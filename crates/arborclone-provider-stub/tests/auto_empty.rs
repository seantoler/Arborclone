//! Empty the Trash by itself (SERVICE-BATCH 3.2): Never by default; after
//! 7, 30 or 90 days, once an hour, by the same code and rules as Empty
//! Trash. Counted cloud calls on the stand-in, the test clock.

mod common;
use common::*;

use arborclone_core::{ProviderEvent, RelPath};

const HOUR: i64 = 60 * 60 * 1000;
const DAY: i64 = 24 * HOUR;
const MIN: i64 = 60 * 1000;

fn deletes(h: &H) -> usize {
    h.mock.count("operations/deletefile") + h.mock.count("operations/purge") + h.mock.count("operations/rmdir")
}

/// A file made here and uploaded, then deleted here: one entry waiting
/// in the Trash.
async fn one_in_the_trash(h: &H) -> i64 {
    h.sync().await;
    h.write_local("a.txt", b"in the cloud");
    h.sync().await;
    assert!(h.mock.get(FS, "a.txt").is_some(), "uploaded");
    std::fs::remove_file(h.local("a.txt")).unwrap();
    h.eng
        .handle_event(ProviderEvent::LocalDeleted {
            drive: h.d.id,
            path: RelPath::new("a.txt").unwrap(),
        })
        .unwrap();
    h.eng.run_until_idle(true, 50).await.unwrap();
    let t = h.eng.trash_list().unwrap();
    assert_eq!(t.len(), 1, "{t:?}");
    t[0].id
}

fn status(h: &H, id: i64) -> String {
    h.eng.db.trash_entry(id).unwrap().unwrap().status
}

#[tokio::test]
async fn never_by_default_deletes_nothing_in_a_simulated_year() {
    let h = harness().await;
    let id = one_in_the_trash(&h).await;
    assert_eq!(h.eng.auto_empty_days().unwrap(), None, "Never is the default");
    let before = deletes(&h);
    for _ in 0..365 * 24 {
        h.clock.advance(HOUR);
        assert!(h.eng.auto_empty_pass().await.unwrap().is_none());
    }
    assert_eq!(deletes(&h), before, "{:?}", h.mock.calls());
    assert_eq!(status(&h, id), "pending");
}

#[tokio::test]
async fn only_the_owners_choices_are_taken() {
    let h = harness().await;
    for d in [7, 30, 90] {
        h.eng.set_auto_empty_days(Some(d)).unwrap();
        assert_eq!(h.eng.auto_empty_days().unwrap(), Some(d));
    }
    for d in [0, 1, 14, 365] {
        assert!(h.eng.set_auto_empty_days(Some(d)).is_err(), "{d} days");
    }
    assert_eq!(h.eng.auto_empty_days().unwrap(), Some(90), "unchanged by a refused one");
    h.eng.set_auto_empty_days(None).unwrap();
    assert_eq!(h.eng.auto_empty_days().unwrap(), None);
}

#[tokio::test]
async fn an_entry_a_minute_younger_than_the_time_is_never_deleted() {
    let h = harness().await;
    let id = one_in_the_trash(&h).await;
    h.eng.set_auto_empty_days(Some(30)).unwrap();
    let before = deletes(&h);
    h.clock.advance(30 * DAY - MIN);
    assert!(h.eng.auto_empty_pass().await.unwrap().is_none());
    assert_eq!(deletes(&h), before);
    assert_eq!(status(&h, id), "pending");
    h.clock.advance(MIN);
    let r = h.eng.auto_empty_pass().await.unwrap().expect("due now");
    assert_eq!((r.emptied, r.put_back), (1, 0));
    assert_eq!(deletes(&h), before + 1);
    assert_eq!(status(&h, id), "emptied");
    assert!(h.mock.get(FS, "a.txt").is_none(), "deleted from the cloud");
    // One row says what the pass did.
    let rows: Vec<String> = h
        .eng
        .db
        .activity(50)
        .unwrap()
        .into_iter()
        .filter(|a| a.message.contains("by itself"))
        .map(|a| a.message)
        .collect();
    assert_eq!(
        rows,
        ["Emptied 1 item from Arborclone's Trash by itself: deleted on this computer more than 30 days ago."]
    );
}

#[tokio::test]
async fn an_entry_changed_in_the_cloud_is_put_back_not_deleted() {
    let h = harness().await;
    let id = one_in_the_trash(&h).await;
    h.eng.set_auto_empty_days(Some(7)).unwrap();
    h.clock.advance(HOUR);
    h.mock.put(FS, "a.txt", b"changed in the cloud since");
    let before = deletes(&h);
    h.clock.advance(7 * DAY);
    let r = h.eng.auto_empty_pass().await.unwrap().expect("due");
    assert_eq!((r.emptied, r.put_back), (0, 1));
    assert_eq!(deletes(&h), before, "{:?}", h.mock.calls());
    assert_eq!(status(&h, id), "cancelled");
    assert_eq!(h.mock.get(FS, "a.txt").unwrap(), b"changed in the cloud since");
    let row = h
        .eng
        .db
        .activity(50)
        .unwrap()
        .into_iter()
        .find(|a| a.message.contains("by itself"))
        .unwrap();
    assert_eq!(
        row.message,
        "Emptied 0 items from Arborclone's Trash by itself: deleted on this computer more than 7 days ago. 1 was put back because it changed in the cloud."
    );
}

#[tokio::test]
async fn a_paused_drive_is_skipped() {
    let h = harness().await;
    let id = one_in_the_trash(&h).await;
    h.eng.set_auto_empty_days(Some(7)).unwrap();
    h.eng.set_paused(h.d.id, true).unwrap();
    h.clock.advance(8 * DAY);
    let before = deletes(&h);
    assert!(h.eng.auto_empty_pass().await.unwrap().is_none());
    assert_eq!(deletes(&h), before);
    assert_eq!(status(&h, id), "pending");
    h.eng.set_paused(h.d.id, false).unwrap();
    assert!(h.eng.auto_empty_pass().await.unwrap().is_some());
    assert_eq!(status(&h, id), "emptied");
}

#[tokio::test]
async fn set_back_to_never_a_pass_not_started_does_nothing() {
    let h = harness().await;
    let id = one_in_the_trash(&h).await;
    h.eng.set_auto_empty_days(Some(7)).unwrap();
    h.clock.advance(8 * DAY);
    h.eng.set_auto_empty_days(None).unwrap();
    let before = deletes(&h);
    assert!(h.eng.auto_empty_pass().await.unwrap().is_none());
    assert_eq!(deletes(&h), before);
    assert_eq!(status(&h, id), "pending");
}

fn said(h: &H) -> Vec<String> {
    h.eng
        .db
        .activity(50)
        .unwrap()
        .into_iter()
        .filter(|a| a.message.contains("by itself"))
        .map(|a| a.message)
        .collect()
}

/// D-104: the service's worker has the file in hand when the pass begins.
/// The pass counted at once, so its row said "Emptied 0 items" although
/// the file was deleted a moment later.
#[tokio::test]
async fn a_deletion_already_in_hand_is_waited_for_and_counted() {
    let h = harness().await;
    let id = one_in_the_trash(&h).await;
    h.eng.set_auto_empty_days(Some(30)).unwrap();
    h.clock.advance(31 * DAY);
    let held = h.eng.hold_for_test(h.d.id, &RelPath::new("a.txt").unwrap());
    let release = tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
        drop(held);
    });
    let r = h.eng.auto_empty_pass().await.unwrap().expect("due");
    release.await.unwrap();
    assert_eq!((r.emptied, r.put_back), (1, 0), "{:?}", said(&h));
    assert_eq!(status(&h, id), "emptied");
    assert!(h.mock.get(FS, "a.txt").is_none(), "deleted from the cloud");
    assert_eq!(
        said(&h),
        ["Emptied 1 item from Arborclone's Trash by itself: deleted on this computer more than 30 days ago."]
    );
}

/// D-104: past the time limit the row says what is still going on, and the
/// deletion is not given up.
#[tokio::test]
async fn past_the_time_limit_the_row_says_what_is_still_being_deleted() {
    let h = harness().await;
    let id = one_in_the_trash(&h).await;
    h.eng.set_auto_empty_days(Some(30)).unwrap();
    h.clock.advance(31 * DAY);
    let held = h.eng.hold_for_test(h.d.id, &RelPath::new("a.txt").unwrap());
    let r = h
        .eng
        .auto_empty_pass_within(std::time::Duration::from_millis(300))
        .await
        .unwrap()
        .expect("due");
    assert_eq!((r.emptied, r.put_back, r.going_on), (0, 0, 1));
    assert_eq!(
        said(&h),
        ["Emptied 0 items from Arborclone's Trash by itself: deleted on this computer more than 30 days ago. 1 more is still being deleted."]
    );
    assert_eq!(status(&h, id), "pending");
    drop(held);
    h.eng.run_until_idle(false, 50).await.unwrap();
    assert_eq!(status(&h, id), "emptied");
    assert!(h.mock.get(FS, "a.txt").is_none(), "deleted from the cloud");
}

//! The steps of one drive never hold up another drive's (found on 27 Dec in
//! the test machine, D-112): the steps due were taken oldest first, 256 at a
//! time, and only then was looked which of them can run. A drive with more
//! than that many waiting steps that can't run filled every batch, and no
//! drive synced any more.

mod common;
use common::*;

const MANY: usize = 700;

/// The harness's drive with `MANY` waiting uploads, all older than the one
/// upload that waits on a second drive.
async fn two_drives() -> (H, arborclone_core::Drive) {
    let h = harness().await;
    h.mock.add_remote("s");
    let other = h.eng.connect_remote("s", Some("Other")).await.unwrap();
    h.eng.run_until_idle(true, 50).await.unwrap();
    for i in 0..MANY {
        h.write_local(&format!("new-{i}.txt"), b"waits");
    }
    h.eng.scan_drive(h.d.id).unwrap();
    let mine = h.stub.path_of(&other, &rp("mine.txt"));
    std::fs::create_dir_all(mine.parent().unwrap()).unwrap();
    std::fs::write(&mine, b"to be uploaded").unwrap();
    h.eng.scan_drive(other.id).unwrap();
    assert!(h.eng.db.ops_for(h.d.id).unwrap().len() >= MANY);
    assert!(!h.eng.db.ops_for(other.id).unwrap().is_empty());
    h.clock.advance(60_000);
    (h, other)
}

/// As the service's loop does it, on a disk where each batch takes a while.
async fn rounds(h: &H, n: usize) {
    for _ in 0..n {
        h.eng.run_due().await.unwrap();
        h.clock.advance(2_500);
    }
}

#[tokio::test]
async fn a_drive_whose_folder_was_deleted_is_disconnected_and_the_others_sync() {
    let (h, _other) = two_drives().await;
    std::fs::remove_dir_all(h.stub.drive_dir(&h.d)).unwrap();
    let before = h.mock.store(FS).files.len();
    rounds(&h, 12).await;
    assert_eq!(
        h.mock.get("s:", "mine.txt").as_deref(),
        Some(&b"to be uploaded"[..]),
        "the other drive's upload waits behind {} steps",
        h.eng.db.ops_for(h.d.id).unwrap().len()
    );
    assert_eq!(
        h.eng.drive(h.d.id).unwrap().state,
        arborclone_core::DriveState::Disconnected
    );
    assert!(h.eng.db.ops_for(h.d.id).unwrap().is_empty());
    assert!(h.eng.trash_list().unwrap().is_empty());
    assert_eq!(h.mock.store(FS).files.len(), before, "nothing was changed in the cloud");
}

#[tokio::test]
async fn a_paused_drive_with_many_waiting_steps_holds_up_no_other_drive() {
    let (h, _other) = two_drives().await;
    h.eng.set_paused(h.d.id, true).unwrap();
    rounds(&h, 3).await;
    assert_eq!(h.mock.get("s:", "mine.txt").as_deref(), Some(&b"to be uploaded"[..]));
    assert_eq!(h.mock.get(FS, "new-0.txt"), None, "the paused drive uploads nothing");
    // And its own steps are all still there for later.
    h.eng.set_paused(h.d.id, false).unwrap();
    rounds(&h, 6).await;
    assert_eq!(h.mock.store(FS).files.len(), MANY);
}

#[tokio::test]
async fn a_held_drive_with_many_waiting_steps_holds_up_no_other_drive() {
    let (h, _other) = two_drives().await;
    h.eng
        .db
        .set_attention(h.d.id, Some("its folder is gone from the cloud"))
        .unwrap();
    rounds(&h, 3).await;
    assert_eq!(h.mock.get("s:", "mine.txt").as_deref(), Some(&b"to be uploaded"[..]));
    assert_eq!(h.mock.get(FS, "new-0.txt"), None);
}

/// Two busy drives take turns: the one that queued first doesn't have to be
/// through before the other begins.
#[tokio::test]
async fn two_busy_drives_take_turns() {
    let (h, _other) = two_drives().await;
    rounds(&h, 1).await;
    assert_eq!(h.mock.get("s:", "mine.txt").as_deref(), Some(&b"to be uploaded"[..]));
    let done = h.mock.store(FS).files.len();
    assert!(done > 0 && done < MANY, "{done}");
}

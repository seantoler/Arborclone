//! Where the file of an activity row is now (the feel batch, D-136): the
//! panel's rows offer Restore for one in the Trash and nothing for one that
//! is gone, and never call a file gone that may still be there.

mod common;
use common::*;

use arborclone_core::db::ActivityQuery;
use arborclone_core::engine::now_at::NowAt;

/// The newest row about `path`, and where the engine says its file is.
fn now(h: &H, path: &str) -> Option<NowAt> {
    let rows = h
        .eng
        .db
        .activity_query(&ActivityQuery {
            limit: 200,
            ..Default::default()
        })
        .unwrap();
    let all = h.eng.now_at(&rows).unwrap();
    assert_eq!(all.len(), rows.len());
    let i = rows
        .iter()
        .position(|a| a.path.as_deref() == Some(path))
        .unwrap_or_else(|| panic!("no row for {path}: {rows:#?}"));
    all[i].clone()
}

/// The oldest row about `path`: the one from before what happened since.
fn first(h: &H, path: &str) -> Option<NowAt> {
    let rows = h
        .eng
        .db
        .activity_query(&ActivityQuery {
            limit: 200,
            ..Default::default()
        })
        .unwrap();
    let i = rows.iter().rposition(|a| a.path.as_deref() == Some(path)).unwrap();
    h.eng.now_at(&rows).unwrap()[i].clone()
}

async fn uploaded(files: &[&str]) -> H {
    let h = harness().await;
    h.sync().await;
    for f in files {
        std::fs::create_dir_all(h.local(f).parent().unwrap()).unwrap();
        h.write_local(f, f.as_bytes());
    }
    h.sync().await;
    h
}

#[tokio::test]
async fn a_file_is_here_then_in_the_trash_then_gone_with_the_time() {
    let h = uploaded(&["a.txt", "Old/b.txt", "stays.txt"]).await;
    assert_eq!(now(&h, "a.txt"), Some(NowAt::Here));
    // In the Trash by itself, and with the folder it was in.
    std::fs::remove_file(h.local("a.txt")).unwrap();
    std::fs::remove_dir_all(h.local("Old")).unwrap();
    h.sync().await;
    let list = h.eng.trash_list().unwrap();
    let id = |p: &str| list.iter().find(|t| t.path == rp(p)).unwrap().id;
    let there = |s: Option<NowAt>| match s {
        Some(NowAt::Trash { trash_id, .. }) => trash_id,
        o => panic!("not in the Trash: {o:?}"),
    };
    assert_eq!(there(first(&h, "a.txt")), id("a.txt"));
    assert_eq!(there(first(&h, "Old/b.txt")), id("Old"));
    assert_eq!(now(&h, "stays.txt"), Some(NowAt::Here));
    // Deleted from the cloud: gone, and it is known since when.
    h.eng.request_empty_trash().unwrap();
    h.sync().await;
    for p in ["a.txt", "Old/b.txt"] {
        let s = first(&h, p);
        assert!(
            matches!(s, Some(NowAt::Gone { deleted_at: Some(t) }) if t > 0),
            "{p}: {s:?}"
        );
    }
    // Made again under the same name: the old row's file is there again.
    h.write_local("a.txt", b"new");
    h.sync().await;
    assert_eq!(first(&h, "a.txt"), Some(NowAt::Here));
}

#[tokio::test]
async fn a_renamed_file_is_gone_under_its_old_name_and_was_not_deleted() {
    let h = uploaded(&["before.txt"]).await;
    std::fs::rename(h.local("before.txt"), h.local("after.txt")).unwrap();
    h.sync().await;
    let s = first(&h, "before.txt");
    // The stub sees a rename as a file gone and a new one: whichever way it
    // went, a deletion is only said when a row says so.
    let rows = h.eng.db.deletions(h.d.id).unwrap();
    match s {
        Some(NowAt::Gone { deleted_at }) => assert_eq!(deleted_at.is_some(), rows.contains_key("before.txt")),
        Some(NowAt::Trash { .. }) => {}
        o => panic!("{o:?}"),
    }
    assert_eq!(now(&h, "after.txt"), Some(NowAt::Here));
}

#[tokio::test]
async fn a_new_file_that_could_not_be_uploaded_is_never_called_gone() {
    let h = harness().await;
    h.sync().await;
    h.write_local("new.txt", b"not in the cloud yet");
    h.eng.scan_drive(h.d.id).unwrap();
    h.eng.db.log_activity(
        Some(h.d.id),
        Some(&rp("new.txt")),
        "upload",
        "Could not upload yet.",
        true,
    );
    let s = now(&h, "new.txt");
    assert!(!matches!(s, Some(NowAt::Gone { .. })), "{s:?}");
}

#[tokio::test]
async fn of_a_disconnected_drive_nothing_is_said() {
    let h = uploaded(&["a.txt"]).await;
    let mut d = h.eng.drive(h.d.id).unwrap();
    d.state = arborclone_core::DriveState::Disconnected;
    h.eng.db.update_drive(&d).unwrap();
    assert_eq!(now(&h, "a.txt"), None);
}

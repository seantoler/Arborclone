//! The engine while the Arborclone folder is moved (D-101): nothing begins,
//! no cloud is written to, no record changes, and in the new place
//! everything is as it was.

mod common;

use std::path::PathBuf;
use std::sync::Arc;

use arborclone_core::moving::*;
use arborclone_core::*;
use arborclone_provider_stub::moving::StubDisk;
use arborclone_provider_stub::StubProvider;
use common::*;

/// The engine started again on the folder at `root`, as after the switch.
fn started_on(h: &H, root: PathBuf) -> (Arc<Engine>, Arc<StubProvider>) {
    let p = Arc::new(StubProvider::new(root, h.tmp.path().join("recycle")));
    let e = Engine::new(
        h.eng.db.clone(),
        h.eng.api.clone(),
        p.clone(),
        h.clock.clone(),
        default_settings(),
        h.tmp.path().join("state"),
    );
    (e, p)
}

/// Everything the service does by itself.
async fn by_itself(h: &H, e: &std::sync::Arc<Engine>) {
    e.set_auto_empty_days(Some(7)).unwrap();
    for _ in 0..3 {
        h.clock.advance(100 * 24 * 60 * 60_000);
        e.scan_drive(h.d.id).unwrap();
        e.run_due().await.unwrap();
        e.poll_drive(h.d.id).await.unwrap();
        e.poll_hot(h.d.id).await.unwrap();
        e.auto_empty_pass().await.unwrap();
        e.run_until_idle(true, 20).await.unwrap();
    }
    e.set_auto_empty_days(None).unwrap();
}

#[tokio::test]
async fn while_it_is_held_nothing_begins() {
    let h = busy_drive().await;
    let before = records(&h.eng);
    let calls = h.mock.calls().len();
    h.eng.hold_for_move();
    assert!(h.eng.moving() && h.eng.at_rest());
    by_itself(&h, &h.eng).await;
    assert_eq!(records(&h.eng), before);
    assert_eq!(h.mock.calls().len(), calls, "no cloud is asked anything");
    h.eng.end_move_hold();
    h.sync().await;
    assert_eq!(h.remote("docs/edited.txt").unwrap(), b"edited here, not uploaded");
}

#[tokio::test]
async fn what_is_under_way_is_waited_for() {
    let h = harness().await;
    let w = h.eng.begin_work().expect("nothing is being moved");
    h.eng.hold_for_move();
    assert!(!h.eng.at_rest());
    assert!(h.eng.begin_work().is_none(), "nothing new");
    drop(w);
    assert!(h.eng.at_rest());
    let t = h.eng.transfers.start(
        h.d.id,
        "Cloud",
        &rp("a.txt"),
        engine::progress::Direction::Download,
        10,
        None,
    );
    assert!(!h.eng.at_rest(), "a download the system asked for");
    drop(t);
    assert!(h.eng.at_rest());
}

/// To another disk: the new folder holds copies of the files with content
/// and nothing else, until it is settled.
#[tokio::test]
async fn in_the_new_place_everything_is_as_it_was() {
    let h = busy_drive().await;
    h.put("docs/later/deep.txt", b"deep");
    let disk = StubDisk::new(h.tmp.path().join("bin"));
    let before = records(&h.eng);
    let writes = h.mock.remote_write_calls();
    h.eng.hold_for_move();
    let from = h.stub.root().to_path_buf();
    let to = h.tmp.path().join("new disk").join("Arborclone");
    std::fs::create_dir_all(&to).unwrap();
    let mut list = List::new();
    while copy_changes(&disk, &from, &to, &mut list, &|_| Ok(()))
        .unwrap()
        .is_some()
    {}
    let places = Places::new(&disk, &list);
    assert_eq!(h.eng.not_yet_known_in_cloud(&places).unwrap(), None);
    let (e, p) = started_on(&h, to.clone());
    e.hold_for_move();
    assert_eq!(
        p.local_status(&h.d, &rp("docs/cloud-only.txt")).unwrap(),
        LocalStatus::Absent
    );
    assert!(e.settle_after_move(Some(&places)).unwrap().is_empty());
    assert_eq!(
        p.local_status(&h.d, &rp("docs/cloud-only.txt")).unwrap(),
        LocalStatus::Placeholder
    );
    assert_eq!(
        p.local_status(&h.d, &rp("docs/gone.txt")).unwrap(),
        LocalStatus::Absent,
        "deleted before"
    );
    assert!(
        e.settle_after_move(Some(&places)).unwrap().is_empty(),
        "again, after a cut"
    );
    assert_eq!(records(&e), before, "no record changes");
    assert_eq!(h.mock.remote_write_calls(), writes);
    // The old files: only what the cloud has exactly so is deleted.
    let up = e.uploaded_files(&places).unwrap();
    let in_cloud = |p: &std::path::Path| up.get(&places.key(p)).is_some_and(|fp| list[p].is(fp));
    let left = clear_old(&disk, &from, &list, &in_cloud).unwrap();
    assert!(left.is_empty(), "{left:?}");
    assert!(!from.exists());
    let mut binned: Vec<_> = disk
        .recycled()
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().to_string())
        .collect();
    binned.sort();
    // The renamed one: the record still has the old name, so in doubt.
    assert_eq!(binned, ["edited.txt", "new name.txt", "new.txt"]);
    // Syncing goes on: what waited runs, nothing is taken for deleted.
    e.end_move_hold();
    e.sync_drive_now(h.d.id).await.unwrap();
    e.sync_drive_now(h.d.id).await.unwrap();
    assert_eq!(h.remote("docs/edited.txt").unwrap(), b"edited here, not uploaded");
    assert_eq!(h.remote("docs/new.txt").unwrap(), b"new here, not uploaded");
    assert_eq!(h.remote("docs/new name.txt").unwrap(), b"docs/old name.txt");
    assert!(h.remote("docs/old name.txt").is_none());
    assert!(h.remote("docs/gone.txt").is_none(), "Empty Trash was asked for before");
    assert_eq!(h.remote("docs/cloud-only.txt").unwrap(), b"docs/cloud-only.txt");
    assert!(e.trash_list().unwrap().is_empty());
    assert_eq!(
        p.local_status(&h.d, &rp("docs/later/deep.txt")).unwrap(),
        LocalStatus::Placeholder
    );
}

/// A cloud-only file renamed here a moment ago: the records have it under
/// the old name, so it could not be made again.
#[tokio::test]
async fn a_cloud_only_file_the_records_do_not_have_stops_the_move() {
    let h = busy_drive().await;
    let stub_file = |n: &str| h.local("docs").join(format!("{n}.sclstub"));
    std::fs::rename(stub_file("cloud-only.txt"), stub_file("other.txt")).unwrap();
    h.eng.hold_for_move();
    let disk = StubDisk::new(h.tmp.path().join("bin"));
    let mut list = List::new();
    let work = h.tmp.path().join("work");
    std::fs::create_dir(&work).unwrap();
    copy_changes(&disk, h.stub.root(), &work, &mut list, &|_| Ok(())).unwrap();
    let places = Places::new(&disk, &list);
    assert_eq!(
        h.eng.not_yet_known_in_cloud(&places).unwrap().as_deref(),
        Some("Cloud/docs/other.txt")
    );
}

/// What cannot be put back is not taken for deleted.
#[tokio::test]
async fn a_cloud_only_file_that_cannot_be_put_back_comes_with_the_next_look() {
    let h = harness().await;
    h.put("a.txt", b"a");
    h.sync().await;
    let writes = h.mock.remote_write_calls();
    h.eng.hold_for_move();
    std::fs::remove_file(h.local("a.txt.sclstub")).unwrap();
    h.eng.forget_until_next_look(&[(h.d.id, rp("a.txt"))]).unwrap();
    h.eng.end_move_hold();
    h.sync().await;
    assert!(h.is_placeholder("a.txt"));
    assert!(h.eng.trash_list().unwrap().is_empty());
    assert_eq!(h.mock.remote_write_calls(), writes);
}

/// A drive's folder deleted while the move waited: disconnected, as always.
#[tokio::test]
async fn a_drive_whose_folder_was_deleted_is_disconnected_not_emptied() {
    let h = harness().await;
    h.put("a.txt", b"a");
    h.sync().await;
    h.eng.hold_for_move();
    std::fs::remove_dir_all(h.stub.drive_dir(&h.d)).unwrap();
    let writes = h.mock.remote_write_calls();
    h.eng.settle_after_move(None).unwrap();
    assert_eq!(h.eng.drive(h.d.id).unwrap().state, DriveState::Disconnected);
    h.eng.end_move_hold();
    h.eng.run_until_idle(true, 10).await.unwrap();
    assert!(h.eng.trash_list().unwrap().is_empty());
    assert_eq!(h.mock.remote_write_calls(), writes);
}

//! A drive's main folder deleted, but not to the end (D-113, found on
//! 27 Dec in the test machine): the folder is still here and the files in
//! it are gone. Nobody deleted those one by one, so none may wait in
//! Arborclone's Trash, from where emptying it deletes them in the cloud.

mod common;
use common::*;

use arborclone_core::*;

const FILES: [&str; 5] = ["A/1.txt", "A/2.txt", "A/deep/x.txt", "B/1.txt", "top.txt"];
/// As Windows deletes: what is in a folder before the folder.
const GONE: [&str; 8] = [
    "A/1.txt",
    "A/2.txt",
    "A/deep/x.txt",
    "A/deep",
    "A",
    "B/1.txt",
    "B",
    "top.txt",
];

async fn drive() -> H {
    let h = harness().await;
    for f in FILES {
        h.put(f, f.as_bytes());
    }
    h.sync().await;
    h.open("B/1.txt").await;
    h.sync().await;
    assert!(h.eng.db.ops(None).unwrap().is_empty());
    h
}

fn delete_here(h: &H, p: &str) {
    let path = h.local(p);
    // A cloud-only file of the stand-in is an empty file beside the name.
    let mut only_in_cloud = path.clone().into_os_string();
    only_in_cloud.push(arborclone_provider_stub::STUB_EXT);
    if path.is_dir() {
        std::fs::remove_dir_all(path).unwrap();
    } else if path.exists() {
        std::fs::remove_file(path).unwrap();
    } else if std::path::Path::new(&only_in_cloud).exists() {
        std::fs::remove_file(only_in_cloud).unwrap();
    }
    assert_eq!(h.status(p), LocalStatus::Absent, "{p} is still here");
}

fn with_drive(h: &H, p: &str) {
    h.eng
        .handle_event(ProviderEvent::LocalDeletedWithDrive {
            drive: h.d.id,
            path: rp(p),
        })
        .unwrap();
}

fn on_its_own(h: &H, p: &str) {
    h.eng
        .handle_event(ProviderEvent::LocalDeleted {
            drive: h.d.id,
            path: rp(p),
        })
        .unwrap();
}

async fn settle(h: &H) {
    for _ in 0..12 {
        h.clock.advance(2_000);
        h.eng.run_due().await.unwrap();
    }
    h.sync().await;
}

fn in_trash(h: &H) -> Vec<String> {
    let mut v: Vec<String> = h.eng.trash_list().unwrap().iter().map(|t| t.path.to_string()).collect();
    v.sort();
    v
}

fn all_back(h: &H, files: &[&str]) {
    for f in files {
        // A folder nobody opened lists its files when it is opened.
        let listed = h.stub.is_populated(&h.d, &rp(f).parent().unwrap_or_default());
        assert!(!listed || h.status(f) != LocalStatus::Absent, "{f} is not back");
        assert_eq!(h.item(f).unwrap().local_state, LocalState::Placeholder, "{f}");
    }
}

async fn nothing_is_deleted_by_emptying(h: &H) {
    h.eng.request_empty_trash().unwrap();
    settle(h).await;
    for f in FILES {
        assert_eq!(h.remote(f).as_deref(), Some(f.as_bytes()), "{f} in the cloud");
    }
}

#[tokio::test]
async fn files_of_a_main_folder_that_stayed_come_back() {
    let h = drive().await;
    for p in GONE {
        delete_here(&h, p);
        with_drive(&h, p);
    }
    settle(&h).await;
    assert_eq!(in_trash(&h), Vec::<String>::new());
    all_back(&h, &FILES);
    assert_eq!(h.eng.drive(h.d.id).unwrap().state, DriveState::Connected);
    let said: Vec<_> = h
        .eng
        .db
        .activity(50)
        .unwrap()
        .into_iter()
        .filter(|a| a.message.contains("was not deleted"))
        .collect();
    assert_eq!(said.len(), 1, "one line for the whole delete: {said:?}");
    nothing_is_deleted_by_emptying(&h).await;
}

/// A long delete: the first files are in the Trash before Windows asks for
/// the main folder.
#[tokio::test]
async fn files_already_in_the_trash_come_back_too() {
    let h = drive().await;
    for p in GONE {
        delete_here(&h, p);
        on_its_own(&h, p);
    }
    h.sync().await;
    assert!(!in_trash(&h).is_empty(), "the test needs entries in the Trash");
    for p in GONE {
        with_drive(&h, p);
    }
    settle(&h).await;
    assert_eq!(in_trash(&h), Vec::<String>::new());
    all_back(&h, &FILES);
    nothing_is_deleted_by_emptying(&h).await;
}

/// What was deleted by itself before stays in the Trash, also when the
/// folder it was in went to the Trash as a whole afterwards.
#[tokio::test]
async fn a_file_deleted_on_its_own_before_stays_in_the_trash() {
    let h = drive().await;
    delete_here(&h, "A/1.txt");
    on_its_own(&h, "A/1.txt");
    h.sync().await;
    assert_eq!(in_trash(&h), ["A/1.txt"]);
    for p in &GONE[1..] {
        delete_here(&h, p);
        on_its_own(&h, p);
    }
    h.sync().await;
    for p in &GONE[1..] {
        with_drive(&h, p);
    }
    settle(&h).await;
    assert_eq!(in_trash(&h), ["A/1.txt"]);
    assert_eq!(h.item("A/1.txt").unwrap().local_state, LocalState::Trashed);
    all_back(&h, &FILES[1..]);
}

/// The main folder went after all: the drive is disconnected, as before.
#[tokio::test]
async fn a_main_folder_that_went_disconnects_the_drive() {
    let h = drive().await;
    for p in GONE {
        delete_here(&h, p);
        with_drive(&h, p);
    }
    std::fs::remove_dir_all(h.stub.drive_dir(&h.d)).unwrap();
    for _ in 0..12 {
        h.clock.advance(2_000);
        h.eng.run_due().await.unwrap();
    }
    assert_eq!(h.eng.drive(h.d.id).unwrap().state, DriveState::Disconnected);
    assert!(h.eng.db.ops_for(h.d.id).unwrap().is_empty());
    assert!(h.eng.db.trash(Some("pending")).unwrap().is_empty());
    for f in FILES {
        assert!(h.remote(f).is_some(), "{f} in the cloud");
    }
}

/// While files still go, none is put back.
#[tokio::test]
async fn nothing_comes_back_while_the_delete_goes_on() {
    let h = drive().await;
    for p in GONE {
        delete_here(&h, p);
        with_drive(&h, p);
        h.clock.advance(2_500);
        h.eng.run_due().await.unwrap();
        assert_eq!(h.status(p), LocalStatus::Absent, "{p} came back during the delete");
    }
    settle(&h).await;
    assert_eq!(in_trash(&h), Vec::<String>::new());
    all_back(&h, &FILES);
}

/// The service stopped between the delete and putting the files back.
#[tokio::test]
async fn a_restart_in_between_loses_none() {
    let h = drive().await;
    for p in GONE {
        delete_here(&h, p);
        with_drive(&h, p);
    }
    let again = Engine::new(
        h.eng.db.clone(),
        std::sync::Arc::new(h.mock.clone()),
        h.stub.clone(),
        h.clock.clone(),
        default_settings(),
        h.tmp.path().join("state"),
    );
    let h = H { eng: again, ..h };
    // As at every start: what changed meanwhile is looked for first.
    h.eng.scan_drive(h.d.id).unwrap();
    settle(&h).await;
    assert_eq!(in_trash(&h), Vec::<String>::new());
    all_back(&h, &FILES);
    nothing_is_deleted_by_emptying(&h).await;
}

/// A new file saved under the same name meanwhile is never overwritten.
#[tokio::test]
async fn a_new_file_under_the_same_name_is_kept() {
    let h = drive().await;
    for p in GONE {
        delete_here(&h, p);
        with_drive(&h, p);
    }
    h.write_local("top.txt", b"written after the delete");
    settle(&h).await;
    assert_eq!(in_trash(&h), Vec::<String>::new());
    let mut found: Vec<Vec<u8>> = h.read_local("top.txt").into_iter().collect();
    for c in h.conflict_copies("") {
        found.extend(h.read_local(&c));
    }
    assert!(
        found.contains(&b"written after the delete".to_vec()),
        "the new file is gone"
    );
    all_back(&h, &FILES[..4]);
}

/// The same found at a start (D-134): no call to the cloud but reads, in
/// fact none at all, and an edit that waited goes nowhere.
#[tokio::test]
async fn a_main_folder_deleted_while_closed_disconnects_the_drive() {
    let h = drive().await;
    h.open("A/1.txt").await;
    h.write_local("A/1.txt", b"edited, not uploaded");
    h.eng.scan_drive(h.d.id).unwrap();
    std::fs::remove_dir_all(h.stub.drive_dir(&h.d)).unwrap();
    let calls = h.mock.calls().len();
    h.eng.come_in_at_start(&h.d).unwrap();
    assert!(!h.stub.drive_dir(&h.d).exists(), "made again");
    for _ in 0..12 {
        h.clock.advance(2_000);
        h.eng.run_due().await.unwrap();
    }
    assert_eq!(h.eng.drive(h.d.id).unwrap().state, DriveState::Disconnected);
    assert!(h.eng.db.ops_for(h.d.id).unwrap().is_empty());
    assert!(h.eng.db.trash(Some("pending")).unwrap().is_empty());
    assert_eq!(h.mock.calls().len(), calls, "the cloud was asked");
    for f in FILES {
        assert_eq!(h.remote(f).as_deref(), Some(f.as_bytes()), "{f} in the cloud");
    }
}

/// Closed while it was being connected for the first time: its folder was
/// never there, and nobody deleted it.
#[tokio::test]
async fn a_drive_whose_connecting_was_cut_off_gets_its_folder() {
    let h = harness().await;
    std::fs::remove_dir_all(h.stub.drive_dir(&h.d)).unwrap();
    assert!(h.eng.db.last_poll(h.d.id).unwrap().is_none());
    h.eng.come_in_at_start(&h.d).unwrap();
    assert!(h.stub.drive_dir(&h.d).is_dir());
    assert_eq!(h.eng.drive(h.d.id).unwrap().state, DriveState::Connected);
}

//! A folder deleted here is in Arborclone's Trash, and the user makes a folder
//! with the same name again and puts files in it (found by the property
//! test on 27 December, D-121).

mod common;

use common::*;

/// `docs` with two files, deleted here: one entry in the Trash.
async fn docs_in_the_trash() -> H {
    let h = harness().await;
    h.put("docs/old.txt", b"old");
    h.put("docs/same.txt", b"the first one");
    h.sync().await;
    h.open("docs/same.txt").await;
    h.stub.delete_folder(&h.d, &rp("docs")).unwrap();
    h.sync().await;
    assert_eq!(in_trash(&h), ["docs"]);
    h
}

fn in_trash(h: &H) -> Vec<String> {
    let mut v: Vec<String> = h.eng.trash_list().unwrap().iter().map(|t| t.path.to_string()).collect();
    v.sort();
    v
}

/// Its new files reach the cloud. The old ones stay in the Trash, except
/// one that was saved again under its old name: that is an edit, as it is
/// for a file deleted on its own.
#[tokio::test]
async fn new_files_in_it_are_uploaded_and_the_old_ones_stay_in_the_trash() {
    let h = docs_in_the_trash().await;
    h.write_local("docs/new.txt", b"new");
    h.write_local("docs/same.txt", b"the second one");
    h.write_local("docs/more/deep.txt", b"deep");
    h.sync().await;
    h.sync().await;
    assert_eq!(h.remote("docs/new.txt").as_deref(), Some(&b"new"[..]));
    assert_eq!(h.remote("docs/same.txt").as_deref(), Some(&b"the second one"[..]));
    assert_eq!(h.remote("docs/more/deep.txt").as_deref(), Some(&b"deep"[..]));
    assert_eq!(in_trash(&h), ["docs/old.txt"]);
    assert_eq!(
        h.remote("docs/old.txt").as_deref(),
        Some(&b"old"[..]),
        "until the Trash is emptied"
    );

    h.eng.request_empty_trash().unwrap();
    h.sync().await;
    assert_eq!(h.remote("docs/old.txt"), None);
    for (p, c) in [
        ("docs/new.txt", &b"new"[..]),
        ("docs/same.txt", b"the second one"),
        ("docs/more/deep.txt", b"deep"),
    ] {
        assert_eq!(h.remote(p).as_deref(), Some(c));
        assert_eq!(h.read_local(p).as_deref(), Some(c));
    }
}

/// Restore after that brings the old files back beside the new ones.
#[tokio::test]
async fn restoring_the_old_files_leaves_the_new_ones() {
    let h = docs_in_the_trash().await;
    h.write_local("docs/new.txt", b"new");
    h.sync().await;
    h.sync().await;
    h.eng.restore_all().unwrap();
    h.sync().await;
    assert!(in_trash(&h).is_empty());
    assert!(h.is_placeholder("docs/old.txt"));
    assert_eq!(h.read_local("docs/same.txt").as_deref(), Some(&b"the first one"[..]));
    assert_eq!(h.read_local("docs/new.txt").as_deref(), Some(&b"new"[..]));
    assert_eq!(h.remote("docs/new.txt").as_deref(), Some(&b"new"[..]));
}

/// A file is taken out of the Trash right after the folder it was in was
/// deleted too, before the service got to that. The file comes back, and
/// the rest of the folder goes to the Trash.
#[tokio::test]
async fn a_file_restored_right_after_its_folder_was_deleted_comes_back() {
    let h = harness().await;
    for f in ["docs/a.txt", "docs/b.txt"] {
        h.put(f, f.as_bytes());
    }
    h.sync().await;
    std::fs::remove_file(h.local("docs/a.txt.sclstub")).unwrap();
    h.sync().await;
    assert_eq!(in_trash(&h), ["docs/a.txt"]);
    h.stub.delete_folder(&h.d, &rp("docs")).unwrap();
    let gone = arborclone_core::ProviderEvent::LocalDeleted {
        drive: h.d.id,
        path: rp("docs"),
    };
    h.eng.handle_event(gone).unwrap();
    h.eng.restore_all().unwrap();
    h.sync().await;
    assert_eq!(in_trash(&h), ["docs/b.txt"]);
    assert!(h.is_placeholder("docs/a.txt"));
    h.eng.request_empty_trash().unwrap();
    h.sync().await;
    assert!(h.remote("docs/a.txt").is_some());
    assert_eq!(h.remote("docs/b.txt"), None);
}

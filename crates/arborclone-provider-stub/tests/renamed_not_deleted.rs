//! A file goes to Arborclone's Trash only when it was deleted here (D-127).
//! While a rename of it, or of a folder it is or was in, waits or runs, was
//! just taken over from the cloud, or failed, a missing file is shown as
//! cloud-only again. A real delete still counts, also right after a rename.

mod common;
use common::*;

use arborclone_core::*;
use arborclone_rclone::ErrorKind;

const FILES: [&str; 4] = ["Books/1.txt", "Books/2.txt", "Books/in/3.txt", "Other/4.txt"];

/// The files, downloaded or cloud-only.
async fn drive(downloaded: bool) -> H {
    let h = harness().await;
    for f in FILES {
        h.put(f, f.as_bytes());
    }
    h.sync().await;
    if downloaded {
        for f in FILES {
            h.open(f).await;
        }
        h.sync().await;
    }
    h
}

/// Where `p` is on disk: the file, its cloud-only entry, or the folder.
fn on_disk(h: &H, p: &str) -> std::path::PathBuf {
    let path = h.local(p);
    if path.exists() {
        return path;
    }
    let mut s = path.into_os_string();
    s.push(arborclone_provider_stub::STUB_EXT);
    s.into()
}

fn rename(h: &H, from: &str, to: &str) {
    let src = on_disk(h, from);
    let mut dst = h.local(to).into_os_string();
    if src
        .extension()
        .is_some_and(|e| arborclone_provider_stub::STUB_EXT.ends_with(e.to_str().unwrap()))
    {
        dst.push(arborclone_provider_stub::STUB_EXT);
    }
    std::fs::rename(src, dst).unwrap();
    let (drive, from, to) = (h.d.id, rp(from), rp(to));
    h.eng
        .handle_event(ProviderEvent::LocalRenamed { drive, from, to })
        .unwrap();
}

fn delete(h: &H, p: &str) {
    let at = on_disk(h, p);
    if at.is_dir() {
        std::fs::remove_dir_all(at).unwrap();
    } else {
        std::fs::remove_file(at).unwrap();
    }
    let (drive, path) = (h.d.id, rp(p));
    h.eng.handle_event(ProviderEvent::LocalDeleted { drive, path }).unwrap();
}

async fn settle(h: &H) {
    for _ in 0..5 {
        h.sync().await;
        h.clock.advance(5_000);
    }
}

fn trash(h: &H) -> Vec<String> {
    let mut t: Vec<String> = h.eng.trash_list().unwrap().iter().map(|t| t.path.to_string()).collect();
    t.sort();
    t
}

fn cloud(h: &H) -> Vec<String> {
    h.mock.store(FS).files.keys().cloned().collect()
}

#[tokio::test]
async fn a_file_deleted_right_after_its_folder_was_renamed_here_goes_to_the_trash() {
    for downloaded in [false, true] {
        let h = drive(downloaded).await;
        rename(&h, "Books", "Archive");
        delete(&h, "Archive/1.txt");
        delete(&h, "Archive/in/3.txt");
        settle(&h).await;
        assert_eq!(
            trash(&h),
            ["Archive/1.txt", "Archive/in/3.txt"],
            "downloaded: {downloaded}"
        );
        assert!(cloud(&h).contains(&"Archive/1.txt".to_string()), "only in the Trash");
        assert_ne!(h.status("Archive/2.txt"), LocalStatus::Absent);
    }
}

#[tokio::test]
async fn a_file_deleted_right_before_its_folder_was_renamed_here_goes_to_the_trash() {
    for downloaded in [false, true] {
        let h = drive(downloaded).await;
        delete(&h, "Books/1.txt");
        rename(&h, "Books", "Archive");
        rename(&h, "Archive", "Shelf");
        settle(&h).await;
        assert_eq!(trash(&h), ["Shelf/1.txt"], "downloaded: {downloaded}");
        assert!(cloud(&h).contains(&"Shelf/1.txt".to_string()), "only in the Trash");
        assert_ne!(h.status("Shelf/2.txt"), LocalStatus::Absent);
    }
}

#[tokio::test]
async fn a_folder_deleted_right_after_it_was_renamed_here_goes_to_the_trash() {
    for downloaded in [false, true] {
        for what in ["Archive", "Archive/in"] {
            let h = drive(downloaded).await;
            rename(&h, "Books", "Archive");
            delete(&h, what);
            settle(&h).await;
            assert_eq!(trash(&h), [what], "downloaded: {downloaded}");
            assert_eq!(h.status(what), LocalStatus::Absent, "downloaded: {downloaded}");
        }
    }
}

#[tokio::test]
async fn a_file_deleted_right_after_it_was_renamed_here_goes_to_the_trash() {
    for downloaded in [false, true] {
        let h = drive(downloaded).await;
        rename(&h, "Books/1.txt", "Books/new.txt");
        delete(&h, "Books/new.txt");
        settle(&h).await;
        assert_eq!(trash(&h), ["Books/new.txt"], "downloaded: {downloaded}");
        assert_eq!(
            cloud(&h),
            ["Books/2.txt", "Books/in/3.txt", "Books/new.txt", "Other/4.txt"]
        );
    }
}

/// The delete's step comes up while the rename waits to be tried again.
#[tokio::test]
async fn a_delete_waits_for_a_rename_that_is_tried_again() {
    let h = drive(true).await;
    h.mock.fail_next("sync/move", ErrorKind::Network, 3);
    rename(&h, "Books", "Archive");
    delete(&h, "Archive/1.txt");
    for _ in 0..200 {
        h.clock.advance(1_000);
        h.eng.run_due().await.unwrap();
    }
    settle(&h).await;
    assert_eq!(trash(&h), ["Archive/1.txt"]);
}

#[tokio::test]
async fn a_file_deleted_right_after_its_folder_was_renamed_in_the_cloud_goes_to_the_trash() {
    for downloaded in [false, true] {
        let h = drive(downloaded).await;
        h.mock.rename(FS, "Books", "Archive");
        h.eng.poll_drive(h.d.id).await.unwrap();
        delete(&h, "Archive/1.txt");
        settle(&h).await;
        assert_eq!(trash(&h), ["Archive/1.txt"], "downloaded: {downloaded}");
    }
}

/// A file moved out of a folder, and the folder deleted before the cloud has
/// moved the file: the folder goes to the Trash without it.
#[tokio::test]
async fn a_folder_deleted_right_after_a_file_was_moved_out_goes_without_it() {
    for downloaded in [false, true] {
        for tries in [0, 3] {
            let h = drive(downloaded).await;
            h.mock.fail_next("operations/movefile", ErrorKind::Network, tries);
            rename(&h, "Books/1.txt", "Other/1.txt");
            delete(&h, "Books");
            for _ in 0..200 {
                h.clock.advance(1_000);
                h.eng.run_due().await.unwrap();
            }
            settle(&h).await;
            assert_eq!(trash(&h), ["Books"], "downloaded: {downloaded}, {tries}");
            for t in h.eng.trash_list().unwrap() {
                let moved = rp("Books/1.txt");
                assert!(
                    t.snapshot.items.iter().all(|(p, _)| *p != moved),
                    "the moved file is in the Trash"
                );
            }
            assert!(cloud(&h).contains(&"Other/1.txt".to_string()));
            assert_ne!(h.status("Other/1.txt"), LocalStatus::Absent);
        }
    }
}

/// The cloud refuses a rename for good: under the old name the file is still
/// there, and nobody deleted it. Deleted after that, it is.
#[tokio::test]
async fn a_rename_that_fails_puts_nothing_in_the_trash() {
    for downloaded in [false, true] {
        let h = drive(downloaded).await;
        h.mock.fail_next("operations/movefile", ErrorKind::BadRequest, 1);
        rename(&h, "Books/1.txt", "Books/new.txt");
        settle(&h).await;
        assert_eq!(trash(&h), Vec::<String>::new(), "downloaded: {downloaded}");
        // One with content is known again by it, and renamed at the next try.
        let there = if downloaded { "Books/new.txt" } else { "Books/1.txt" };
        assert_ne!(h.status(there), LocalStatus::Absent, "downloaded: {downloaded}");
        assert!(cloud(&h).contains(&there.to_string()), "downloaded: {downloaded}");
        delete(&h, there);
        settle(&h).await;
        assert_eq!(trash(&h), [there], "downloaded: {downloaded}");
    }
}

#[tokio::test]
async fn a_folder_rename_that_fails_puts_nothing_in_the_trash() {
    for downloaded in [false, true] {
        let h = drive(downloaded).await;
        h.mock.fail_next("sync/move", ErrorKind::BadRequest, 1);
        rename(&h, "Books", "Archive");
        settle(&h).await;
        assert_eq!(trash(&h), Vec::<String>::new(), "downloaded: {downloaded}");
        for f in &FILES[..3] {
            assert_eq!(h.status(f), LocalStatus::Placeholder, "{f}, downloaded: {downloaded}");
            assert!(cloud(&h).contains(&f.to_string()));
        }
    }
}

//! A file that comes into a folder in the cloud after that folder was
//! deleted here was not deleted by anyone: it is kept and shown, and its
//! folder with it (D-133, PLAN.md §4.6 rule 8). In the round of 28 December
//! such a file, new seconds after the delete, went to the Trash with it.

mod common;
use common::*;

use arborclone_core::*;

const FILES: [&str; 4] = ["Books/1.txt", "Books/in/2.txt", "Books/in/3.txt", "Other/4.txt"];

async fn drive() -> H {
    let h = harness().await;
    for f in FILES {
        h.put(f, f.as_bytes());
    }
    h.sync().await;
    h
}

fn gone(h: &H, p: &str) {
    std::fs::remove_dir_all(h.local(p)).unwrap();
}

fn say_so(h: &H, p: &str) {
    let (drive, path) = (h.d.id, rp(p));
    h.eng.handle_event(ProviderEvent::LocalDeleted { drive, path }).unwrap();
}

fn delete(h: &H, p: &str) {
    gone(h, p);
    say_so(h, p);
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

/// Shown here, and in the cloud, and nothing is in the Trash.
fn all_here(h: &H, files: &[&str]) {
    assert_eq!(trash(h), Vec::<String>::new());
    for f in files {
        assert_eq!(h.status(f), LocalStatus::Placeholder, "{f}");
        assert_eq!(h.item(f).unwrap().local_state, LocalState::Placeholder, "{f}");
        assert!(h.remote(f).is_some(), "{f}");
    }
}

/// The look at the cloud that finds the new file comes at different times
/// around the delete.
#[tokio::test]
async fn a_new_file_in_a_folder_deleted_here_is_kept_and_shown() {
    for told_first in [true, false] {
        for only_open_folders in [true, false] {
            for (folder, new) in [
                ("Books", "Books/new.txt"),
                ("Books", "Books/in/new.txt"),
                ("Books/in", "Books/in/new.txt"),
            ] {
                println!("told {told_first}, open {only_open_folders}, {folder}, {new}");
                let h = drive().await;
                gone(&h, folder);
                if told_first {
                    say_so(&h, folder);
                }
                h.put(new, b"new");
                if only_open_folders {
                    for f in ["Books", "Books/in"] {
                        h.eng.touch_folder(h.d.id, &rp(f));
                    }
                    h.eng.poll_hot(h.d.id).await.unwrap();
                } else {
                    h.eng.poll_drive(h.d.id).await.unwrap();
                }
                if !told_first {
                    say_so(&h, folder);
                }
                settle(&h).await;
                all_here(&h, &FILES);
                all_here(&h, &[new]);
            }
        }
    }
}

/// Also a new folder with files in it, and what was moved there in the cloud.
#[tokio::test]
async fn a_new_folder_and_a_file_moved_there_in_the_cloud_are_kept_too() {
    let h = drive().await;
    delete(&h, "Books");
    h.put("Books/new/deep/5.txt", b"5");
    h.eng.poll_drive(h.d.id).await.unwrap();
    settle(&h).await;
    all_here(&h, &FILES);
    all_here(&h, &["Books/new/deep/5.txt"]);

    let h = drive().await;
    delete(&h, "Books");
    h.mock.rename(FS, "Other/4.txt", "Books/in/4.txt");
    h.eng.poll_drive(h.d.id).await.unwrap();
    settle(&h).await;
    // Nobody deleted that one. The others were in the folder, and stay in
    // the Trash.
    assert_eq!(trash(&h), &FILES[..3]);
    assert_eq!(h.status("Books/in/4.txt"), LocalStatus::Placeholder);
    assert!(h.remote("Books/in/4.txt").is_some());
    assert_eq!(h.status("Other/4.txt"), LocalStatus::Absent);
}

/// It comes when the folder is in the Trash already.
#[tokio::test]
async fn a_new_file_in_a_folder_in_the_trash_brings_it_back() {
    for new in ["Books/new.txt", "Books/in/new.txt"] {
        let h = drive().await;
        delete(&h, "Books");
        settle(&h).await;
        assert_eq!(trash(&h), ["Books"]);
        h.put(new, b"new");
        settle(&h).await;
        all_here(&h, &FILES);
        all_here(&h, &[new]);
    }
}

/// Much later nobody looks into it any more. Emptying the Trash does: the
/// new file stays in the cloud, and is shown.
#[tokio::test]
async fn emptying_the_trash_keeps_a_file_that_came_much_later() {
    let h = drive().await;
    delete(&h, "Books");
    settle(&h).await;
    h.clock.advance(2 * 3600 * 1000);
    h.put("Books/in/new.txt", b"new");
    settle(&h).await;
    assert_eq!(trash(&h), ["Books"]);
    let id = h.eng.trash_list().unwrap()[0].id;
    let r = h.eng.empty_trash_entry(id).await.unwrap();
    println!("{r:?}");
    settle(&h).await;
    assert_eq!(h.remote("Books/in/new.txt").as_deref(), Some(&b"new"[..]));
    all_here(&h, &["Books/in/new.txt"]);
}

/// New in the cloud before the folder was deleted: it goes with the folder,
/// also when nobody ever looked into the folder here.
#[tokio::test]
async fn a_file_that_came_before_the_delete_goes_to_the_trash_with_its_folder() {
    for unlisted in [false, true] {
        let h = harness().await;
        if unlisted {
            h.stub.fill_on_demand();
        }
        for f in FILES {
            h.put(f, f.as_bytes());
        }
        h.sync().await;
        assert_eq!(h.stub.unlisted(&h.d).contains(&rp("Books")), unlisted);
        h.put("Books/new.txt", b"new");
        h.eng.poll_drive(h.d.id).await.unwrap();
        delete(&h, "Books");
        settle(&h).await;
        assert_eq!(trash(&h), ["Books"]);
        assert_eq!(h.item("Books/new.txt").unwrap().local_state, LocalState::Trashed);
    }
}

/// Deleted again, now with the new file in it: that one is meant.
#[tokio::test]
async fn deleted_again_the_folder_goes_to_the_trash() {
    let h = drive().await;
    delete(&h, "Books");
    h.put("Books/new.txt", b"new");
    h.eng.poll_drive(h.d.id).await.unwrap();
    settle(&h).await;
    all_here(&h, &["Books/new.txt"]);
    delete(&h, "Books");
    settle(&h).await;
    assert_eq!(trash(&h), ["Books"]);
    assert_eq!(h.item("Books/new.txt").unwrap().local_state, LocalState::Trashed);
}

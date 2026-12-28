//! More than 100 files of a drive deleted within a minute (D-118): one
//! question for the whole delete, "Empty the Trash by itself" waits for its
//! answer, and "Put them back" restores those files and no others.

mod common;
use common::*;

use arborclone_core::engine::mass_delete::MassDelete;
use arborclone_core::*;

const DAY: i64 = 24 * 60 * 60 * 1000;

fn name(i: usize) -> String {
    format!("Books/{i:03}.txt")
}

/// A drive with `n` files in the folder Books and three beside it.
async fn drive(n: usize) -> H {
    let h = harness().await;
    for i in 0..n {
        h.put(&name(i), format!("book {i}").as_bytes());
    }
    for f in ["other.txt", "Notes/1.txt", "Notes/2.txt"] {
        h.put(f, f.as_bytes());
    }
    h.sync().await;
    h
}

fn remove_here(h: &H, p: &str) {
    let path = h.local(p);
    let mut only_in_cloud = path.clone().into_os_string();
    only_in_cloud.push(arborclone_provider_stub::STUB_EXT);
    if path.is_dir() {
        std::fs::remove_dir_all(path).unwrap();
    } else if path.exists() {
        std::fs::remove_file(path).unwrap();
    } else {
        std::fs::remove_file(only_in_cloud).unwrap();
    }
}

fn delete_here(h: &H, p: &str) {
    remove_here(h, p);
    h.eng
        .handle_event(ProviderEvent::LocalDeleted {
            drive: h.d.id,
            path: rp(p),
        })
        .unwrap();
}

async fn settle(h: &H) {
    for _ in 0..4 {
        h.clock.advance(2_000);
        h.eng.run_until_idle(true, 10_000).await.unwrap();
    }
}

fn asked(h: &H) -> Vec<MassDelete> {
    h.eng.mass_deletes().unwrap()
}

fn in_trash(h: &H) -> usize {
    h.eng.trash_list().unwrap().len()
}

fn ids(h: &H) -> Vec<i64> {
    h.eng.trash_list().unwrap().iter().map(|t| t.id).collect()
}

fn deletes(h: &H) -> usize {
    h.mock.count("operations/deletefile") + h.mock.count("operations/purge") + h.mock.count("operations/rmdir")
}

#[tokio::test]
async fn a_hundred_files_are_not_asked_about_and_one_more_is() {
    let h = drive(101).await;
    for i in 0..100 {
        delete_here(&h, &name(i));
    }
    settle(&h).await;
    assert_eq!(in_trash(&h), 100);
    assert_eq!(asked(&h), [], "100 files");
    delete_here(&h, &name(100));
    settle(&h).await;
    let a = asked(&h);
    assert_eq!(a.len(), 1, "one item for the whole delete: {a:?}");
    assert_eq!((a[0].drive_id, a[0].files), (h.d.id, 101));
}

#[tokio::test]
async fn deleted_slowly_nothing_is_asked() {
    let h = drive(150).await;
    // Ten every ten seconds: never more than 70 within a minute.
    for i in 0..150 {
        delete_here(&h, &name(i));
        if i % 10 == 9 {
            h.clock.advance(10_000);
            h.eng.run_until_idle(true, 10_000).await.unwrap();
        }
    }
    settle(&h).await;
    assert_eq!(in_trash(&h), 150);
    assert_eq!(asked(&h), []);
}

/// What counts is when the files went, not how long the cloud took over
/// the steps.
#[tokio::test]
async fn a_slow_cloud_makes_no_difference_and_nothing_is_said_halfway() {
    let h = drive(130).await;
    for i in 0..130 {
        delete_here(&h, &name(i));
    }
    // Each step takes the cloud a second and a half: more than three
    // minutes for all of them.
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    for i in 0..130 {
        let (clock, eng, seen) = (h.clock.clone(), h.eng.clone(), seen.clone());
        h.stub.when_looked_at(h.d.id, &rp(&name(i)), move || {
            clock.advance(1_500);
            seen.lock()
                .unwrap()
                .extend(eng.mass_deletes().unwrap().into_iter().map(|a| a.files));
        });
    }
    settle(&h).await;
    let mut seen = std::mem::take(&mut *seen.lock().unwrap());
    seen.extend(asked(&h).into_iter().map(|a| a.files));
    assert_eq!(in_trash(&h), 130);
    seen.dedup();
    assert_eq!(seen, [130], "told once, with the whole number");
}

#[tokio::test]
async fn a_folder_deleted_whole_counts_the_files_in_it_once() {
    let h = drive(120).await;
    // Two went a while before the folder did, on their own.
    delete_here(&h, &name(0));
    delete_here(&h, &name(1));
    settle(&h).await;
    h.clock.advance(5 * 60_000);
    delete_here(&h, "Books");
    settle(&h).await;
    assert_eq!(in_trash(&h), 3);
    let a = asked(&h);
    assert_eq!(a.len(), 1);
    assert_eq!(a[0].files, 118, "the two from before aren't of this delete");
    // Put back: the folder and its files, and not the two.
    assert_eq!(h.eng.put_back_mass_delete(a[0].id).unwrap(), 118);
    settle(&h).await;
    h.sync().await;
    assert_eq!(in_trash(&h), 2);
    assert_eq!(h.item(&name(2)).unwrap().local_state, LocalState::Placeholder);
    assert_eq!(h.item(&name(0)).unwrap().local_state, LocalState::Trashed);
    assert_eq!(asked(&h), []);
}

/// Deleted while Arborclone wasn't running: found together, asked once.
#[tokio::test]
async fn files_found_gone_at_a_scan_are_one_delete() {
    let h = drive(110).await;
    for i in 0..110 {
        remove_here(&h, &name(i));
    }
    h.sync().await;
    settle(&h).await;
    let a = asked(&h);
    assert_eq!(a.iter().map(|a| a.files).collect::<Vec<_>>(), [110]);
}

#[tokio::test]
async fn put_them_back_restores_that_delete_only_and_emptying_then_deletes_none_of_it() {
    let h = drive(251).await;
    h.open(&name(7)).await;
    h.sync().await;
    delete_here(&h, "other.txt");
    settle(&h).await;
    h.clock.advance(10 * 60_000);
    for i in 0..251 {
        delete_here(&h, &name(i));
    }
    delete_here(&h, "Books");
    settle(&h).await;
    let a = asked(&h);
    assert_eq!(a.iter().map(|a| a.files).collect::<Vec<_>>(), [251]);
    // And one more, well after it.
    h.clock.advance(10 * 60_000);
    delete_here(&h, "Notes/1.txt");
    settle(&h).await;
    assert_eq!(asked(&h), a, "a later delete isn't part of it");

    assert_eq!(h.eng.put_back_mass_delete(a[0].id).unwrap(), 251);
    settle(&h).await;
    h.sync().await;
    assert_eq!(asked(&h), []);
    let mut left: Vec<String> = h.eng.trash_list().unwrap().iter().map(|t| t.path.to_string()).collect();
    left.sort();
    assert_eq!(left, ["Notes/1.txt", "other.txt"]);
    // One that had been downloaded is downloaded again, as Restore does it.
    assert_eq!(h.read_local(&name(7)).as_deref(), Some(&b"book 7"[..]));

    let before = deletes(&h);
    h.eng.request_empty_trash().unwrap();
    settle(&h).await;
    assert_eq!(deletes(&h), before + 2, "{:?}", h.mock.calls());
    for i in 0..251 {
        assert_eq!(h.remote(&name(i)).unwrap(), format!("book {i}").as_bytes());
    }
    assert!(h.remote("Notes/2.txt").is_some());
}

#[tokio::test]
async fn emptying_by_itself_waits_for_the_answer_and_counts_from_it() {
    let h = drive(101).await;
    h.eng.set_auto_empty_days(Some(7)).unwrap();
    delete_here(&h, "other.txt");
    settle(&h).await;
    h.clock.advance(5 * 60_000);
    for i in 0..101 {
        delete_here(&h, &name(i));
    }
    settle(&h).await;
    let a = asked(&h);
    assert_eq!(a.len(), 1);

    let before = deletes(&h);
    h.clock.advance(100 * DAY);
    let r = h.eng.auto_empty_pass().await.unwrap().expect("the other file is due");
    assert_eq!(r.emptied, 1);
    assert_eq!(deletes(&h), before + 1);
    assert_eq!(in_trash(&h), 101, "not answered: left alone");
    assert_eq!(asked(&h).len(), 1, "and still asked");

    h.eng.leave_mass_delete(a[0].id).unwrap();
    assert_eq!(asked(&h), [], "answered");
    assert_eq!(in_trash(&h), 101);
    h.clock.advance(7 * DAY - 60_000);
    assert!(
        h.eng.auto_empty_pass().await.unwrap().is_none(),
        "seven days from the answer"
    );
    assert_eq!(deletes(&h), before + 1);
    h.clock.advance(60_000);
    assert_eq!(h.eng.auto_empty_pass().await.unwrap().unwrap().emptied, 101);
    assert_eq!(asked(&h), []);
}

/// Restored or emptied by hand meanwhile: the number follows, and nothing
/// left is nothing to ask.
#[tokio::test]
async fn the_question_follows_what_is_still_in_the_trash() {
    let h = drive(103).await;
    for i in 0..103 {
        delete_here(&h, &name(i));
    }
    settle(&h).await;
    let first = h.eng.trash_list().unwrap()[0].id;
    h.eng.restore_trash(first, None).unwrap();
    assert_eq!(asked(&h)[0].files, 102);
    h.eng.request_empty_trash().unwrap();
    settle(&h).await;
    assert_eq!(asked(&h), []);
}

#[tokio::test]
async fn a_restart_keeps_the_question_and_each_delete_has_its_own() {
    let h = drive(202).await;
    for i in 0..101 {
        delete_here(&h, &name(i));
    }
    settle(&h).await;
    h.clock.advance(5 * 60_000);
    for i in 101..202 {
        delete_here(&h, &name(i));
    }
    settle(&h).await;
    let a = asked(&h);
    assert_eq!(a.iter().map(|a| a.files).collect::<Vec<_>>(), [101, 101]);
    let again = Engine::new(
        h.eng.db.clone(),
        std::sync::Arc::new(h.mock.clone()),
        h.stub.clone(),
        h.clock.clone(),
        default_settings(),
        h.tmp.path().join("state"),
    );
    assert_eq!(again.mass_deletes().unwrap(), a);
    assert_eq!(again.put_back_mass_delete(a[1].id).unwrap(), 101);
    assert_eq!(again.mass_deletes().unwrap(), a[..1]);
    assert_eq!(in_trash(&h), 101);
}

/// A drive's main folder that was not let go (D-117): its files are on
/// their way back, so nothing is asked about them, not even for a moment.
#[tokio::test]
async fn files_that_come_back_with_their_main_folder_are_never_asked_about() {
    let h = drive(110).await;
    for i in 0..110 {
        delete_here(&h, &name(i));
    }
    // They reached the Trash before Windows came to the main folder.
    h.clock.advance(2_000);
    h.eng.run_until_idle(true, 10_000).await.unwrap();
    assert_eq!(in_trash(&h), 110);
    for i in 0..110 {
        h.eng
            .handle_event(ProviderEvent::LocalDeletedWithDrive {
                drive: h.d.id,
                path: rp(&name(i)),
            })
            .unwrap();
    }
    for _ in 0..40 {
        h.clock.advance(250);
        h.eng.run_due().await.unwrap();
        assert_eq!(asked(&h), []);
    }
    assert_eq!(in_trash(&h), 0);
}

/// `gone` files deleted on purpose, and within the same minute the main
/// folder with `back` files more, which Arborclone does not let go.
async fn some_and_then_the_main_folder(gone: usize, back: usize) -> H {
    let h = drive(gone + back).await;
    for i in 0..gone {
        delete_here(&h, &name(i));
    }
    settle(&h).await;
    h.clock.advance(5_000);
    for i in gone..gone + back {
        delete_here(&h, &name(i));
    }
    // They reached the Trash before Windows came to the main folder.
    h.clock.advance(2_000);
    h.eng.run_until_idle(true, 10_000).await.unwrap();
    assert_eq!(in_trash(&h), gone + back);
    for i in gone..gone + back {
        h.eng
            .handle_event(ProviderEvent::LocalDeletedWithDrive {
                drive: h.d.id,
                path: rp(&name(i)),
            })
            .unwrap();
    }
    for _ in 0..60 {
        h.clock.advance(250);
        h.eng.run_due().await.unwrap();
    }
    h.clock.advance(60_000);
    h.eng.run_due().await.unwrap();
    assert_eq!(in_trash(&h), gone, "what was deleted on purpose stays there");
    h
}

/// Seen in File Explorer: "1 file of Books was deleted", for the one file
/// deleted half a minute before the main folder.
#[tokio::test]
async fn a_few_files_deleted_before_a_main_folder_that_stayed_are_no_mass_delete() {
    for gone in [1, 3, 100] {
        let h = some_and_then_the_main_folder(gone, 150).await;
        assert_eq!(asked(&h), [], "{gone} files");
        assert_eq!(h.eng.unanswered_in(&ids(&h)).unwrap(), [], "{gone} files");
    }
}

#[tokio::test]
async fn many_files_deleted_before_a_main_folder_that_stayed_are_still_asked_about() {
    let h = some_and_then_the_main_folder(120, 150).await;
    let a = asked(&h);
    assert_eq!(a.iter().map(|a| a.files).collect::<Vec<_>>(), [120]);
    // One of them restored by hand: the others are asked about all the same.
    h.eng.restore_trash(ids(&h)[0], None).unwrap();
    settle(&h).await;
    assert_eq!(asked(&h).iter().map(|a| a.files).collect::<Vec<_>>(), [119]);
}

/// The folder the files were in, deleted minutes after them, has a row of
/// its own in the Trash, and emptying that row would take the files along.
async fn files_first_their_folder_later() -> (H, MassDelete) {
    let h = drive(121).await;
    for i in 0..120 {
        delete_here(&h, &name(i));
    }
    settle(&h).await;
    h.clock.advance(10 * 60_000);
    delete_here(&h, "Books");
    settle(&h).await;
    let a = asked(&h);
    assert_eq!(a.iter().map(|a| a.files).collect::<Vec<_>>(), [120]);
    assert_eq!(in_trash(&h), 121);
    (h, a[0].clone())
}

#[tokio::test]
async fn emptying_by_itself_leaves_a_folder_with_unanswered_files_in_it() {
    let (h, a) = files_first_their_folder_later().await;
    h.eng.set_auto_empty_days(Some(7)).unwrap();
    let before = deletes(&h);
    h.clock.advance(100 * DAY);
    h.eng.auto_empty_pass().await.unwrap();
    assert_eq!(deletes(&h), before, "{:?}", h.mock.calls());
    assert_eq!(in_trash(&h), 121);
    h.eng.leave_mass_delete(a.id).unwrap();
    h.clock.advance(6 * DAY);
    h.eng.auto_empty_pass().await.unwrap();
    assert_eq!(in_trash(&h), 121, "the folder waits as long as what was in it");
    h.clock.advance(DAY);
    h.eng.auto_empty_pass().await.unwrap();
    assert_eq!(in_trash(&h), 0);
    assert!(h.remote(&name(0)).is_none());
}

#[tokio::test]
async fn put_back_out_of_a_folder_deleted_later_they_stay_in_the_cloud() {
    let (h, a) = files_first_their_folder_later().await;
    h.eng.put_back_mass_delete(a.id).unwrap();
    settle(&h).await;
    h.sync().await;
    for i in 0..120 {
        assert!(!h.eng.trash_list().unwrap().iter().any(|t| t.path == rp(&name(i))));
    }
    // What went with the folder, and only that, is still in the Trash.
    let left: Vec<String> = h.eng.trash_list().unwrap().iter().map(|t| t.path.to_string()).collect();
    assert_eq!(left, [name(120)]);
    h.eng.request_empty_trash().unwrap();
    settle(&h).await;
    for i in 0..120 {
        assert_eq!(h.remote(&name(i)).unwrap(), format!("book {i}").as_bytes());
    }
    h.open(&name(7)).await;
    assert_eq!(h.read_local(&name(7)).as_deref(), Some(&b"book 7"[..]));
    assert!(h.remote(&name(120)).is_none());
}

/// The same for one file taken back by hand, with no question anywhere.
#[tokio::test]
async fn one_file_restored_out_of_a_folder_deleted_later_stays_in_the_cloud() {
    let h = drive(3).await;
    delete_here(&h, &name(0));
    settle(&h).await;
    h.clock.advance(10 * 60_000);
    delete_here(&h, "Books");
    settle(&h).await;
    let t = h.eng.trash_list().unwrap();
    assert_eq!(t.len(), 2);
    let one = t.iter().find(|t| t.path == rp(&name(0))).unwrap().id;
    h.eng.restore_trash(one, None).unwrap();
    settle(&h).await;
    h.sync().await;
    h.eng.request_empty_trash().unwrap();
    settle(&h).await;
    assert!(h.remote(&name(0)).is_some(), "{:?}", h.mock.calls());
    assert!(h.remote(&name(1)).is_none() && h.remote(&name(2)).is_none());
}

/// What Empty Trash and "Delete from the cloud" ask before they delete
/// (the panel's question, and its answer to "Ask before emptying" off).
#[tokio::test]
async fn unanswered_files_are_named_before_they_are_emptied() {
    let h = drive(121).await;
    let ask = |ids: &[i64]| -> Vec<(i64, i64)> {
        h.eng
            .unanswered_in(ids)
            .unwrap()
            .iter()
            .map(|m| (m.drive_id, m.files))
            .collect()
    };
    delete_here(&h, "other.txt");
    settle(&h).await;
    h.clock.advance(10 * 60_000);
    let other = h.eng.trash_list().unwrap()[0].id;
    for i in 0..120 {
        delete_here(&h, &name(i));
    }
    settle(&h).await;
    h.clock.advance(10 * 60_000);
    delete_here(&h, "Books");
    settle(&h).await;
    let t = h.eng.trash_list().unwrap();
    let id = |p: &str| t.iter().find(|t| t.path == rp(p)).unwrap().id;
    let all: Vec<i64> = t.iter().map(|t| t.id).collect();
    assert_eq!(ask(&all), [(h.d.id, 120)], "all of them");
    assert_eq!(ask(&[id(&name(5))]), [(h.d.id, 1)], "one of them");
    assert_eq!(ask(&[id("Books")]), [(h.d.id, 120)], "the folder they were in");
    assert_eq!(ask(&[other]), [], "another file");
    h.eng.leave_mass_delete(asked(&h)[0].id).unwrap();
    assert_eq!(ask(&all), [], "answered");
}

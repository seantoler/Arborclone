//! The whole Arborclone folder missing while the service runs, or another
//! folder in its place (D-092): nothing is a delete, no record changes, no
//! cloud is written to, and syncing goes on when the folder is back.

mod common;

use arborclone_core::*;
use common::*;

/// Everything recorded about files: what must be the same afterwards.
fn records(e: &Engine) -> Vec<String> {
    let c = e.db.lock();
    let mut out = Vec::new();
    for t in ["drives", "items", "trash", "ops", "conflicts", "freed"] {
        let mut st = c.prepare(&format!("SELECT * FROM {t}")).unwrap();
        let n = st.column_count();
        let mut rows: Vec<String> = st
            .query_map([], |r| {
                Ok((0..n)
                    .map(|i| format!("{:?}", r.get_ref(i).unwrap()))
                    .collect::<Vec<_>>()
                    .join("|"))
            })
            .unwrap()
            .map(|r| format!("{t}: {}", r.unwrap()))
            .collect();
        rows.sort();
        out.extend(rows);
    }
    out
}

/// A drive with one of each: downloaded, cloud-only, edited and not
/// uploaded, new and not uploaded, in Arborclone's Trash with Empty Trash
/// already asked for, and renamed with the rename still waiting.
async fn busy_drive() -> H {
    let h = harness().await;
    for p in [
        "docs/kept.txt",
        "docs/cloud-only.txt",
        "docs/edited.txt",
        "docs/gone.txt",
        "docs/old name.txt",
    ] {
        h.put(p, p.as_bytes());
    }
    h.sync().await;
    for p in ["docs/kept.txt", "docs/edited.txt", "docs/gone.txt", "docs/old name.txt"] {
        h.open(p).await;
    }
    h.sync().await;
    std::fs::remove_file(h.local("docs/gone.txt")).unwrap();
    h.sync().await;
    assert_eq!(h.eng.trash_list().unwrap().len(), 1, "a real delete goes to the Trash");
    // From here on nothing runs: the steps wait.
    h.write_local("docs/edited.txt", b"edited here, not uploaded");
    h.write_local("docs/new.txt", b"new here, not uploaded");
    for p in ["docs/edited.txt", "docs/new.txt"] {
        h.eng
            .handle_event(ProviderEvent::LocalModified {
                drive: h.d.id,
                path: rp(p),
            })
            .unwrap();
    }
    std::fs::rename(h.local("docs/old name.txt"), h.local("docs/new name.txt")).unwrap();
    h.eng
        .handle_event(ProviderEvent::LocalRenamed {
            drive: h.d.id,
            from: rp("docs/old name.txt"),
            to: rp("docs/new name.txt"),
        })
        .unwrap();
    h.eng.request_empty_trash().unwrap();
    h
}

/// Everything the service does by itself and everything a person can ask
/// for, over and over.
async fn try_everything(h: &H) {
    let e = &h.eng;
    let t = e.trash_list().unwrap()[0].id;
    for _ in 0..3 {
        h.clock.advance(10 * 60_000);
        let _ = e.scan_drive(h.d.id);
        let _ = e.run_due().await;
        let _ = e.poll_drive(h.d.id).await;
        let _ = e.poll_hot(h.d.id).await;
        let _ = e.sync_drive_now(h.d.id).await;
        let _ = e.refresh(&[h.d.id], std::time::Duration::from_millis(200)).await;
        // What the OS reports of a folder that went away.
        for p in ["docs", "docs/kept.txt", "docs/cloud-only.txt"] {
            let _ = e.handle_event(ProviderEvent::LocalDeleted {
                drive: h.d.id,
                path: rp(p),
            });
        }
        let _ = e.handle_event(ProviderEvent::DriveRootRemoved { drive: h.d.id });
        let _ = e.run_until_idle(true, 20).await;
    }
    // By hand and by itself.
    e.set_auto_empty_days(Some(7)).unwrap();
    h.clock.advance(100 * 24 * 60 * 60_000);
    let _ = e.auto_empty_pass().await;
    assert!(e.request_empty_trash().is_err(), "Empty Trash is refused");
    assert!(e.empty_trash_entry(t).await.is_err(), "Empty Trash is refused");
    assert!(e.restore_trash(t, None).is_err(), "Restore is refused");
    assert!(e.disconnect(h.d.id, false).await.is_err(), "Disconnect is refused");
    assert!(e.remove_drive(h.d.id, true).await.is_err(), "Remove is refused");
    assert!(e.rename_drive(h.d.id, "Other").is_err(), "Rename is refused");
    assert!(e.free(h.d.id, &rp("docs"), true).is_err(), "Free up space is refused");
    assert!(
        e.pin(h.d.id, &rp("docs"), true).await.is_err(),
        "Always keep is refused"
    );
}

async fn check_carries_on(h: &H) {
    h.eng.set_auto_empty_days(None).unwrap();
    h.sync().await;
    h.sync().await;
    assert_eq!(h.eng.drive(h.d.id).unwrap().state, DriveState::Connected);
    assert_eq!(h.remote("docs/edited.txt").unwrap(), b"edited here, not uploaded");
    assert_eq!(h.remote("docs/new.txt").unwrap(), b"new here, not uploaded");
    assert_eq!(h.remote("docs/new name.txt").unwrap(), b"docs/old name.txt");
    assert!(h.remote("docs/old name.txt").is_none(), "the waiting rename ran");
    assert!(
        h.remote("docs/gone.txt").is_none(),
        "the Trash was emptied as asked before"
    );
    assert_eq!(h.remote("docs/kept.txt").unwrap(), b"docs/kept.txt");
    assert!(h.is_placeholder("docs/cloud-only.txt"));
    assert!(h.eng.trash_list().unwrap().is_empty(), "nothing was taken for a delete");
}

fn says_so(h: &H) {
    let e = h.eng.request_empty_trash().unwrap_err();
    assert!(arborclone_core::folder::is_folder_missing(&e), "{e:#}");
    assert!(
        e.to_string()
            .starts_with("Arborclone can't find its folder. It should be at "),
        "{e}"
    );
}

#[tokio::test]
async fn the_whole_folder_gone_while_running_changes_nothing() {
    let h = busy_drive().await;
    let away = h.tmp.path().join("unplugged");
    std::fs::rename(h.stub.root(), &away).unwrap();
    let before = records(&h.eng);
    let writes = h.mock.remote_write_calls();
    try_everything(&h).await;
    assert_eq!(records(&h.eng), before, "every record is as it was");
    assert_eq!(h.mock.remote_write_calls(), writes, "{:?}", h.mock.calls());
    assert!(!h.stub.root().exists(), "no folder is made in its place");
    says_so(&h);
    std::fs::rename(&away, h.stub.root()).unwrap();
    check_carries_on(&h).await;
}

#[tokio::test]
async fn an_empty_folder_in_its_place_is_not_the_arborclone_folder() {
    let h = busy_drive().await;
    let away = h.tmp.path().join("moved");
    std::fs::rename(h.stub.root(), &away).unwrap();
    std::fs::create_dir(h.stub.root()).unwrap();
    let before = records(&h.eng);
    let writes = h.mock.remote_write_calls();
    try_everything(&h).await;
    assert_eq!(records(&h.eng), before, "every record is as it was");
    assert_eq!(h.mock.remote_write_calls(), writes, "{:?}", h.mock.calls());
    assert_eq!(
        std::fs::read_dir(h.stub.root()).unwrap().count(),
        0,
        "nothing is put into the other folder"
    );
    std::fs::remove_dir(h.stub.root()).unwrap();
    std::fs::rename(&away, h.stub.root()).unwrap();
    check_carries_on(&h).await;
}

/// The same at a start: the service runs on a stand-in until it is back.
#[tokio::test]
async fn the_whole_folder_gone_at_a_start_changes_nothing() {
    let mut h = busy_drive().await;
    let away = h.tmp.path().join("unplugged");
    std::fs::rename(h.stub.root(), &away).unwrap();
    let before = records(&h.eng);
    let writes = h.mock.remote_write_calls();
    let started = |h: &H, p: std::sync::Arc<dyn Provider>| {
        Engine::new(
            h.eng.db.clone(),
            h.eng.api.clone(),
            p,
            h.clock.clone(),
            default_settings(),
            h.tmp.path().join("state"),
        )
    };
    let root = h.stub.root().to_path_buf();
    let running = h.eng.clone();
    h.eng = started(
        &h,
        std::sync::Arc::new(MissingFolder::new(&root, NameRules::POSIX)) as std::sync::Arc<dyn Provider>,
    );
    h.eng.recover().unwrap();
    try_everything(&h).await;
    assert_eq!(records(&h.eng), before, "every record is as it was");
    assert_eq!(h.mock.remote_write_calls(), writes, "{:?}", h.mock.calls());
    assert!(!root.exists(), "no folder is made in its place");
    says_so(&h);
    let unsynced: Vec<String> = h
        .eng
        .unsynced_by_record(h.d.id)
        .unwrap()
        .iter()
        .map(|p| p.to_string())
        .collect();
    assert_eq!(
        unsynced,
        ["docs/edited.txt", "docs/new.txt"],
        "files not uploaded yet are named from the records"
    );
    std::fs::rename(&away, &root).unwrap();
    h.eng = running;
    check_carries_on(&h).await;
}

#[tokio::test]
async fn one_file_and_one_folder_that_cannot_be_read_are_not_deletes() {
    let h = harness().await;
    for p in ["a.txt", "b.txt", "shut/c.txt", "shut/deep/d.txt", "open/e.txt"] {
        h.put(p, p.as_bytes());
    }
    h.sync().await;
    for p in ["a.txt", "b.txt", "shut/c.txt", "shut/deep/d.txt", "open/e.txt"] {
        h.open(p).await;
    }
    h.sync().await;
    let items = |h: &H| -> Vec<String> { records(&h.eng).into_iter().filter(|r| r.starts_with("items")).collect() };
    let before = items(&h);
    h.stub.set_unreadable(vec![(h.d.id, rp("a.txt")), (h.d.id, rp("shut"))]);
    let writes = h.mock.remote_write_calls();
    for p in ["a.txt", "shut", "shut/c.txt"] {
        h.eng
            .handle_event(ProviderEvent::LocalModified {
                drive: h.d.id,
                path: rp(p),
            })
            .unwrap();
    }
    for _ in 0..3 {
        h.clock.advance(60_000);
        h.eng.scan_drive(h.d.id).unwrap();
        h.eng.run_until_idle(true, 5).await.unwrap();
    }
    assert!(h.eng.trash_list().unwrap().is_empty(), "nothing goes to the Trash");
    assert_eq!(items(&h), before, "no record changes");
    assert_eq!(h.mock.remote_write_calls(), writes, "{:?}", h.mock.calls());
    // Remove, which empties the folder, does not take it for empty.
    assert!(h.eng.remove_drive(h.d.id, true).await.is_err());
    assert_eq!(h.read_local("a.txt").unwrap(), b"a.txt");
    // Readable again: a real change and a real delete are seen as ever.
    h.eng.db.update_drive(&h.d).unwrap();
    h.stub.set_unreadable(Vec::new());
    h.write_local("a.txt", b"changed");
    std::fs::remove_file(h.local("shut/c.txt")).unwrap();
    h.sync().await;
    assert_eq!(h.remote("a.txt").unwrap(), b"changed");
    let t = h.eng.trash_list().unwrap();
    assert_eq!(t.len(), 1);
    assert_eq!(t[0].path, rp("shut/c.txt"));
}

#[tokio::test]
async fn a_drives_own_folder_deleted_still_disconnects_it() {
    let h = harness().await;
    h.put("a.txt", b"a");
    h.sync().await;
    let writes = h.mock.remote_write_calls();
    std::fs::remove_dir_all(h.stub.drive_dir(&h.d)).unwrap();
    h.eng.scan_drive(h.d.id).unwrap();
    h.clock.advance(5_000);
    h.eng.run_until_idle(false, 10).await.unwrap();
    assert_eq!(h.eng.drive(h.d.id).unwrap().state, DriveState::Disconnected);
    assert_eq!(h.mock.remote_write_calls(), writes);
}

#[tokio::test]
async fn giving_the_folder_up_disconnects_and_deletes_nothing() {
    let h = busy_drive().await;
    std::fs::rename(h.stub.root(), h.tmp.path().join("lost")).unwrap();
    let calls = h.mock.calls().len();
    let gone = h.eng.give_up_folder().unwrap();
    assert_eq!(gone.len(), 1);
    assert_eq!(h.eng.drive(h.d.id).unwrap().state, DriveState::Disconnected);
    assert_eq!(h.mock.calls().len(), calls, "no cloud is asked anything");
    assert_eq!(h.remote("docs/gone.txt").unwrap(), b"docs/gone.txt");
}

/// Four downloaded files in a folder, and what is on record of them.
async fn four_files() -> H {
    let h = harness().await;
    let all = ["docs/a.txt", "docs/b.txt", "docs/c.txt", "docs/d.txt"];
    for p in all {
        h.put(p, p.as_bytes());
    }
    h.sync().await;
    for p in all {
        h.open(p).await;
    }
    h.sync().await;
    h
}

fn deleted(h: &H, p: &str) {
    h.eng
        .handle_event(ProviderEvent::LocalDeleted {
            drive: h.d.id,
            path: rp(p),
        })
        .unwrap();
}

/// Run `f` at the worst instant: a step has found the drive's folder there
/// and is about to look at `p`.
fn between_the_folder_and(h: &H, p: &str, f: impl FnOnce() + Send + 'static) {
    let (id, stub, p) = (h.d.id, h.stub.clone(), rp(p));
    h.stub
        .when_looked_at(id, &RelPath::root(), move || stub.when_looked_at(id, &p, f));
}

fn in_trash(h: &H) -> Vec<String> {
    let mut v: Vec<String> = h
        .eng
        .db
        .trash(None)
        .unwrap()
        .into_iter()
        .map(|t| t.path.to_string())
        .collect();
    v.sort();
    v
}

async fn all_four_are_kept(h: &H) {
    h.sync().await;
    h.sync().await;
    assert_eq!(h.eng.drive(h.d.id).unwrap().state, DriveState::Connected);
    assert!(in_trash(h).is_empty(), "{:?}", in_trash(h));
    for p in ["docs/a.txt", "docs/b.txt", "docs/c.txt", "docs/d.txt"] {
        assert_eq!(h.remote(p).unwrap(), p.as_bytes(), "{p} in the cloud");
        assert_eq!(std::fs::read(h.local(p)).unwrap(), p.as_bytes(), "{p} here");
    }
}

/// The drive's folder is there when a step begins and gone when it looks at
/// the file: "path not found" for the file is then no delete.
#[tokio::test]
async fn the_drives_folder_going_away_between_two_looks_is_no_delete() {
    let h = four_files().await;
    let (dir, away) = (h.stub.drive_dir(&h.d), h.tmp.path().join("drive away"));
    let writes = h.mock.remote_write_calls();
    for p in ["docs/a.txt", "docs"] {
        let (from, to) = (dir.clone(), away.clone());
        deleted(&h, p);
        between_the_folder_and(&h, p, move || std::fs::rename(from, to).unwrap());
        h.clock.advance(5_000);
        let _ = h.eng.run_due().await;
        assert!(away.exists(), "the folder went away while {p} was looked at");
        assert!(in_trash(&h).is_empty(), "{p}: {:?}", in_trash(&h));
        std::fs::rename(&away, &dir).unwrap();
        h.clock.advance(10_000);
        h.sync().await;
    }
    assert_eq!(h.mock.remote_write_calls(), writes, "{:?}", h.mock.calls());
    all_four_are_kept(&h).await;
}

/// Gone when the file is looked at, back when the folder is checked: the
/// check alone would confirm a delete that never was. The file is looked
/// at again after it.
#[tokio::test]
async fn the_drives_folder_back_before_it_is_checked_is_no_delete() {
    let h = four_files().await;
    let (dir, away) = (h.stub.drive_dir(&h.d), h.tmp.path().join("drive away"));
    let (id, stub) = (h.d.id, h.stub.clone());
    deleted(&h, "docs/a.txt");
    between_the_folder_and(&h, "docs/a.txt", move || {
        std::fs::rename(&dir, &away).unwrap();
        stub.when_looked_at(id, &RelPath::root(), move || std::fs::rename(&away, &dir).unwrap());
    });
    h.clock.advance(5_000);
    let _ = h.eng.run_due().await;
    assert!(in_trash(&h).is_empty(), "{:?}", in_trash(&h));
    // Had the step not looked again, the folder would still be away.
    let _ = h.stub.local_status(&h.d, &RelPath::root());
    all_four_are_kept(&h).await;
}

/// A folder is being deleted, two of its four files are gone, and the disk
/// (the whole Arborclone folder) goes away: only the two were deleted.
#[tokio::test]
async fn the_disk_going_away_while_a_folder_is_being_deleted_deletes_nothing_more() {
    for drive_only in [false, true] {
        let h = four_files().await;
        let from = if drive_only {
            h.stub.drive_dir(&h.d)
        } else {
            h.stub.root().to_path_buf()
        };
        let away = h.tmp.path().join("unplugged");
        std::fs::remove_file(h.local("docs/a.txt")).unwrap();
        std::fs::remove_file(h.local("docs/b.txt")).unwrap();
        let writes = h.mock.remote_write_calls();
        let (f, t) = (from.clone(), away.clone());
        for p in ["docs/a.txt", "docs/b.txt"] {
            deleted(&h, p);
        }
        h.clock.advance(5_000);
        let _ = h.eng.run_due().await;
        assert_eq!(in_trash(&h), ["docs/a.txt", "docs/b.txt"], "the real deletes");
        deleted(&h, "docs/c.txt");
        between_the_folder_and(&h, "docs/c.txt", move || std::fs::rename(f, t).unwrap());
        h.clock.advance(5_000);
        let _ = h.eng.run_due().await;
        for p in ["docs/d.txt", "docs"] {
            deleted(&h, p);
        }
        h.clock.advance(1_500);
        let _ = h.eng.run_due().await;
        assert!(away.exists(), "it went away while the folder was being deleted");
        for p in in_trash(&h) {
            assert!(
                p == "docs/a.txt" || p == "docs/b.txt",
                "{p} was never deleted (drive_only: {drive_only})"
            );
        }
        std::fs::rename(&away, &from).unwrap();
        h.clock.advance(10 * 60_000);
        h.sync().await;
        h.sync().await;
        assert_eq!(h.eng.drive(h.d.id).unwrap().state, DriveState::Connected);
        assert_eq!(in_trash(&h), ["docs/a.txt", "docs/b.txt"], "the real deletes");
        for p in ["docs/a.txt", "docs/b.txt", "docs/c.txt", "docs/d.txt"] {
            assert_eq!(h.remote(p).unwrap(), p.as_bytes(), "{p} in the cloud");
        }
        for p in ["docs/c.txt", "docs/d.txt"] {
            assert_eq!(std::fs::read(h.local(p)).unwrap(), p.as_bytes(), "{p} here");
        }
        assert_eq!(h.mock.remote_write_calls(), writes, "{:?}", h.mock.calls());
    }
}

/// What the panel shows is the last look's answer (D-095). It may still say
/// "there" for a folder that is gone: nothing may act on it.
#[tokio::test]
async fn gone_while_the_panel_still_shows_it_changes_nothing() {
    let h = busy_drive().await;
    assert!(h.eng.folder_there_noted());
    let before = records(&h.eng);
    let writes = h.mock.remote_write_calls();
    let away = h.tmp.path().join("unplugged");
    std::fs::rename(h.stub.root(), &away).unwrap();
    assert!(h.eng.folder_there_shown(), "what is shown is the last look's answer");
    // (Paused is what a drive shows while the folder is missing.)
    let t = h.eng.trash_list().unwrap()[0].id;
    let shows = |h: &H| h.eng.drive_status(&h.eng.drive(h.d.id).unwrap(), false, "drime").key;
    assert_ne!(shows(&h), "paused");
    let start = std::time::Instant::now();
    try_everything_but_wait(&h, t).await;
    if start.elapsed() < std::time::Duration::from_millis(2_500) {
        assert!(h.eng.folder_there_shown(), "still the same answer after all of that");
    }
    assert_eq!(records(&h.eng), before, "no record changes");
    assert_eq!(h.mock.remote_write_calls(), writes, "nothing changes in the cloud");
    // Asked again after 3 s, the panel learns of it; and of its return.
    shown_becomes(&h, false).await;
    assert_eq!(shows(&h), "paused");
    std::fs::rename(&away, h.stub.root()).unwrap();
    assert!(!h.eng.folder_there_shown(), "the last look's answer");
    assert!(h.eng.folder_there(), "whatever acts looks for itself");
    shown_becomes(&h, true).await;
    assert_ne!(shows(&h), "paused");
    assert_eq!(records(&h.eng), before);
    check_carries_on(&h).await;
}

/// One round of what the service does by itself and what the OS reports.
async fn try_everything_but_wait(h: &H, t: i64) {
    let e = &h.eng;
    h.clock.advance(10 * 60_000);
    let _ = e.scan_drive(h.d.id);
    let _ = e.run_due().await;
    let _ = e.poll_drive(h.d.id).await;
    let _ = e.poll_hot(h.d.id).await;
    let _ = e.sync_drive_now(h.d.id).await;
    for p in ["docs", "docs/kept.txt", "docs/cloud-only.txt"] {
        let _ = e.handle_event(ProviderEvent::LocalDeleted {
            drive: h.d.id,
            path: rp(p),
        });
    }
    let _ = e.handle_event(ProviderEvent::DriveRootRemoved { drive: h.d.id });
    let _ = e.run_due().await;
    assert!(e.request_empty_trash().is_err(), "Empty Trash is refused");
    assert!(e.empty_trash_entry(t).await.is_err(), "Empty Trash is refused");
    assert!(e.restore_trash(t, None).is_err(), "Restore is refused");
    assert!(e.disconnect(h.d.id, false).await.is_err(), "Disconnect is refused");
    assert!(e.free(h.d.id, &rp("docs"), true).is_err(), "Free up space is refused");
}

async fn shown_becomes(h: &H, there: bool) {
    let t = std::time::Instant::now();
    while h.eng.folder_there_shown() != there {
        assert!(t.elapsed() < std::time::Duration::from_secs(10), "never shown: {there}");
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
}

/// A look that takes 1 s: every answer comes at once, one look at a time,
/// never "missing" meanwhile, and nobody looks when nobody asks.
#[tokio::test]
async fn what_is_shown_never_waits_for_a_slow_folder() {
    use std::time::{Duration, Instant};
    let h = harness().await;
    assert!(h.eng.folder_there_noted());
    h.stub.slow_disk(Duration::from_secs(1));
    tokio::time::sleep(Duration::from_millis(3_500)).await;
    assert!(h.stub.disk_is_quick_again().is_empty(), "nobody asked");
    h.stub.slow_disk(Duration::from_secs(1));
    let (t, mut asked) = (Instant::now(), 0);
    while t.elapsed() < Duration::from_millis(4_500) {
        let one = Instant::now();
        assert!(h.eng.folder_there_shown(), "a slow look is not a missing folder");
        let took = one.elapsed();
        assert!(took < Duration::from_millis(250), "answered in {took:?}");
        asked += 1;
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let looks = h.stub.disk_is_quick_again();
    // One at the first question (1 s), the next not before 3 s later.
    assert!(!looks.is_empty() && looks.len() <= 2, "{asked} asked: {looks:?}");
    // Gone, and the look is slow: "there" until it has answered.
    let away = h.tmp.path().join("unplugged");
    std::fs::rename(h.stub.root(), &away).unwrap();
    shown_becomes(&h, false).await;
    std::fs::rename(&away, h.stub.root()).unwrap();
    shown_becomes(&h, true).await;
}

/// Disconnect reads what is on disk after it has let go of the folder. A
/// folder or disk that goes away just then says nothing about the files:
/// each record stays as it was, also that of a file never uploaded.
#[tokio::test]
async fn the_folder_going_away_while_disconnecting_changes_no_record() {
    for whole in [false, true] {
        let h = four_files().await;
        h.write_local("docs/new.txt", b"never uploaded");
        h.eng
            .handle_event(ProviderEvent::LocalModified {
                drive: h.d.id,
                path: rp("docs/new.txt"),
            })
            .unwrap();
        // On record, and its upload has not worked so far.
        h.eng
            .db
            .upsert_item(&arborclone_core::db::Item {
                dirty: true,
                local_state: LocalState::Downloaded,
                remote: None,
                synced: None,
                ..arborclone_core::db::Item::new_remote(
                    h.d.id,
                    rp("docs/new.txt"),
                    RemoteMeta {
                        is_dir: false,
                        size: 14,
                        mtime_ns: None,
                        hash: None,
                        id: None,
                    },
                )
            })
            .unwrap();
        let items = |h: &H| -> Vec<String> {
            let mut v: Vec<String> = h
                .eng
                .db
                .subtree(h.d.id, &RelPath::root())
                .unwrap()
                .iter()
                .map(|i| format!("{i:?}"))
                .collect();
            v.sort();
            v
        };
        let steps = |h: &H| h.eng.db.ops_for(h.d.id).unwrap().len();
        let (before, waiting) = (items(&h), steps(&h));
        assert!(waiting > 0, "the upload waits");
        let from = if whole {
            h.stub.root().to_path_buf()
        } else {
            h.stub.drive_dir(&h.d)
        };
        let away = h.tmp.path().join("unplugged");
        let (f, t) = (from.clone(), away.clone());
        // The first file looked at after the folder was let go.
        h.stub
            .when_looked_at(h.d.id, &rp("docs/a.txt"), move || std::fs::rename(f, t).unwrap());
        let _ = h.eng.disconnect(h.d.id, false).await;
        assert!(away.exists(), "it went away while the drive was disconnected");
        assert_eq!(items(&h), before, "whole folder: {whole}");
        assert_eq!(steps(&h), waiting, "the steps wait on");
        // Back: everything is there, here and in the cloud.
        std::fs::rename(&away, &from).unwrap();
        h.eng.reconnect(h.d.id).await.unwrap();
        h.clock.advance(60_000);
        h.sync().await;
        h.sync().await;
        assert!(in_trash(&h).is_empty(), "{:?}", in_trash(&h));
        for p in ["docs/a.txt", "docs/b.txt", "docs/c.txt", "docs/d.txt"] {
            assert_eq!(h.remote(p).unwrap(), p.as_bytes(), "{p} in the cloud");
            assert_eq!(std::fs::read(h.local(p)).unwrap(), p.as_bytes(), "{p} here");
        }
        assert_eq!(h.remote("docs/new.txt").unwrap(), b"never uploaded");
    }
}

/// Calls that ask the cloud about files or folders.
fn questions(h: &H) -> usize {
    h.mock.calls().len()
}

/// 80 files of a folder deleted here, reported as Windows does: each file,
/// then the folder. The folder is clearly gone, so nothing has to be asked
/// about each file (81 questions until now, D-093).
#[tokio::test]
async fn deleting_a_large_folder_asks_about_the_folder_and_not_about_each_file() {
    let h = harness().await;
    let files: Vec<String> = (0..80).map(|n| format!("docs/sub{}/f{n:02}.txt", n % 4)).collect();
    for p in &files {
        h.put(p, p.as_bytes());
    }
    h.sync().await;
    // Half of them downloaded, the others only in the cloud.
    for p in files.iter().step_by(2) {
        h.open(p).await;
    }
    h.sync().await;
    h.sync().await;
    std::fs::remove_dir_all(h.local("docs")).unwrap();
    for p in &files {
        deleted(&h, p);
    }
    for p in ["docs/sub0", "docs/sub1", "docs/sub2", "docs/sub3", "docs"] {
        deleted(&h, p);
    }
    h.mock.clear_calls();
    // Past the usual short wait, and no longer: no step waits in between.
    h.clock.advance(h.eng.settings.debounce_ms.max(1_000));
    while h.eng.run_due().await.unwrap().executed > 0 {}
    assert_eq!(in_trash(&h), ["docs"], "the folder, whole");
    let t = &h.eng.db.trash(None).unwrap()[0];
    let kept = t.snapshot.items.iter().filter(|(_, m)| !m.is_dir).count();
    assert_eq!(kept, 80, "with every file of it");
    assert!(h.eng.db.ops_for(h.d.id).unwrap().is_empty(), "nothing waits");
    assert!(questions(&h) <= 6, "{} questions: {:?}", questions(&h), h.mock.calls());
    assert_eq!(h.mock.remote_write_calls(), 0);
    for p in &files {
        assert_eq!(h.remote(p).unwrap(), p.as_bytes(), "{p} in the cloud");
    }
    // Emptied, the folder goes from the cloud; not before.
    h.eng.request_empty_trash().unwrap();
    h.eng.run_until_idle(true, 20).await.unwrap();
    assert!(h.remote(&files[0]).is_none());
}

/// The same, but one file had a change that is not in the cloud yet: it is
/// looked at by the usual rules, as before.
#[tokio::test]
async fn a_changed_file_in_a_deleted_folder_keeps_its_rules() {
    let h = four_files().await;
    h.write_local("docs/b.txt", b"changed here");
    h.eng
        .handle_event(ProviderEvent::LocalModified {
            drive: h.d.id,
            path: rp("docs/b.txt"),
        })
        .unwrap();
    let mut b = h.item("docs/b.txt").unwrap();
    b.dirty = true;
    h.eng.db.upsert_item(&b).unwrap();
    std::fs::remove_dir_all(h.local("docs")).unwrap();
    for p in ["docs/a.txt", "docs/b.txt", "docs/c.txt", "docs/d.txt", "docs"] {
        deleted(&h, p);
    }
    h.mock.clear_calls();
    h.clock.advance(5_000);
    while h.eng.run_due().await.unwrap().executed > 0 {}
    assert_eq!(in_trash(&h), ["docs"]);
    assert_eq!(
        questions(&h),
        2,
        "the folder and the changed file: {:?}",
        h.mock.calls()
    );
    for p in ["docs/a.txt", "docs/b.txt", "docs/c.txt", "docs/d.txt"] {
        assert_eq!(h.remote(p).unwrap(), p.as_bytes(), "{p} in the cloud");
    }
}

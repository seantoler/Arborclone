//! Moving the Arborclone folder, the files alone: what is copied, how a
//! copy is proven, and what may be deleted (MOVE-FOLDER.md, D-101).

use std::path::{Path, PathBuf};

use arborclone_core::moving::*;
use arborclone_provider_stub::moving::StubDisk;

struct T {
    tmp: arborclone_testdir::TempDir,
    disk: StubDisk,
    from: PathBuf,
    work: PathBuf,
    list: List,
}

fn t() -> T {
    let tmp = arborclone_testdir::tempdir().unwrap();
    let from = tmp.path().join("old");
    let work = tmp.path().join("work");
    std::fs::create_dir_all(from.join("Drive/sub/empty")).unwrap();
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(from.join("loose.txt"), "at the top").unwrap();
    std::fs::write(from.join("Drive/a.txt"), "aaa").unwrap();
    std::fs::write(from.join("Drive/sub/b.txt"), vec![7u8; 3_000_001]).unwrap();
    std::fs::write(from.join("Drive/nothing.txt"), "").unwrap();
    std::fs::write(from.join("Drive/cloud.txt.sclstub"), "").unwrap();
    T {
        disk: StubDisk::new(tmp.path().join("bin")),
        from,
        work,
        list: List::new(),
        tmp,
    }
}

impl T {
    fn copy(&mut self) -> anyhow::Result<bool> {
        copy_changes(&self.disk, &self.from, &self.work, &mut self.list, &|_| Ok(())).map(|c| c.is_some())
    }
    fn all(&mut self) {
        while self.copy().unwrap() {}
    }
    fn clear(&self) -> Vec<Left> {
        clear_old(&self.disk, &self.from, &self.list, &|_| true).unwrap()
    }
}

fn mtime(p: &Path) -> std::time::SystemTime {
    std::fs::metadata(p).unwrap().modified().unwrap()
}

fn set_mtime(p: &Path, t: std::time::SystemTime) {
    std::fs::OpenOptions::new()
        .write(true)
        .open(p)
        .unwrap()
        .set_modified(t)
        .unwrap();
}

#[test]
fn everything_with_content_is_copied_with_its_time_and_nothing_from_the_cloud() {
    let mut t = t();
    let old = std::time::UNIX_EPOCH + std::time::Duration::new(1_700_000_000, 123_456_700);
    set_mtime(&t.from.join("Drive/a.txt"), old);
    let sum = std::cell::Cell::new(0i64);
    let (disk, from, work) = (t.disk.clone(), t.from.clone(), t.work.clone());
    assert!(copy_changes(&disk, &from, &work, &mut t.list, &|n| {
        sum.set(sum.get() + n);
        Ok(())
    })
    .unwrap()
    .is_some());
    assert_eq!(sum.get(), 10 + 3 + 3_000_001, "the bytes copied");
    assert!(!t.copy().unwrap(), "a second look finds nothing new");
    assert_eq!(std::fs::read(work.join("loose.txt")).unwrap(), b"at the top");
    assert_eq!(
        std::fs::read(work.join("Drive/sub/b.txt")).unwrap(),
        vec![7u8; 3_000_001]
    );
    assert_eq!(std::fs::read(work.join("Drive/nothing.txt")).unwrap(), b"");
    assert_eq!(mtime(&work.join("Drive/a.txt")), old);
    assert!(work.join("Drive/sub/empty").is_dir());
    assert!(!work.join("Drive/cloud.txt.sclstub").exists(), "only in the cloud");
    assert_eq!(
        t.list[Path::new("Drive").join("cloud.txt.sclstub").as_path()].kind,
        "cloud"
    );
}

#[test]
fn what_changes_meanwhile_is_copied_again_and_what_goes_is_taken_out() {
    let mut t = t();
    t.all();
    std::fs::write(t.from.join("Drive/a.txt"), "changed").unwrap();
    std::fs::write(t.from.join("Drive/new.txt"), "new").unwrap();
    std::fs::remove_file(t.from.join("loose.txt")).unwrap();
    std::fs::remove_dir_all(t.from.join("Drive/sub")).unwrap();
    assert!(t.copy().unwrap());
    assert!(!t.copy().unwrap());
    assert_eq!(std::fs::read(t.work.join("Drive/a.txt")).unwrap(), b"changed");
    assert_eq!(std::fs::read(t.work.join("Drive/new.txt")).unwrap(), b"new");
    assert!(!t.work.join("loose.txt").exists());
    assert!(!t.work.join("Drive/sub").exists());
}

/// A mounted encrypted container is rewritten in place and gets its old
/// time back: neither size nor time says so.
#[test]
fn a_change_that_hides_its_time_is_found() {
    let mut t = t();
    let p = t.from.join("Drive/a.txt");
    t.all();
    let was = mtime(&p);
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(&p, "bbb").unwrap();
    set_mtime(&p, was);
    assert!(t.copy().unwrap(), "seen by the disk's own change time");
    assert_eq!(std::fs::read(t.work.join("Drive/a.txt")).unwrap(), b"bbb");
    // And after the last look: it stays in the old folder.
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(&p, "ccc").unwrap();
    set_mtime(&p, was);
    let left = t.clear();
    assert_eq!(left.len(), 1, "{left:?}");
    assert_eq!(left[0].why, Why::Changed);
    assert_eq!(std::fs::read(&p).unwrap(), b"ccc");
}

#[test]
fn a_file_being_written_is_named_and_the_others_are_copied_meanwhile() {
    let mut t = t();
    let open = t.from.join("Drive/a.txt");
    t.disk.set_writing(&open, true);
    let e = t.copy().unwrap_err();
    assert_eq!(e.downcast_ref::<Blocked>(), Some(&Blocked::Open(vec![open.clone()])));
    assert!(t.work.join("Drive/sub/b.txt").exists());
    t.disk.set_writing(&open, false);
    t.all();
    assert!(t.work.join("Drive/a.txt").exists());
}

#[test]
fn stopping_leaves_the_old_folder_as_it_was_and_the_working_folder_goes() {
    let mut t = t();
    let n = std::cell::Cell::new(0);
    let e = copy_changes(&t.disk, &t.from, &t.work, &mut t.list, &|b| {
        n.set(n.get() + b);
        if n.get() > 2_000_000 {
            return Err(Cancelled.into());
        }
        Ok(())
    })
    .unwrap_err();
    assert!(e.downcast_ref::<Cancelled>().is_some(), "{e:#}");
    let mut r = Record::new(&t.from, &t.tmp.path().join("to"), false).unwrap();
    r.id = "1".into();
    std::fs::rename(&t.work, r.work()).unwrap();
    remove_work(&r).unwrap();
    assert!(!r.work().exists());
    assert_eq!(std::fs::read(t.from.join("Drive/a.txt")).unwrap(), b"aaa");
    assert_eq!(std::fs::read(t.from.join("Drive/sub/b.txt")).unwrap().len(), 3_000_001);
}

#[test]
fn old_files_go_only_while_they_are_the_ones_copied() {
    let mut t = t();
    t.all();
    std::fs::write(t.from.join("Drive/a.txt"), "edited after the copy").unwrap();
    std::fs::write(t.from.join("Drive/late.txt"), "made after the copy").unwrap();
    let mut left = t.clear();
    left.sort_by_key(|l| l.why as u8);
    let d = Path::new("Drive");
    assert_eq!(
        left,
        vec![
            Left {
                path: d.join("a.txt"),
                why: Why::Changed
            },
            Left {
                path: d.join("late.txt"),
                why: Why::New
            },
        ]
    );
    assert_eq!(
        std::fs::read(t.from.join("Drive/a.txt")).unwrap(),
        b"edited after the copy"
    );
    assert!(!t.from.join("loose.txt").exists());
    assert!(!t.from.join("Drive/sub").exists());
    assert!(!t.from.join("Drive/cloud.txt.sclstub").exists());
    // Cut off and done again: the same answer, nothing more goes.
    assert_eq!(t.clear().len(), 2);
}

#[test]
fn a_file_not_in_the_cloud_goes_to_the_recycle_bin_or_stays() {
    let mut t = t();
    t.all();
    let mine = Path::new("Drive").join("a.txt");
    let in_cloud = |p: &Path| p != mine;
    t.disk.bin_refuses(true);
    let left = clear_old(&t.disk, &t.from, &t.list, &in_cloud).unwrap();
    assert_eq!(
        left,
        vec![Left {
            path: mine.clone(),
            why: Why::Recycle
        }]
    );
    assert!(t.from.join(&mine).exists(), "never deleted instead");
    t.disk.bin_refuses(false);
    assert!(clear_old(&t.disk, &t.from, &t.list, &in_cloud).unwrap().is_empty());
    assert_eq!(t.disk.recycled(), vec![t.from.join(&mine)]);
    assert!(!t.from.exists(), "nothing left, so the folder goes");
}

#[test]
fn a_file_missing_in_the_new_folder_is_copied_again() {
    let mut t = t();
    t.all();
    std::fs::remove_file(t.work.join("Drive/a.txt")).unwrap();
    std::fs::write(t.work.join("loose.txt"), "edited in the new folder").unwrap();
    complete(&t.from, &t.work, &t.list, &|_| Ok(())).unwrap();
    assert_eq!(std::fs::read(t.work.join("Drive/a.txt")).unwrap(), b"aaa");
    assert_eq!(
        std::fs::read(t.work.join("loose.txt")).unwrap(),
        b"edited in the new folder"
    );
}

#[test]
fn going_back_takes_only_the_copies_out_again() {
    let mut t = t();
    t.all();
    std::fs::write(t.work.join("Drive/new.txt"), "x").unwrap();
    let p = t.work.join("Drive/a.txt");
    let was = mtime(&p);
    std::fs::write(&p, "bbb").unwrap();
    set_mtime(&p, was);
    assert!(!discard(&t.work, &t.list));
    assert!(t.work.join("Drive/new.txt").exists());
    assert_eq!(std::fs::read(&p).unwrap(), b"bbb", "changed there, with its old time");
    assert!(!t.work.join("loose.txt").exists());
    std::fs::remove_file(&p).unwrap();
    std::fs::remove_file(t.work.join("Drive/new.txt")).unwrap();
    assert!(discard(&t.work, &t.list));
}

#[test]
fn the_record_and_the_list_come_back_and_a_newer_one_is_left_alone() {
    let mut t = t();
    t.all();
    let state = t.tmp.path().join("state");
    std::fs::create_dir(&state).unwrap();
    assert_eq!(Record::load(&state).unwrap(), None);
    let mut r = Record::new(&t.from, &t.tmp.path().join("to"), false).unwrap();
    r.at(&state, Stage::Switching).unwrap();
    save_list(&state, &t.list).unwrap();
    assert_eq!(Record::load(&state).unwrap(), Some(r));
    assert_eq!(load_list(&state).unwrap(), t.list);
    let text = std::fs::read_to_string(record_file(&state)).unwrap();
    std::fs::write(record_file(&state), text.replace("\"version\": 1", "\"version\": 2")).unwrap();
    let e = Record::load(&state).unwrap_err().to_string();
    assert!(e.contains("newer version"), "{e}");
    std::fs::write(record_file(&state), "").unwrap();
    assert!(Record::load(&state).is_err(), "never taken for no move at all");
}

#[test]
fn a_chosen_folder_with_something_in_it_is_never_replaced() {
    let t = t();
    let to = t.tmp.path().join("deep/er/Arborclone");
    make_way(&to).unwrap();
    assert!(to.parent().unwrap().is_dir() && !to.exists());
    std::fs::create_dir(&to).unwrap();
    make_way(&to).unwrap();
    assert!(!to.exists(), "an empty one goes");
    std::fs::create_dir(&to).unwrap();
    std::fs::write(to.join("mine.txt"), "x").unwrap();
    let e = make_way(&to).unwrap_err();
    assert_eq!(e.downcast_ref::<Blocked>(), Some(&Blocked::Taken(to.clone())));
    assert!(disk::rename_no_replace(&t.from, &to).is_err());
    assert!(to.join("mine.txt").exists() && t.from.exists());
}

/// Cut off, or refused a delete, in the middle of putting its own files
/// away: the move is over all the same. A record without its list could
/// never be finished.
#[test]
fn a_finished_move_never_leaves_a_record_without_its_list() {
    let mut t = t();
    t.all();
    let state = t.tmp.path().join("state");
    std::fs::create_dir(&state).unwrap();
    let mut r = Record::new(&t.from, &t.tmp.path().join("to"), false).unwrap();
    r.at(&state, Stage::Clearing).unwrap();
    // A folder in its place: no program can delete that as a file.
    std::fs::create_dir_all(database_copy(&state).join("held")).unwrap();
    save_list(&state, &t.list).unwrap();
    let _ = Record::done(&state);
    assert!(
        Record::load(&state).unwrap().is_none() || load_list(&state).is_ok(),
        "a record, and no list to finish it with"
    );
}

#[test]
fn two_names_that_differ_only_in_case_are_never_copied_over_each_other() {
    let t = t();
    let f = |p: &str| Found {
        path: PathBuf::from(p),
        kind: Kind::File,
        stamp: arborclone_core::types::LocalFingerprint { size: 1, mtime_ns: 1 },
        change: 1,
    };
    let two = [f("Drive/A.txt"), f("Drive/b.txt"), f("Drive/a.txt")];
    assert_eq!(
        stopped_by(&t.disk, &t.from, &two),
        None,
        "two files where names keep their case"
    );
    t.disk.folds_case(true);
    assert_eq!(
        stopped_by(&t.disk, &t.from, &two),
        Some(Blocked::Twin(t.from.join("Drive/a.txt")))
    );
    // Not one name for Windows: "ß" has no capital of one letter.
    assert_eq!(stopped_by(&t.disk, &t.from, &[f("Maß.txt"), f("MASS.txt")]), None);
}

#[test]
fn a_disk_that_went_away_is_not_taken_for_a_cleared_folder() {
    let mut t = t();
    let disk = t.tmp.path().join("old disk");
    std::fs::create_dir(&disk).unwrap();
    std::fs::rename(&t.from, disk.join("old")).unwrap();
    t.from = disk.join("old");
    t.all();
    std::fs::rename(&disk, t.tmp.path().join("unplugged")).unwrap();
    assert!(clear_old(&t.disk, &t.from, &t.list, &|_| true).is_err());
    std::fs::rename(t.tmp.path().join("unplugged"), &disk).unwrap();
    std::fs::remove_dir_all(&t.from).unwrap();
    assert!(t.clear().is_empty(), "cleared before it was cut off");
}

/// A name that ends in a dot or a space: Windows drops the ending from an
/// ordinary path and then says that nothing is there.
#[cfg(windows)]
#[test]
fn a_name_that_windows_changes_stops_the_copy_and_is_never_passed_over() {
    for name in ["notes.", "photo ", "NUL"] {
        let mut t = t();
        let raw = PathBuf::from(format!(r"\\?\{}\Drive\{name}", t.from.display()));
        std::fs::write(&raw, "only here").unwrap();
        let e = t.copy().expect_err(name);
        assert!(e.to_string().contains("Drive"), "{name}: {e}");
        std::fs::remove_file(&raw).unwrap();
        t.all();
        // One that came after the copies: named, not said to be deleted.
        std::fs::write(&raw, "only here").unwrap();
        let left = t.clear();
        assert_eq!(left.len(), 1, "{name}: {left:?}");
        assert_eq!(std::fs::read(&raw).unwrap(), b"only here");
        std::fs::remove_file(&raw).unwrap();
    }
}

#[test]
fn the_space_asked_for() {
    assert_eq!(needed(12_400_000_000), 13_400_000_000);
    assert_eq!(needed(100_000_000_000), 105_000_000_000);
}

#[cfg(windows)]
#[test]
fn hidden_read_only_and_where_it_came_from_come_along() {
    use std::os::windows::fs::MetadataExt;
    let mut t = t();
    let p = t.from.join("Drive/a.txt");
    std::fs::write(format!("{}:Zone.Identifier", p.display()), "[ZoneTransfer]\r\nZoneId=3").unwrap();
    let o = std::process::Command::new("attrib")
        .args(["+h", "+r"])
        .arg(&p)
        .status()
        .unwrap();
    assert!(o.success());
    t.all();
    let c = t.work.join("Drive/a.txt");
    let a = std::fs::metadata(&c).unwrap().file_attributes();
    assert_eq!(a & 3, 3, "hidden and read-only: {a:#x}");
    let zone = std::fs::read_to_string(format!("{}:Zone.Identifier", c.display())).unwrap();
    assert!(zone.contains("ZoneId=3"));
    assert!(t.clear().is_empty(), "a read-only file is deleted like any other");
    assert!(!t.from.exists());
}

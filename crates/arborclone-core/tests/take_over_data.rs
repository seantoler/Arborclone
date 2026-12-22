//! Moving the data folder the previous name left (D-078): with old data,
//! already moved, no old data, a move cut short halfway, and one cut short
//! between its last two steps. Everything happens in a temp folder.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use arborclone_core::db::{Db, Item, TrashEntry, TrashSnapshot};
use arborclone_core::previous::{kept_name, take_over_data_between, DataTakeOver, MOVED_NOTE};
use arborclone_core::*;

const OLD: &str = "Synclone";
const NEW: &str = "Arborclone";

/// Every file under `dir`, relative path -> bytes.
fn tree(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let e = e.unwrap();
            let p = e.path();
            if p.is_dir() {
                walk(base, &p, out);
            } else {
                out.insert(p.strip_prefix(base).unwrap().to_path_buf(), std::fs::read(&p).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    if dir.exists() {
        walk(dir, dir, &mut out);
    }
    out
}

/// Every row of every table, as text: what the data says, whatever its
/// bytes on disk.
fn rows(db: &Path) -> String {
    let db = Db::open(db).unwrap();
    let c = db.lock();
    let tables: Vec<String> = c
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let mut out = String::new();
    for t in tables {
        let mut st = c.prepare(&format!("SELECT * FROM \"{t}\" ORDER BY 1")).unwrap();
        let n = st.column_count();
        let mut q = st.query([]).unwrap();
        while let Some(r) = q.next().unwrap() {
            out.push_str(&t);
            for i in 0..n {
                let v: rusqlite::types::Value = r.get(i).unwrap();
                out.push_str(&format!(" | {v:?}"));
            }
            out.push('\n');
        }
    }
    out
}

/// A data folder as alpha.2 leaves it: a drive with synced, cloud-only and
/// "always keep" items, a pending Trash entry, a conflict, a dismissed
/// attention item, a sign-in it made, operations waiting and one running,
/// plus where the sync folder is, Recovered, logs and staging.
fn old_data(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    {
        let db = Db::open(&dir.join("state.db")).unwrap();
        let d = db
            .insert_drive(&Drive {
                id: 0,
                remote_name: "drime-1".into(),
                display_name: "Drime".into(),
                root_path: String::new(),
                provider_type: "drime".into(),
                added_at: 0,
                paused: false,
                state: DriveState::Connected,
                imported: false,
                hash_type: None,
                time_tolerance_ns: 1_000_000_000,
                keeps_mod_times: true,
                poll_interval_secs: 300,
                attention: None,
            })
            .unwrap();
        let meta = |size: i64| RemoteMeta {
            id: Some(format!("id-{size}")),
            size,
            mtime_ns: Some(1_700_000_000_000_000_000),
            hash: Some(format!("h{size}")),
            is_dir: false,
        };
        for (p, size, state, pinned) in [
            ("a/cloud-only.txt", 10, LocalState::Placeholder, false),
            ("a/downloaded.txt", 20, LocalState::Downloaded, false),
            ("kept/always.txt", 30, LocalState::Downloaded, true),
            ("edited.txt", 40, LocalState::Downloaded, false),
        ] {
            let mut it = Item::new_remote(d, RelPath::new(p).unwrap(), meta(size));
            it.local_state = state;
            it.pinned = pinned;
            if p == "edited.txt" {
                it.dirty = true;
            }
            db.upsert_item(&it).unwrap();
        }
        db.insert_trash(&TrashEntry {
            id: 0,
            drive_id: d,
            path: RelPath::new("gone.txt").unwrap(),
            is_dir: false,
            size: 5,
            deleted_at: 1,
            snapshot: TrashSnapshot::default(),
            status: "pending".into(),
            note: None,
        })
        .unwrap();
        db.insert_conflict(
            d,
            &RelPath::new("both.txt").unwrap(),
            &RelPath::new("both (conflict).txt").unwrap(),
        )
        .unwrap();
        db.set_setting("dismissed_attention", r#"[{"key":"drive:1:gone","until":0}]"#)
            .unwrap();
        db.set_setting("created_remotes", r#"["drime-1"]"#).unwrap();
        db.enqueue_op(
            "upload",
            d,
            &RelPath::new("edited.txt").unwrap(),
            &serde_json::json!({}),
            0,
        )
        .unwrap();
        let running = db
            .enqueue_op(
                "download",
                d,
                &RelPath::new("a/downloaded.txt").unwrap(),
                &serde_json::json!({}),
                0,
            )
            .unwrap();
        db.mark_op_running(running).unwrap();
    }
    std::fs::write(dir.join("folder.txt"), r"D:\Synclone").unwrap();
    for (p, s) in [
        ("logs/daemon.log", "old log line\n"),
        ("logs/rclone.log", "rclone said\n"),
        ("Recovered/Drive/kept.txt", "recovered bytes"),
        ("staging/1/part", "half a download"),
    ] {
        std::fs::create_dir_all(dir.join(p).parent().unwrap()).unwrap();
        std::fs::write(dir.join(p), s).unwrap();
    }
}

fn base() -> arborclone_testdir::TempDir {
    arborclone_testdir::tempdir().unwrap()
}

#[test]
fn the_old_data_is_moved_whole_and_the_old_folder_kept() {
    let t = base();
    let (old, new) = (t.path().join(OLD), t.path().join(NEW));
    old_data(&old);
    let before_files = tree(&old);
    // Read through a copy, so reading never touches the original.
    let probe = t.path().join("probe");
    std::fs::create_dir_all(&probe).unwrap();
    for (rel, bytes) in &before_files {
        std::fs::create_dir_all(probe.join(rel).parent().unwrap()).unwrap();
        std::fs::write(probe.join(rel), bytes).unwrap();
    }
    let before_rows = rows(&probe.join("state.db"));
    assert!(before_rows.contains("ops"), "{before_rows}");

    let r = take_over_data_between(t.path(), OLD, NEW, None).unwrap();
    let kept = t.path().join(kept_name(OLD, NEW));
    match &r {
        DataTakeOver::Moved(m) => {
            assert_eq!(m.from, old);
            assert_eq!(m.to, new);
            assert_eq!(m.kept_as.as_deref(), Some(kept.as_path()));
            assert_eq!(m.files as usize, before_files.len());
        }
        other => panic!("{other:?}"),
    }
    // The old folder: kept whole under its new name, byte for byte.
    assert!(!old.exists());
    assert_eq!(tree(&kept), before_files);
    // The new folder: the same files, plus the note.
    let mut after = tree(&new);
    let note = after.remove(Path::new(MOVED_NOTE)).expect("the note");
    assert!(String::from_utf8_lossy(&note).contains(&kept.display().to_string()));
    assert_eq!(after, before_files);
    // The same data: drives, items with their states, Trash, conflicts,
    // dismissed items, sign-ins made, and operations as they were (the
    // running one is still marked running: the next start's `recover`
    // puts it back to pending, as after any restart).
    assert_eq!(rows(&new.join("state.db")), before_rows);
    let db = Db::open(&new.join("state.db")).unwrap();
    assert_eq!(db.ops(Some("pending")).unwrap().len(), 1);
    assert_eq!(db.ops(Some("running")).unwrap().len(), 1);
    assert_eq!(db.reset_running_ops().unwrap(), 1);
    assert_eq!(db.ops(Some("pending")).unwrap().len(), 2);
    assert!(!t.path().join(format!("{NEW}.copying")).exists());
}

#[test]
fn a_second_start_changes_nothing() {
    let t = base();
    old_data(&t.path().join(OLD));
    take_over_data_between(t.path(), OLD, NEW, None).unwrap();
    let (new, kept) = (t.path().join(NEW), t.path().join(kept_name(OLD, NEW)));
    let (n, k) = (tree(&new), tree(&kept));
    assert_eq!(
        take_over_data_between(t.path(), OLD, NEW, None).unwrap(),
        DataTakeOver::AlreadyHere
    );
    assert_eq!(tree(&new), n);
    assert_eq!(tree(&kept), k);
    assert!(!t.path().join(OLD).exists());
}

#[test]
fn with_no_old_data_nothing_is_made() {
    let t = base();
    assert_eq!(
        take_over_data_between(t.path(), OLD, NEW, None).unwrap(),
        DataTakeOver::NothingThere
    );
    assert_eq!(std::fs::read_dir(t.path()).unwrap().count(), 0, "nothing created");
    // An old folder without a database (installed, never used) is left alone.
    std::fs::create_dir_all(t.path().join(OLD).join("logs")).unwrap();
    assert_eq!(
        take_over_data_between(t.path(), OLD, NEW, None).unwrap(),
        DataTakeOver::NothingThere
    );
    assert!(t.path().join(OLD).join("logs").is_dir());
    assert!(!t.path().join(NEW).exists());
}

#[test]
fn this_products_own_data_is_never_replaced() {
    let t = base();
    old_data(&t.path().join(OLD));
    let new = t.path().join(NEW);
    std::fs::create_dir_all(&new).unwrap();
    drop(Db::open(&new.join("state.db")).unwrap());
    let n = tree(&new);
    let o = tree(&t.path().join(OLD));
    assert_eq!(
        take_over_data_between(t.path(), OLD, NEW, None).unwrap(),
        DataTakeOver::AlreadyHere
    );
    assert_eq!(tree(&new), n);
    assert_eq!(tree(&t.path().join(OLD)), o, "the old folder is not touched");
}

#[test]
fn a_move_cut_short_halfway_leaves_the_old_data_as_it_was_and_is_done_again() {
    let t = base();
    let old = t.path().join(OLD);
    old_data(&old);
    let before = tree(&old);
    let e = take_over_data_between(t.path(), OLD, NEW, Some(3)).unwrap_err();
    assert!(format!("{e:#}").contains("stopped on purpose"), "{e:#}");
    // What a power cut there leaves: the old folder whole, a part copy on
    // the side, and nothing with this product's name holding a database.
    assert_eq!(tree(&old), before);
    let part = t.path().join(format!("{NEW}.copying"));
    assert!(part.is_dir());
    assert_eq!(tree(&part).len(), 3);
    assert!(!t.path().join(NEW).join("state.db").exists());

    match take_over_data_between(t.path(), OLD, NEW, None).unwrap() {
        DataTakeOver::Moved(m) => assert_eq!(m.files as usize, before.len()),
        other => panic!("{other:?}"),
    }
    assert!(!part.exists());
    let mut after = tree(&t.path().join(NEW));
    after.remove(Path::new(MOVED_NOTE));
    assert_eq!(after, before);
    assert_eq!(tree(&t.path().join(kept_name(OLD, NEW))), before);
}

#[test]
fn a_move_cut_short_before_the_old_folder_was_set_aside_is_finished() {
    let t = base();
    let old = t.path().join(OLD);
    old_data(&old);
    let before = tree(&old);
    take_over_data_between(t.path(), OLD, NEW, None).unwrap();
    // As if the start had stopped just before renaming the old folder.
    let kept = t.path().join(kept_name(OLD, NEW));
    std::fs::rename(&kept, &old).unwrap();
    let new_before = tree(&t.path().join(NEW));
    assert_eq!(
        take_over_data_between(t.path(), OLD, NEW, None).unwrap(),
        DataTakeOver::FinishedEarlierMove { kept_as: kept.clone() }
    );
    assert!(!old.exists());
    assert_eq!(tree(&kept), before);
    assert_eq!(
        tree(&t.path().join(NEW)),
        new_before,
        "the moved data is not copied again"
    );
}

#[test]
fn a_kept_folder_from_before_is_never_overwritten() {
    let t = base();
    let earlier = t.path().join(kept_name(OLD, NEW));
    std::fs::create_dir_all(&earlier).unwrap();
    std::fs::write(earlier.join("x"), "earlier").unwrap();
    old_data(&t.path().join(OLD));
    match take_over_data_between(t.path(), OLD, NEW, None).unwrap() {
        DataTakeOver::Moved(m) => {
            assert_eq!(m.kept_as, Some(t.path().join(format!("{} 2", kept_name(OLD, NEW)))))
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(std::fs::read_to_string(earlier.join("x")).unwrap(), "earlier");
}

#[test]
fn log_lines_written_before_the_move_are_kept_inside_the_moved_folder() {
    let t = base();
    old_data(&t.path().join(OLD));
    let new = t.path().join(NEW);
    std::fs::create_dir_all(new.join("logs")).unwrap();
    std::fs::write(new.join("logs").join("daemon.log"), "first line of the new name\n").unwrap();
    assert!(matches!(
        take_over_data_between(t.path(), OLD, NEW, None).unwrap(),
        DataTakeOver::Moved(_)
    ));
    let after = tree(&new);
    assert_eq!(after[Path::new("logs/daemon.log")], b"old log line\n");
    assert!(
        after
            .iter()
            .any(|(k, v)| k.to_string_lossy().starts_with("from before the move ")
                && v == b"first line of the new name\n")
    );
}

#[test]
fn program_files_an_early_install_kept_in_the_data_folder_are_not_copied() {
    let t = base();
    let old = t.path().join(OLD);
    old_data(&old);
    for f in ["Synclone.exe", "rclone.exe", "uninstall.exe", "WebView2Loader.dll"] {
        std::fs::write(old.join(f), "program").unwrap();
    }
    take_over_data_between(t.path(), OLD, NEW, None).unwrap();
    let new = t.path().join(NEW);
    for f in ["Synclone.exe", "rclone.exe", "uninstall.exe", "WebView2Loader.dll"] {
        assert!(!new.join(f).exists(), "{f}");
        assert!(
            t.path().join(kept_name(OLD, NEW)).join(f).exists(),
            "{f} kept with the old folder"
        );
    }
}

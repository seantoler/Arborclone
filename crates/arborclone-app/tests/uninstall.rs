//! `Arborclone --uninstall` (4 Dec retest, findings 1 and 3; D-044). No
//! service runs here and nothing is registered with Windows: everything is
//! in a folder under Cargo's temp dir in the repository.

use std::path::{Path, PathBuf};

use arborclone_app::uninstall::{run, Options};

struct Tmp(PathBuf);
impl Tmp {
    fn new(name: &str) -> Self {
        let p = arborclone_testdir::removed_at_the_end(
            PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("uninst-{}-{name}", std::process::id())),
        );
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Tmp(p)
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn config(base: &Path) -> arborclone_daemon::Config {
    let mut c = arborclone_daemon::Config::from_env();
    c.state_dir = base.join("state");
    c.sync_root = base.join("home").join("Arborclone");
    c.socket = if cfg!(windows) {
        format!(
            r"\\.\pipe\arborclone-uninst-{}",
            base.file_name().unwrap().to_string_lossy()
        )
    } else {
        base.join("d.sock").display().to_string()
    };
    // Never registered: the account of no sync root.
    c.sync_root_account = format!("test-{}-never-registered", std::process::id());
    c
}

/// Arborclone's data, as an install in use leaves it.
fn state(dir: &Path) {
    std::fs::create_dir_all(dir.join("logs")).unwrap();
    std::fs::create_dir_all(dir.join("Recovered")).unwrap();
    std::fs::write(dir.join("state.db"), b"not a real database").unwrap();
    std::fs::write(dir.join("folder.txt"), b"D:\\Arborclone").unwrap();
    std::fs::write(dir.join("logs").join("daemon.log"), b"log").unwrap();
    std::fs::write(dir.join("Recovered").join("saved.txt"), b"saved").unwrap();
}

/// Every file and folder under `dir`, relative, sorted.
fn tree(dir: &Path) -> Vec<String> {
    fn walk(d: &Path, base: &Path, out: &mut Vec<String>) {
        for e in std::fs::read_dir(d).unwrap().flatten() {
            let rel = e
                .path()
                .strip_prefix(base)
                .unwrap()
                .display()
                .to_string()
                .replace(char::from(92), "/");
            if e.path().is_dir() {
                out.push(format!("{rel}/"));
                walk(&e.path(), base, out);
            } else {
                out.push(rel);
            }
        }
    }
    let mut v = Vec::new();
    walk(dir, dir, &mut v);
    v.sort();
    v
}

/// Finding 1: the "Just for me" uninstall deleted the settings, database
/// and logs with "Delete the application data" unticked.
#[tokio::test]
async fn uninstalling_keeps_arborclones_data_unless_asked_to_delete_it() {
    let t = Tmp::new("keep");
    let c = config(&t.0);
    state(&c.state_dir);
    let before = tree(&c.state_dir);
    let out = run(&c, Options::default()).await;
    let mut after = tree(&c.state_dir);
    after.retain(|p| p != "logs/uninstall.log");
    assert_eq!(after, before, "kept: {out:?}");
    assert!(!out.data_deleted);

    let out = run(
        &c,
        Options {
            delete_data: true,
            ..Default::default()
        },
    )
    .await;
    assert!(out.data_deleted, "{out:?}");
    assert_eq!(
        tree(&c.state_dir),
        vec!["Recovered/", "Recovered/saved.txt"],
        "only the Recovered folder stays"
    );
}

/// The data of the previous name, kept beside this product's after the
/// move (D-078), is settings and sync history too: kept with them, and
/// deleted with them when the box is ticked (Recovered files stay).
#[tokio::test]
async fn the_previous_names_kept_data_goes_only_with_the_box_ticked() {
    let t = Tmp::new("kept");
    let c = config(&t.0);
    state(&c.state_dir);
    let kept = t.0.join(arborclone_core::previous::kept_name(
        arborclone_core::PREVIOUS_APP_NAME,
        arborclone_core::APP_NAME,
    ));
    let kept2 = t.0.join(format!("{} 2", kept.file_name().unwrap().to_string_lossy()));
    let other = t.0.join("Something else");
    for d in [&kept, &kept2, &other] {
        state(d);
    }
    let before = tree(&kept);
    run(&c, Options::default()).await;
    assert_eq!(tree(&kept), before, "kept with the settings");
    assert_eq!(tree(&kept2), before);
    let out = run(
        &c,
        Options {
            delete_data: true,
            ..Default::default()
        },
    )
    .await;
    assert!(out.data_deleted, "{out:?}");
    for d in [&kept, &kept2] {
        assert_eq!(tree(d), vec!["Recovered/", "Recovered/saved.txt"], "{}", d.display());
    }
    assert_eq!(tree(&other), before, "nothing else is touched");
}

/// Finding 3 (and what it did to the tester's own folder): an uninstall run
/// as an administrator released that administrator's
/// `%USERPROFILE%\Arborclone`, which was not an Arborclone folder at all: it
/// removed its empty folders and wrote a note into it. Only a folder
/// Windows has registered for Arborclone is ever touched.
#[tokio::test]
async fn a_folder_that_is_not_registered_is_never_touched() {
    let t = Tmp::new("unreg");
    let c = config(&t.0);
    let root = &c.sync_root;
    std::fs::create_dir_all(root.join(".git").join("refs").join("tags")).unwrap();
    std::fs::create_dir_all(root.join("empty")).unwrap();
    std::fs::write(root.join("notes.txt"), b"mine").unwrap();
    let before = tree(root);
    for all_users in [false, true] {
        let out = run(
            &c,
            Options {
                delete_data: false,
                all_users,
            },
        )
        .await;
        assert_eq!(tree(root), before, "{out:?}");
        assert_eq!(out.released, None);
    }
}

#[test]
fn the_uninstallers_arguments_are_read() {
    let o = Options::from_args(["Arborclone.exe", "--uninstall", "--delete-data"].map(String::from));
    assert_eq!(
        o,
        Options {
            delete_data: true,
            all_users: false
        }
    );
    let o = Options::from_args(["x", "--uninstall", "--all-users"].map(String::from));
    assert!(o.all_users && !o.delete_data);
}

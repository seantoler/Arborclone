//! The tray's headline before anything is set up: never "Up to date" while
//! no drive is set up, but "Not set up yet" (D-070). On a first run (no
//! Arborclone folder chosen), after the wizard is left partway (signed in,
//! no folder of the cloud connected), and after the last drive is
//! removed. The stub provider and real rclone, in a temp folder; the
//! user's rclone config is never read.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use arborclone_daemon::{Config, Daemon, ProviderKind};
use serde_json::{json, Value};

fn config(base: &Path, first_run: bool) -> Config {
    let mut c = Config::from_env();
    c.state_dir = base.join("state");
    c.sync_root = base.join("home").join("Arborclone");
    c.socket = if cfg!(windows) {
        let tag = base.file_name().unwrap().to_string_lossy();
        format!(r"\\.\pipe\arborclone-{tag}")
    } else {
        base.join("d.sock").display().to_string()
    };
    c.rclone_config = Some(base.join("rclone.conf"));
    c.rclone = Some(arborclone_rclone::locate::find_rclone().expect("rclone: run scripts/fetch-rclone"));
    c.rclone_args = Vec::new();
    c.provider = ProviderKind::Stub;
    c.sync_root_account = "test-unused".into();
    c.settings.only_remotes = None;
    c.first_run = first_run;
    c
}

async fn call(d: &Arc<Daemon>, m: &str, p: Value) -> anyhow::Result<Value> {
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    d.dispatch(m, p, tx).await
}

async fn headline(d: &Arc<Daemon>) -> Value {
    call(d, "status", json!({})).await.unwrap()["state"].clone()
}

struct Tmp(std::path::PathBuf);
impl Tmp {
    fn new(name: &str) -> Self {
        let p = arborclone_testdir::removed_at_the_end(
            std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
                .join(format!("notsetup-{}-{name}", std::process::id())),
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

/// A new install: the Arborclone folder is not chosen yet.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_first_run_is_not_set_up_yet() {
    let tmp = Tmp::new("first");
    let d = Daemon::start(config(&tmp.0, true)).await.unwrap();
    tokio::spawn(d.clone().run());
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(headline(&d).await, "Not set up yet");
    d.shutdown();
}

/// The wizard left partway: signed in to a cloud, no folder of it
/// connected. Then the first drive is connected (up to date), then removed
/// again (not set up yet).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_wizard_left_partway_and_the_last_drive_removed_are_not_set_up_yet() {
    let tmp = Tmp::new("wizard");
    let cloud = tmp.0.join("cloud");
    std::fs::create_dir_all(&cloud).unwrap();
    std::fs::write(cloud.join("held.txt"), b"held").unwrap();
    std::fs::write(tmp.0.join("rclone.conf"), "").unwrap();
    let d = Daemon::start(config(&tmp.0, false)).await.unwrap();
    tokio::spawn(d.clone().run());
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(headline(&d).await, "Not set up yet", "nothing signed in yet");

    // The wizard's sign-in step, and then Cancel: no drive.
    let remote = call(
        &d,
        "drive.sign_in",
        json!({"type": "alias", "params": {"remote": cloud.display().to_string()}}),
    )
    .await
    .unwrap()["remote"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(d.engine.drives().unwrap().is_empty());
    assert_eq!(headline(&d).await, "Not set up yet", "signed in, no folder connected");

    // The wizard's last step: the drive is set up, and once its files are
    // listed it is up to date.
    let created = call(&d, "drive.connect", json!({"remote": remote, "root_path": ""}))
        .await
        .unwrap();
    let id = created["id"].as_i64().unwrap();
    d.engine.poll_drive(id).await.unwrap();
    let t = Instant::now();
    while headline(&d).await != "Up to date" {
        assert!(
            t.elapsed() < Duration::from_secs(20),
            "a set-up drive never read Up to date: {}",
            headline(&d).await
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    // The last drive removed: not set up any more.
    call(&d, "drive.remove_for_good", json!({ "drive_id": id }))
        .await
        .unwrap();
    assert!(d.engine.drives().unwrap().is_empty());
    assert_eq!(headline(&d).await, "Not set up yet", "the last drive was removed");
    d.shutdown();
}

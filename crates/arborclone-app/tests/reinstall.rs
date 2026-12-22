//! Uninstalling with "Also delete settings and sync history" unticked, then
//! installing again, carries on as before (the reinstall check of the
//! alpha.3 upgrade round, 13 Dec): a dismissed item stays dismissed, and
//! the start-at-sign-in choice is what it was. The service runs here with
//! the stub provider and real rclone, in a temp folder; the user's rclone
//! config is never read, and nothing is registered with Windows.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use arborclone_app::uninstall::{keep_for_reinstall, run, Options};
use arborclone_daemon::{Config, Daemon, ProviderKind};
use serde_json::{json, Value};

fn config(base: &Path) -> Config {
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
    // Never registered: the uninstall finds no folder of this account.
    c.sync_root_account = format!("test-{}-never-registered", std::process::id());
    c.settings.only_remotes = Some(Vec::new());
    c.first_run = false;
    c
}

async fn call(d: &Arc<Daemon>, m: &str, p: Value) -> anyhow::Result<Value> {
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    d.dispatch(m, p, tx).await
}

struct Tmp(std::path::PathBuf);
impl Tmp {
    fn new(name: &str) -> Self {
        let p = arborclone_testdir::removed_at_the_end(
            std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
                .join(format!("reinstall-{}-{name}", std::process::id())),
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

async fn started(base: &Path) -> Arc<Daemon> {
    let d = Daemon::start(config(base)).await.unwrap();
    tokio::spawn(d.clone().run());
    let t = Instant::now();
    while call(&d, "status", json!({})).await.is_err() && t.elapsed() < Duration::from_secs(20) {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    d
}

async fn stopped(d: Arc<Daemon>) {
    d.shutdown();
    drop(d);
    tokio::time::sleep(Duration::from_millis(800)).await;
}

async fn keys(d: &Arc<Daemon>) -> Vec<String> {
    call(d, "attention", json!({})).await.unwrap()["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["key"].as_str().unwrap().to_string())
        .collect()
}

/// A drive whose folder is gone from the cloud: something still going on,
/// which D-072 brings back once at the next start of the service.
async fn held_drive(tmp: &Path) -> (Arc<Daemon>, String) {
    let cloud = tmp.join("cloud");
    std::fs::create_dir_all(cloud.join("two")).unwrap();
    std::fs::write(cloud.join("two").join("kept.txt"), b"kept").unwrap();
    std::fs::write(
        tmp.join("rclone.conf"),
        format!("[mine]\ntype = alias\nremote = {}\n", cloud.display()),
    )
    .unwrap();
    let d = started(tmp).await;
    let two = call(&d, "drive.connect", json!({"remote": "mine", "root_path": "two"}))
        .await
        .unwrap()["id"]
        .as_i64()
        .unwrap();
    d.engine.poll_drive(two).await.unwrap();
    std::fs::rename(cloud.join("two"), tmp.join("two, moved away")).unwrap();
    d.engine.poll_drive(two).await.unwrap();
    let k = keys(&d).await;
    assert_eq!(k.len(), 1, "{k:?}");
    (d, k[0].clone())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_dismissed_item_stays_dismissed_after_uninstalling_and_installing_again() {
    let tmp = Tmp::new("dismissed");
    let (d, held) = held_drive(&tmp.0).await;
    call(&d, "attention.dismiss", json!({ "key": held })).await.unwrap();
    assert!(keys(&d).await.is_empty());
    let cfg = d.config.clone();
    stopped(d).await;

    // Uninstall, keeping settings and sync history; install again.
    let out = run(&cfg, Options::default()).await;
    assert!(!out.data_deleted, "{out:?}");
    let d = started(&tmp.0).await;
    assert!(
        keys(&d).await.is_empty(),
        "dismissed before the uninstall, still dismissed after installing again"
    );

    // An ordinary restart after that is a start like any other (D-072):
    // still going on, it comes back once.
    stopped(d).await;
    let d = started(&tmp.0).await;
    assert_eq!(keys(&d).await, vec![held], "comes back once at a later start");
    d.shutdown();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_start_at_sign_in_choice_is_kept_for_the_next_install_and_read_once() {
    for on in [true, false] {
        let tmp = Tmp::new(if on { "start-on" } else { "start-off" });
        let cfg = config(&tmp.0);
        let d = started(&tmp.0).await;
        assert_eq!(
            call(&d, "settings.take_start_at_sign_in", json!({})).await.unwrap(),
            Value::Null,
            "nothing kept before an uninstall"
        );
        stopped(d).await;
        keep_for_reinstall(&cfg.state_dir, Some(on)).unwrap();
        let d = started(&tmp.0).await;
        assert_eq!(
            call(&d, "settings.take_start_at_sign_in", json!({})).await.unwrap(),
            json!(on),
            "the choice the uninstall found"
        );
        assert_eq!(
            call(&d, "settings.take_start_at_sign_in", json!({})).await.unwrap(),
            Value::Null,
            "read once: a later change in Settings is not undone at the next start"
        );
        d.shutdown();
    }
}

/// The uninstall itself records the choice it finds (Windows: the entry in
/// HKCU's Run key, which the uninstaller removes right after).
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_uninstall_records_whether_the_program_started_at_sign_in() {
    let tmp = Tmp::new("records");
    let d = started(&tmp.0).await;
    let cfg = d.config.clone();
    stopped(d).await;
    let out = run(&cfg, Options::default()).await;
    assert!(!out.data_deleted);
    let d = started(&tmp.0).await;
    assert!(
        call(&d, "settings.take_start_at_sign_in", json!({}))
            .await
            .unwrap()
            .is_boolean(),
        "recorded, on or off"
    );
    d.shutdown();
}

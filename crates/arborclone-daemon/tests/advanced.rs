//! Settings › Advanced (SERVICE-BATCH.md 1.6): the rclone version, detailed
//! logging and the 14-day log files, with the real pinned rclone and a
//! throwaway rclone file; nothing is asked of any cloud.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use arborclone_daemon::{Config, Daemon, PersonConfig, ProviderKind};
use serde_json::{json, Value};

struct Tmp(PathBuf);
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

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
    c.person_rclone_config = PersonConfig::None;
    c.rclone = Some(arborclone_rclone::locate::find_rclone().expect("rclone: run scripts/fetch-rclone"));
    c.rclone_args = Vec::new();
    c.provider = ProviderKind::Stub;
    c.sync_root_account = "test-unused".into();
    c.settings.only_remotes = Some(Vec::new());
    c.first_run = false;
    c
}

async fn call(d: &Arc<Daemon>, m: &str, p: Value) -> anyhow::Result<Value> {
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    d.dispatch(m, p, tx).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn rclone_version_detailed_logging_and_daily_log_files() {
    let base = arborclone_testdir::removed_at_the_end(
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("advanced-{}", std::process::id())),
    );
    let _ = std::fs::remove_dir_all(&base);
    let logs = base.join("state").join("logs");
    std::fs::create_dir_all(&logs).unwrap();
    let tmp = Tmp(base.clone());
    std::fs::write(base.join("rclone.conf"), "").unwrap();
    // Files from more than 14 days ago go at the start; others stay.
    let old = logs.join("rclone-2020-01-01.log");
    std::fs::write(&old, "old").unwrap();
    std::fs::write(logs.join("notes.txt"), "mine").unwrap();
    let d = Daemon::start(config(&base)).await.unwrap();
    assert!(!old.exists(), "removed at the start");
    assert!(logs.join("notes.txt").exists());

    let st = call(&d, "status", json!({})).await.unwrap();
    assert_eq!(st["rclone_version"], json!("1.76.0"), "{st}");

    let s = call(&d, "settings.get", json!({})).await.unwrap();
    assert_eq!(s["detailed_logging"], json!(false), "{s}");
    assert!(s["detailed_logging_until"].is_null(), "{s}");
    let s = call(&d, "settings.set", json!({"detailed_logging": true}))
        .await
        .unwrap();
    assert_eq!(s["detailed_logging"], json!(true), "{s}");
    let until = s["detailed_logging_until"].as_i64().expect("until");
    let left = until - arborclone_core::db::now_ms();
    assert!(left > 23 * 3_600_000 && left <= 24 * 3_600_000, "{left}");

    // rclone's lines are in today's file, DEBUG ones after the switch.
    let local = base.join("folder");
    std::fs::create_dir_all(&local).unwrap();
    d.engine
        .api
        .list(&local.display().to_string(), "", &Default::default())
        .await
        .unwrap();
    let today = logs.join(format!("rclone-{}.log", chrono::Local::now().format("%Y-%m-%d")));
    let t = std::time::Instant::now();
    let has_debug = || std::fs::read_to_string(&today).unwrap_or_default().contains("DEBUG");
    while !has_debug() && t.elapsed() < std::time::Duration::from_secs(10) {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert!(has_debug(), "{}", std::fs::read_to_string(&today).unwrap_or_default());
    assert!(!logs.join("rclone.log").exists(), "no single file any more");

    let s = call(&d, "settings.set", json!({"detailed_logging": false}))
        .await
        .unwrap();
    assert_eq!(s["detailed_logging"], json!(false), "{s}");
    d.shutdown();
    d.rclone.shutdown().await;
    drop(tmp);
}

/// Two of the app's settings changed at once (a list and a switch on the
/// Notifications page, 21 Dec) both stay: each change is merged into what
/// is stored without another change in between.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn app_settings_changed_at_once_all_stay() {
    let base = arborclone_testdir::removed_at_the_end(
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("ui-at-once-{}", std::process::id())),
    );
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let _tmp = Tmp(base.clone());
    std::fs::write(base.join("rclone.conf"), "").unwrap();
    let d = Daemon::start(config(&base)).await.unwrap();
    for round in 0..5 {
        let calls: Vec<_> = (0..16)
            .map(|i| {
                let d = d.clone();
                tokio::spawn(async move {
                    call(&d, "settings.set", json!({"ui": {format!("k{round}_{i}"): i}}))
                        .await
                        .unwrap()
                })
            })
            .collect();
        for c in calls {
            c.await.unwrap();
        }
        let ui = call(&d, "settings.get", json!({})).await.unwrap()["ui"].clone();
        for i in 0..16 {
            assert_eq!(ui[format!("k{round}_{i}")], json!(i), "round {round}: {ui}");
        }
    }
}

/// SERVICE-BATCH 3.2: the Trash empties itself only when asked: Never by
/// default, then 7, 30 or 90 days; nothing else is taken.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_trash_empties_itself_only_after_the_chosen_days() {
    let base = arborclone_testdir::removed_at_the_end(
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("auto-empty-{}", std::process::id())),
    );
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let _tmp = Tmp(base.clone());
    std::fs::write(base.join("rclone.conf"), "").unwrap();
    let d = Daemon::start(config(&base)).await.unwrap();
    let get = || async { call(&d, "settings.get", json!({})).await.unwrap()["trash_auto_empty_days"].clone() };
    assert_eq!(get().await, Value::Null, "Never by default");
    call(&d, "settings.set", json!({"trash_auto_empty_days": 30}))
        .await
        .unwrap();
    assert_eq!(get().await, json!(30));
    assert!(call(&d, "settings.set", json!({"trash_auto_empty_days": 1}))
        .await
        .is_err());
    assert_eq!(get().await, json!(30));
    call(&d, "settings.set", json!({"trash_auto_empty_days": null}))
        .await
        .unwrap();
    assert_eq!(get().await, Value::Null);
}

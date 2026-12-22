//! Dismissing "What needs attention" items (D-072), through the service's
//! own requests: one item, all of them; nothing on disk, in the cloud, in
//! Conflicts or in the Trash changes; a problem still going on keeps the
//! tray at "Attention needed" and comes back once at the next start; a new
//! conflict always shows. The stub provider and real rclone, in a temp
//! folder; the user's rclone config is never read.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use arborclone_core::RelPath;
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
    c.sync_root_account = "test-unused".into();
    // Nothing imported by itself: the test connects its two folders.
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
                .join(format!("dismiss-{}-{name}", std::process::id())),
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

async fn items(d: &Arc<Daemon>) -> Vec<Value> {
    call(d, "attention", json!({})).await.unwrap()["items"]
        .as_array()
        .cloned()
        .unwrap()
}

fn kinds(v: &[Value]) -> Vec<String> {
    let mut k: Vec<String> = v.iter().map(|i| i["kind"].as_str().unwrap().to_string()).collect();
    k.sort();
    k
}

async fn headline(d: &Arc<Daemon>) -> Value {
    call(d, "status", json!({})).await.unwrap()["state"].clone()
}

/// Every file and folder under `dir`, with its size.
fn snapshot(dir: &Path) -> Vec<(String, u64)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let m = e.metadata().unwrap();
            out.push((e.path().display().to_string(), if m.is_dir() { 0 } else { m.len() }));
            if m.is_dir() {
                stack.push(e.path());
            }
        }
    }
    out.sort();
    out
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn dismissed_items_stay_dismissed_change_nothing_and_ongoing_ones_come_back_once() {
    let tmp = Tmp::new("a");
    let cloud = tmp.0.join("cloud");
    std::fs::create_dir_all(&cloud).unwrap();
    std::fs::write(cloud.join("held.txt"), b"held").unwrap();
    std::fs::write(
        tmp.0.join("rclone.conf"),
        format!("[mine]\ntype = alias\nremote = {}\n", cloud.display()),
    )
    .unwrap();
    let d = started(&tmp.0).await;
    // Drive "one" holds a conflict: the file and its copy, in the cloud.
    std::fs::create_dir_all(cloud.join("one")).unwrap();
    std::fs::write(cloud.join("one").join("a.txt"), b"a").unwrap();
    std::fs::write(cloud.join("one").join("a (conflict).txt"), b"a, here").unwrap();
    std::fs::write(cloud.join("one").join("b.txt"), b"b").unwrap();
    std::fs::write(cloud.join("one").join("b (conflict).txt"), b"b, here").unwrap();
    std::fs::create_dir_all(cloud.join("two")).unwrap();
    std::fs::write(cloud.join("two").join("kept.txt"), b"kept").unwrap();
    let one = call(&d, "drive.connect", json!({"remote": "mine", "root_path": "one"}))
        .await
        .unwrap();
    let two = call(&d, "drive.connect", json!({"remote": "mine", "root_path": "two"}))
        .await
        .unwrap();
    let (one, two) = (one["id"].as_i64().unwrap(), two["id"].as_i64().unwrap());
    d.engine.poll_drive(one).await.unwrap();
    d.engine.poll_drive(two).await.unwrap();
    // Something still going on: drive "two"'s folder is gone from the cloud.
    std::fs::rename(cloud.join("two"), tmp.0.join("two, moved away")).unwrap();
    d.engine.poll_drive(two).await.unwrap();
    // Something that happened: a conflict.
    let first = d
        .engine
        .db
        .insert_conflict(
            one,
            &RelPath::new("a.txt").unwrap(),
            &RelPath::new("a (conflict).txt").unwrap(),
        )
        .unwrap();
    let all = items(&d).await;
    assert_eq!(kinds(&all), vec!["conflict", "drive"]);
    assert!(all.iter().all(|i| i["key"].is_string()), "each item has a key: {all:?}");
    assert_eq!(headline(&d).await, "Attention needed");
    let here = snapshot(&tmp.0.join("home"));
    let there = snapshot(&cloud);
    let trash = call(&d, "trash.list", json!({})).await.unwrap();

    // Dismiss one.
    let held = all.iter().find(|i| i["kind"] == "drive").unwrap()["key"].clone();
    call(&d, "attention.dismiss", json!({ "key": held })).await.unwrap();
    assert_eq!(kinds(&items(&d).await), vec!["conflict"]);
    // Dismiss all.
    let r = call(&d, "attention.dismiss_all", json!({})).await.unwrap();
    assert_eq!(r["dismissed"], 1, "{r}");
    assert!(items(&d).await.is_empty());
    let a = call(&d, "attention", json!({})).await.unwrap();
    assert_eq!(a["dismissed_still_going_on"], 1, "{a}");
    // The drive's missing folder is still going on: the tray says so.
    assert_eq!(headline(&d).await, "Attention needed");

    // Nothing changed anywhere.
    assert_eq!(snapshot(&tmp.0.join("home")), here);
    assert_eq!(snapshot(&cloud), there);
    assert_eq!(call(&d, "trash.list", json!({})).await.unwrap(), trash);
    assert_eq!(d.engine.open_conflicts().unwrap().len(), 1, "the conflict stays open");

    // A new conflict always shows.
    d.engine
        .db
        .insert_conflict(
            one,
            &RelPath::new("b.txt").unwrap(),
            &RelPath::new("b (conflict).txt").unwrap(),
        )
        .unwrap();
    assert_eq!(kinds(&items(&d).await), vec!["conflict"]);
    call(&d, "attention.dismiss_all", json!({})).await.unwrap();
    assert!(first > 0);

    // The next start: the ongoing one comes back once; the conflicts do not.
    stopped(d).await;
    let d = started(&tmp.0).await;
    assert_eq!(kinds(&items(&d).await), vec!["drive"], "remembered across a restart");
    assert_eq!(headline(&d).await, "Attention needed");
    call(&d, "attention.dismiss_all", json!({})).await.unwrap();
    assert!(items(&d).await.is_empty());
    stopped(d).await;
    let d = started(&tmp.0).await;
    assert!(
        items(&d).await.is_empty(),
        "came back once; dismissed again it stays dismissed"
    );
    assert_eq!(headline(&d).await, "Attention needed", "while it lasts");

    // It ends: the folder is back.
    std::fs::rename(tmp.0.join("two, moved away"), cloud.join("two")).unwrap();
    d.engine.poll_drive(two).await.unwrap();
    for c in d.engine.open_conflicts().unwrap() {
        d.engine.db.resolve_conflict(c.id).unwrap();
    }
    assert!(items(&d).await.is_empty());
    assert_eq!(headline(&d).await, "Up to date");
    d.shutdown();
}

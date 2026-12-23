//! The panel is answered at once while the look at the Arborclone folder
//! takes long (23 Dec, D-095): `status` opened the folder itself, twice for
//! each answer, and on a GitHub machine one such answer took 0.5 s. The
//! stub provider, all in a temp folder; the user's rclone file is never
//! read.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use arborclone_daemon::{Config, Daemon, PersonConfig, ProviderKind};
use serde_json::{json, Value};

/// The same limit as in `large_file_answers`.
const SLOWEST: Duration = Duration::from_millis(250);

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

async fn started(name: &str) -> (Arc<Daemon>, PathBuf) {
    let base = arborclone_testdir::removed_at_the_end(
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("slow-folder-{}-{name}", std::process::id())),
    );
    let _ = std::fs::remove_dir_all(&base);
    let cloud = base.join("cloud");
    std::fs::create_dir_all(&cloud).unwrap();
    std::fs::write(
        base.join("rclone.conf"),
        format!("[wrapped]\ntype = alias\nremote = {}\n", cloud.display()),
    )
    .unwrap();
    let d = Daemon::start(config(&base)).await.unwrap();
    call(&d, "drive.connect", json!({"remote": "wrapped", "root_path": ""}))
        .await
        .unwrap();
    (d, base)
}

/// Every look takes 1 s, and the panel asks for 5 s: long enough that the
/// remembered answer is made anew at least once.
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn the_panel_is_answered_while_the_folder_is_slow() {
    let (d, base) = started("panel").await;
    // On a worker, as the service answers.
    let me = d.clone();
    let (late, looks) = tokio::spawn(async move {
        let d = me;
        let stub = d.stub().unwrap().clone();
        stub.slow_disk(Duration::from_secs(1));
        let (t, mut late) = (Instant::now(), Vec::new());
        while t.elapsed() < Duration::from_secs(5) {
            for m in ["status", "drive.list", "attention"] {
                let one = Instant::now();
                let r = call(&d, m, json!({})).await.unwrap();
                if one.elapsed() >= SLOWEST {
                    late.push(format!("{m}: {:?}", one.elapsed()));
                }
                if m == "status" {
                    assert!(r["folder_missing"].is_null(), "slow is not missing: {r}");
                }
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        (late, stub.disk_is_quick_again())
    })
    .await
    .unwrap();
    assert!(late.is_empty(), "{late:?}");
    assert!(
        looks.iter().any(|s| s == "folder_there "),
        "the folder was looked at: {looks:?}"
    );
    d.release();
    drop(base);
}

/// "Try again" looks now and waits for it; the panel is answered meanwhile.
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn try_again_looks_now_and_holds_nobody_up() {
    let (d, base) = started("retry").await;
    let stub = d.stub().unwrap().clone();
    stub.slow_disk(Duration::from_secs(1));
    let me = d.clone();
    let retry = tokio::spawn(async move {
        let t = Instant::now();
        let r = call(&me, "folder.retry", json!({})).await.unwrap();
        (r, t.elapsed())
    });
    tokio::time::sleep(Duration::from_millis(200)).await;
    let me = d.clone();
    let slowest = tokio::spawn(async move {
        let mut slowest = Duration::ZERO;
        for _ in 0..5 {
            let t = Instant::now();
            call(&me, "status", json!({})).await.unwrap();
            slowest = slowest.max(t.elapsed());
        }
        slowest
    })
    .await
    .unwrap();
    let (r, took) = retry.await.unwrap();
    assert_eq!(r["found"], true, "{r}");
    assert!(took >= Duration::from_secs(1), "it did not look now: {took:?}");
    assert!(slowest < SLOWEST, "status waited {slowest:?}");
    // Gone, while what is shown still says it is there.
    stub.disk_is_quick_again();
    let (root, away) = (base.join("home").join("Arborclone"), base.join("away"));
    std::fs::rename(&root, &away).unwrap();
    let r = call(&d, "folder.retry", json!({})).await.unwrap();
    assert_eq!(r["found"], false, "it looked now: {r}");
    // And what it found is shown at once.
    assert!(!call(&d, "status", json!({})).await.unwrap()["folder_missing"].is_null());
    std::fs::rename(&away, &root).unwrap();
    let r = call(&d, "folder.retry", json!({})).await.unwrap();
    assert_eq!(r["found"], true, "{r}");
    d.release();
}

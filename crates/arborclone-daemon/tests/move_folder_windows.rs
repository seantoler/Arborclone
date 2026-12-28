//! Layer 3: the whole service moves its folder on real Windows folders
//! (D-101). A service process of its own on a registered folder, real
//! rclone and a temp "cloud"; this program is "another program" that reads
//! the files. It ends in the middle of the move, as in a crash, and is
//! started again. Everything is in Cargo's temp dir; each test registers
//! its folder under an account of its own.
#![cfg(windows)]

use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use arborclone_daemon::{chosen_location, location_file, rpc};
use serde_json::{json, Value};

const RECALL: u32 = 0x0040_0000;

/// Windows refuses two registrations at the same moment.
static ONE_AT_A_TIME: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

struct S {
    base: PathBuf,
    account: String,
    other: bool,
    child: std::process::Child,
}

impl Drop for S {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn start(base: &Path, account: &str, other: bool) -> std::process::Child {
    let mut c = std::process::Command::new(env!("CARGO_BIN_EXE_arborclone-daemon"));
    c.env_remove("ARBORCLONE_ROOT")
        .env("ARBORCLONE_STATE_DIR", base.join("state"))
        .env("ARBORCLONE_DEFAULT_ROOT", base.join("home/Arborclone"))
        .env("ARBORCLONE_SOCKET", socket(account))
        .env("ARBORCLONE_PROVIDER", "native")
        .env("ARBORCLONE_SYNC_ROOT_ACCOUNT", account)
        .env("ARBORCLONE_RCLONE_CONFIG", base.join("rclone.conf"))
        .env("RCLONE_CONFIG", base.join("no-person-config"))
        .env(
            "ARBORCLONE_RCLONE",
            arborclone_rclone::locate::find_rclone().expect("rclone: run scripts/fetch-rclone"),
        )
        .env("ARBORCLONE_HOT_POLL_SECS", "0")
        .env("ARBORCLONE_DEBOUNCE_MS", "200")
        .env("ARBORCLONE_MOVE_TEST_DIR", base.join("steps"))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    if other {
        c.env("ARBORCLONE_MOVE_OTHER_DISK", base.join("new place"));
    }
    c.spawn().unwrap()
}

fn socket(account: &str) -> String {
    format!(r"\\.\pipe\arborclone-{account}")
}

impl S {
    fn from(&self) -> PathBuf {
        self.base.join("old place").join("Arborclone")
    }
    fn to(&self) -> PathBuf {
        self.base.join("new place").join("Arborclone")
    }
    async fn call(&self, m: &str, p: Value) -> anyhow::Result<Value> {
        rpc::call(&socket(&self.account), m, p, &mut |_| {}).await
    }
    async fn status(&self) -> Option<Value> {
        self.call("status", json!({})).await.ok()
    }
    async fn until(&self, what: &str, f: impl Fn(&Value) -> bool) -> Value {
        let t = Instant::now();
        loop {
            if let Some(s) = self.status().await.filter(|s| f(s)) {
                return s;
            }
            assert!(
                t.elapsed() < Duration::from_secs(90),
                "timed out: {what}\n{}",
                self.log()
            );
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
    fn log(&self) -> String {
        std::fs::read_dir(self.base.join("state/logs"))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("daemon"))
            .map(|e| std::fs::read_to_string(e.path()).unwrap_or_default())
            .collect()
    }
    fn crash_at(&self, step: &str, on: bool) {
        let p = self.base.join("steps").join(format!("stop-{step}"));
        if on {
            std::fs::write(p, "").unwrap();
        } else {
            std::fs::remove_file(p).unwrap();
        }
    }
    fn ended(&mut self) {
        let t = Instant::now();
        while self.child.try_wait().unwrap().is_none() {
            assert!(t.elapsed() < Duration::from_secs(60), "it did not end\n{}", self.log());
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

fn wait(what: &str, f: impl Fn() -> bool) {
    let t = Instant::now();
    while !f() {
        assert!(t.elapsed() < Duration::from_secs(60), "timed out: {what}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn cloud_only(p: &Path) -> bool {
    std::fs::symlink_metadata(p).unwrap().file_attributes() & RECALL != 0
}

async fn moves(other: bool, crash: Option<&str>) {
    if !arborclone_provider_windows::cloud_files_supported() {
        return arborclone_testdir::skipped("the Cloud Files API is not available on this machine");
    }
    let _one = ONE_AT_A_TIME.lock().await;
    let tag = format!(
        "{}-{}{}",
        std::process::id(),
        if other { "o" } else { "s" },
        crash.unwrap_or("")
    );
    let account = format!("test-mv{tag}");
    let mut tmp = env!("CARGO_TARGET_TMPDIR").to_string();
    tmp[..1].make_ascii_uppercase();
    let base = arborclone_testdir::removed_at_the_end(PathBuf::from(tmp).join(format!("mvw{tag}")));
    let _ = std::fs::remove_dir_all(&base);
    for d in [
        "cloud/docs",
        "cloud/never opened",
        "state",
        "steps",
        "old place",
        "new place",
    ] {
        std::fs::create_dir_all(base.join(d)).unwrap();
    }
    for n in ["docs/kept.txt", "docs/cloud only.txt", "never opened/deep.txt"] {
        std::fs::write(base.join("cloud").join(n), format!("cloud {n}")).unwrap();
    }
    std::fs::write(
        base.join("rclone.conf"),
        format!("[cloud]\ntype = alias\nremote = {}\n", base.join("cloud").display()),
    )
    .unwrap();
    std::fs::write(
        location_file(&base.join("state")),
        base.join("old place/Arborclone")
            .display()
            .to_string()
            .replace('/', "\\"),
    )
    .unwrap();
    let _unregister = arborclone_provider_windows::testing::UnregisterOnDrop(account.clone());
    let child = start(&base, &account, other);
    let mut s = S {
        base,
        account,
        other,
        child,
    };
    s.until("the drive is there", |s| s["drives"] == 1 && s["pending"] == 0)
        .await;
    let old = s.from().join("cloud");
    wait("the files show", || old.join("docs").join("kept.txt").exists());
    // Opened by another program: this one.
    assert_eq!(
        std::fs::read(old.join("docs/kept.txt")).unwrap(),
        b"cloud docs/kept.txt"
    );
    wait("it is on this computer", || !cloud_only(&old.join("docs/kept.txt")));
    assert!(cloud_only(&old.join("docs/cloud only.txt")));
    s.until("the download is written down", |s| {
        s["pending"] == 0 && s["transfers"].as_array().is_some_and(|t| t.is_empty())
    })
    .await;
    s.call("pause_all", json!({})).await.unwrap();
    std::fs::write(old.join("docs/new here.txt"), "made here, not uploaded").unwrap();
    s.until("the new file waits", |s| s["pending"].as_i64() > Some(0)).await;
    if let Some(step) = crash {
        s.crash_at(step, true);
    }
    let m = s
        .call("location.move", json!({ "path": s.base.join("new place") }))
        .await
        .unwrap();
    assert_eq!((&m["ok"], &m["same_disk"]), (&json!(true), &json!(!s.other)), "{m}");
    if let Some(step) = crash {
        s.ended();
        s.crash_at(step, false);
        s.child = start(&s.base, &s.account, other);
    }
    // The result is kept before the move's record goes, so that a crash
    // between the two loses neither: for a moment there are both.
    let end = s
        .until("the move is over", |s| {
            !s["move_result"].is_null() && s["move"].is_null()
        })
        .await;
    let o = &end["move_result"];
    assert_eq!(o["ok"], true, "{o}\n{}", s.log());
    assert_eq!(o["left"], json!([]), "{o}");
    assert!(end["folder_missing"].is_null(), "{end}");
    let new = s.to().join("cloud");
    assert!(!s.from().exists(), "the old folder is gone\n{}", s.log());
    assert_eq!(chosen_location(&s.base.join("state")), Some(s.to()));
    assert!(!cloud_only(&new.join("docs/kept.txt")), "stays on this computer");
    assert_eq!(
        std::fs::read(new.join("docs/kept.txt")).unwrap(),
        b"cloud docs/kept.txt"
    );
    assert_eq!(
        std::fs::read(new.join("docs/new here.txt")).unwrap(),
        b"made here, not uploaded"
    );
    // Only in the cloud before, and still: listed, not downloaded.
    assert!(cloud_only(&new.join("docs/cloud only.txt")), "{}", s.log());
    assert!(
        cloud_only(&new.join("never opened/deep.txt")),
        "a folder never opened lists its files"
    );
    // And it opens from the new place.
    assert_eq!(
        std::fs::read(new.join("docs/cloud only.txt")).unwrap(),
        b"cloud docs/cloud only.txt"
    );
    // Syncing goes on, and only the new file is new in the cloud.
    s.call("resume_all", json!({})).await.unwrap();
    let cloud = s.base.join("cloud");
    wait("the new file is uploaded", || {
        std::fs::read(cloud.join("docs/new here.txt")).is_ok_and(|c| c == b"made here, not uploaded")
    });
    std::fs::write(cloud.join("docs/later.txt"), "later").unwrap();
    s.call("sync", json!({})).await.unwrap();
    wait("what is new in the cloud shows", || new.join("docs/later.txt").exists());
    for n in ["docs/kept.txt", "docs/cloud only.txt", "never opened/deep.txt"] {
        assert_eq!(
            std::fs::read(cloud.join(n)).unwrap(),
            format!("cloud {n}").as_bytes(),
            "{n}"
        );
    }
    let trash = s.call("trash.list", json!({})).await.unwrap();
    assert_eq!(trash, json!([]), "nothing was taken for deleted");
    s.call("shutdown", json!({})).await.unwrap();
    s.ended();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_the_same_disk() {
    moves(false, None).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_the_same_disk_cut_off_right_after_the_rename() {
    moves(false, Some("renamed")).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn to_another_disk() {
    moves(true, None).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn to_another_disk_cut_off_before_and_after_the_old_one_is_cleared() {
    moves(true, Some("started")).await;
    moves(true, Some("cleared")).await;
}

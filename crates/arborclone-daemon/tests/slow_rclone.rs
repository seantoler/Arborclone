//! What the panel, the tray and Settings ask every few seconds is answered
//! at once, however long rclone takes (22 Dec, D-095).
//!
//! Since 21 Dec `status` asked rclone each time which service is behind a
//! drive on an alias or another wrapper, and waited: over a second on
//! GitHub's Windows machines. Here the real rclone is stopped on purpose
//! (its process is suspended), so whatever waits for it waits for good.
//! The stub provider, all in a temp folder; the user's rclone file is never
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

/// rclone's process, suspended until dropped.
struct Stopped(u32);

#[cfg(windows)]
fn suspend(pid: u32, on: bool) {
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtSuspendProcess(h: *mut std::ffi::c_void) -> i32;
        fn NtResumeProcess(h: *mut std::ffi::c_void) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut std::ffi::c_void;
        fn CloseHandle(h: *mut std::ffi::c_void) -> i32;
    }
    const PROCESS_SUSPEND_RESUME: u32 = 0x0800;
    unsafe {
        let h = OpenProcess(PROCESS_SUSPEND_RESUME, 0, pid);
        assert!(!h.is_null(), "opening rclone's process");
        let r = if on { NtSuspendProcess(h) } else { NtResumeProcess(h) };
        CloseHandle(h);
        assert_eq!(r, 0, "suspending or resuming rclone");
    }
}

#[cfg(unix)]
fn suspend(pid: u32, on: bool) {
    let ok = std::process::Command::new("kill")
        .arg(if on { "-STOP" } else { "-CONT" })
        .arg(pid.to_string())
        .status()
        .unwrap()
        .success();
    assert!(ok, "suspending or resuming rclone");
}

impl Stopped {
    async fn rclone_of(d: &Arc<Daemon>) -> Self {
        let pid = d.rclone_pid().await.expect("rclone runs");
        suspend(pid, true);
        Stopped(pid)
    }
}
impl Drop for Stopped {
    fn drop(&mut self) {
        suspend(self.0, false);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_panel_is_answered_while_rclone_does_not_answer() {
    let base = arborclone_testdir::removed_at_the_end(
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("slow-rclone-{}", std::process::id())),
    );
    let _ = std::fs::remove_dir_all(&base);
    let cloud = base.join("cloud");
    std::fs::create_dir_all(&cloud).unwrap();
    std::fs::write(cloud.join("a.txt"), b"in the cloud").unwrap();
    std::fs::write(
        base.join("rclone.conf"),
        format!("[wrapped]\ntype = alias\nremote = {}\n", cloud.display()),
    )
    .unwrap();
    let d = Daemon::start(config(&base)).await.unwrap();
    let id = call(&d, "drive.connect", json!({"remote": "wrapped", "root_path": ""}))
        .await
        .unwrap()["id"]
        .clone();
    let list = call(&d, "drive.list", json!({})).await.unwrap();
    assert_eq!(list[0]["service"], "A folder on this computer", "{list}");

    call(&d, "ls", json!({"drive_id": id, "path": ""})).await.unwrap();

    let mut late = Vec::new();
    {
        let _stopped = Stopped::rclone_of(&d).await;
        // Everything `panel::gather`, the tray's own look and the Settings
        // page ask again every 1 to 5 seconds, and search as it is typed.
        for (m, p) in [
            ("status", json!({})),
            ("drive.list", json!({})),
            ("attention", json!({})),
            ("activity", json!({"limit": 200})),
            ("activity", json!({"per_drive": 10, "files_only": true, "limit": 1000})),
            ("trash.list", json!({})),
            ("settings.get", json!({})),
            ("transfers", json!({})),
            ("transfers.finished", json!({})),
            ("conflicts.list", json!({})),
            ("search", json!({"q": "a"})),
        ] {
            let t = Instant::now();
            // (Longer than the limit, to tell slow from never.)
            let r = tokio::time::timeout(Duration::from_secs(2), call(&d, m, p)).await;
            let took = t.elapsed();
            match r {
                Ok(r) => {
                    let v = r.unwrap();
                    if m == "drive.list" {
                        assert_eq!(v[0]["id"], id);
                        assert_eq!(v[0]["service"], "A folder on this computer", "the name is remembered");
                    }
                    if m == "search" {
                        assert_eq!(v[0]["service"], "A folder on this computer", "{v}");
                    }
                    if took >= SLOWEST {
                        late.push(format!("{m}: {took:?}"));
                    }
                }
                Err(_) => late.push(format!("{m}: no answer in 2 s")),
            }
        }
    }
    d.shutdown();
    assert!(late.is_empty(), "these waited for rclone: {late:?}");
}

/// A running service with one drive, and `n` files waiting in its Trash.
struct Emptying {
    d: Arc<Daemon>,
    cloud: PathBuf,
    base: PathBuf,
    ids: Vec<i64>,
}

impl Emptying {
    async fn with(name: &str, n: usize) -> Self {
        let base = arborclone_testdir::removed_at_the_end(
            PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("emptying-{name}-{}", std::process::id())),
        );
        let _ = std::fs::remove_dir_all(&base);
        let cloud = base.join("cloud");
        std::fs::create_dir_all(&cloud).unwrap();
        for i in 0..n {
            std::fs::write(cloud.join(format!("{i}.txt")), b"in the cloud").unwrap();
        }
        std::fs::write(
            base.join("rclone.conf"),
            format!("[wrapped]\ntype = alias\nremote = {}\n", cloud.display()),
        )
        .unwrap();
        let d = Daemon::start(config(&base)).await.unwrap();
        call(&d, "drive.connect", json!({"remote": "wrapped", "root_path": ""}))
            .await
            .unwrap();
        call(&d, "sync", json!({})).await.unwrap();
        let drive = d.engine.drives().unwrap().remove(0);
        for i in 0..n {
            std::fs::remove_file(d.folder(&drive).join(format!("{i}.txt.sclstub"))).unwrap();
        }
        d.engine.scan_drive(drive.id).unwrap();
        call(&d, "sync", json!({})).await.unwrap();
        let mut list = d.engine.trash_list().unwrap();
        list.sort_by_key(|t| t.path.to_string());
        let ids: Vec<i64> = list.iter().map(|t| t.id).collect();
        assert_eq!(ids.len(), n, "all of them wait in the Trash");
        // The service's own worker, from here on. It starts once rclone has
        // answered a few things: seen at work before rclone is stopped.
        tokio::spawn(d.clone().run());
        std::fs::write(d.folder(&drive).join("at work.txt"), b"x").unwrap();
        let t = Instant::now();
        while !cloud.join("at work.txt").exists() {
            assert!(t.elapsed() < Duration::from_secs(60), "the worker uploads a file");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        Emptying { d, cloud, base, ids }
    }

    /// The service's own worker is deleting these, and rclone does not get on.
    async fn worker_deletes(&self, ids: &[i64]) -> Stopped {
        let t = Instant::now();
        while !self.d.engine.db.ops(None).unwrap().is_empty() {
            assert!(t.elapsed() < Duration::from_secs(20), "the service comes to rest");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let stopped = Stopped::rclone_of(&self.d).await;
        self.d.engine.request_empty_trash_of(Some(ids)).unwrap();
        let t = Instant::now();
        loop {
            let on = self.d.engine.db.ops(Some("running")).unwrap();
            if on.iter().filter(|o| o.kind == "empty_trash").count() == ids.len() {
                return stopped;
            }
            assert!(t.elapsed() < Duration::from_secs(20), "the worker takes them");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    fn ask(&self, p: Value) -> tokio::task::JoinHandle<anyhow::Result<Value>> {
        let d = self.d.clone();
        tokio::spawn(async move { call(&d, "trash.empty", p).await })
    }

    async fn over(self) {
        self.d.shutdown();
        tokio::time::sleep(Duration::from_millis(500)).await;
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

/// The service's own worker already deletes a file when Empty Trash is
/// asked for (CI on macOS, 26 Dec; "0 deleted" on Google Drive in the round
/// of 25 Dec): the answer waits for that deletion, and counts it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn empty_trash_answers_after_a_deletion_the_worker_already_holds() {
    let t = Emptying::with("all", 2).await;
    let stopped = t.worker_deletes(&t.ids).await;
    let asked = t.ask(json!({"confirm": true}));
    tokio::time::sleep(Duration::from_secs(1)).await;
    let early = asked.is_finished();
    assert!(t.cloud.join("0.txt").exists(), "the deletion is still held");
    drop(stopped);
    let r = asked.await.unwrap().unwrap();
    let there = (0..2).filter(|i| t.cloud.join(format!("{i}.txt")).exists()).count();
    assert!(!early, "answered while the files were still in the cloud: {r}");
    assert_eq!(there, 0, "gone from the cloud when it answers: {r}");
    assert_eq!(r["deleted"], 2, "{r}");
    assert_eq!(r["left"]["count"], 0, "{r}");
    t.over().await;
}

/// The same for "Delete selected", and the one not selected stays.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn delete_selected_answers_after_a_deletion_the_worker_already_holds() {
    let t = Emptying::with("selected", 3).await;
    let stopped = t.worker_deletes(&t.ids[..2]).await;
    let asked = t.ask(json!({"confirm": true, "ids": t.ids[..2]}));
    tokio::time::sleep(Duration::from_secs(1)).await;
    let early = asked.is_finished();
    drop(stopped);
    let r = asked.await.unwrap().unwrap();
    let there: Vec<bool> = (0..3).map(|i| t.cloud.join(format!("{i}.txt")).exists()).collect();
    assert!(!early, "answered while the files were still in the cloud: {r}");
    assert_eq!(r["deleted"], 2, "{r}");
    assert_eq!(there, [false, false, true], "{r}");
    assert_eq!(r["left"]["count"], 1, "{r}");
    t.over().await;
}

/// A cloud that does not answer: the request does, after its time limit,
/// and says that the deletions go on. They do, and none is cut off.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn empty_trash_answers_after_its_time_limit_and_the_deletions_go_on() {
    let t = Emptying::with("limit", 2).await;
    // One in the worker's hands, the other started by the request.
    let stopped = t.worker_deletes(&t.ids[..1]).await;
    let began = Instant::now();
    let r = t.ask(json!({"confirm": true, "wait_secs": 2})).await.unwrap().unwrap();
    let took = began.elapsed();
    assert!(
        took >= Duration::from_secs(2) && took < Duration::from_secs(10),
        "{took:?}"
    );
    assert_eq!(r["still_working"], true, "{r}");
    assert_eq!(r["deleted"], 0, "{r}");
    assert!((0..2).all(|i| t.cloud.join(format!("{i}.txt")).exists()));
    drop(stopped);
    let began = Instant::now();
    while !(t.d.engine.trash_list().unwrap().is_empty() && t.d.engine.db.ops(None).unwrap().is_empty()) {
        assert!(
            began.elapsed() < Duration::from_secs(60),
            "both are finished: {:?}",
            t.d.engine.db.ops(None)
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!((0..2).all(|i| !t.cloud.join(format!("{i}.txt")).exists()));
    t.over().await;
}

/// A deletion the cloud refuses, and one on a paused drive, are not waited
/// for, and not counted.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_deletion_that_failed_or_is_paused_is_not_waited_for_or_counted() {
    let t = Emptying::with("fails", 1).await;
    let file = t.cloud.join("0.txt");
    #[cfg(windows)]
    let held = {
        use std::os::windows::fs::OpenOptionsExt;
        // Others may read it, not delete it.
        std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&file)
            .unwrap()
    };
    #[cfg(unix)]
    let rights = |mode| {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&t.cloud, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    #[cfg(unix)]
    rights(0o555);
    let began = Instant::now();
    let r = t.ask(json!({"confirm": true})).await.unwrap().unwrap();
    #[cfg(windows)]
    drop(held);
    #[cfg(unix)]
    rights(0o755);
    assert!(
        began.elapsed() < Duration::from_secs(60),
        "well before the time limit: {:?}",
        began.elapsed()
    );
    assert_eq!(r["deleted"], 0, "{r}");
    assert_eq!(r["still_working"], false, "{r}");
    assert_eq!(r["left"]["count"], 1, "{r}");

    call(&t.d, "pause_all", json!({})).await.unwrap();
    let began = Instant::now();
    let r = t.ask(json!({"confirm": true})).await.unwrap().unwrap();
    assert!(began.elapsed() < Duration::from_secs(10), "{:?}", began.elapsed());
    assert_eq!(r["deleted"], 0, "{r}");
    assert_eq!(r["left"]["count"], 1, "{r}");
    assert!(file.exists());
    t.over().await;
}

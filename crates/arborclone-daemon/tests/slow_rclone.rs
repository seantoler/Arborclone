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

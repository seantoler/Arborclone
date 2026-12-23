//! Keep this computer awake (SERVICE-BATCH 1.3), layer 3 on this PC: with
//! the switch on and an upload held running, Windows holds the service's
//! request to stay awake; after the upload, paused, and with the switch
//! off, it does not. Windows' record is read two ways, neither needing an
//! administrator: the service thread's own record (what
//! `SetThreadExecutionState` answers for it), and the system's state from
//! `CallNtPowerInformation`, which shows it unless another program on the
//! PC already holds the same request (21 Dec: this PC has one).
#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use arborclone_core::engine::progress::Direction;
use arborclone_core::RelPath;
use arborclone_daemon::{Config, Daemon, ProviderKind};
use serde_json::{json, Value};
use windows::Win32::System::Power::{
    CallNtPowerInformation, SystemExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
};

fn config(base: &Path) -> Config {
    let mut c = Config::from_env();
    c.state_dir = base.join("state");
    c.sync_root = base.join("home").join("Arborclone");
    let tag = base.file_name().unwrap().to_string_lossy();
    c.socket = format!(r"\\.\pipe\arborclone-{tag}");
    c.rclone_config = Some(base.join("rclone.conf"));
    c.rclone = Some(arborclone_rclone::locate::find_rclone().expect("rclone: run scripts/fetch-rclone"));
    c.rclone_args = Vec::new();
    c.provider = ProviderKind::Stub;
    c.sync_root_account = "test-unused".into();
    c.settings.only_remotes = None;
    c.first_run = false;
    c
}

async fn call(d: &Arc<Daemon>, m: &str, p: Value) -> anyhow::Result<Value> {
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    d.dispatch(m, p, tx).await
}

/// One test after the other: both read the whole computer's state, so each
/// would see the other's request (CI on 22 Dec: "system state after
/// quitting", with the service's own record right).
static ONE_AT_A_TIME: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn system_state() -> u32 {
    let mut v: u32 = 0;
    unsafe {
        CallNtPowerInformation(SystemExecutionState, None, 0, Some(&mut v as *mut u32 as *mut _), 4)
            .ok()
            .expect("CallNtPowerInformation");
    }
    v
}

async fn record_becomes(d: &Arc<Daemon>, want: u32, within: Duration, what: &str) {
    let t = Instant::now();
    loop {
        let (r, _) = d.keep_awake_record();
        if r == want {
            return;
        }
        assert!(
            t.elapsed() < within,
            "{what}: Windows' record is {r:#x}, wanted {want:#x}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

struct Tmp(PathBuf);
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn windows_holds_the_request_only_while_an_upload_runs_with_the_switch_on() {
    let _alone = ONE_AT_A_TIME.lock().await;
    let base = arborclone_testdir::removed_at_the_end(
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("awake-{}", std::process::id())),
    );
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(base.join("cloud")).unwrap();
    let _tmp = Tmp(base.clone());
    std::fs::write(
        base.join("rclone.conf"),
        format!("[drime]\ntype = alias\nremote = {}\n", base.join("cloud").display()),
    )
    .unwrap();
    let others = system_state() & ES_SYSTEM_REQUIRED.0 != 0;
    let d = Daemon::start(config(&base)).await.unwrap();
    let id = call(&d, "drive.connect", json!({"remote": "drime", "root_path": ""}))
        .await
        .unwrap()["id"]
        .as_i64()
        .unwrap();
    let run = d.clone();
    let serving = tokio::spawn(async move { run.run().await });
    let held = ES_CONTINUOUS.0 | ES_SYSTEM_REQUIRED.0;
    let quick = Duration::from_secs(5);

    // Off by default: an upload running asks nothing.
    assert_eq!(
        call(&d, "settings.get", json!({})).await.unwrap()["keep_awake"],
        json!(false)
    );
    let up = d.engine.transfers.start(
        id,
        "Drime",
        &RelPath::new("big.bin").unwrap(),
        Direction::Upload,
        1 << 30,
        None,
    );
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(d.keep_awake_record().0 & ES_SYSTEM_REQUIRED.0, 0, "the switch is off");

    // On: held, and never the screen.
    call(&d, "settings.set", json!({"keep_awake": true})).await.unwrap();
    record_becomes(&d, held, quick, "switch on, upload running").await;
    let sys = system_state();
    assert_ne!(
        sys & ES_SYSTEM_REQUIRED.0,
        0,
        "Windows' system state shows it: {sys:#x}"
    );
    assert_eq!(d.keep_awake_record().0 & ES_DISPLAY_REQUIRED.0, 0, "never the screen");
    assert_eq!(
        call(&d, "status", json!({})).await.unwrap()["keep_awake_held"],
        json!(true)
    );

    // Paused: let go at once.
    call(&d, "drive.pause", json!({"drive_id": id})).await.unwrap();
    record_becomes(&d, ES_CONTINUOUS.0, quick, "paused").await;
    if !others {
        assert_eq!(system_state() & ES_SYSTEM_REQUIRED.0, 0, "system state after the pause");
    }
    call(&d, "drive.resume", json!({"drive_id": id})).await.unwrap();
    record_becomes(&d, held, quick, "resumed").await;

    // The upload finishes: let go within a minute.
    up.finished();
    record_becomes(&d, ES_CONTINUOUS.0, Duration::from_secs(60), "after the upload").await;
    assert_eq!(
        call(&d, "status", json!({})).await.unwrap()["keep_awake_held"],
        json!(false)
    );
    if !others {
        assert_eq!(
            system_state() & ES_SYSTEM_REQUIRED.0,
            0,
            "system state after the upload"
        );
    }

    // Another upload with the switch turned off: let go at once.
    let up = d.engine.transfers.start(
        id,
        "Drime",
        &RelPath::new("b2.bin").unwrap(),
        Direction::Upload,
        1 << 30,
        None,
    );
    record_becomes(&d, held, quick, "second upload").await;
    call(&d, "settings.set", json!({"keep_awake": false})).await.unwrap();
    record_becomes(&d, ES_CONTINUOUS.0, quick, "switched off").await;
    drop(up);
    d.shutdown();
    serving.await.unwrap().unwrap();
    eprintln!("another program held the same request throughout: {others}");
}

/// Quitting with an upload still running lets go of the request (the
/// owner's review of 21 Dec): Windows' record for the service's thread
/// goes back to nothing asked as the service stops.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_request_is_let_go_when_the_service_stops_mid_upload() {
    let _alone = ONE_AT_A_TIME.lock().await;
    let base = arborclone_testdir::removed_at_the_end(
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("awake-quit-{}", std::process::id())),
    );
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(base.join("cloud")).unwrap();
    let _tmp = Tmp(base.clone());
    std::fs::write(
        base.join("rclone.conf"),
        format!("[drime]\ntype = alias\nremote = {}\n", base.join("cloud").display()),
    )
    .unwrap();
    let others = system_state() & ES_SYSTEM_REQUIRED.0 != 0;
    let d = Daemon::start(config(&base)).await.unwrap();
    let id = call(&d, "drive.connect", json!({"remote": "drime", "root_path": ""}))
        .await
        .unwrap()["id"]
        .as_i64()
        .unwrap();
    let run = d.clone();
    let serving = tokio::spawn(async move { run.run().await });
    call(&d, "settings.set", json!({"keep_awake": true})).await.unwrap();
    let up = d.engine.transfers.start(
        id,
        "Drime",
        &RelPath::new("big.bin").unwrap(),
        Direction::Upload,
        1 << 30,
        None,
    );
    record_becomes(
        &d,
        ES_CONTINUOUS.0 | ES_SYSTEM_REQUIRED.0,
        Duration::from_secs(5),
        "switch on, upload running",
    )
    .await;

    // Quit: the upload has not finished.
    d.shutdown();
    serving.await.unwrap().unwrap();
    assert_eq!(
        d.keep_awake_record().0,
        ES_CONTINUOUS.0,
        "Windows' record once the service has stopped"
    );
    if !others {
        assert_eq!(system_state() & ES_SYSTEM_REQUIRED.0, 0, "system state after quitting");
    }
    drop(up);
}

//! The real service behind a drive on a wrapping sign-in (SERVICE-BATCH.md
//! 2.5), with the real pinned rclone and a throwaway rclone file; nothing
//! is asked of any cloud.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use arborclone_core::db::Db;
use arborclone_core::types::{Drive, DriveState};
use arborclone_daemon::{Config, Daemon, PersonConfig, ProviderKind};
use serde_json::{json, Value};

struct Tmp(PathBuf);
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn drive(remote: &str, kind: &str, root: &str) -> Drive {
    Drive {
        id: 0,
        remote_name: remote.into(),
        display_name: format!("{remote} drive"),
        root_path: root.into(),
        provider_type: kind.into(),
        added_at: 0,
        paused: false,
        state: DriveState::Disconnected,
        imported: true,
        hash_type: None,
        time_tolerance_ns: 1_000_000_000,
        keeps_mod_times: true,
        poll_interval_secs: 300,
        attention: None,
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
async fn a_drive_on_a_wrapping_sign_in_names_the_service_underneath() {
    let base = arborclone_testdir::removed_at_the_end(
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("service-type-{}", std::process::id())),
    );
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(base.join("state")).unwrap();
    let tmp = Tmp(base.clone());
    let local = base.join("folder");
    std::fs::create_dir_all(&local).unwrap();
    std::fs::write(
        base.join("rclone.conf"),
        format!(
            "[g]\ntype = drive\nscope = drive\n\n[a]\ntype = alias\nremote = g:Work\n\n[b]\ntype = alias\nremote = a:Sub\n\n\
             [c]\ntype = alias\nremote = {}\n\n[x]\ntype = alias\nremote = y:\n\n[y]\ntype = alias\nremote = x:\n\n\
             [enc]\ntype = crypt\nremote = g:Secret\npassword = AAAA\n",
            local.display()
        ),
    )
    .unwrap();
    {
        let db = Db::open(&base.join("state").join("state.db")).unwrap();
        for (r, k) in [
            ("g", "drive"),
            ("a", "alias"),
            ("b", "alias"),
            ("c", "alias"),
            ("x", "alias"),
            ("enc", "crypt"),
        ] {
            db.insert_drive(&drive(r, k, "")).unwrap();
        }
    }
    let d = Daemon::start(config(&base)).await.unwrap();
    // Before rclone has said what is behind them (D-095): the drive's own
    // service, or "the cloud"; rclone's word for a wrapper is never shown.
    let early = call(&d, "drive.list", json!({})).await.unwrap();
    let shown: Vec<&str> = early
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["service"].as_str().unwrap())
        .collect();
    assert_eq!(
        shown,
        [
            "Google Drive",
            "the cloud",
            "the cloud",
            "the cloud",
            "the cloud",
            "the cloud"
        ]
    );
    // What the service does in the background once it runs.
    d.engine.look_behind_due().await;
    let list = call(&d, "drive.list", json!({})).await.unwrap();
    let got: Vec<(String, String, String)> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|v| {
            (
                v["remote"].as_str().unwrap().to_string(),
                v["service_type"].as_str().unwrap_or("?").to_string(),
                v["service"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    let want = |r: &str, t: &str, s: &str| (r.to_string(), t.to_string(), s.to_string());
    assert_eq!(
        got,
        vec![
            want("g", "drive", "Google Drive"),
            // An alias over Google Drive, and a chain of two.
            want("a", "drive", "Google Drive"),
            want("b", "drive", "Google Drive"),
            // An alias over a folder on this computer.
            want("c", "local", "A folder on this computer"),
            // Two sign-ins naming each other: the answer comes, and there
            // is no service to name.
            want("x", "alias", "the cloud"),
            // Encrypted, over Google Drive.
            want("enc", "drive", "Google Drive"),
        ],
        "{list}"
    );
    // The rclone type stays where it was.
    assert_eq!(list[1]["type"], "alias");
    d.shutdown();
    drop(tmp);
}

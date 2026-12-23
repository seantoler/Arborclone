//! Save a report for troubleshooting (SERVICE-BATCH.md 1.7), with the real
//! pinned rclone, a throwaway rclone file holding a made-up token, and log
//! lines with names and secrets planted in them. Nothing is asked of a cloud.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use arborclone_core::db::Db;
use arborclone_core::types::{Drive, DriveState, RelPath};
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

/// The zip's files, read with flate2 (as any unzip would).
fn read_zip(b: &[u8]) -> std::collections::HashMap<String, Vec<u8>> {
    use std::io::Read;
    let u16_at = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]) as usize;
    let u32_at = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as usize;
    let eocd = b.len() - 22;
    assert_eq!(u32_at(eocd), 0x0605_4b50, "end of the zip");
    let (n, mut at) = (u16_at(eocd + 10), u32_at(eocd + 16));
    let mut out = std::collections::HashMap::new();
    for _ in 0..n {
        let (csize, nlen, off) = (u32_at(at + 20), u16_at(at + 28), u32_at(at + 42));
        let name = String::from_utf8(b[at + 46..at + 46 + nlen].to_vec()).unwrap();
        let data_at = off + 30 + u16_at(off + 26) + u16_at(off + 28);
        let mut data = Vec::new();
        flate2::read::DeflateDecoder::new(&b[data_at..data_at + csize])
            .read_to_end(&mut data)
            .unwrap();
        out.insert(name, data);
        at += 46 + nlen;
    }
    out
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_report_holds_logs_and_a_summary_and_nothing_private() {
    let base = arborclone_testdir::removed_at_the_end(
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("report-{}", std::process::id())),
    );
    let _ = std::fs::remove_dir_all(&base);
    let logs = base.join("state").join("logs");
    std::fs::create_dir_all(&logs).unwrap();
    let tmp = Tmp(base.clone());
    let local = base.join("Lisbon trip folder");
    std::fs::create_dir_all(&local).unwrap();
    let conf = format!(
        "[gd]\ntype = drive\ntoken = {{\"access_token\":\"ya29.REPORTPLANTED\",\"refresh_token\":\"1//0gREPORTREFRESH\"}}\n\n\
         [photos]\ntype = alias\nremote = {}\n",
        local.display()
    );
    std::fs::write(base.join("rclone.conf"), &conf).unwrap();
    {
        let db = Db::open(&base.join("state").join("state.db")).unwrap();
        let mut d = drive("photos", "alias", "");
        d.display_name = "Holiday Photos".into();
        let id = db.insert_drive(&d).unwrap();
        db.enqueue_op(
            "upload",
            id,
            &RelPath::new("Trip to Lisbon/beach day.jpg").unwrap(),
            &json!({}),
            0,
        )
        .unwrap();
        db.log_activity(
            Some(id),
            RelPath::new("Trip to Lisbon/passport scan.pdf").as_ref(),
            "upload",
            "Uploaded passport scan.pdf",
            false,
        );
    }
    let cfg = config(&base);
    let root = cfg.sync_root.display().to_string();
    let d = Daemon::start(cfg).await.unwrap();
    let today = chrono::Local::now().date_naive();
    let day = |n: i64| (today - chrono::Duration::days(n)).format("%Y-%m-%d").to_string();
    std::fs::write(
        logs.join(format!("daemon-{}.log", day(0))),
        format!(
            "2026-12-21T10:00:00Z  INFO arborclone_core::engine::ops: uploaded {root}\\Holiday Photos\\Trip to Lisbon\\beach day.jpg (12 bytes)\n\
             2026-12-21T10:00:01Z  INFO arborclone_core::engine::account: Holiday Photos is signed in to traveller.person@example.org\n\
             2026-12-21T10:00:02Z DEBUG arborclone_rclone::client: Authorization: Bearer ya29.REPORTPLANTED\n"
        ),
    )
    .unwrap();
    std::fs::write(
        logs.join(format!("rclone-{}.log", day(2))),
        "2026/12/19 10:00:00 INFO  : Trip to Lisbon/passport scan.pdf: Copied (new)\n",
    )
    .unwrap();
    // Older than 3 days: left out.
    std::fs::write(logs.join(format!("daemon-{}.log", day(3))), "four days ago\n").unwrap();

    // Files copied, renamed and deleted by the real rclone with detailed
    // logging on: none is in the database, all are in its log.
    call(&d, "settings.set", json!({"detailed_logging": true}))
        .await
        .unwrap();
    std::fs::create_dir_all(local.join("Porto (old), mum's")).unwrap();
    std::fs::write(local.join("Porto (old), mum's").join("tax return.pdf"), "x").unwrap();
    let c = d.rclone.client();
    for (m, p) in [
        (
            "operations/copyfile",
            json!({"srcFs": local, "srcRemote": "Porto (old), mum's/tax return.pdf",
                   "dstFs": "photos:", "dstRemote": "Porto (old), mum's/tax copy.pdf"}),
        ),
        (
            "operations/movefile",
            json!({"srcFs": "photos:", "srcRemote": "Porto (old), mum's/tax copy.pdf",
                   "dstFs": "photos:", "dstRemote": "tax moved.pdf"}),
        ),
        (
            "operations/list",
            json!({"fs": "photos:", "remote": "Porto (old), mum's"}),
        ),
        (
            "operations/deletefile",
            json!({"fs": "photos:", "remote": "tax moved.pdf"}),
        ),
    ] {
        c.call(m, p).await.unwrap();
    }
    let _ = c
        .call(
            "operations/list",
            json!({"fs": "photos:", "remote": "never there at all"}),
        )
        .await;
    let written = std::fs::read_to_string(logs.join(format!("rclone-{}.log", day(0)))).unwrap();
    for w in [
        "with parameters",
        "tax return.pdf",
        "tax moved.pdf",
        "never there at all",
    ] {
        assert!(written.contains(w), "{w} is not in rclone's own log:\n{written}");
    }

    let out = base.join("out").join("report.zip");
    std::fs::create_dir_all(out.parent().unwrap()).unwrap();
    let r = call(&d, "report.save", json!({"path": out})).await.unwrap();
    assert_eq!(r["path"], json!(out.display().to_string()), "{r}");
    let bytes = std::fs::read(&out).unwrap();
    let files = read_zip(&bytes);
    let mut names: Vec<String> = files.keys().cloned().collect();
    names.sort();
    // Today's rclone file is the one the real rclone of this test writes.
    let mut want = vec![
        "README.txt".to_string(),
        "summary.json".to_string(),
        format!("logs/daemon-{}.log", day(0)),
        format!("logs/rclone-{}.log", day(2)),
        format!("logs/rclone-{}.log", day(0)),
    ];
    want.sort();
    assert_eq!(names, want, "the last 3 days of logs, never the rclone file");
    let all: String = files
        .values()
        .map(|v| String::from_utf8_lossy(v).into_owned())
        .collect();
    for planted in [
        "ya29",
        "REPORTPLANTED",
        "REPORTREFRESH",
        "Trip to Lisbon",
        "Trip",
        "Lisbon",
        "beach day",
        "beach",
        "passport",
        "Holiday",
        "Photos",
        "passport scan",
        "Holiday Photos",
        "Lisbon trip folder",
        "traveller.person",
        "example.org",
        "[gd]",
        "type = drive",
    ] {
        assert!(!all.contains(planted), "{planted} is in the report:\n{all}");
    }
    // The whole report, in capitals or not: the names rclone wrote, whoever
    // is signed in here, and this computer.
    let low = all.to_lowercase();
    for private in ["porto", "mum's", "tax", "return.pdf", "never there"] {
        assert!(!low.contains(private), "{private} is in the report:\n{all}");
    }
    let words: Vec<&str> = low.split(|c: char| !c.is_alphanumeric() && c != '-').collect();
    let user = dirs::home_dir().and_then(|h| Some(h.file_name()?.to_string_lossy().to_lowercase()));
    let computer = arborclone_core::conflict::device_name().to_lowercase();
    for private in user.into_iter().chain([computer]) {
        assert!(!words.contains(&private.as_str()), "{private} is in the report:\n{all}");
    }
    let summary: Value = serde_json::from_slice(&files["summary.json"]).unwrap();
    assert_eq!(summary["rclone"], json!("1.76.0"), "{summary}");
    assert!(summary["windows"].as_str().is_some_and(|w| !w.is_empty()), "{summary}");
    assert_eq!(summary["arborclone"], json!(arborclone_core::VERSION), "{summary}");
    let drives = summary["drives"].as_array().unwrap();
    assert_eq!(drives.len(), 1, "{summary}");
    assert_eq!(drives[0]["service"], json!("A folder on this computer"), "{summary}");
    assert_eq!(drives[0]["mode"], json!("whole"), "{summary}");
    assert_eq!(drives[0]["steps_waiting"], json!(1), "{summary}");
    let steps = summary["steps"].as_array().unwrap();
    assert_eq!(steps.len(), 1, "{summary}");
    assert!(steps[0]["path"].as_str().unwrap().starts_with("f-"), "{summary}");
    assert!(summary["settings"].is_object(), "{summary}");
    // The same name has the same code in the summary and in the logs.
    let code = steps[0]["path"].as_str().unwrap().rsplit('/').next().unwrap();
    assert!(code.ends_with(".jpg"), "{code}");
    assert!(all.matches(code).count() >= 2, "{code} in the logs too:\n{all}");
    // Nothing is left beside it.
    let left: Vec<_> = std::fs::read_dir(out.parent().unwrap())
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert_eq!(left.len(), 1, "{left:?}");
    d.shutdown();
    d.rclone.shutdown().await;
    drop(tmp);
}

//! The service's view of transfers (D-062): `transfers`, and `status`'s
//! line for the tray. Stub provider, real rclone, temp folder only.

use std::path::Path;
use std::sync::Arc;

use arborclone_core::engine::progress::Direction;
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
    c.settings.only_remotes = None;
    c.first_run = false;
    c
}

async fn call(d: &Arc<Daemon>, m: &str, p: Value) -> anyhow::Result<Value> {
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    d.dispatch(m, p, tx).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn status_has_the_trays_line_while_a_file_moves() {
    let base = arborclone_testdir::removed_at_the_end(
        std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("progress-{}", std::process::id())),
    );
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    // One drive set up: with none, the headline is "Not set up yet" (D-070).
    let cloud = base.join("cloud");
    std::fs::create_dir_all(&cloud).unwrap();
    std::fs::write(
        base.join("rclone.conf"),
        format!("[drime]\ntype = alias\nremote = {}\n", cloud.display()),
    )
    .unwrap();
    let d = Daemon::start(config(&base)).await.unwrap();
    let created = call(&d, "drive.connect", json!({"remote": "drime", "root_path": ""}))
        .await
        .unwrap();
    let id = created["id"].as_i64().unwrap();
    d.engine.poll_drive(id).await.unwrap();
    let s = call(&d, "status", json!({})).await.unwrap();
    assert_eq!(s["transfer_line"], Value::Null);
    assert_eq!(call(&d, "transfers", json!({})).await.unwrap(), json!([]));

    let t = d.engine.transfers.start(
        id,
        "Drime",
        &RelPath::new("Books/Audiobook.m4b").unwrap(),
        Direction::Upload,
        4_187_593_113,
        None,
    );
    let s = call(&d, "status", json!({})).await.unwrap();
    assert_eq!(s["state"], "Syncing", "a file moving is work going on");
    assert_eq!(s["transfer_line"], "Uploading 1 file \u{b7} Audiobook.m4b 0% of 3.9 GB");
    let list = call(&d, "transfers", json!({})).await.unwrap();
    assert_eq!(list[0]["name"], "Audiobook.m4b");
    assert_eq!(list[0]["direction"], "upload");
    assert_eq!(list[0]["state"], "running");
    drop(t);
    let s = call(&d, "status", json!({})).await.unwrap();
    assert_eq!(s["transfer_line"], Value::Null, "cleared when it fails or is cancelled");
    assert_ne!(s["state"], "Syncing");
    let _ = std::fs::remove_dir_all(&base);
}

/// SERVICE-BATCH 1.2: what finished since the app last asked, each once,
/// even when it came and went between two looks.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn finished_transfers_are_given_once_after_the_number_asked() {
    let base = arborclone_testdir::removed_at_the_end(
        std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("finished-{}", std::process::id())),
    );
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let cloud = base.join("cloud");
    std::fs::create_dir_all(&cloud).unwrap();
    std::fs::write(
        base.join("rclone.conf"),
        format!("[drime]\ntype = alias\nremote = {}\n", cloud.display()),
    )
    .unwrap();
    let d = Daemon::start(config(&base)).await.unwrap();
    let created = call(&d, "drive.connect", json!({"remote": "drime", "root_path": ""}))
        .await
        .unwrap();
    let id = created["id"].as_i64().unwrap();
    // The app starting: nothing to tell, and the number to ask after.
    let first = call(&d, "transfers.finished", json!({})).await.unwrap();
    assert_eq!(first["items"], json!([]));
    let after = first["last"].as_u64().unwrap();
    let path = RelPath::new("Books/Audiobook.m4b").unwrap();
    d.engine
        .transfers
        .start(id, "Drime", &path, Direction::Download, 2_000_000_000, None)
        .finished();
    let got = call(&d, "transfers.finished", json!({"after": after})).await.unwrap();
    let items = got["items"].as_array().unwrap();
    assert_eq!(items.len(), 1, "{got}");
    assert_eq!(items[0]["name"], "Audiobook.m4b");
    assert_eq!(items[0]["drive"], "Drime");
    assert_eq!(items[0]["direction"], "download");
    assert_eq!(items[0]["size"], 2_000_000_000u64);
    assert_eq!(items[0]["ok"], true);
    let again = call(&d, "transfers.finished", json!({"after": got["last"]}))
        .await
        .unwrap();
    assert_eq!(again["items"], json!([]), "once");
    let _ = std::fs::remove_dir_all(&base);
}

/// SERVICE-BATCH 2.4: All activity through the service, filtered by
/// drive and kind, with sizes.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn activity_is_filtered_by_the_service_with_sizes() {
    let base = arborclone_testdir::removed_at_the_end(
        std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("activity-{}", std::process::id())),
    );
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(base.join("cloud")).unwrap();
    std::fs::write(
        base.join("rclone.conf"),
        format!("[drime]\ntype = alias\nremote = {}\n", base.join("cloud").display()),
    )
    .unwrap();
    let d = Daemon::start(config(&base)).await.unwrap();
    let id = call(&d, "drive.connect", json!({"remote": "drime", "root_path": ""}))
        .await
        .unwrap()["id"]
        .as_i64()
        .unwrap();
    d.engine.db.log_activity(Some(id), None, "upload", "Uploaded a", false);
    d.engine.db.log_activity(Some(id), None, "trash", "Moved b", false);
    d.engine
        .db
        .log_activity(Some(id + 1), None, "upload", "Uploaded c", false);
    let rows = call(&d, "activity", json!({"drive_id": id, "kinds": ["upload"]}))
        .await
        .unwrap();
    let rows = rows.as_array().unwrap();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["message"], "Uploaded a");
    assert!(
        rows[0].get("size").is_some() && rows[0]["is_dir"] == json!(false),
        "{}",
        rows[0]
    );
    let latest = call(&d, "activity", json!({"per_drive": 1})).await.unwrap();
    assert_eq!(latest.as_array().unwrap().len(), 2, "one for each drive: {latest}");
    let _ = std::fs::remove_dir_all(&base);
}

/// SERVICE-BATCH 3.1: `search` answers from the index with where each
/// item is; `search.place` puts one on this computer for Show in folder.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn search_answers_from_the_index_and_places_a_result() {
    let base = arborclone_testdir::removed_at_the_end(
        std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("search-{}", std::process::id())),
    );
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(base.join("cloud/Students/Winter recital")).unwrap();
    std::fs::write(base.join("cloud/Students/Winter recital/order.docx"), b"order").unwrap();
    std::fs::write(base.join("cloud/Recital budget.xlsx"), b"sums!").unwrap();
    std::fs::write(
        base.join("rclone.conf"),
        format!("[drime]\ntype = alias\nremote = {}\n", base.join("cloud").display()),
    )
    .unwrap();
    let d = Daemon::start(config(&base)).await.unwrap();
    let id = call(&d, "drive.connect", json!({"remote": "drime", "root_path": ""}))
        .await
        .unwrap()["id"]
        .as_i64()
        .unwrap();
    d.engine.poll_drive(id).await.unwrap();
    let r = call(&d, "search", json!({"q": "recital"})).await.unwrap();
    let hits = r.as_array().unwrap();
    assert_eq!(hits.len(), 2, "{r}");
    assert_eq!(hits[0]["path"], "Recital budget.xlsx");
    assert_eq!(hits[0]["name"], "Recital budget.xlsx");
    assert_eq!(hits[0]["drive_id"], id);
    assert_eq!(hits[0]["drive"], "drime");
    // The drive's service as drive.list names it, for the result's line.
    let listed = call(&d, "drive.list", json!({})).await.unwrap();
    assert_eq!(hits[0]["service"], listed[0]["service"]);
    assert_eq!(hits[0]["size"], 5);
    assert_eq!(hits[0]["on_computer"], false);
    assert_eq!(hits[0]["problem"], false);
    assert_eq!(hits[1]["path"], "Students/Winter recital");
    assert_eq!(hits[1]["is_dir"], true);
    assert!(
        call(&d, "search", json!({"q": "recital", "limit": 1}))
            .await
            .unwrap()
            .as_array()
            .unwrap()
            .len()
            == 1
    );
    assert!(
        call(&d, "search", json!({})).await.is_err(),
        "what to look for is asked"
    );

    let placed = call(
        &d,
        "search.place",
        json!({"drive_id": id, "path": "Students/Winter recital/order.docx"}),
    )
    .await
    .unwrap();
    let p = std::path::PathBuf::from(placed["local_path"].as_str().unwrap());
    assert_eq!(
        p,
        d.engine.provider.content_path(
            &d.engine.drive(id).unwrap(),
            &RelPath::new("Students/Winter recital/order.docx").unwrap()
        )
    );
    assert!(
        call(&d, "search.place", json!({"drive_id": id, "path": "not/there.txt"}))
            .await
            .is_err()
    );
    let _ = std::fs::remove_dir_all(&base);
}

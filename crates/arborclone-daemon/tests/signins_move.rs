//! The sign-ins move with the whole service and the real pinned rclone
//! (D-090). "The person's own rclone file" here is always a throwaway file
//! this test writes in its own temp folder; the real one is never read.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use arborclone_core::db::Db;
use arborclone_core::rclone_file::RcloneFile;
use arborclone_core::types::{Drive, DriveState};
use arborclone_daemon::{Config, Daemon, PersonConfig, ProviderKind};
use serde_json::{json, Value};

struct Tmp(PathBuf);
impl Tmp {
    fn new(name: &str) -> Self {
        let p = arborclone_testdir::removed_at_the_end(
            PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("signins-{}-{name}", std::process::id())),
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

fn config(base: &Path, person: &Path) -> Config {
    let mut c = Config::from_env();
    c.state_dir = base.join("state");
    c.sync_root = base.join("home").join("Arborclone");
    c.socket = if cfg!(windows) {
        let tag = base.file_name().unwrap().to_string_lossy();
        format!(r"\\.\pipe\arborclone-{tag}")
    } else {
        base.join("d.sock").display().to_string()
    };
    // Arborclone's own file: the default place, in the state folder.
    c.rclone_config = None;
    c.person_rclone_config = PersonConfig::Path(person.to_path_buf());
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

async fn started(base: &Path, person: &Path) -> Arc<Daemon> {
    let d = Daemon::start(config(base, person)).await.unwrap();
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

fn drive(remote: &str, kind: &str, imported: bool) -> Drive {
    Drive {
        id: 0,
        remote_name: remote.into(),
        display_name: format!("{remote} drive"),
        root_path: String::new(),
        provider_type: kind.into(),
        added_at: 0,
        paused: false,
        state: DriveState::Connected,
        imported,
        hash_type: None,
        time_tolerance_ns: 1_000_000_000,
        keeps_mod_times: true,
        poll_interval_secs: 300,
        attention: None,
    }
}

/// A connected drive from before the upgrade: its record, and its folder in
/// the Arborclone folder. Without the folder it is a missing one, which
/// Arborclone waits for (D-092).
fn drive_before(db: &Db, base: &Path, d: &Drive) {
    db.insert_drive(d).unwrap();
    std::fs::create_dir_all(base.join("home").join("Arborclone").join(&d.display_name)).unwrap();
}

/// Every file in a folder with its size and time.
fn listing(dir: &Path) -> Vec<(String, u64, SystemTime)> {
    let mut v: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| {
            let e = e.unwrap();
            let m = e.metadata().unwrap();
            (
                e.file_name().to_string_lossy().into_owned(),
                m.len(),
                m.modified().unwrap(),
            )
        })
        .collect();
    v.sort();
    v
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_persons_rclone_file_is_never_written_after_the_move() {
    let tmp = Tmp::new("never");
    let base = tmp.0.clone();
    let cloud = |n: &str| {
        let p = base.join("clouds").join(n);
        std::fs::create_dir_all(&p).unwrap();
        p
    };
    let (made, theirs, wrapbase) = (cloud("made"), cloud("theirs"), cloud("wrapbase"));
    std::fs::create_dir_all(wrapbase.join("sub")).unwrap();
    std::fs::write(made.join("a.txt"), b"made").unwrap();
    std::fs::write(wrapbase.join("sub").join("b.txt"), b"wrapped").unwrap();
    let person_dir = base.join("person-rclone");
    std::fs::create_dir_all(&person_dir).unwrap();
    let person = person_dir.join("rclone.conf");
    let original = format!(
        "# my own rclone setup\n\n[made]\ntype = alias\nremote = {}\n\n[theirs]\ntype = alias\nremote = {}\n\n\
         [theirbox]\ntype = box\ntoken = {{\"access_token\":\"x\",\"refresh_token\":\"y\",\"expiry\":\"2026-01-01T00:00:00Z\"}}\n\n\
         [otherbox]\ntype = box\ntoken = {{\"access_token\":\"o\"}}\n\n\
         [base]\ntype = alias\nremote = {}\n\n[wrap]\ntype = alias\nremote = base:sub\n",
        made.display(),
        theirs.display(),
        wrapbase.display()
    );
    std::fs::write(&person, &original).unwrap();
    // Arborclone as an earlier version left it: a drive on a sign-in it
    // made, and a drive on the person's own Box sign-in.
    std::fs::create_dir_all(base.join("state")).unwrap();
    {
        let db = Db::open(&base.join("state").join("state.db")).unwrap();
        drive_before(&db, &base, &drive("made", "alias", false));
        drive_before(&db, &base, &drive("theirbox", "box", true));
        db.set_setting("created_remotes", r#"["made"]"#).unwrap();
    }

    // The upgrade's first start: the move.
    let d = started(&base, &person).await;
    let ours = base.join("state").join("rclone.conf");
    assert_eq!(
        d.rclone.config_file(),
        Some(ours.as_path()),
        "rclone runs on Arborclone's own file"
    );
    let after_move = std::fs::read_to_string(&person).unwrap();
    let want = RcloneFile::parse(original.as_bytes())
        .unwrap()
        .without(&["made".into()])
        .render();
    assert_eq!(after_move, want, "only the sign-in Arborclone made is taken out");
    let backups: Vec<_> = listing(&person_dir)
        .into_iter()
        .filter(|(n, ..)| n.contains("arborclone-backup"))
        .collect();
    assert_eq!(backups.len(), 1);
    assert_eq!(
        std::fs::read_to_string(person_dir.join(&backups[0].0)).unwrap(),
        original
    );
    // From here on, nothing in the person's rclone folder may change.
    let frozen = listing(&person_dir);
    let frozen_bytes = std::fs::read(&person).unwrap();

    // The drive on the sign-in Arborclone made works from its own file.
    let list = call(&d, "drive.list", json!({})).await.unwrap();
    let made_id = list
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["remote"] == "made" || x["name"] == "made drive")
        .map(|x| x["id"].as_i64().unwrap())
        .expect("the made drive");
    d.engine.poll_drive(made_id).await.unwrap();
    // The person's Box sign-in was not copied: its drive asks for a sign-in.
    let items = call(&d, "attention", json!({})).await.unwrap()["items"]
        .as_array()
        .cloned()
        .unwrap();
    let sign_in: Vec<_> = items.iter().filter(|i| i["kind"] == "sign_in").collect();
    assert_eq!(sign_in.len(), 1, "{items:?}");
    let text = sign_in[0]["text"].as_str().unwrap();
    assert!(
        text.contains("one program at a time") && text.contains("Sign in to Box again"),
        "{text}"
    );

    // Settings > Advanced: what the person's own file offers.
    let c = call(&d, "drive.bring_in_candidates", json!({})).await.unwrap();
    let names: Vec<(&str, bool)> = c["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| (i["name"].as_str().unwrap(), i["one_copy"].as_bool().unwrap()))
        .collect();
    assert_eq!(
        names,
        [("theirs", false), ("otherbox", true), ("base", false), ("wrap", false)],
        "{c}"
    );
    // What each is, in plain words: no rclone type name.
    let said: Vec<&str> = c["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["service"].as_str().unwrap())
        .collect();
    assert_eq!(
        said,
        [
            "A folder on this computer",
            "Box",
            "A folder on this computer",
            "\u{201c}sub\u{201d} in \u{201c}base\u{201d}"
        ],
        "{c}"
    );
    // A wrapped sign-in comes with what it wraps; a Box one never.
    let r = call(&d, "drive.bring_in", json!({"names": ["wrap", "otherbox"]}))
        .await
        .unwrap();
    assert!(r[0]["drive"]["id"].is_i64(), "{r}");
    assert!(r[1]["error"].as_str().unwrap().contains("one program at a time"), "{r}");
    let ours_now = RcloneFile::parse(&std::fs::read(&ours).unwrap()).unwrap();
    assert!(ours_now.section("wrap").is_some() && ours_now.section("base").is_some());
    assert!(ours_now.section("otherbox").is_none() && ours_now.section("theirbox").is_none());
    let src = RcloneFile::parse(original.as_bytes()).unwrap();
    assert_eq!(ours_now.pairs("wrap"), src.pairs("wrap"));
    assert_eq!(ours_now.pairs("base"), src.pairs("base"));
    let wrap_id = r[0]["drive"]["id"].as_i64().unwrap();
    d.engine.poll_drive(wrap_id).await.unwrap();
    // One folder instead of the whole cloud (what the retest kit does with
    // an installed copy): bring it in, disconnect the whole-cloud drive
    // without signing out, connect the folder. The sign-in stays ours.
    std::fs::create_dir_all(theirs.join("inner")).unwrap();
    let r = call(&d, "drive.bring_in", json!({"names": ["theirs"]})).await.unwrap();
    let whole = r[0]["drive"]["id"].as_i64().unwrap();
    call(&d, "drive.remove", json!({"drive_id": whole, "forget": true}))
        .await
        .unwrap();
    let inner = call(&d, "drive.connect", json!({"remote": "theirs:inner", "name": "Inner"}))
        .await
        .unwrap();
    let ours_now = RcloneFile::parse(&std::fs::read(&ours).unwrap()).unwrap();
    assert_eq!(ours_now.pairs("theirs"), src.pairs("theirs"));
    // Out of the way of the "extra" sign-in below, on the same folder.
    call(&d, "drive.remove", json!({"drive_id": inner["id"], "forget": true}))
        .await
        .unwrap();

    // Sign-ins made, changed and deleted in Arborclone: its own file only.
    d.engine
        .api
        .config_create(
            "extra",
            "alias",
            serde_json::from_value(json!({"remote": theirs.display().to_string()})).unwrap(),
            &arborclone_rclone::ConfigOpts {
                non_interactive: true,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    call(&d, "drive.connect", json!({"remote": "extra:", "name": "Extra"}))
        .await
        .unwrap();
    call(
        &d,
        "drive.remove_for_good",
        json!({"drive_id": made_id, "keep_unsynced": true}),
    )
    .await
    .unwrap();
    assert_eq!(
        listing(&person_dir),
        frozen,
        "nothing in the person's rclone folder changed"
    );

    // Two more starts.
    stopped(d).await;
    let d = started(&base, &person).await;
    assert_eq!(d.rclone.config_file(), Some(ours.as_path()));
    stopped(d).await;
    let d = started(&base, &person).await;
    let _ = call(&d, "drive.bring_in_candidates", json!({})).await.unwrap();
    stopped(d).await;
    assert_eq!(
        std::fs::read(&person).unwrap(),
        frozen_bytes,
        "the person's file, byte for byte"
    );
    assert_eq!(
        listing(&person_dir),
        frozen,
        "the person's rclone folder: same files, sizes and times"
    );
}

/// Arborclone's sections, by name.
fn ours_names(ours: &Path) -> Vec<String> {
    RcloneFile::parse(&std::fs::read(ours).unwrap()).unwrap().names()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn removing_the_last_drive_on_a_copied_sign_in_takes_the_copy_out_of_arborclones_file_only() {
    let tmp = Tmp::new("remove-copy");
    let base = tmp.0.clone();
    let cloud = |n: &str| {
        let p = base.join("clouds").join(n);
        std::fs::create_dir_all(&p).unwrap();
        p
    };
    let (moved, theirs, wrapbase) = (cloud("moved"), cloud("theirs"), cloud("wrapbase"));
    for d in ["a", "b"] {
        std::fs::create_dir_all(theirs.join(d)).unwrap();
    }
    for d in ["sub", "other"] {
        std::fs::create_dir_all(wrapbase.join(d)).unwrap();
    }
    let person_dir = base.join("person-rclone");
    std::fs::create_dir_all(&person_dir).unwrap();
    let person = person_dir.join("rclone.conf");
    let original = format!(
        "[moved]\ntype = alias\nremote = {}\n\n[theirs]\ntype = alias\nremote = {}\n\n\
         [base]\ntype = alias\nremote = {}\n\n[wrap]\ntype = alias\nremote = base:sub\n",
        moved.display(),
        theirs.display(),
        wrapbase.display()
    );
    std::fs::write(&person, &original).unwrap();
    // Before the upgrade: a drive the person brought in ("moved"), which
    // the move copies into Arborclone's file.
    std::fs::create_dir_all(base.join("state")).unwrap();
    {
        let db = Db::open(&base.join("state").join("state.db")).unwrap();
        drive_before(&db, &base, &drive("moved", "alias", true));
    }
    let d = started(&base, &person).await;
    let ours = base.join("state").join("rclone.conf");
    assert!(ours_names(&ours).contains(&"moved".to_string()));
    let frozen_bytes = std::fs::read(&person).unwrap();
    let frozen = listing(&person_dir);

    // Brought in from Settings > Advanced: "wrap" (with "base", which it
    // wraps) and "theirs".
    let r = call(&d, "drive.bring_in", json!({"names": ["wrap", "theirs"]}))
        .await
        .unwrap();
    let wrap_id = r[0]["drive"]["id"].as_i64().unwrap();
    let theirs_whole = r[1]["drive"]["id"].as_i64().unwrap();
    // Two folders of "theirs" instead of the whole cloud, and a folder of
    // "base" next to the one "wrap" shows.
    call(&d, "drive.remove", json!({"drive_id": theirs_whole, "forget": true}))
        .await
        .unwrap();
    let ta = call(&d, "drive.connect", json!({"remote": "theirs:a", "name": "A"}))
        .await
        .unwrap()["id"]
        .as_i64()
        .unwrap();
    let tb = call(&d, "drive.connect", json!({"remote": "theirs:b", "name": "B"}))
        .await
        .unwrap()["id"]
        .as_i64()
        .unwrap();
    let other = call(&d, "drive.connect", json!({"remote": "base:other", "name": "Other"}))
        .await
        .unwrap()["id"]
        .as_i64()
        .unwrap();
    let moved_id = d.engine.db.drive_by_remote("moved").unwrap().unwrap().id;
    let remove = |id: i64| {
        let d = d.clone();
        async move {
            let p = call(&d, "drive.remove_preview", json!({"drive_id": id})).await.unwrap();
            let r = call(
                &d,
                "drive.remove_for_good",
                json!({"drive_id": id, "keep_unsynced": false}),
            )
            .await
            .unwrap();
            assert_eq!(
                p["deletes_sign_in"], r["deleted_sign_in"],
                "the preview says what Remove does"
            );
            (p, r)
        }
    };

    // Another drive still uses the sign-in: it stays.
    let (p, _) = remove(ta).await;
    assert_eq!(p["deletes_sign_in"], false, "{p}");
    assert!(ours_names(&ours).contains(&"theirs".to_string()));
    // The last one: Arborclone's copy goes, and the preview says it is a copy.
    let (p, _) = remove(tb).await;
    assert_eq!(p["deletes_sign_in"], true, "{p}");
    assert_eq!(p["sign_in_copy"], true, "{p}");
    assert!(!ours_names(&ours).contains(&"theirs".to_string()));
    // A wrapping sign-in goes; what it wraps stays while a drive uses it.
    remove(wrap_id).await;
    let names = ours_names(&ours);
    assert!(
        !names.contains(&"wrap".to_string()) && names.contains(&"base".to_string()),
        "{names:?}"
    );
    remove(other).await;
    assert!(!ours_names(&ours).contains(&"base".to_string()));
    // The copy the move made goes the same way.
    let (p, _) = remove(moved_id).await;
    assert_eq!(p["sign_in_copy"], true, "{p}");
    assert!(!ours_names(&ours).contains(&"moved".to_string()));

    stopped(d).await;
    assert_eq!(
        std::fs::read(&person).unwrap(),
        frozen_bytes,
        "the person's file, byte for byte"
    );
    assert_eq!(listing(&person_dir), frozen, "the person's rclone folder");
}

//! What needs attention, item by item (SERVICE-BATCH 2.2 and 2.3): one
//! item per conflict, each dismissed on its own (D-072), and on every item
//! when it was first seen, its drive and its service. Stub provider, real
//! rclone, temp folders only.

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
            std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("items-{}-{name}", std::process::id())),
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

fn rel(p: &str) -> RelPath {
    RelPath::new(p).unwrap()
}

/// A cloud folder with `one/a.txt`, `one/b.txt` and `two/kept.txt`, and a
/// drive on each folder.
async fn two_drives(tmp: &Tmp) -> (Arc<Daemon>, i64, i64) {
    let cloud = tmp.0.join("cloud");
    for (f, body) in [
        ("one/a.txt", "a"),
        ("one/b.txt", "b"),
        ("one/a (conflict).txt", "a, here"),
        ("one/a (conflict 2).txt", "a, again"),
        ("one/b (conflict).txt", "b, here"),
        ("two/kept.txt", "kept"),
    ] {
        let p = cloud.join(f);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, body).unwrap();
    }
    std::fs::write(
        tmp.0.join("rclone.conf"),
        format!("[mine]\ntype = alias\nremote = {}\n", cloud.display()),
    )
    .unwrap();
    let d = started(&tmp.0).await;
    let mut ids = Vec::new();
    for (root, name) in [("one", "Studio"), ("two", "Audiobooks")] {
        let v = call(
            &d,
            "drive.connect",
            json!({"remote": "mine", "root_path": root, "name": name}),
        )
        .await
        .unwrap();
        let id = v["id"].as_i64().unwrap();
        call(&d, "drive.rename", json!({"drive_id": id, "new_name": name}))
            .await
            .unwrap();
        d.engine.poll_drive(id).await.unwrap();
        ids.push(id);
    }
    (d, ids[0], ids[1])
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn one_item_per_conflict_each_dismissed_on_its_own() {
    let tmp = Tmp::new("conflicts");
    let (d, one, _) = two_drives(&tmp).await;
    let a = d
        .engine
        .db
        .insert_conflict(one, &rel("a.txt"), &rel("a (conflict).txt"))
        .unwrap();
    let b = d
        .engine
        .db
        .insert_conflict(one, &rel("b.txt"), &rel("b (conflict).txt"))
        .unwrap();
    let all = items(&d).await;
    assert!(all.iter().all(|i| i["kind"] != "conflicts"), "no grouped item: {all:?}");
    let conflicts: Vec<&Value> = all.iter().filter(|i| i["kind"] == "conflict").collect();
    assert_eq!(conflicts.len(), 2, "{all:?}");
    let ia = conflicts
        .iter()
        .find(|i| i["conflict_id"] == json!(a))
        .expect("a's item");
    assert_eq!(ia["key"], json!(format!("conflict:{a}")));
    assert_eq!(ia["title"], "\u{201c}a.txt\u{201d} changed in two places");
    assert_eq!(
        ia["text"],
        "Arborclone kept both versions. Yours is saved next to it as a conflict copy."
    );
    let copy = ia["local_path"].as_str().unwrap();
    assert!(
        copy.ends_with("a (conflict).txt"),
        "Show in folder selects the copy: {copy}"
    );

    // Dismissing one leaves the other.
    call(&d, "attention.dismiss", json!({"key": format!("conflict:{a}")}))
        .await
        .unwrap();
    let left: Vec<Value> = items(&d)
        .await
        .into_iter()
        .filter(|i| i["kind"] == "conflict")
        .collect();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0]["conflict_id"], json!(b));
    // A new conflict on the dismissed file shows again (D-072).
    let a2 = d
        .engine
        .db
        .insert_conflict(one, &rel("a.txt"), &rel("a (conflict 2).txt"))
        .unwrap();
    let ids: Vec<Value> = items(&d)
        .await
        .into_iter()
        .filter(|i| i["kind"] == "conflict")
        .map(|i| i["conflict_id"].clone())
        .collect();
    assert_eq!(ids.len(), 2, "{ids:?}");
    assert!(ids.contains(&json!(a2)) && ids.contains(&json!(b)) && !ids.contains(&json!(a)));
    // Mark as done takes one away.
    call(&d, "conflicts.resolve", json!({"id": b})).await.unwrap();
    let ids: Vec<Value> = items(&d)
        .await
        .into_iter()
        .filter(|i| i["kind"] == "conflict")
        .map(|i| i["conflict_id"].clone())
        .collect();
    assert_eq!(ids, vec![json!(a2)]);
    d.shutdown();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn every_item_says_when_where_and_which_service_and_when_stays_put() {
    let tmp = Tmp::new("fields");
    let (d, one, two) = two_drives(&tmp).await;
    let cloud = tmp.0.join("cloud");
    // A drive held: its folder is gone from the cloud.
    std::fs::rename(cloud.join("two"), tmp.0.join("two, moved away")).unwrap();
    d.engine.poll_drive(two).await.unwrap();
    // A step that failed (not due for an hour, so the loop leaves it).
    let later = arborclone_core::db::now_ms() + 3_600_000;
    let op = d
        .engine
        .db
        .enqueue_op("reconcile", one, &rel("a.txt"), &json!({}), later)
        .unwrap();
    d.engine.db.fail_op(op, "the service said no").unwrap();
    // A name that cannot sync.
    let mut it = d.engine.db.item(one, &rel("b.txt")).unwrap().unwrap();
    it.unsyncable = Some("Windows does not allow this name.".into());
    d.engine.db.upsert_item(&it).unwrap();
    // A conflict.
    let c = d
        .engine
        .db
        .insert_conflict(one, &rel("a.txt"), &rel("a (conflict).txt"))
        .unwrap();
    let detected = d
        .engine
        .db
        .conflicts(false)
        .unwrap()
        .iter()
        .find(|x| x.id == c)
        .unwrap()
        .detected_at;

    let first = items(&d).await;
    let mut kinds: Vec<&str> = first.iter().map(|i| i["kind"].as_str().unwrap()).collect();
    kinds.sort();
    assert_eq!(kinds, ["conflict", "drive", "failed", "unsyncable"], "{first:?}");
    for i in &first {
        let drive = if i["kind"] == "drive" { "Audiobooks" } else { "Studio" };
        assert_eq!(i["drive"], drive, "{i}");
        assert_eq!(
            i["drive_id"],
            json!(if i["kind"] == "drive" { two } else { one }),
            "{i}"
        );
        assert_eq!(i["service"], "A folder on this computer", "{i}");
        assert!(i["at"].as_i64().unwrap_or(0) > 0, "{i}");
        let title = i["title"].as_str().unwrap();
        assert!(
            !title.contains("Studio") && !title.contains("Audiobooks"),
            "the drive is in the meta line, not the title: {title}"
        );
    }
    let by = |k: &str| first.iter().find(|i| i["kind"] == k).unwrap().clone();
    assert_eq!(by("conflict")["at"], json!(detected), "a conflict: when it was found");
    // In step with the cloud here, so not an upload (the frame's upload
    // wording is the engine's `failed_is_upload`, tested in layer 2).
    assert_eq!(by("failed")["title"], "Could not sync \u{201c}a.txt\u{201d}");
    assert_eq!(
        by("failed")["text"],
        "Arborclone tried several times and stopped. Nothing was deleted. Try again, for example once you are back online."
    );
    assert_eq!(by("unsyncable")["title"], "\u{201c}b.txt\u{201d} is not synced");
    let local = by("unsyncable")["local_path"].as_str().unwrap().to_string();
    assert!(local.ends_with("b.txt") && local.contains("Studio"), "{local}");

    // The times stay put: asked again later (the app asks every few
    // seconds), and across a restart. (A full look at drive "one" would
    // rightly clear the mark planted on b.txt, which syncs fine.)
    tokio::time::sleep(Duration::from_millis(1_100)).await;
    let at = |v: &[Value]| -> Vec<(String, Value)> {
        let mut x: Vec<(String, Value)> = v
            .iter()
            .map(|i| (i["key"].as_str().unwrap().to_string(), i["at"].clone()))
            .collect();
        x.sort_by(|a, b| a.0.cmp(&b.0));
        x
    };
    assert_eq!(at(&items(&d).await), at(&first), "asked again");
    stopped(d).await;
    let d = started(&tmp.0).await;
    assert_eq!(at(&items(&d).await), at(&first), "across a restart");
    d.shutdown();
}

async fn status_of(d: &Arc<Daemon>, id: i64) -> (String, String) {
    let list = call(d, "drive.list", json!({})).await.unwrap();
    let x = list
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["id"] == json!(id))
        .unwrap()
        .clone();
    (
        x["status"].as_str().unwrap_or("").into(),
        x["status_text"].as_str().unwrap_or("").into(),
    )
}

/// SERVICE-BATCH 2.1: each drive's words in drive.list, Needs attention
/// while one of its items is shown.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn drive_list_says_what_each_drive_is_doing() {
    let tmp = Tmp::new("status");
    let (d, one, two) = two_drives(&tmp).await;
    let up = ("up_to_date".to_string(), "Up to date".to_string());
    let needs = ("attention".to_string(), "Needs attention".to_string());
    assert_eq!(status_of(&d, one).await, up);
    let c = d
        .engine
        .db
        .insert_conflict(one, &rel("a.txt"), &rel("a (conflict).txt"))
        .unwrap();
    assert_eq!(status_of(&d, one).await, needs);
    assert_eq!(status_of(&d, two).await, up, "the other drive");
    // Dismissed: no longer shown, so no longer said.
    call(&d, "attention.dismiss", json!({"key": format!("conflict:{c}")}))
        .await
        .unwrap();
    assert_eq!(status_of(&d, one).await, up);
    call(&d, "drive.pause", json!({"drive_id": two})).await.unwrap();
    assert_eq!(status_of(&d, two).await, ("paused".to_string(), "Paused".to_string()));
    // A step that failed marks its drive, over paused.
    let later = arborclone_core::db::now_ms() + 3_600_000;
    let op = d
        .engine
        .db
        .enqueue_op("reconcile", two, &rel("kept.txt"), &json!({}), later)
        .unwrap();
    d.engine.db.fail_op(op, "no").unwrap();
    assert_eq!(status_of(&d, two).await, needs);
    assert_eq!(status_of(&d, one).await, up, "not the other drive");
    d.shutdown();
}

/// D-118: more than 100 files of a drive deleted within a minute are one
/// item, which stays until it is answered; "Put them back" restores them.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn many_files_deleted_at_once_are_one_item_until_it_is_answered() {
    let tmp = Tmp::new("many");
    let cloud = tmp.0.join("cloud");
    for i in 0..240 {
        let p = cloud.join(format!("one/{i:03}.txt"));
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, format!("book {i}")).unwrap();
    }
    let (d, one, _) = two_drives(&tmp).await;
    call(&d, "drive.rename", json!({"drive_id": one, "new_name": "Books"}))
        .await
        .unwrap();
    let drive = d.engine.drive(one).unwrap();
    let there = |i: usize| {
        let mut p = d
            .engine
            .provider
            .content_path(&drive, &rel(&format!("{i:03}.txt")))
            .into_os_string();
        p.push(arborclone_provider_stub::STUB_EXT);
        std::path::PathBuf::from(p)
    };
    let delete = |files: std::ops::Range<usize>| {
        for i in files {
            std::fs::remove_file(there(i)).unwrap();
            d.engine
                .handle_event(arborclone_core::ProviderEvent::LocalDeleted {
                    drive: one,
                    path: rel(&format!("{i:03}.txt")),
                })
                .unwrap();
        }
    };
    let asked = async || -> Vec<Value> { items(&d).await.into_iter().filter(|i| i["kind"] == "deleted").collect() };
    let wait = async |n: usize| {
        let t = Instant::now();
        loop {
            let a = asked().await;
            if a.len() == n {
                return a;
            }
            assert!(t.elapsed() < Duration::from_secs(20), "{n} items expected: {a:?}");
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    };

    delete(0..120);
    let a = wait(1).await;
    assert_eq!(a[0]["title"], "120 files of Books were deleted");
    assert_eq!(a[0]["text"], "They're in Arborclone's Trash and still in the cloud.");
    assert_eq!((&a[0]["drive_id"], &a[0]["drive"]), (&json!(one), &json!("Books")));
    assert!(a[0]["at"].as_i64().is_some());
    assert_eq!(
        call(&d, "status", json!({})).await.unwrap()["state"],
        "Attention needed"
    );

    // Until it is answered, emptying asks and says so (the panel does what
    // this says, whatever "Ask before emptying the Trash" is).
    let waiting = async || {
        call(&d, "trash.list", json!({}))
            .await
            .unwrap()
            .as_array()
            .unwrap()
            .clone()
    };
    let t = waiting().await;
    assert!(
        t.len() == 120 && t.iter().all(|t| t["always_ask"] == true),
        "{:?}",
        t[0]
    );
    let ids: Vec<Value> = t.iter().map(|t| t["id"].clone()).collect();
    assert_eq!(
        call(&d, "trash.question", json!({"ids": ids})).await.unwrap(),
        json!({"always_ask": true, "includes": ["This includes 120 files of Books that were deleted at once."]})
    );
    assert_eq!(
        call(&d, "trash.question", json!({"ids": [ids[3]]})).await.unwrap(),
        json!({"always_ask": true, "includes": ["This includes 1 file of Books that was deleted at once."]})
    );
    let no = call(&d, "trash.empty", json!({})).await.unwrap_err().to_string();
    assert!(
        no.contains("This includes 120 files of Books that were deleted at once. Confirm"),
        "{no}"
    );

    // Neither the x nor "Dismiss all" is an answer.
    call(&d, "attention.dismiss", json!({"key": a[0]["key"]}))
        .await
        .unwrap();
    call(&d, "attention.dismiss_all", json!({})).await.unwrap();
    assert_eq!(asked().await.len(), 1);

    let r = call(&d, "trash.put_back", json!({"id": a[0]["mass_id"]}))
        .await
        .unwrap();
    assert_eq!(r, json!({"restored": 120}));
    assert_eq!(asked().await, Vec::<Value>::new());
    assert_eq!(call(&d, "trash.list", json!({})).await.unwrap(), json!([]));
    assert!((0..120).all(|i| there(i).is_file()), "back in the folder");
    let again = call(&d, "trash.put_back", json!({"id": a[0]["mass_id"]})).await;
    assert_eq!(
        again.unwrap_err().to_string(),
        "These files are no longer in Arborclone's Trash."
    );

    // Another delete is another item, and "Leave in Trash" ends it.
    delete(120..240);
    let b = wait(1).await;
    assert_ne!(a[0]["key"], b[0]["key"]);
    call(&d, "trash.leave", json!({"id": b[0]["mass_id"]})).await.unwrap();
    assert_eq!(asked().await, Vec::<Value>::new());
    // Answered: entries like any other, and the setting counts again.
    let t = waiting().await;
    assert!(t.len() == 120 && t.iter().all(|t| t["always_ask"] == false));
    let ids: Vec<Value> = t.iter().map(|t| t["id"].clone()).collect();
    assert_eq!(
        call(&d, "trash.question", json!({"ids": ids})).await.unwrap(),
        json!({"always_ask": false, "includes": []})
    );
    assert!((0..240).all(|i| cloud.join(format!("one/{i:03}.txt")).is_file()));
    stopped(d).await;
}

//! The service and a missing Arborclone folder (D-092): at a start, while
//! running, and with `folder.txt` missing, empty or unreadable. The stub
//! provider, real rclone and a temp "cloud"; the user's rclone config is
//! never read.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use arborclone_core::*;
use arborclone_daemon::{chosen_location, location_file, Config, Daemon, ProviderKind};
use serde_json::{json, Value};

/// A folder under Cargo's temp dir (Windows refuses an Arborclone folder
/// under %TEMP%), removed when dropped.
struct T {
    base: PathBuf,
}

impl Drop for T {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

struct Running {
    d: Arc<Daemon>,
    task: tokio::task::JoinHandle<anyhow::Result<()>>,
}

impl Running {
    async fn stop(self) {
        self.d.shutdown();
        let _ = tokio::time::timeout(Duration::from_secs(20), self.task).await;
    }
    async fn call(&self, m: &str, p: Value) -> anyhow::Result<Value> {
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        self.d.dispatch(m, p, tx).await
    }
    fn drive(&self) -> Drive {
        self.d.engine.drives().unwrap().remove(0)
    }
    /// The records of files, Trash and steps.
    fn records(&self) -> Vec<String> {
        let c = self.d.engine.db.lock();
        let mut out = Vec::new();
        // The times of a waiting step are not part of what waits.
        for q in [
            "SELECT id, state, display_name FROM drives",
            "SELECT * FROM items",
            "SELECT * FROM trash",
            "SELECT id, kind, path, state, payload_json FROM ops",
        ] {
            let mut st = c.prepare(q).unwrap();
            let n = st.column_count();
            let rows: Vec<String> = st
                .query_map([], |r| {
                    Ok((0..n)
                        .map(|i| format!("{:?}", r.get_ref(i).unwrap()))
                        .collect::<Vec<_>>()
                        .join("|"))
                })
                .unwrap()
                .map(|r| format!("{q}: {}", r.unwrap()))
                .collect();
            out.extend(rows);
        }
        out.sort();
        out
    }
}

impl T {
    fn new(name: &str) -> Self {
        let base = arborclone_testdir::removed_at_the_end(
            PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("missing-{}-{name}", std::process::id())),
        );
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("cloud/docs")).unwrap();
        std::fs::create_dir_all(base.join("state")).unwrap();
        for n in ["a.txt", "b.txt"] {
            std::fs::write(base.join("cloud/docs").join(n), n).unwrap();
        }
        std::fs::write(
            base.join("rclone.conf"),
            format!("[cloud]\ntype = alias\nremote = {}\n", base.join("cloud").display()),
        )
        .unwrap();
        T { base }
    }
    /// Where the folder really is: not the default place.
    fn root(&self) -> PathBuf {
        self.base.join("other disk").join("Arborclone")
    }
    /// What a start falls back to when nothing says where it is.
    fn default_root(&self) -> PathBuf {
        self.base.join("home").join("Arborclone")
    }
    fn state(&self) -> PathBuf {
        self.base.join("state")
    }
    /// The settings as a start reads them: `folder.txt`, else the default.
    fn config(&self) -> Config {
        let mut c = Config::from_env();
        c.state_dir = self.state();
        let chosen = chosen_location(&c.state_dir);
        c.first_run = chosen.is_none();
        c.sync_root = chosen.unwrap_or_else(|| self.default_root());
        c.socket = if cfg!(windows) {
            format!(
                r"\\.\pipe\arborclone-{}",
                self.base.file_name().unwrap().to_string_lossy()
            )
        } else {
            std::env::temp_dir()
                .join(format!("{}.sock", self.base.file_name().unwrap().to_string_lossy()))
                .display()
                .to_string()
        };
        c.rclone_config = Some(self.base.join("rclone.conf"));
        c.rclone = Some(arborclone_rclone::locate::find_rclone().expect("rclone: run scripts/fetch-rclone"));
        c.rclone_args = Vec::new();
        c.provider = ProviderKind::Stub;
        c.sync_root_account = "test-unused".into();
        c.scan_interval = Duration::from_millis(500);
        c.settings.only_remotes = None;
        c.settings.debounce_ms = 200;
        c
    }
    async fn start(&self) -> Running {
        let d = Daemon::start(self.config()).await.unwrap();
        let task = tokio::spawn(d.clone().run());
        tokio::time::sleep(Duration::from_millis(300)).await;
        Running { d, task }
    }
    /// A drive in use: everything indexed, one file downloaded, one deleted
    /// (in the Trash), the drive paused with an edit not uploaded.
    async fn in_use(&self) -> Running {
        std::fs::write(location_file(&self.state()), self.root().display().to_string()).unwrap();
        let r = self.start().await;
        until("the drive is there", || !r.d.engine.drives().unwrap().is_empty()).await;
        let d = r.drive();
        until("the files are listed", || {
            r.d.engine.db.item(d.id, &rp("docs/a.txt")).unwrap().is_some()
        })
        .await;
        for n in ["a.txt", "b.txt"] {
            r.call("download", json!({ "drive_id": d.id, "path": format!("docs/{n}") }))
                .await
                .unwrap();
        }
        let dir = self.root().join(&d.display_name).join("docs");
        until("both downloaded", || {
            dir.join("a.txt").exists() && dir.join("b.txt").exists()
        })
        .await;
        until("nothing left to do", || r.d.engine.db.ops(None).unwrap().is_empty()).await;
        std::fs::remove_file(dir.join("b.txt")).unwrap();
        until("the real delete is in the Trash", || {
            r.d.engine.trash_list().unwrap().len() == 1
        })
        .await;
        r.call("drive.pause", json!({ "drive_id": d.id })).await.unwrap();
        std::fs::write(dir.join("a.txt"), "edited, not uploaded").unwrap();
        until("the edit waits", || !r.d.engine.db.ops(None).unwrap().is_empty()).await;
        r
    }
    fn cloud(&self) -> Vec<(String, Vec<u8>)> {
        let mut v: Vec<_> = std::fs::read_dir(self.base.join("cloud/docs"))
            .unwrap()
            .flatten()
            .map(|e| {
                (
                    e.file_name().to_string_lossy().to_string(),
                    std::fs::read(e.path()).unwrap(),
                )
            })
            .collect();
        v.sort();
        v
    }
    /// Held: says so in the same words everywhere, changes nothing.
    async fn assert_held(&self, r: &Running, before: &[String], at: Option<&Path>) {
        tokio::time::sleep(Duration::from_millis(2_500)).await;
        let s = r.call("status", json!({})).await.unwrap();
        let f = &s["folder_missing"];
        assert_eq!(f["path"].as_str().map(PathBuf::from).as_deref(), at, "{s}");
        assert_eq!(f["unsynced"][0]["path"], "docs/a.txt", "{s}");
        assert_eq!(f["unsynced"].as_array().unwrap().len(), 1, "{s}");
        let a = r.call("attention", json!({})).await.unwrap();
        let first = &a["items"][0];
        assert_eq!(first["title"], "Can't find the Arborclone folder", "{a}");
        if let Some(p) = at {
            assert_eq!(
                first["text"],
                format!(
                    "It should be at {}. Syncing is paused, and nothing has been deleted.",
                    p.display()
                )
            );
        }
        // It cannot be put away.
        r.call("attention.dismiss_all", json!({})).await.unwrap();
        let a = r.call("attention", json!({})).await.unwrap();
        assert_eq!(a["items"][0]["kind"], "folder", "{a}");
        assert!(r.call("trash.empty", json!({})).await.is_err());
        let retry = r.call("folder.retry", json!({})).await.unwrap();
        assert_eq!(retry["found"], false);
        assert_eq!(r.records(), before, "no record changes");
        assert!(!self.default_root().exists(), "the default folder is not made");
    }
    async fn assert_carries_on(&self, r: &Running) {
        assert!(r.call("status", json!({})).await.unwrap()["folder_missing"].is_null());
        let d = r.drive();
        assert_eq!(d.state, DriveState::Connected);
        assert_eq!(r.d.engine.provider.folder_path(), self.root());
        r.call("drive.resume", json!({ "drive_id": d.id })).await.unwrap();
        until("the edit is uploaded", || {
            self.cloud()
                .iter()
                .any(|(n, c)| n == "a.txt" && c == b"edited, not uploaded")
        })
        .await;
        assert_eq!(r.d.engine.trash_list().unwrap().len(), 1, "only the real delete");
        assert_eq!(self.cloud().len(), 2, "nothing was deleted from the cloud");
    }
}

fn rp(s: &str) -> RelPath {
    RelPath::new(s).unwrap()
}

async fn until(what: &str, mut f: impl FnMut() -> bool) {
    let t = Instant::now();
    while !f() {
        assert!(t.elapsed() < Duration::from_secs(30), "timed out: {what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn gone_at_a_start_or_replaced_by_an_empty_one_it_waits() {
    let t = T::new("start");
    let r = t.in_use().await;
    r.stop().await;
    let cloud = t.cloud();
    let away = t.base.join("away");
    std::fs::rename(t.root(), &away).unwrap();
    // Gone.
    let r = t.start().await;
    let before = r.records();
    t.assert_held(&r, &before, Some(&t.root())).await;
    assert!(!t.root().exists(), "no folder is made in its place");
    r.stop().await;
    // An empty one in its place.
    std::fs::create_dir(t.root()).unwrap();
    let r = t.start().await;
    t.assert_held(&r, &before, Some(&t.root())).await;
    assert_eq!(std::fs::read_dir(t.root()).unwrap().count(), 0, "nothing is put in it");
    assert_eq!(t.cloud(), cloud);
    // Back: noticed by itself, and the service starts again on it.
    std::fs::remove_dir(t.root()).unwrap();
    std::fs::rename(&away, t.root()).unwrap();
    until("noticed", || r.d.restart_requested()).await;
    r.stop().await;
    let r = t.start().await;
    t.assert_carries_on(&r).await;
    r.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn gone_while_running_it_waits() {
    let t = T::new("running");
    let r = t.in_use().await;
    let before = r.records();
    let cloud = t.cloud();
    let away = t.base.join("away");
    std::fs::rename(t.root(), &away).unwrap();
    t.assert_held(&r, &before, Some(&t.root())).await;
    assert!(!t.root().exists());
    assert_eq!(t.cloud(), cloud);
    std::fs::rename(&away, t.root()).unwrap();
    until("noticed", || r.d.restart_requested()).await;
    r.stop().await;
    let r = t.start().await;
    t.assert_carries_on(&r).await;
    r.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn folder_txt_missing_empty_or_unreadable_never_means_the_default_folder() {
    let t = T::new("text");
    let r = t.in_use().await;
    r.stop().await;
    let txt = location_file(&t.state());
    let mut last = None;
    for case in ["missing", "empty", "unreadable"] {
        let _ = std::fs::remove_file(&txt);
        match case {
            "missing" => {}
            "empty" => std::fs::write(&txt, "").unwrap(),
            // Not text: reading it is an error.
            _ => std::fs::write(&txt, [0xff, 0xfe, 0x00, 0xd8, 0xff]).unwrap(),
        }
        let r = t.start().await;
        assert_eq!(r.d.engine.provider.folder_path(), t.root(), "{case}");
        assert!(!t.default_root().exists(), "{case}: the default folder is not made");
        assert_eq!(
            chosen_location(&t.state()),
            Some(t.root()),
            "{case}: written down again"
        );
        assert_eq!(r.drive().state, DriveState::Connected, "{case}");
        assert_eq!(r.d.engine.trash_list().unwrap().len(), 1, "{case}");
        r.stop().await;
        last = Some(case);
    }
    assert_eq!(last, Some("unreadable"));
    // And with the folder gone as well.
    std::fs::remove_file(&txt).unwrap();
    std::fs::rename(t.root(), t.base.join("away")).unwrap();
    let r = t.start().await;
    let before = r.records();
    t.assert_held(&r, &before, Some(&t.root())).await;
    r.stop().await;
}

/// Records from a version that did not write down which folder it is: the
/// folder itself has to look like ours.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn after_an_upgrade_an_empty_folder_is_not_taken_for_ours() {
    let t = T::new("upgrade");
    let r = t.in_use().await;
    arborclone_core::folder::forget_folder(&r.d.engine.db).unwrap();
    r.stop().await;
    let away = t.base.join("away");
    std::fs::rename(t.root(), &away).unwrap();
    std::fs::create_dir(t.root()).unwrap();
    let r = t.start().await;
    let before = r.records();
    t.assert_held(&r, &before, Some(&t.root())).await;
    r.stop().await;
    std::fs::remove_dir(t.root()).unwrap();
    std::fs::rename(&away, t.root()).unwrap();
    let r = t.start().await;
    t.assert_carries_on(&r).await;
    r.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_new_folder_only_after_the_question_and_nothing_is_deleted() {
    let t = T::new("new");
    let r = t.in_use().await;
    r.stop().await;
    let cloud = t.cloud();
    std::fs::rename(t.root(), t.base.join("away")).unwrap();
    let r = t.start().await;
    let before = r.records();
    let new = t.base.join("new place").join("Arborclone");
    let ask = json!({ "path": new.display().to_string() });
    let a = r.call("folder.start_new", ask.clone()).await.unwrap();
    assert_eq!(
        (a["ok"].clone(), a["changed"].clone()),
        (json!(true), json!(false)),
        "{a}"
    );
    assert!(!new.exists(), "asking makes nothing");
    assert_eq!(r.records(), before);
    // A folder with other files in it is refused, as on a first run.
    let full = t.base.join("full");
    std::fs::create_dir_all(&full).unwrap();
    std::fs::write(full.join("mine.txt"), "x").unwrap();
    let no = r
        .call(
            "folder.start_new",
            json!({ "path": full.display().to_string(), "confirm": true }),
        )
        .await
        .unwrap();
    assert_eq!(no["ok"], false, "{no}");
    assert_eq!(r.records(), before);
    let a = r
        .call(
            "folder.start_new",
            json!({ "path": new.display().to_string(), "confirm": true }),
        )
        .await
        .unwrap();
    assert_eq!(a["changed"], true, "{a}");
    until("starting again", || r.d.restart_requested()).await;
    r.stop().await;
    let r = t.start().await;
    assert!(r.call("status", json!({})).await.unwrap()["folder_missing"].is_null());
    assert_eq!(r.d.engine.provider.folder_path(), new);
    assert_eq!(r.drive().state, DriveState::Disconnected);
    assert_eq!(t.cloud(), cloud, "nothing deleted from the cloud, nothing uploaded");
    assert_eq!(
        std::fs::read(t.base.join("away/cloud/docs/a.txt")).unwrap(),
        b"edited, not uploaded",
        "the old folder is as it was"
    );
    r.stop().await;
}

/// With the folder there, the two buttons' calls do nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nothing_is_given_up_while_the_folder_is_there() {
    let t = T::new("there");
    let r = t.in_use().await;
    assert_eq!(r.call("folder.retry", json!({})).await.unwrap()["found"], true);
    assert!(!r.d.restart_requested());
    let new = t.base.join("new place").join("Arborclone");
    assert!(r
        .call(
            "folder.start_new",
            json!({ "path": new.display().to_string(), "confirm": true })
        )
        .await
        .is_err());
    assert_eq!(r.drive().state, DriveState::Connected);
    r.stop().await;
}

/// A drive's folder deleted while Arborclone is closed (D-134): treated as
/// one deleted while it runs. Not made again, the drive disconnected, and
/// nothing in the cloud touched. The other drives go on.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_drives_folder_deleted_while_closed_is_not_made_again() {
    let t = T::new("closed");
    std::fs::create_dir_all(t.base.join("cloud2")).unwrap();
    std::fs::write(t.base.join("cloud2/c.txt"), "c.txt").unwrap();
    let conf = t.base.join("rclone.conf");
    let mut text = std::fs::read_to_string(&conf).unwrap();
    text += &format!("[cloud2]\ntype = alias\nremote = {}\n", t.base.join("cloud2").display());
    std::fs::write(&conf, text).unwrap();
    std::fs::write(location_file(&t.state()), t.root().display().to_string()).unwrap();
    let r = t.start().await;
    let drives = || r.d.engine.drives().unwrap();
    until("both looked through", || {
        drives().len() == 2
            && drives()
                .iter()
                .all(|d| r.d.engine.db.last_poll(d.id).unwrap().is_some())
    })
    .await;
    let of = |name: &str| drives().into_iter().find(|d| d.remote_name == name).unwrap();
    let (gone, other) = (of("cloud"), of("cloud2"));
    r.call("download", json!({ "drive_id": gone.id, "path": "docs/a.txt" }))
        .await
        .unwrap();
    let dir = t.root().join(&gone.display_name);
    until("downloaded", || dir.join("docs/a.txt").exists()).await;
    until("nothing left to do", || r.d.engine.db.ops(None).unwrap().is_empty()).await;
    r.stop().await;
    let cloud = t.cloud();

    std::fs::remove_dir_all(&dir).unwrap();
    let r = t.start().await;
    // As long as a look at the drives and a check of the cloud take.
    tokio::time::sleep(Duration::from_secs(3)).await;
    let now = |id| r.d.engine.drive(id).unwrap().state;
    assert!(!dir.exists(), "the folder was made again");
    assert_eq!(now(gone.id), DriveState::Disconnected);
    assert!(r.d.engine.trash_list().unwrap().is_empty());
    assert!(r.d.engine.db.ops_for(gone.id).unwrap().is_empty());
    assert_eq!(t.cloud(), cloud, "nothing changed in the cloud");
    assert_eq!(now(other.id), DriveState::Connected);
    assert!(t.root().join(&other.display_name).is_dir());

    // Connected again, it starts afresh, with all its files.
    r.call("drive.connect", json!({ "drive_id": gone.id })).await.unwrap();
    until("its files are here again", || {
        r.d.engine.db.item(gone.id, &rp("docs/b.txt")).unwrap().is_some() && dir.join("docs").is_dir()
    })
    .await;
    assert_eq!(t.cloud(), cloud);
    r.stop().await;
}

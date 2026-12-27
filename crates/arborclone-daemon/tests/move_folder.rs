//! Moving the Arborclone folder through the service (D-101): the same disk
//! and another one, an open file, Cancel, failures, and a real service
//! process that ends at every step of a move and is started again. The stub
//! provider, real rclone and a temp "cloud"; the user's rclone config is
//! never read.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use arborclone_core::*;
use arborclone_daemon::{chosen_location, location_file, rpc, Config, Daemon, ProviderKind};
use arborclone_provider_stub::moving::StubDisk;
use serde_json::{json, Value};

/// A folder under Cargo's temp dir (Windows refuses an Arborclone folder
/// under %TEMP%), removed when dropped.
struct T {
    base: PathBuf,
    disk: StubDisk,
}

impl Drop for T {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

/// Every file below `dir`, by its path with "/"; empty folders end in "/".
fn files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        let mut any = false;
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            any = true;
            if e.path().is_dir() {
                walk(base, &e.path(), out);
            } else {
                out.insert(name(base, &e.path()), std::fs::read(e.path()).unwrap_or_default());
            }
        }
        if !any && dir != base {
            out.insert(format!("{}/", name(base, dir)), Vec::new());
        }
    }
    fn name(base: &Path, p: &Path) -> String {
        p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/")
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

async fn until<F: std::future::Future<Output = bool>>(what: &str, mut f: impl FnMut() -> F) {
    let t = Instant::now();
    while !f().await {
        assert!(t.elapsed() < Duration::from_secs(60), "timed out: {what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// A service in this process, started again by itself as the real one is.
struct Here {
    now: Arc<Mutex<Option<Arc<Daemon>>>>,
    task: tokio::task::JoinHandle<anyhow::Result<()>>,
}

impl Here {
    fn d(&self) -> Arc<Daemon> {
        self.now.lock().unwrap().clone().unwrap()
    }
    async fn call(&self, m: &str, p: Value) -> anyhow::Result<Value> {
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        self.d().dispatch(m, p, tx).await
    }
    async fn status(&self) -> Value {
        self.call("status", json!({})).await.unwrap()
    }
    async fn stage(&self) -> String {
        self.status().await["move"]["stage"].as_str().unwrap_or("").to_string()
    }
    async fn over(&self) -> Value {
        until("the move is over", || async { self.status().await["move"].is_null() }).await;
        self.status().await["move_result"].clone()
    }
    async fn stop(self) {
        self.d().shutdown();
        let r = tokio::time::timeout(Duration::from_secs(20), self.task).await;
        r.expect("the service ends").unwrap().unwrap();
    }
}

/// A service process of its own.
struct There {
    child: std::process::Child,
    socket: String,
    base: PathBuf,
}

impl Drop for There {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl There {
    /// What the services of this test said, for a failure nobody saw: the
    /// end of their logs, and why one ended by itself.
    fn told(&self) -> String {
        let mut out = String::new();
        for d in ["state/logs", "steps"] {
            for e in std::fs::read_dir(self.base.join(d)).into_iter().flatten().flatten() {
                let text = String::from_utf8_lossy(&std::fs::read(e.path()).unwrap_or_default()).into_owned();
                let lines: Vec<&str> = text.lines().collect();
                let last = lines[lines.len().saturating_sub(60)..].join("\n");
                out.push_str(&format!("--- {d}/{}\n{last}\n", e.file_name().to_string_lossy()));
            }
        }
        out
    }
    async fn call(&self, m: &str, p: Value) -> anyhow::Result<Value> {
        rpc::call(&self.socket, m, p, &mut |_| {}).await
    }
    async fn ready(&self) {
        until("the service answers", || async {
            self.call("status", json!({})).await.is_ok()
        })
        .await;
    }
    async fn ended(&mut self) {
        let t = Instant::now();
        while self.child.try_wait().unwrap().is_none() {
            assert!(t.elapsed() < Duration::from_secs(60), "the service did not end");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
    /// A move in which the service is made to crash. It can end before its
    /// answer is out: a cut connection is allowed, an answer that says no is
    /// not.
    async fn move_and_end(&mut self, to: &Path) {
        match self.call("location.move", json!({ "path": to })).await {
            Ok(a) => assert_eq!(a["ok"], true, "{a}"),
            Err(e) => assert!(
                e.is::<std::io::Error>() || e.to_string().ends_with("closed the connection"),
                "{e:#}"
            ),
        }
        self.ended().await;
    }
    async fn stop(mut self) {
        self.call("shutdown", json!({})).await.unwrap();
        self.ended().await;
    }
    async fn over(&self) -> Value {
        let t = Instant::now();
        loop {
            // It starts again in the middle, and does not answer then.
            let s = self.call("status", json!({})).await;
            if matches!(&s, Ok(s) if s["move"].is_null()) {
                break;
            }
            assert!(
                t.elapsed() < Duration::from_secs(60),
                "timed out: the move is over\nits last answer: {s:?}\n{}",
                self.told()
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        self.call("status", json!({})).await.unwrap()["move_result"].clone()
    }
}

impl T {
    fn new(name: &str, other_disk: bool) -> Self {
        let mut tmp = env!("CARGO_TARGET_TMPDIR").to_string();
        if cfg!(windows) {
            // As Windows writes it: "C:", whatever the build was given.
            tmp[..1].make_ascii_uppercase();
        }
        let base = arborclone_testdir::removed_at_the_end(
            PathBuf::from(tmp).join(format!("mv-{}-{name}", std::process::id())),
        );
        let _ = std::fs::remove_dir_all(&base);
        for d in [
            "cloud/docs/deep",
            "cloud/empty",
            "state",
            "old place",
            "new place",
            "steps",
        ] {
            std::fs::create_dir_all(base.join(d)).unwrap();
        }
        for n in ["docs/a.txt", "docs/b.txt", "docs/c.txt", "docs/deep/d.txt", "e.txt"] {
            std::fs::write(base.join("cloud").join(n), format!("cloud {n}")).unwrap();
        }
        std::fs::write(
            base.join("rclone.conf"),
            format!("[cloud]\ntype = alias\nremote = {}\n", base.join("cloud").display()),
        )
        .unwrap();
        let disk = StubDisk::new(base.join("state/recycle"));
        if other_disk {
            disk.another_disk(base.join("new place"));
        }
        let t = T { base, disk };
        std::fs::write(location_file(&t.state()), t.from().display().to_string()).unwrap();
        t
    }
    fn from(&self) -> PathBuf {
        self.base.join("old place").join("Arborclone")
    }
    fn to(&self) -> PathBuf {
        self.base.join("new place").join("Arborclone")
    }
    fn state(&self) -> PathBuf {
        self.base.join("state")
    }
    fn cloud(&self) -> BTreeMap<String, Vec<u8>> {
        files(&self.base.join("cloud"))
    }
    fn tag(&self) -> String {
        self.base.file_name().unwrap().to_string_lossy().to_string()
    }
    fn socket(&self) -> String {
        if cfg!(windows) {
            format!(r"\\.\pipe\arborclone-{}", self.tag())
        } else {
            std::env::temp_dir()
                .join(format!("{}.sock", self.tag()))
                .display()
                .to_string()
        }
    }
    fn config(base: &Path, socket: &str, disk: &StubDisk) -> Config {
        let mut c = Config::from_env();
        c.state_dir = base.join("state");
        let chosen = chosen_location(&c.state_dir);
        c.first_run = chosen.is_none();
        c.sync_root = chosen.unwrap_or_else(|| base.join("home/Arborclone"));
        c.root_given = false;
        c.stub_disk = Some(disk.clone());
        c.socket = socket.to_string();
        c.rclone_config = Some(base.join("rclone.conf"));
        c.rclone = Some(arborclone_rclone::locate::find_rclone().expect("rclone: run scripts/fetch-rclone"));
        c.rclone_args = Vec::new();
        c.provider = ProviderKind::Stub;
        c.sync_root_account = "test-unused".into();
        c.scan_interval = Duration::from_millis(500);
        c.settings.only_remotes = None;
        c.settings.debounce_ms = 200;
        c.settings.hot_poll_secs = Some(0);
        c
    }
    async fn here(&self) -> Here {
        let now: Arc<Mutex<Option<Arc<Daemon>>>> = Default::default();
        let (base, socket, disk, n) = (self.base.clone(), self.socket(), self.disk.clone(), now.clone());
        let task = tokio::spawn(arborclone_daemon::run_service(
            move || T::config(&base, &socket, &disk),
            |_| Ok(()),
            move |d| *n.lock().unwrap() = Some(d.clone()),
        ));
        until("the service starts", || async { now.lock().unwrap().is_some() }).await;
        Here { now, task }
    }
    fn there(&self) -> There {
        static STARTS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = STARTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let said = std::fs::File::create(self.base.join(format!("steps/said-{n:03}.txt"))).unwrap();
        let c = std::process::Command::new(env!("CARGO_BIN_EXE_arborclone-daemon"))
            .env_remove("ARBORCLONE_ROOT")
            .env("ARBORCLONE_STATE_DIR", self.state())
            .env("ARBORCLONE_DEFAULT_ROOT", self.base.join("home/Arborclone"))
            .env("ARBORCLONE_SOCKET", self.socket())
            .env("ARBORCLONE_PROVIDER", "stub")
            .env("ARBORCLONE_SYNC_ROOT_ACCOUNT", "test-unused")
            .env("ARBORCLONE_RCLONE_CONFIG", self.base.join("rclone.conf"))
            .env("RCLONE_CONFIG", self.base.join("no-person-config"))
            .env(
                "ARBORCLONE_RCLONE",
                arborclone_rclone::locate::find_rclone().expect("rclone: run scripts/fetch-rclone"),
            )
            .env("ARBORCLONE_SCAN_SECS", "1")
            .env("ARBORCLONE_HOT_POLL_SECS", "0")
            .env("ARBORCLONE_DEBOUNCE_MS", "200")
            .env("ARBORCLONE_MOVE_TEST_DIR", self.base.join("steps"))
            .env(
                "ARBORCLONE_MOVE_OTHER_DISK",
                if self.same_disk() {
                    self.base.join("nowhere")
                } else {
                    self.base.join("new place")
                },
            )
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(said)
            .spawn()
            .unwrap();
        There {
            child: c,
            base: self.base.clone(),
            socket: self.socket(),
        }
    }
    fn same_disk(&self) -> bool {
        use arborclone_core::moving::MoveDisk;
        self.disk.same_disk(&self.from(), &self.to()).unwrap()
    }
    /// A drive in use, then paused: a.txt downloaded and edited (not
    /// uploaded), b.txt deleted (in the Trash), d.txt and e.txt downloaded,
    /// c.txt only in the cloud, an empty folder, and a file of the person's
    /// own beside the drive.
    async fn in_use(&self) -> Here {
        let r = self.here().await;
        until("the drive is there", || async {
            !r.d().engine.drives().unwrap().is_empty()
        })
        .await;
        let d = r.d().engine.drives().unwrap().remove(0);
        until("the files are listed", || async {
            ["docs/deep/d.txt", "e.txt", "docs/c.txt", "empty"].iter().all(|p| {
                let p = RelPath::new(p).unwrap();
                r.d().engine.db.item(d.id, &p).unwrap().is_some()
            })
        })
        .await;
        for p in ["docs/a.txt", "docs/b.txt", "docs/deep/d.txt", "e.txt"] {
            r.call("download", json!({ "drive_id": d.id, "path": p }))
                .await
                .unwrap();
        }
        let dir = self.from().join(&d.display_name);
        until("nothing left to do", || async {
            dir.join("e.txt").exists() && r.d().engine.db.ops(None).unwrap().is_empty()
        })
        .await;
        std::fs::remove_file(dir.join("docs/b.txt")).unwrap();
        until("the delete is in the Trash", || async {
            r.d().engine.trash_list().unwrap().len() == 1
        })
        .await;
        r.call("drive.pause", json!({ "drive_id": d.id })).await.unwrap();
        std::fs::write(dir.join("docs/a.txt"), "edited, not uploaded").unwrap();
        until("the edit waits", || async {
            let ops = r.d().engine.db.ops(None).unwrap();
            ops.iter().any(|o| o.path.as_str() == "docs/a.txt")
        })
        .await;
        std::fs::write(self.from().join("my notes.txt"), "beside the drive").unwrap();
        r
    }
    /// The records of files, Trash and steps, with the service stopped.
    fn records(&self) -> Vec<String> {
        let db = arborclone_core::db::Db::open(&self.state().join("state.db")).unwrap();
        let c = db.lock();
        let mut out = Vec::new();
        for q in [
            "SELECT id, state, display_name, paused FROM drives",
            "SELECT * FROM items",
            "SELECT * FROM trash",
            "SELECT kind, path, state, payload_json FROM ops",
        ] {
            let mut st = c.prepare(q).unwrap();
            let n = st.column_count();
            out.extend(
                st.query_map([], |r| {
                    Ok((0..n)
                        .map(|i| format!("{:?}", r.get_ref(i).unwrap()))
                        .collect::<Vec<_>>()
                        .join("|"))
                })
                .unwrap()
                .map(|r| format!("{q}: {}", r.unwrap())),
            );
        }
        out.sort();
        out
    }
    /// Nothing of the move is left anywhere.
    fn assert_no_traces(&self, what: &str) {
        for d in ["old place", "new place"] {
            for e in std::fs::read_dir(self.base.join(d)).unwrap().flatten() {
                assert_eq!(e.file_name(), "Arborclone", "{what}: {d}");
            }
        }
        for f in ["move.json", "move-files.jsonl", "state-before-move.db"] {
            assert!(!self.state().join(f).exists(), "{what}: {f}");
        }
    }
}

const WAIT: Duration = Duration::from_millis(1500);

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn it_moves_on_the_same_disk_and_to_another_and_syncing_goes_on() {
    for other in [false, true] {
        let t = T::new(if other { "to-other" } else { "to-same" }, other);
        let r = t.in_use().await;
        let (cloud, had) = (t.cloud(), files(&t.from()));
        let place = t.base.join("new place").display().to_string();
        let c = r.call("location.move_check", json!({ "path": place })).await.unwrap();
        assert_eq!(c["ok"], true, "{c}");
        assert_eq!(c["path"], json!(t.to()), "the folder keeps its name: {c}");
        assert_eq!(c["same_disk"], !other, "{c}");
        assert!(c["bytes"].as_u64().unwrap() > 0, "{c}");
        assert_eq!(files(&t.from()), had, "a question changes nothing");
        r.call("location.move", json!({ "path": place })).await.unwrap();
        let o = r.over().await;
        assert_eq!(o["ok"], true, "{o}");
        assert_eq!(o["left"], json!([]), "{o}");
        assert_eq!(files(&t.to()), had, "everything is there");
        assert!(!t.from().exists(), "the old folder is gone");
        assert_eq!(chosen_location(&t.state()), Some(t.to()));
        assert_eq!(t.cloud(), cloud, "no cloud was changed");
        t.assert_no_traces("moved");
        // What was not uploaded yet went to the Recycle Bin, not away.
        let bin: Vec<_> = t.disk.recycled();
        if other {
            assert!(bin.iter().any(|p| p.ends_with("a.txt")), "{bin:?}");
            assert!(!bin.iter().any(|p| p.ends_with("d.txt")), "{bin:?}");
        } else {
            assert!(bin.is_empty());
        }
        // The windows say "deleted" only when that is all that happened.
        assert_eq!(o["recycled"], json!(bin.len()), "{o}");
        assert_eq!(c["recycles"], json!(bin.len()), "{c}");
        // Shown once.
        r.call("location.move_seen", json!({})).await.unwrap();
        assert!(r.status().await["move_result"].is_null());
        // Syncing goes on from the new place.
        let d = r.d().engine.drives().unwrap().remove(0);
        r.call("drive.resume", json!({ "drive_id": d.id })).await.unwrap();
        until("the edit is uploaded", || async {
            t.cloud()["docs/a.txt"] == b"edited, not uploaded"
        })
        .await;
        tokio::time::sleep(WAIT).await;
        let mut now = t.cloud();
        now.insert("docs/a.txt".into(), cloud["docs/a.txt"].clone());
        assert_eq!(now, cloud, "nothing else changed in the cloud");
        assert_eq!(r.d().engine.trash_list().unwrap().len(), 1);
        r.stop().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_open_file_waits_for_the_person_and_cancel_puts_everything_back() {
    for other in [false, true] {
        let t = T::new(if other { "open-other" } else { "open-same" }, other);
        let r = t.in_use().await;
        let (cloud, had) = (t.cloud(), files(&t.from()));
        let open = t.from().join("my notes.txt");
        let set = |on: bool| {
            if other {
                t.disk.set_writing(&open, on);
            } else {
                hold_open(&t.disk, on.then_some(&open));
            }
        };
        if !other && !cfg!(windows) {
            // Only Windows refuses to rename a folder with an open file.
            r.stop().await;
            continue;
        }
        let keep = (!other).then(|| std::fs::File::open(&open).unwrap());
        set(true);
        let to = json!({ "path": t.to() });
        r.call("location.move", to.clone()).await.unwrap();
        until("it says that a file is open", || async { r.stage().await == "open" }).await;
        let s = r.status().await;
        assert_eq!(s["move"]["files"], json!([open]), "{s}");
        assert_eq!(s["move"]["can_cancel"], true, "{s}");
        assert_eq!(s["state"], "Syncing", "{s}");
        // It needs the person: said also where no window is open.
        let a = r.call("attention", json!({})).await.unwrap();
        let item = a["items"].as_array().unwrap().iter().find(|i| i["kind"] == "move_open");
        let item = item.unwrap_or_else(|| panic!("{a}"));
        assert_eq!(item["title"], "my notes.txt is open in another program", "{a}");
        assert_eq!(item["files"], json!([open]), "{a}");
        assert_eq!(
            item["text"],
            format!(
                "Save and close it, then try again. Your folder is still at {}. Syncing stays paused until you try again or cancel.",
                t.from().display()
            ),
            "{a}"
        );
        // Everything waits meanwhile, and says so.
        let l = r.call("drive.list", json!({})).await.unwrap();
        assert_eq!(l[0]["status"], "paused", "{l}");
        for m in arborclone_daemon::mover::NOT_DURING_A_MOVE {
            let e = r.call(m, json!({ "drive_id": 1, "path": "docs/c.txt" })).await;
            assert!(e.unwrap_err().to_string().contains("is being moved"), "{m}");
        }
        assert!(r.call("location.move", to.clone()).await.is_err(), "one move at a time");
        // Still open.
        r.call("location.move_retry", json!({})).await.unwrap();
        tokio::time::sleep(Duration::from_millis(300)).await;
        until("it is still open", || async { r.stage().await == "open" }).await;
        let c = r.call("location.move_cancel", json!({})).await.unwrap();
        assert_eq!(c["cancelled"], true);
        let o = r.over().await;
        assert!(o.is_null(), "the person cancelled: nothing to tell ({o})");
        let a = r.call("attention", json!({})).await.unwrap();
        assert!(!a.to_string().contains("move_open"), "{a}");
        assert_eq!(files(&t.from()), had);
        assert!(!t.to().exists());
        t.assert_no_traces("cancelled");
        assert_eq!(chosen_location(&t.state()), Some(t.from()));
        // Again, and the file is closed this time.
        r.call("location.move", to).await.unwrap();
        until("it says so again", || async { r.stage().await == "open" }).await;
        drop(keep);
        set(false);
        r.call("location.move_retry", json!({})).await.unwrap();
        let o = r.over().await;
        assert_eq!(o["ok"], true, "{o}");
        assert_eq!(files(&t.to()), had);
        assert_eq!(t.cloud(), cloud);
        r.stop().await;
    }
}

/// Several files are open: Needs attention says how many and names them.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn several_open_files_are_counted_and_named() {
    let t = T::new("open-several", true);
    let r = t.in_use().await;
    let drive = r.d().engine.drives().unwrap().remove(0).display_name;
    let open = [
        t.from().join("my notes.txt"),
        t.from().join(&drive).join("e.txt"),
        t.from().join(&drive).join("docs").join("a.txt"),
    ];
    for p in &open {
        t.disk.set_writing(p, true);
    }
    r.call("location.move", json!({ "path": t.to() })).await.unwrap();
    until("it says that files are open", || async { r.stage().await == "open" }).await;
    let s = r.status().await;
    let files = s["move"]["files"].as_array().unwrap().clone();
    assert_eq!(files.len(), 3, "{s}");
    assert!(open.iter().all(|p| files.contains(&json!(p))), "{s}");
    let names: Vec<&str> = files
        .iter()
        .map(|f| Path::new(f.as_str().unwrap()).file_name().unwrap().to_str().unwrap())
        .collect();
    let a = r.call("attention", json!({})).await.unwrap();
    let item = a["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["kind"] == "move_open")
        .unwrap()
        .clone();
    assert_eq!(item["title"], "3 files are open in another program", "{a}");
    assert_eq!(
        item["text"],
        format!(
            "{}, {} and {}. Save and close them, then try again. Your folder is still at {}. Syncing stays paused until you try again or cancel.",
            names[0], names[1], names[2],
            t.from().display()
        ),
        "{a}"
    );
    r.call("location.move_cancel", json!({})).await.unwrap();
    r.over().await;
    r.stop().await;
}

fn hold_open(disk: &StubDisk, p: Option<&PathBuf>) {
    disk.set_open(p.map(PathBuf::as_path));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn refused_places_and_too_little_space_change_nothing() {
    let t = T::new("refused", true);
    let r = t.in_use().await;
    let had = files(&t.from());
    std::fs::create_dir_all(t.to()).unwrap();
    std::fs::write(t.to().join("theirs.txt"), "not ours").unwrap();
    for (path, why) in [
        (t.from().join("in it"), "inside"),
        (t.to(), "empty"),
        (PathBuf::from("no full path"), "full"),
    ] {
        for m in ["location.move_check", "location.move"] {
            let c = r.call(m, json!({ "path": path })).await.unwrap();
            assert_eq!((&c["ok"], &c["kind"]), (&json!(false), &json!("place")), "{c}");
            assert!(c["reason"].as_str().unwrap().contains(why), "{c}");
        }
    }
    std::fs::remove_file(t.to().join("theirs.txt")).unwrap();
    t.disk.set_free(5_000);
    let c = r.call("location.move", json!({ "path": t.to() })).await.unwrap();
    assert_eq!((&c["ok"], &c["kind"]), (&json!(false), &json!("space")), "{c}");
    assert_eq!(c["free"], 5_000);
    assert!(c["needed"].as_u64().unwrap() > 1_000_000_000, "{c}");
    assert!(r.status().await["move"].is_null());
    assert_eq!(files(&t.from()), had);
    r.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn files_the_recycle_bin_cannot_take_stay_and_are_named() {
    let t = T::new("left", true);
    let r = t.in_use().await;
    let had = files(&t.from());
    t.disk.bin_refuses(true);
    r.call("location.move", json!({ "path": t.to() })).await.unwrap();
    let o = r.over().await;
    assert_eq!(o["ok"], true, "{o}");
    let left = o["left"].as_array().unwrap();
    assert!(!left.is_empty() && left.iter().all(|l| l["why"] == "recycle"), "{o}");
    assert!(
        left.iter().any(|l| l["path"].as_str().unwrap().ends_with("a.txt")),
        "{o}"
    );
    assert_eq!(files(&t.to()), had);
    let old = files(&t.from());
    assert_eq!(old.len(), left.len(), "only those are left: {old:?}");
    r.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_failed_move_says_why_until_it_is_put_away() {
    let t = T::new("failed", true);
    let r = t.in_use().await;
    let had = files(&t.from());
    r.stop().await;
    std::fs::write(t.base.join("steps/fail-connect"), "").unwrap();
    let r = t.there();
    r.ready().await;
    r.call("location.move", json!({ "path": t.to() })).await.unwrap();
    let o = r.over().await;
    assert_eq!(o["ok"], false, "{o}");
    assert_eq!(o["seen"], false, "{o}");
    assert_eq!(files(&t.from()), had);
    assert!(!t.to().exists());
    t.assert_no_traces("failed");
    let a = r.call("attention", json!({})).await.unwrap();
    let item = &a["items"][0];
    assert_eq!(item["kind"], "move", "{a}");
    assert_eq!(item["title"], "The Arborclone folder could not be moved", "{a}");
    assert!(
        item["text"].as_str().unwrap().contains(&t.from().display().to_string()),
        "{a}"
    );
    // Its dialog was shown: still in the list.
    r.call("location.move_seen", json!({})).await.unwrap();
    assert_eq!(r.call("status", json!({})).await.unwrap()["move_result"]["seen"], true);
    let a = r.call("attention", json!({})).await.unwrap();
    assert_eq!(a["items"][0]["kind"], "move", "{a}");
    r.call("attention.dismiss", json!({ "key": a["items"][0]["key"] }))
        .await
        .unwrap();
    let a = r.call("attention", json!({})).await.unwrap();
    assert!(
        !a["items"].as_array().unwrap().iter().any(|i| i["kind"] == "move"),
        "{a}"
    );
    r.stop().await;
}

/// The service ends at `step` of a move, as in a crash, and is started
/// again. `moved`: whether the move is finished then, or undone.
async fn cut_off(t: T, step: &str, other: bool, moved: bool, fail: bool) {
    let what = format!("{step}, {}", if other { "another disk" } else { "same disk" });
    let r = t.in_use().await;
    r.stop().await;
    let (cloud, had, records) = (t.cloud(), files(&t.from()), t.records());
    let stop = t.base.join("steps").join(format!("stop-{step}"));
    std::fs::write(&stop, "").unwrap();
    if fail {
        std::fs::write(t.base.join("steps/fail-connect"), "").unwrap();
    }
    let mut r = t.there();
    r.ready().await;
    r.move_and_end(&t.to()).await;
    // Every byte is in the old folder or in the new one.
    let (a, b) = (files(&t.from()), files(&t.to()));
    let recycled: Vec<Vec<u8>> = files(&t.state().join("recycle")).into_values().collect();
    for (p, c) in had.iter().filter(|(p, _)| !p.ends_with(".sclstub")) {
        assert!(
            a.get(p) == Some(c) || b.get(p) == Some(c) || recycled.contains(c),
            "{what}: {p} is nowhere"
        );
    }
    std::fs::remove_file(&stop).unwrap();
    let r = t.there();
    let o = r.over().await;
    r.stop().await;
    let (at, not) = if moved { (t.to(), t.from()) } else { (t.from(), t.to()) };
    assert_eq!(files(&at), had, "{what}: everything is there");
    assert!(!not.exists(), "{what}: {} is gone", not.display());
    assert_eq!(chosen_location(&t.state()), Some(at.clone()), "{what}");
    assert_eq!(o["ok"], moved, "{what}: {o}");
    if !moved && !fail {
        assert!(o["why"].as_str().unwrap().contains("restarted"), "{what}: {o}");
    }
    assert_eq!(t.cloud(), cloud, "{what}: no cloud was changed");
    assert_eq!(t.records(), records, "{what}: the records are as before");
    t.assert_no_traces(&what);
    // And nothing is taken for deleted when syncing goes on.
    let r = t.there();
    r.ready().await;
    r.call("drive.resume", json!({ "drive_id": 1 })).await.unwrap();
    until("the edit is uploaded", || async {
        t.cloud()["docs/a.txt"] == b"edited, not uploaded"
    })
    .await;
    tokio::time::sleep(WAIT).await;
    let mut now = t.cloud();
    now.insert("docs/a.txt".into(), cloud["docs/a.txt"].clone());
    assert_eq!(now, cloud, "{what}: nothing else changed in the cloud");
    r.stop().await;
}

/// A few at a time: each is a service of its own, started four times.
async fn cut_off_at(steps: &'static [(&'static str, bool)], other: bool, fail: bool) {
    let mut left = steps.iter();
    let mut set = tokio::task::JoinSet::new();
    loop {
        while set.len() < 4 {
            let Some((step, moved)) = left.next() else { break };
            // Made here: its folder goes when the thread that made it ends,
            // and one of the runtime's own may end in the middle.
            let t = T::new(&format!("cut-{step}-{}", if other { "o" } else { "s" }), other);
            set.spawn(cut_off(t, step, other, *moved, fail));
        }
        match set.join_next().await {
            Some(r) => r.unwrap(),
            None => break,
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cut_off_anywhere_on_the_same_disk_it_is_undone_or_finished() {
    cut_off_at(
        &[
            ("recorded", false),
            ("waited", false),
            ("switching", false),
            ("renamed", true),
            ("settling", true),
            ("started", true),
            ("settled", true),
            ("cleared", true),
            ("result", true),
        ],
        false,
        false,
    )
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cut_off_anywhere_on_the_way_to_another_disk_it_is_undone_or_finished() {
    cut_off_at(
        &[
            ("recorded", false),
            ("waited", false),
            ("copying", false),
            ("checking", false),
            ("switching", false),
            ("disconnected", false),
            ("listed", false),
            ("renamed", true),
            ("settling", true),
            ("started", true),
            ("settled", true),
            ("cleared", true),
            ("result", true),
        ],
        true,
        false,
    )
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cut_off_while_going_back_it_goes_back() {
    cut_off_at(&[("undoing", false)], true, true).await;
    cut_off_at(&[("undoing", false)], false, true).await;
}

/// A virus scanner or the search index looks at a file that was just
/// written. To a service that starts again after a crash it is no other
/// service: one that only reads is no hindrance, any other is waited for.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_program_that_looks_at_the_lock_for_a_moment_is_no_other_service() {
    let t = T::new("looked-at", false);
    let r = t.in_use().await;
    r.stop().await;
    let had = files(&t.from());
    let stop = t.base.join("steps/stop-waited");
    std::fs::write(&stop, "").unwrap();
    let mut r = t.there();
    r.ready().await;
    r.move_and_end(&t.to()).await;
    std::fs::remove_file(&stop).unwrap();
    use std::os::windows::fs::OpenOptionsExt;
    let lock = t.state().join("move.lock");
    let nobody_else = std::fs::OpenOptions::new().read(true).share_mode(0).open(&lock);
    let mut r = t.there();
    // As long as nobody else may open it, the service neither ends nor goes on.
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(r.child.try_wait().unwrap().is_none(), "the service ended\n{}", r.told());
    assert!(arborclone_core::moving::record_file(&t.state()).exists());
    drop(nobody_else.unwrap());
    assert_eq!(r.over().await["ok"], false);
    r.stop().await;
    // One that lets others write reads all the time.
    std::fs::write(&stop, "").unwrap();
    let mut r = t.there();
    r.ready().await;
    r.move_and_end(&t.to()).await;
    std::fs::remove_file(&stop).unwrap();
    let reads = std::fs::File::open(&lock).unwrap();
    let r = t.there();
    assert_eq!(r.over().await["ok"], false);
    drop(reads);
    r.stop().await;
    assert_eq!(files(&t.from()), had);
    assert!(!t.to().exists());
    t.assert_no_traces("looked at");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cancel_while_copying_and_a_second_service_changes_nothing() {
    let t = T::new("second", true);
    let r = t.in_use().await;
    r.stop().await;
    let had = files(&t.from());
    let wait = t.base.join("steps/wait-copying");
    std::fs::write(&wait, "").unwrap();
    let r = t.there();
    r.ready().await;
    r.call("location.move", json!({ "path": t.to() })).await.unwrap();
    until("it copies", || async { t.base.join("steps/at-copying").exists() }).await;
    let s = r.call("status", json!({})).await.unwrap();
    assert_eq!(s["move"]["stage"], "copying", "{s}");
    // Another start sees the move under way and ends, without a touch.
    let mut second = t.there();
    second.ended().await;
    assert!(arborclone_core::moving::record_file(&t.state()).exists());
    assert!(!r.call("status", json!({})).await.unwrap()["move"].is_null());
    r.call("location.move_cancel", json!({})).await.unwrap();
    std::fs::remove_file(&wait).unwrap();
    assert!(r.over().await.is_null());
    assert_eq!(files(&t.from()), had);
    assert!(!t.to().exists());
    t.assert_no_traces("cancelled");
    r.stop().await;
}

/// Rewrites `p` again and again, as a program that saves all the time does,
/// until told to stop; the last text it wrote.
fn keep_writing(p: PathBuf) -> (Arc<std::sync::atomic::AtomicBool>, std::thread::JoinHandle<String>) {
    let on = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let go = on.clone();
    let t = std::thread::spawn(move || {
        let mut last = String::new();
        for n in 0u64.. {
            if !go.load(std::sync::atomic::Ordering::SeqCst) {
                break;
            }
            let text = format!("saved {n}");
            if std::fs::write(&p, &text).is_ok() {
                last = text;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        last
    });
    (on, t)
}

/// A program that saves a file without end, never found open: the move
/// says which file, instead of looking again for ever or going on without
/// it. The file would then look deleted here, and go to the Trash.
///
/// One look that finds nothing changed is enough for the move to go on, and
/// on any system a look can fall between two saves (CI on macOS and Linux,
/// 25 Dec). What was saved is checked for that too; but the file has to be
/// named in one of a few tries.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_file_that_keeps_changing_is_named_and_never_left_out() {
    for step in ["checking", "disconnected"] {
        let mut tries = 1;
        while !named_while_it_changes(step, tries).await {
            assert!(tries < 5, "{step}: never named in {tries} tries");
            tries += 1;
        }
    }
}

/// One move with a program that saves a file all the time from `step` on.
/// `false`: a look fell between two saves, and the move went on, with
/// nothing lost.
async fn named_while_it_changes(step: &str, n: u32) -> bool {
    let t = T::new(&format!("changing-{step}-{n}"), true);
    let r = t.in_use().await;
    let name = r.d().engine.drives().unwrap()[0].display_name.clone();
    r.stop().await;
    let cloud = t.cloud();
    let wait = t.base.join("steps").join(format!("wait-{step}"));
    std::fs::write(&wait, "").unwrap();
    let r = t.there();
    r.ready().await;
    r.call("location.move", json!({ "path": t.to() })).await.unwrap();
    until("it gets there", || async {
        t.base.join("steps").join(format!("at-{step}")).exists()
    })
    .await;
    // Synced, and now being changed.
    let file = t.from().join(&name).join("e.txt");
    let (on, writer) = keep_writing(file.clone());
    std::fs::remove_file(&wait).unwrap();
    until("it names the file, or is over", || async {
        matches!(r.call("status", json!({})).await, Ok(s)
            if s["move"]["stage"] == "open" || (s["move"].is_null() && !s["move_result"].is_null()))
    })
    .await;
    let s = r.call("status", json!({})).await.unwrap();
    let named = s["move"]["stage"] == "open";
    if named {
        assert_eq!(s["move"]["files"], json!([file]), "{step}: {s}");
        assert_eq!(s["move"]["changing"], true, "{step}: {s}");
        assert_eq!(s["move"]["can_cancel"], true, "{step}: {s}");
        let a = r.call("attention", json!({})).await.unwrap();
        assert!(a.to_string().contains("A file keeps changing"), "{step}: {a}");
    }
    on.store(false, std::sync::atomic::Ordering::SeqCst);
    let last = writer.join().unwrap();
    if named {
        r.call("location.move_retry", json!({})).await.unwrap();
    }
    let o = r.over().await;
    assert_eq!(o["ok"], true, "{step}: {o}");
    let now = std::fs::read_to_string(t.to().join(&name).join("e.txt")).unwrap();
    let old = if file.exists() { "there" } else { "gone" };
    println!("{step}, try {n}: named {named}, moved as \"{now}\", last \"{last}\", the old file is {old}");
    if named || !file.exists() {
        assert!(o["left"].as_array().unwrap().is_empty(), "{step}: {o}");
        assert_eq!(now, last, "{step}: as last saved");
    } else {
        // Saved on after the switch: that stays in the old folder, and is said.
        assert!(
            now.starts_with("saved "),
            "{step}: whole, as it was saved once: {now:?}"
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), last, "{step}: as last saved");
        let left = o["left"].as_array().unwrap();
        assert!(left.len() == 1 && left[0]["why"] == "changed", "{step}: {o}");
        assert!(left[0]["path"].as_str().unwrap().ends_with("e.txt"), "{step}: {o}");
    }
    tokio::time::sleep(WAIT).await;
    let trash = r.call("trash.list", json!({})).await.unwrap();
    assert_eq!(
        trash.as_array().unwrap().len(),
        1,
        "{step}: only what was there: {trash}"
    );
    assert_eq!(t.cloud(), cloud, "{step}");
    r.stop().await;
    named
}

/// What a crash left of the move's own files goes at the next start.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn files_of_a_move_that_is_over_go_at_the_next_start() {
    let t = T::new("rest", true);
    for f in ["move-files.jsonl", "state-before-move.db"] {
        std::fs::write(t.state().join(f), "").unwrap();
    }
    let r = t.in_use().await;
    r.stop().await;
    t.assert_no_traces("over");
}

/// The new folder's disk goes away while the running service finishes the
/// move: that is said, and the folder is connected anew when it is back.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_new_disk_gone_while_finishing_is_said_and_waited_for() {
    let t = T::new("gone-meanwhile", true);
    let r = t.in_use().await;
    r.stop().await;
    let (cloud, had) = (t.cloud(), files(&t.from()));
    let wait = t.base.join("steps/wait-started");
    std::fs::write(&wait, "").unwrap();
    let r = t.there();
    r.ready().await;
    r.call("location.move", json!({ "path": t.to() })).await.unwrap();
    until("it finishes", || async { t.base.join("steps/at-started").exists() }).await;
    std::fs::rename(t.base.join("new place"), t.base.join("unplugged")).unwrap();
    std::fs::remove_file(&wait).unwrap();
    until("it says that the folder is away", || async {
        matches!(r.call("status", json!({})).await,
            Ok(s) if s["folder_missing"]["path"] == json!(t.to()) && s["move"].is_null())
    })
    .await;
    let old = files(&t.from());
    for (p, c) in had.iter().filter(|(p, _)| !p.ends_with(".sclstub")) {
        assert_eq!(old.get(p), Some(c), "{p} stays in the old folder");
    }
    std::fs::remove_file(t.base.join("steps/at-started")).unwrap();
    std::fs::rename(t.base.join("unplugged"), t.base.join("new place")).unwrap();
    until("the move is finished", || async {
        matches!(r.call("status", json!({})).await, Ok(s) if s["move_result"]["ok"] == true)
    })
    .await;
    assert_eq!(files(&t.to()), had);
    assert!(!t.from().exists());
    assert_eq!(t.cloud(), cloud);
    t.assert_no_traces("finished");
    r.stop().await;
}

/// Going back on the same disk, and something was made at the old place
/// meanwhile. An empty folder gives way. Anything else is never replaced;
/// the service waits, without starting again and again, and a new folder
/// can be chosen.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn going_back_to_a_place_that_was_taken() {
    for theirs in [false, true] {
        let t = T::new(if theirs { "taken" } else { "taken-empty" }, false);
        let r = t.in_use().await;
        r.stop().await;
        let had = files(&t.from());
        for f in ["fail-connect", "stop-undoing"] {
            std::fs::write(t.base.join("steps").join(f), "").unwrap();
        }
        let mut r = t.there();
        r.ready().await;
        r.move_and_end(&t.to()).await;
        assert!(t.to().exists() && !t.from().exists());
        std::fs::create_dir(t.from()).unwrap();
        if theirs {
            std::fs::write(t.from().join("theirs.txt"), "not ours").unwrap();
        }
        std::fs::remove_file(t.base.join("steps/stop-undoing")).unwrap();
        let r = t.there();
        if !theirs {
            let o = r.over().await;
            assert_eq!(o["ok"], false, "{o}");
            assert_eq!(files(&t.from()), had);
            assert!(!t.to().exists());
            r.stop().await;
            continue;
        }
        r.ready().await;
        let s = r.call("status", json!({})).await.unwrap();
        assert_eq!(s["folder_missing"]["path"], json!(t.from()), "{s}");
        // One start is one line in its log.
        assert!(!arborclone_daemon::mover::worth_another_start(&t.state()));
        let at = t.base.join("another place").join("Arborclone");
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        let c = r
            .call("folder.start_new", json!({ "path": at, "confirm": true }))
            .await
            .unwrap();
        assert_eq!(c["ok"], true, "{c}");
        until("it starts on the new folder", || async {
            matches!(r.call("status", json!({})).await,
                Ok(s) if s["folder_missing"].is_null() && s["move"].is_null() && s["sync_root"] == json!(at))
        })
        .await;
        assert_eq!(files(&t.to()), had, "nothing is touched");
        assert_eq!(std::fs::read(t.from().join("theirs.txt")).unwrap(), b"not ours");
        r.stop().await;
    }
}

/// The new folder's disk goes away in the middle of finishing: everything
/// waits for it, and nothing of the old folder is deleted.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_new_disk_gone_after_the_switch_is_waited_for() {
    let t = T::new("gone", true);
    let r = t.in_use().await;
    r.stop().await;
    let (cloud, had) = (t.cloud(), files(&t.from()));
    let stop = t.base.join("steps/stop-started");
    std::fs::write(&stop, "").unwrap();
    let mut r = t.there();
    r.ready().await;
    r.move_and_end(&t.to()).await;
    std::fs::remove_file(&stop).unwrap();
    std::fs::rename(t.base.join("new place"), t.base.join("unplugged")).unwrap();
    let r = t.there();
    r.ready().await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    let s = r.call("status", json!({})).await.unwrap();
    assert_eq!(s["folder_missing"]["path"], json!(t.to()), "{s}");
    assert!(s["move"].is_null(), "{s}");
    let old = files(&t.from());
    for (p, c) in had.iter().filter(|(p, _)| !p.ends_with(".sclstub")) {
        assert_eq!(old.get(p), Some(c), "{p} stays in the old folder");
    }
    std::fs::rename(t.base.join("unplugged"), t.base.join("new place")).unwrap();
    until("the move is finished", || async {
        matches!(r.call("status", json!({})).await, Ok(s) if s["move_result"]["ok"] == true)
    })
    .await;
    assert_eq!(files(&t.to()), had);
    assert!(!t.from().exists());
    assert_eq!(t.cloud(), cloud);
    r.stop().await;
}

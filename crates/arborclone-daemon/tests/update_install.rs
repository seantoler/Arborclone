//! "Update now" (docs/plans/updater.md) from the click to the answer: the
//! real service and the real helper, with a stand-in for GitHub on this
//! computer and one for the installer and the program's folder. Nothing is
//! published, nothing is installed, and no test asks the real GitHub. The
//! check of a real signature is in `update_signature.rs`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{bail, Result};
use arborclone_core::engine::progress::Direction;
use arborclone_core::RelPath;
use arborclone_daemon::update::job::{self, How, Installed, Job, Machine, Ran, StillAtWork};
use arborclone_daemon::update::WEEK_MS;
use arborclone_daemon::{Config, Daemon, ProviderKind};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const OLD: &str = env!("CARGO_PKG_VERSION");
const NEW: &str = "99.0.0-alpha.1";
const SETUP: &str = "Arborclone-99.0.0-alpha.1-windows-x64-setup.exe";

fn sha(b: &[u8]) -> String {
    job::hex(&Sha256::digest(b))
}

// ------------------------------------------------------ GitHub's stand-in

#[derive(Clone)]
enum Answer {
    Body(Vec<u8>),
    Status(u16),
    To(String),
    /// Says it has this many bytes, sends these, and closes.
    Cut(usize, Vec<u8>),
    /// Sends these and then nothing more.
    Silent(usize, Vec<u8>),
}

#[derive(Clone)]
struct GitHub {
    at: String,
    pages: Arc<Mutex<HashMap<String, Answer>>>,
    seen: Arc<Mutex<Vec<String>>>,
}

impl GitHub {
    async fn new() -> Self {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let g = GitHub {
            at: format!("http://{}", l.local_addr().unwrap()),
            pages: Default::default(),
            seen: Default::default(),
        };
        let (pages, seen) = (g.pages.clone(), g.seen.clone());
        tokio::spawn(async move {
            loop {
                let Ok((mut c, _)) = l.accept().await else { return };
                let (pages, seen) = (pages.clone(), seen.clone());
                tokio::spawn(async move {
                    let mut buf = Vec::new();
                    let mut b = [0u8; 4096];
                    while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                        match c.read(&mut b).await {
                            Ok(n) if n > 0 => buf.extend_from_slice(&b[..n]),
                            _ => return,
                        }
                    }
                    let text = String::from_utf8_lossy(&buf).to_string();
                    let path = text.split(' ').nth(1).unwrap_or("").to_string();
                    seen.lock().unwrap().push(path.clone());
                    let a = pages.lock().unwrap().get(&path).cloned().unwrap_or(Answer::Status(404));
                    let head = |status: u16, len: usize, more: &str| {
                        format!("HTTP/1.1 {status} X\r\nContent-Length: {len}\r\n{more}Connection: close\r\n\r\n")
                    };
                    let (head, body, wait) = match a {
                        Answer::Body(b) => (head(200, b.len(), ""), b, false),
                        Answer::Status(s) => (head(s, 0, ""), vec![], false),
                        Answer::To(u) => (head(302, 0, &format!("Location: {u}\r\n")), vec![], false),
                        Answer::Cut(len, b) => (head(200, len, ""), b, false),
                        Answer::Silent(len, b) => (head(200, len, ""), b, true),
                    };
                    let _ = c.write_all(head.as_bytes()).await;
                    let _ = c.write_all(&body).await;
                    let _ = c.flush().await;
                    if wait {
                        tokio::time::sleep(Duration::from_secs(60)).await;
                    }
                });
            }
        });
        g
    }
    fn list_url(&self) -> String {
        format!("{}/repos/x/y/releases", self.at)
    }
    fn file(&self, name: &str) -> String {
        format!("{}/files/v{NEW}/{name}", self.at)
    }
    fn put(&self, path: &str, a: Answer) {
        self.pages.lock().unwrap().insert(path.into(), a);
    }
    /// The release as the workflow publishes it.
    fn release(&self, setup: &[u8]) -> Value {
        json!({
            "tag_name": format!("v{NEW}"),
            "html_url": format!("https://github.com/seantoler/Arborclone/releases/tag/v{NEW}"),
            "prerelease": true,
            "draft": false,
            "assets": [
                {"name": SETUP, "size": setup.len(), "digest": format!("sha256:{}", sha(setup)),
                 "browser_download_url": self.file(SETUP)},
                {"name": format!("{SETUP}.sha256"), "size": 113,
                 "browser_download_url": self.file(&format!("{SETUP}.sha256"))},
            ],
        })
    }
    fn publish(&self, setup: &[u8]) {
        self.list(self.release(setup));
        self.setup(Answer::Body(setup.to_vec()));
        self.sum(&format!("{}  {SETUP}\n", sha(setup)));
    }
    fn list(&self, release: Value) {
        self.put(
            "/repos/x/y/releases",
            Answer::Body(serde_json::to_vec(&json!([release])).unwrap()),
        );
    }
    fn setup(&self, a: Answer) {
        self.put(&format!("/files/v{NEW}/{SETUP}"), a);
    }
    fn sum(&self, text: &str) {
        self.put(
            &format!("/files/v{NEW}/{SETUP}.sha256"),
            Answer::Body(text.as_bytes().to_vec()),
        );
    }
    fn asked_for_files(&self) -> usize {
        self.seen
            .lock()
            .unwrap()
            .iter()
            .filter(|p| p.starts_with("/files/"))
            .count()
    }
}

// ------------------------------------------- the computer's stand-in

#[derive(Debug, Clone, Copy, PartialEq)]
enum Act {
    /// Every file replaced by the new version's.
    Install,
    /// Gives up before it has replaced anything.
    GiveUp,
    /// Stopped after it laid its files ready.
    StopWhileStaging,
    /// Stopped after rclone was replaced, its old file still beside it.
    StopHalfway,
    /// The same, with no old file to go back to.
    BreakRclone,
    /// Windows asks, and the answer is no.
    Refuse,
}

#[derive(Debug)]
struct Pc {
    dir: PathBuf,
    installed: AtomicBool,
    act: Mutex<Act>,
    /// Why the check refuses the installer.
    refuses: Mutex<Option<String>>,
    /// The installer (and with it the helper) stays at work while this is on.
    busy: AtomicBool,
    /// The helper is stopped in the middle, without an answer.
    kill: AtomicBool,
    calls: Mutex<Vec<String>>,
}

impl Pc {
    fn new(base: &Path) -> Arc<Pc> {
        let dir = base.join("Programs");
        std::fs::create_dir_all(dir.join("licenses")).unwrap();
        for f in [&job::program_name(), "rclone.exe", "uninstall.exe", "licenses/MIT.txt"] {
            std::fs::write(dir.join(f), format!("{f} {OLD}")).unwrap();
        }
        Arc::new(Pc {
            dir,
            installed: AtomicBool::new(true),
            act: Mutex::new(Act::Install),
            refuses: Default::default(),
            busy: Default::default(),
            kill: Default::default(),
            calls: Default::default(),
        })
    }
    fn call(&self, s: &str) {
        self.calls.lock().unwrap().push(s.into());
    }
    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.dir.join(name), format!("{name} {text}")).unwrap();
    }
}

/// The machine is shared with the helper's thread.
#[derive(Debug, Clone)]
struct Shared(Arc<Pc>);

impl Machine for Shared {
    fn installed(&self) -> Option<Installed> {
        self.0.installed.load(SeqCst).then(|| Installed {
            dir: self.0.dir.clone(),
            everyone: *self.0.act.lock().unwrap() == Act::Refuse,
        })
    }
    fn checked(&self, setup: &Path, version: &str, run: &mut dyn FnMut() -> Result<Ran>) -> Result<Ran> {
        assert_eq!(version, NEW);
        assert_eq!(setup.file_name().unwrap(), SETUP);
        assert_eq!(
            std::fs::read_dir(setup.parent().unwrap()).unwrap().count(),
            1,
            "nothing else is in the installer's folder"
        );
        self.0.call("check");
        if let Some(why) = &*self.0.refuses.lock().unwrap() {
            bail!("{why}");
        }
        run()
    }
    fn start_helper(&self, folder: &Path) -> Result<StillAtWork> {
        self.0.call("helper");
        let (me, folder) = (self.clone(), folder.to_path_buf());
        let t = std::thread::spawn(move || {
            // A killed helper has no last words.
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job::help(&folder, &me, OLD)));
        });
        Ok(Box::new(move || !t.is_finished()))
    }
    fn run_installer(&self, _: &Path, everyone: bool) -> Result<Ran> {
        let act = *self.0.act.lock().unwrap();
        self.0.call(if everyone { "install for everyone" } else { "install" });
        while self.0.busy.load(SeqCst) {
            std::thread::sleep(Duration::from_millis(10));
        }
        let pc = &self.0;
        match act {
            Act::Install => {
                for f in ["rclone.exe", "uninstall.exe", "licenses/MIT.txt", &job::program_name()] {
                    pc.write(f, NEW);
                }
            }
            Act::GiveUp => return Ok(Ran::Exited(2)),
            Act::StopWhileStaging => {
                std::fs::write(pc.dir.join(format!("rclone.exe{}", job::NEW)), NEW).unwrap();
                std::fs::write(pc.dir.join(format!("{}{}", job::program_name(), job::NEW)), "half").unwrap();
            }
            Act::StopHalfway => {
                let old = format!("rclone.exe{}", job::OLD);
                std::fs::rename(pc.dir.join("rclone.exe"), pc.dir.join(old)).unwrap();
                pc.write("rclone.exe", NEW);
                std::fs::write(pc.dir.join(format!("{}{}", job::program_name(), job::NEW)), NEW).unwrap();
            }
            Act::BreakRclone => pc.write("rclone.exe", NEW),
            Act::Refuse => return Ok(Ran::Refused),
        }
        if self.0.kill.load(SeqCst) {
            panic!("the helper is killed");
        }
        Ok(Ran::Exited(if act == Act::Install { 0 } else { 1 }))
    }
    fn version_of(&self, exe: &Path) -> Option<String> {
        let t = std::fs::read_to_string(exe).ok()?;
        t.rsplit(' ').next().map(str::to_string)
    }
    fn open_again(&self, dir: &Path) -> Result<()> {
        assert_eq!(dir, self.0.dir);
        self.0.call("open");
        Ok(())
    }
    fn free_bytes(&self, _: &Path) -> Option<u64> {
        Some(1 << 40)
    }
}

// ---------------------------------------------------------- the service

struct Test {
    base: PathBuf,
    git: GitHub,
    pc: Arc<Pc>,
    d: Arc<Daemon>,
}

fn config(base: &Path, git: &GitHub, pc: &Arc<Pc>) -> Config {
    let mut c = Config::from_env();
    c.state_dir = base.join("state");
    c.sync_root = base.join("home").join("Arborclone");
    let tag = base.file_name().unwrap().to_string_lossy();
    c.socket = if cfg!(windows) {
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
    c.update_url = Some(git.list_url());
    c.update_silence = Some(Duration::from_millis(700));
    c.update_on = Some(Arc::new(Shared(pc.clone())));
    c
}

async fn call(d: &Arc<Daemon>, m: &str, p: Value) -> Result<Value> {
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    d.dispatch(m, p, tx).await
}

/// Look at every drive's folder now.
async fn scan(d: &Arc<Daemon>) {
    let e = d.engine.clone();
    tokio::task::spawn_blocking(move || {
        for drive in e.drives().unwrap() {
            e.scan_drive(drive.id).unwrap();
        }
    })
    .await
    .unwrap();
}

const INSTALLER: &[u8] = b"MZ, and the rest of an installer";

impl Test {
    /// A drive with a cloud in a folder here, a newer version published,
    /// and the check for it made.
    async fn new(name: &str) -> Test {
        let base =
            std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("up-{name}-{}", std::process::id()));
        arborclone_testdir::removed_at_the_end(base.clone());
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("cloud")).unwrap();
        std::fs::write(
            base.join("rclone.conf"),
            format!("[drime]\ntype = alias\nremote = {}\n", base.join("cloud").display()),
        )
        .unwrap();
        let git = GitHub::new().await;
        git.publish(INSTALLER);
        let pc = Pc::new(&base);
        let d = Daemon::start(config(&base, &git, &pc)).await.unwrap();
        call(&d, "drive.connect", json!({"remote": "drime", "root_path": ""}))
            .await
            .unwrap();
        call(&d, "update.check", json!({})).await.unwrap();
        Test { base, git, pc, d }
    }
    async fn status(&self) -> Value {
        call(&self.d, "status", json!({})).await.unwrap()
    }
    async fn card(&self) -> Value {
        self.status().await["update"].clone()
    }
    async fn click(&self) {
        call(&self.d, "update.install", json!({ "version": NEW }))
            .await
            .unwrap();
    }
    async fn until(&self, state: &str) -> Value {
        let t = Instant::now();
        loop {
            let c = self.card().await;
            if c["state"] == state {
                return c;
            }
            assert!(t.elapsed() < Duration::from_secs(30), "not \"{state}\" but {c}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
    fn update_folder(&self) -> PathBuf {
        job::folder(&self.base.join("state"))
    }
    /// The service ends, and another one starts on the same data.
    async fn start_again(&mut self) {
        self.d.shutdown();
        self.d = Daemon::start(config(&self.base, &self.git, &self.pc)).await.unwrap();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nothing_is_downloaded_or_installed_without_a_click() {
    let t = Test::new("click").await;
    let c = t.card().await;
    assert_eq!(c["state"], "ready");
    assert_eq!(c["version"], NEW);
    assert_eq!(t.status().await["update_can"], json!(true));
    // Told of, looked at, checked again: still nothing.
    call(&t.d, "update.check", json!({})).await.unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(t.git.asked_for_files(), 0);
    assert_eq!(t.pc.calls(), Vec::<String>::new());
    assert!(!t.update_folder().exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_click_downloads_checks_installs_and_says_so_once() {
    let mut t = Test::new("done").await;
    t.click().await;
    // A second click changes nothing.
    t.click().await;
    let c = t.until("done").await;
    assert_eq!(c["version"], NEW);
    assert_eq!(
        c["url"],
        format!("https://github.com/seantoler/Arborclone/releases/tag/v{NEW}")
    );
    // Checked by the service, and once more by the helper right before.
    assert_eq!(t.pc.calls(), ["check", "helper", "check", "install", "open"]);
    assert!(!t.d.engine.moving(), "syncing goes on");
    // Still there at the next start, until it was seen.
    t.start_again().await;
    assert_eq!(t.card().await["state"], "done");
    assert!(!t.update_folder().exists(), "nothing of the update is left");
    call(&t.d, "update.later", json!({ "version": NEW })).await.unwrap();
    assert_ne!(t.card().await["state"], "done");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn running_uploads_finish_first_and_cancel_works_until_then() {
    let t = Test::new("uploads").await;
    let id = t.d.engine.drives().unwrap()[0].id;
    let start = |name: &str, d| {
        t.d.engine
            .transfers
            .start(id, "Drime", &RelPath::new(name).unwrap(), d, 1000, None)
    };
    let (one, two) = (start("a.m4b", Direction::Upload), start("b.m4b", Direction::Upload));
    let down = start("c.m4b", Direction::Download);
    t.click().await;
    let c = t.until("waiting").await;
    assert_eq!((&c["uploads"], &c["downloads"]), (&json!(2), &json!(1)));
    assert!(t.d.engine.moving(), "nothing new begins");
    // Neither does a move of the folder, or anything else that acts.
    let to = t.base.join("elsewhere");
    let e = call(&t.d, "location.move", json!({ "path": to })).await.unwrap_err();
    assert!(e.to_string().contains("being updated"), "{e}");
    one.finished();
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(t.card().await["uploads"], 1);
    assert_eq!(t.git.asked_for_files(), 0, "the download waits too");
    // Cancel: as before the click.
    let r = call(&t.d, "update.cancel", json!({})).await.unwrap();
    assert_eq!(r["cancelled"], json!(true));
    t.until("ready").await;
    assert!(!t.d.engine.moving());
    assert_eq!(t.pc.calls(), Vec::<String>::new());
    // Once more: it goes on by itself when all are done, and is too far to
    // cancel then.
    t.pc.busy.store(true, SeqCst);
    t.click().await;
    t.until("waiting").await;
    two.finished();
    down.finished();
    t.until("installing").await;
    let r = call(&t.d, "update.cancel", json!({})).await.unwrap();
    assert_eq!(r["cancelled"], json!(false));
    t.pc.busy.store(false, SeqCst);
    t.until("done").await;
}

/// A file saved while the update is on is uploaded afterward, also when the
/// service was closed by the installer before it could look at it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_file_not_uploaded_yet_is_uploaded_after_the_update() {
    let mut t = Test::new("saved").await;
    let folder = PathBuf::from(
        t.d.engine
            .provider
            .content_path(&t.d.engine.drives().unwrap()[0], &RelPath::root()),
    );
    // Known, and waiting for its turn.
    std::fs::write(folder.join("before.txt"), "saved before").unwrap();
    scan(&t.d).await;
    t.pc.busy.store(true, SeqCst);
    t.click().await;
    t.until("installing").await;
    std::fs::write(folder.join("meanwhile.txt"), "saved meanwhile").unwrap();
    t.d.engine.run_until_idle(true, 5).await.unwrap();
    assert!(!t.base.join("cloud/before.txt").exists(), "nothing begins now");
    // The installer closes the service.
    t.d.shutdown();
    t.pc.busy.store(false, SeqCst);
    t.start_again().await;
    t.until("done").await;
    scan(&t.d).await;
    t.d.engine.run_until_idle(true, 10).await.unwrap();
    for (f, text) in [("before.txt", "saved before"), ("meanwhile.txt", "saved meanwhile")] {
        assert_eq!(std::fs::read_to_string(t.base.join("cloud").join(f)).unwrap(), text);
        assert_eq!(std::fs::read_to_string(folder.join(f)).unwrap(), text);
    }
}

/// Each of these ends before any installer is started, with everything as
/// it was, and the card says so.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_is_not_exactly_our_published_installer_is_never_started() {
    let t = Test::new("refused").await;
    let before = job::program_files(&t.pc.dir).unwrap();
    let other = GitHub::new().await;
    other.publish(INSTALLER);
    let n = INSTALLER.len();
    type Change = Box<dyn Fn(&GitHub)>;
    let edit = |f: fn(&mut Value, &GitHub)| -> Change {
        Box::new(move |g: &GitHub| {
            let mut r = g.release(INSTALLER);
            f(&mut r, g);
            g.list(r);
        })
    };
    let away = other.file(SETUP);
    let cases: Vec<(&str, Change)> = vec![
        ("a draft", edit(|r, _| r["draft"] = json!(true))),
        ("another release", edit(|r, _| r["tag_name"] = json!("v98.0.0"))),
        (
            "no installer in it",
            edit(|r, _| r["assets"][0]["name"] = json!("Other.exe")),
        ),
        (
            "an installer that is somewhere else",
            edit(|r, _| r["assets"][0]["browser_download_url"] = json!("http://127.0.0.1:9/files/x.exe")),
        ),
        (
            "an installer of another release",
            edit(|r, g| {
                r["assets"][0]["browser_download_url"] = json!(g.file(SETUP).replace(NEW, "0.0.1"));
            }),
        ),
        (
            "no checksum file",
            edit(|r, _| r["assets"][1]["name"] = json!("x.sha256")),
        ),
        (
            "GitHub's own checksum is another",
            edit(|r, _| r["assets"][0]["digest"] = json!(format!("sha256:{}", "0".repeat(64)))),
        ),
        (
            "a far too large one",
            edit(|r, _| r["assets"][0]["size"] = json!(5u64 << 30)),
        ),
        (
            "the published checksum is another",
            Box::new(|g| g.sum(&format!("{}  {SETUP}\n", "0".repeat(64)))),
        ),
        (
            "the published checksum is another file's",
            Box::new(|g| g.sum(&format!("{}  Other.exe\n", sha(INSTALLER)))),
        ),
        ("an unreadable checksum", Box::new(|g| g.sum("<html>"))),
        (
            "other bytes of the same length",
            Box::new(move |g| g.setup(Answer::Body(vec![b'x'; n]))),
        ),
        (
            "more bytes than announced",
            Box::new(move |g| g.setup(Answer::Body(vec![b'x'; n + 1]))),
        ),
        (
            "a download that ends early",
            Box::new(move |g| g.setup(Answer::Cut(n, INSTALLER[..10].to_vec()))),
        ),
        (
            "fewer bytes than announced",
            Box::new(|g| g.setup(Answer::Body(INSTALLER[..10].to_vec()))),
        ),
        (
            "a server that falls silent",
            Box::new(move |g| g.setup(Answer::Silent(n, INSTALLER[..10].to_vec()))),
        ),
        ("an error page", Box::new(|g| g.setup(Answer::Status(500)))),
        (
            "a way that leads elsewhere, to the very same bytes",
            Box::new(move |g| g.setup(Answer::To(away.clone()))),
        ),
    ];
    for (what, change) in &cases {
        t.git.publish(INSTALLER);
        change(&t.git);
        t.click().await;
        let c = t.until("failed").await;
        assert_eq!(c["unchanged"], json!(true), "{what}");
        assert_eq!(c["current"], OLD, "{what}");
        assert_eq!(t.pc.calls(), Vec::<String>::new(), "{what}: not even looked at");
        assert!(!t.update_folder().exists(), "{what}: the download is gone");
        assert!(!t.d.engine.moving(), "{what}: syncing goes on");
    }
    assert_eq!(other.seen.lock().unwrap().len(), 0, "nothing was asked elsewhere");
    // Windows' signature, the publisher, the product or its version.
    t.git.publish(INSTALLER);
    *t.pc.refuses.lock().unwrap() = Some("signed by another publisher".into());
    t.click().await;
    assert_eq!(t.until("failed").await["unchanged"], json!(true));
    assert_eq!(t.pc.calls(), ["check"], "no helper, no installer");
    assert_eq!(job::program_files(&t.pc.dir).unwrap(), before);
    // Try again, now that all is well.
    *t.pc.refuses.lock().unwrap() = None;
    t.click().await;
    t.until("done").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn never_an_older_version_nor_the_same_one() {
    let t = Test::new("older").await;
    for v in ["0.0.1", OLD, "latest", ""] {
        let e = call(&t.d, "update.install", json!({ "version": v })).await.unwrap_err();
        assert!(e.to_string().contains("not newer"), "{v}: {e}");
    }
    // The helper looks again itself.
    let folder = t.base.join("made-up");
    std::fs::create_dir_all(&folder).unwrap();
    Job {
        from: OLD.into(),
        version: "0.0.1".into(),
        url: String::new(),
        dir: t.pc.dir.clone(),
        everyone: false,
        setup: folder.join(SETUP),
        before: job::program_files(&t.pc.dir).unwrap(),
    }
    .write(&folder)
    .unwrap();
    let e = job::help(&folder, &Shared(t.pc.clone()), OLD).unwrap();
    assert_eq!(e.how, How::FailedUnchanged);
    assert_eq!(t.pc.calls(), ["open"], "no installer");
}

/// "Nothing was changed" is said only when that is so.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_installer_that_fails_leaves_the_old_version_and_the_card_tells_the_truth() {
    let t = Test::new("fails").await;
    let before = job::program_files(&t.pc.dir).unwrap();
    for act in [Act::GiveUp, Act::StopWhileStaging, Act::StopHalfway] {
        *t.pc.act.lock().unwrap() = act;
        t.click().await;
        assert_eq!(t.until("failed").await["unchanged"], json!(true), "{act:?}");
        assert_eq!(
            job::program_files(&t.pc.dir).unwrap(),
            before,
            "{act:?}: also nothing left beside the files"
        );
        assert_eq!(t.pc.calls().last().unwrap(), "open", "{act:?}: it runs again");
    }
    *t.pc.act.lock().unwrap() = Act::BreakRclone;
    t.click().await;
    let c = t.until("failed").await;
    assert_eq!(c["unchanged"], json!(false));
    assert_eq!(c["current"], OLD);
    assert!(!t.d.engine.moving(), "its drives go on");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_no_to_windows_question_changes_nothing() {
    let t = Test::new("no").await;
    let before = job::program_files(&t.pc.dir).unwrap();
    *t.pc.act.lock().unwrap() = Act::Refuse;
    t.click().await;
    t.until("installing").await;
    let c = t.until("ready").await;
    assert_eq!(c["version"], NEW, "as before the click");
    assert_eq!(
        t.pc.calls(),
        ["check", "helper", "check", "install for everyone"],
        "nothing is opened again: nothing was closed"
    );
    assert_eq!(job::program_files(&t.pc.dir).unwrap(), before);
    assert!(!t.d.engine.moving());
}

/// The power fails, or somebody ends the helper: the next start looks.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_next_start_finds_out_how_a_cut_off_update_ended() {
    for (act, state, unchanged) in [
        (Act::GiveUp, "failed", json!(true)),
        (Act::StopWhileStaging, "failed", json!(true)),
        (Act::StopHalfway, "failed", json!(true)),
        (Act::BreakRclone, "failed", json!(false)),
    ] {
        let mut t = Test::new(&format!("cut-{act:?}")).await;
        *t.pc.act.lock().unwrap() = act;
        t.pc.busy.store(true, SeqCst);
        t.pc.kill.store(act != Act::GiveUp, SeqCst);
        t.click().await;
        t.until("installing").await;
        t.d.shutdown();
        // The old version was started while the helper is still at work.
        let d = Daemon::start(config(&t.base, &t.git, &t.pc)).await.unwrap();
        t.d = d;
        assert_eq!(t.card().await["state"], "installing", "{act:?}: not known yet");
        t.d.shutdown();
        t.pc.busy.store(false, SeqCst);
        let end = Instant::now();
        while job::ended(&t.update_folder(), OLD).unwrap().is_none() {
            assert!(end.elapsed() < Duration::from_secs(10));
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        t.start_again().await;
        let c = t.card().await;
        assert_eq!((&c["state"], &c["unchanged"]), (&json!(state), &unchanged), "{act:?}");
        assert!(!t.update_folder().exists());
    }
    // Cut off after the last file: the new version runs, and knows it.
    let t = Test::new("cut-late").await;
    let folder = t.update_folder();
    std::fs::create_dir_all(&folder).unwrap();
    Job {
        from: OLD.into(),
        version: NEW.into(),
        url: "u".into(),
        dir: t.pc.dir.clone(),
        everyone: false,
        setup: folder.join(SETUP),
        before: job::program_files(&t.pc.dir).unwrap(),
    }
    .write(&folder)
    .unwrap();
    assert_eq!(job::ended(&folder, NEW).unwrap().unwrap().how, How::Done);
    assert_eq!(job::ended(&folder, OLD).unwrap().unwrap().how, How::FailedUnchanged);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn later_hides_the_card_for_a_week_or_until_a_newer_version() {
    let t = Test::new("later").await;
    let now = t.d.engine.now();
    let u = t.d.updates().unwrap();
    let db = &t.d.engine.db;
    let state = |at: i64| u.card(db, at, 0, 0).unwrap()["state"].clone();
    call(&t.d, "update.later", json!({ "version": NEW })).await.unwrap();
    assert_eq!(state(now), Value::Null);
    assert_eq!(state(now + WEEK_MS - 60_000), Value::Null);
    assert_eq!(state(now + WEEK_MS + 60_000), "ready", "a week later");
    // About keeps Update now meanwhile.
    let s = t.status().await;
    assert_eq!(s["update_found"]["version"], NEW);
    assert_eq!(s["update_can"], json!(true));
    // A newer one is out.
    let mut r = t.git.release(INSTALLER);
    r["tag_name"] = json!("v99.0.0-alpha.2");
    t.git.list(r);
    call(&t.d, "update.check", json!({})).await.unwrap();
    assert_eq!(state(now), "ready");
    // The switch in Notifications turns the card off too.
    call(&t.d, "settings.set", json!({ "update_check": false }))
        .await
        .unwrap();
    assert_eq!(state(now), Value::Null);
    call(&t.d, "settings.set", json!({ "update_check": true }))
        .await
        .unwrap();
    // x on "didn't work" is Later as well.
    t.git.publish(INSTALLER);
    t.git.setup(Answer::Status(500));
    call(&t.d, "update.check", json!({})).await.unwrap();
    t.click().await;
    t.until("failed").await;
    call(&t.d, "update.later", json!({ "version": NEW })).await.unwrap();
    assert_eq!(state(now), Value::Null);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_copy_that_was_not_installed_offers_no_update_now() {
    let t = Test::new("copied").await;
    t.pc.installed.store(false, SeqCst);
    let s = t.status().await;
    assert_eq!(s["update"], Value::Null);
    assert_eq!(s["update_can"], json!(false));
    assert_eq!(s["update_found"]["version"], NEW, "it is still told of");
    let e = call(&t.d, "update.install", json!({ "version": NEW }))
        .await
        .unwrap_err();
    assert!(e.to_string().contains("can't update itself"), "{e}");
    assert_eq!(t.git.asked_for_files(), 0);
}

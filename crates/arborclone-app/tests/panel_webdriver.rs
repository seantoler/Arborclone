//! Layer 5 (PLAN.md section 7): the real app's tray panel (D-087), driven
//! through WebDriver, against a stand-in service on the pipe that answers
//! from fixed states. The app works out the view (arborclone_app::panel),
//! the page draws it: this checks what the panel says and which calls its
//! buttons make, in dark and light, and keeps a picture of every screen
//! for the batch 1 screenshot sheet (ARBORCLONE_WEBDRIVER_SHOTS=<dir>).
//!
//! Runs with ARBORCLONE_WEBDRIVER=1 and ARBORCLONE_WEBDRIVER_PANEL=1 and
//! the drivers in place (scripts/webdriver-setup.ps1). Run alone:
//! `cargo test -p arborclone-app --test panel_webdriver -- --test-threads 1`.
#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use fantoccini::{Client as Wd, ClientBuilder};
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::windows::named_pipe::ServerOptions;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn enabled() -> bool {
    arborclone_testdir::switched_on("ARBORCLONE_WEBDRIVER", "to run the WebDriver tests")
        && arborclone_testdir::switched_on("ARBORCLONE_WEBDRIVER_PANEL", "to drive the tray panel")
}

// ------------------------------------------------------------ the service

type Calls = Arc<Mutex<Vec<(String, Value)>>>;

/// A stand-in service: answers each method from the current state, and
/// records every call.
async fn serve(name: String, state: Arc<Mutex<Value>>, calls: Calls) {
    let mut server = ServerOptions::new().first_pipe_instance(true).create(&name).unwrap();
    loop {
        if server.connect().await.is_err() {
            continue;
        }
        let conn = server;
        server = ServerOptions::new().create(&name).unwrap();
        let (state, calls) = (state.clone(), calls.clone());
        tokio::spawn(async move {
            let (r, mut w) = tokio::io::split(conn);
            let mut lines = BufReader::new(r).lines();
            while let Ok(Some(l)) = lines.next_line().await {
                let req: Value = serde_json::from_str(&l).unwrap_or_default();
                let method = req["method"].as_str().unwrap_or("").to_string();
                calls.lock().unwrap().push((method.clone(), req["params"].clone()));
                let result = {
                    let s = state.lock().unwrap();
                    match method.as_str() {
                        // The app's own settings (UI batch 2) are kept here
                        // across states, as the service keeps them.
                        "settings.get" | "settings.set" => {
                            let mut ui = UI.lock().unwrap();
                            if let Some(Value::Object(changes)) = req["params"].get("ui") {
                                for (k, v) in changes {
                                    if v.is_null() {
                                        ui.as_object_mut().unwrap().remove(k);
                                    } else {
                                        ui[k] = v.clone();
                                    }
                                }
                            }
                            json!({ "first_run": false, "ui": *ui })
                        }
                        m => s.get(m).cloned().unwrap_or(Value::Null),
                    }
                };
                let line = json!({ "jsonrpc": "2.0", "id": req["id"], "result": result }).to_string() + "\n";
                if w.write_all(line.as_bytes()).await.is_err() {
                    break;
                }
            }
        });
    }
}

const ROOT: &str = r"C:\Users\Sean\Arborclone";

/// The app's own settings as the stand-in service keeps them.
static UI: std::sync::LazyLock<Mutex<Value>> = std::sync::LazyLock::new(|| Mutex::new(json!({})));

fn drive(id: i64, name: &str, kind: &str, remote: &str) -> Value {
    json!({
        "id": id, "name": name, "type": kind, "remote": remote, "state": "connected",
        "paused": false, "folder": format!(r"{ROOT}\{name}"),
        "status": "up_to_date", "status_text": "Up to date",
    })
}

/// The service's words for a drive (SERVICE-BATCH 2.1).
fn said(mut d: Value, status: &str, text: &str) -> Value {
    d["status"] = json!(status);
    d["status_text"] = json!(text);
    d
}

/// Sets the words of drive `id` in a state.
fn say(s: &mut Value, id: i64, status: &str, text: &str) {
    for d in s["drive.list"].as_array_mut().unwrap() {
        if d["id"] == json!(id) {
            d["status"] = json!(status);
            d["status_text"] = json!(text);
        }
    }
}

/// The panel's clock in this test (item 4 of SERVICE-BATCH.md): 17 Dec
/// 2026, 8:15 PM, shown in UTC, so every time on the page is the same
/// on any machine and in every picture.
const FIXED_NOW: i64 = 1_797_538_500_000;

/// The frames' story: six drives, one uploading, three items needing
/// attention (a failed upload, a conflict, a sign-in).
fn busy(now: i64) -> Value {
    let min = 60_000;
    let mut dropbox = said(drive(4, "Dropbox", "dropbox", "dropbox"), "paused", "Paused");
    dropbox["paused"] = json!(true);
    let drives = json!([
        drive(1, "Drime", "drime", "drime"),
        said(
            drive(2, "OneDrive", "onedrive", "onedrive"),
            "uploading",
            "Uploading 1 file"
        ),
        said(
            drive(3, "Google Drive · Audiobooks", "drive", "gdrive"),
            "attention",
            "Needs attention"
        ),
        dropbox,
        drive(5, "pCloud", "pcloud", "pcloud"),
        said(
            drive(6, "OneDrive · Studio", "onedrive", "studio"),
            "attention",
            "Needs attention"
        ),
    ]);
    let up = json!({
        "drive_id": 2, "drive": "OneDrive", "path": "Audiobooks/Project Hail Mary.m4b",
        "name": "Project Hail Mary.m4b", "direction": "upload",
        "done": 263_108_690u64, "total": 641_728_512u64, "percent": 41, "state": "running",
    });
    let act = |id: i64, ago: i64, drive: i64, path: &str, kind: &str, message: &str, err: bool| {
        // Sizes as the service logs them (SERVICE-BATCH 2.4); none for
        // a row from before they were kept.
        let size = match id {
            10 => json!(2_516_582),
            9 => json!(1_153_434),
            8 => json!(4_404_019),
            _ => Value::Null,
        };
        json!({ "id": id, "at": now - ago, "drive_id": drive, "path": path, "kind": kind,
                "message": message, "is_error": err, "details": null, "size": size, "is_dir": false })
    };
    json!({
        "status": {
            "state": "Syncing", "pending": 0, "failed": 1, "conflicts": 1, "trash_latest": 0,
            "trash": { "count": 4, "total_size": 9_000_000 },
            "transfers": [up], "sync_root": ROOT,
        },
        "drive.list": drives,
        "attention": { "items": [
            { "kind": "failed", "id": 12, "key": "failed:12", "drive_id": 6, "drive": "OneDrive · Studio", "service": "OneDrive",
              "at": now - 10 * min,
              "title": "Could not upload \u{201c}Winter recital order.docx\u{201d}",
              "text": "Arborclone tried several times and stopped. It is still on this computer; try again once you are back online.",
              "details": "HTTP 503 Service Unavailable" },
            // One item per conflict (SERVICE-BATCH 2.2).
            { "kind": "conflict", "key": "conflict:5", "conflict_id": 5, "drive_id": 3,
              "drive": "Google Drive · Audiobooks", "service": "Google Drive", "at": now - 38 * min,
              "path": "Budgets/Recital budget.xlsx",
              "local_path": format!(r"{ROOT}\Google Drive · Audiobooks\Budgets\Recital budget (conflict 2026-12-17).xlsx"),
              "title": "\u{201c}Recital budget.xlsx\u{201d} changed in two places",
              "text": "Arborclone kept both versions. Yours is saved next to it as a conflict copy." },
            { "kind": "sign_in", "key": "sign_in:studio", "drive_id": 6, "remote": "studio",
              "drive": "OneDrive · Studio", "service": "OneDrive", "at": now - 123 * min,
              "title": "Sign in to OneDrive again",
              "text": "OneDrive no longer accepts this computer's sign-in. Nothing has been changed or removed, and what you change here is kept. Sign in to OneDrive again and syncing carries on where it stopped." },
        ], "dismissed_still_going_on": 0 },
        "activity": [
            act(10, 9 * min, 2, "Lessons/Lesson notes, Dec 8.docx", "upload", "Uploaded Lessons/Lesson notes, Dec 8.docx", false),
            act(9, 60 * min, 2, "Charts/Scale chart, two octaves.png", "download", "Downloaded Charts/Scale chart, two octaves.png", false),
            act(8, 63 * min, 1, "Photos/PXL_20261206_160404.jpg", "download", "Downloaded Photos/PXL_20261206_160404.jpg", false),
            act(7, 70 * min, 6, "Winter recital order.docx", "upload", "Could not upload. Arborclone stopped trying; see What needs attention.", true),
            act(6, 180 * min, 4, "Studio tour.mp4", "upload", "Uploaded Studio tour.mp4", false),
            act(5, 26 * 60 * min, 5, "Spring 2027 handouts.zip", "trash", "Spring 2027 handouts.zip moved to Arborclone's Trash (deleted on this computer)", false),
            act(4, 27 * 60 * min, 1, "Recital 2027/Programme.pdf", "rename", "Renamed Recital 2027/Programme.pdf", false),
        ],
        // The Trash tab's frame: four items, 1.3 GB.
        "trash.list": [
            { "id": 21, "drive_id": 5, "drive": "pCloud", "path": "Spring 2027 handouts.zip", "is_dir": false,
              "size": 50_331_648u64, "deleted_at": now - 26 * 60 * min },
            { "id": 22, "drive_id": 1, "drive": "Drime", "path": "Lessons/Rehearsal take 3.m4a", "is_dir": false,
              "size": 1_288_490_189u64, "deleted_at": now - 2 * 24 * 60 * min },
            { "id": 23, "drive_id": 6, "drive": "OneDrive · Studio", "path": "Old lesson plan.docx", "is_dir": false,
              "size": 31_744u64, "deleted_at": now - 2 * 24 * 60 * min - 5 * min },
            { "id": 24, "drive_id": 3, "drive": "Google Drive · Audiobooks", "path": "Photos/IMG_2041.jpg", "is_dir": false,
              "size": 3_565_158u64, "deleted_at": now - 5 * 24 * 60 * min },
        ],
        "trash.restore": { "restored": 1 },
        "trash.empty": { "deleted": 4 },
    })
}

/// A long Trash: the list scrolls, and fades where there is more.
/// The search frame's five results, as the service gives them.
fn recital_hits() -> Value {
    json!([
        {"drive_id": 2, "drive": "OneDrive", "service": "OneDrive", "path": "Recital 2027", "name": "Recital 2027", "is_dir": true, "size": null, "on_computer": false, "problem": false},
        {"drive_id": 1, "drive": "Drime", "service": "Drime", "path": "Students/Winter recital", "name": "Winter recital", "is_dir": true, "size": null, "on_computer": true, "problem": false},
        {"drive_id": 5, "drive": "Studio", "service": "OneDrive", "path": "Winter recital order.docx", "name": "Winter recital order.docx", "is_dir": false, "size": 18000, "on_computer": true, "problem": true},
        {"drive_id": 3, "drive": "Google Drive · Audiobooks", "service": "Google Drive", "path": "Recital budget.xlsx", "name": "Recital budget.xlsx", "is_dir": false, "size": 9000, "on_computer": true, "problem": false},
        {"drive_id": 2, "drive": "OneDrive", "service": "OneDrive", "path": "Recital 2027/Spring recital, full.mp4", "name": "Spring recital, full.mp4", "is_dir": false, "size": 2_576_980_378u64, "on_computer": false, "problem": false}
    ])
}

fn long_trash(now: i64) -> Value {
    let mut s = up_to_date(now);
    s["trash.list"] = Value::Array(
        (0..14)
            .map(|i| {
                json!({ "id": 100 + i, "drive_id": 1, "drive": "Drime", "path": format!("Scans/Page {i}.pdf"),
                        "is_dir": false, "size": 200_000, "deleted_at": now - i * 60_000 })
            })
            .collect(),
    );
    s
}

fn empty_trash(now: i64) -> Value {
    let mut s = up_to_date(now);
    s["trash.list"] = json!([]);
    s["status"]["trash"] = json!({ "count": 0, "total_size": 0 });
    s
}

/// All activity's frame: a download as well.
fn busy_two(now: i64) -> Value {
    let mut s = busy(now);
    s["status"]["transfers"].as_array_mut().unwrap().push(json!({
        "drive_id": 1, "drive": "Drime", "path": "Scores/Bach, Cello Suite No. 1.pdf",
        "name": "Bach, Cello Suite No. 1.pdf", "direction": "download",
        "done": 2_923_429u64, "total": 4_299_162u64, "percent": 68, "state": "running",
    }));
    say(&mut s, 1, "downloading", "Downloading 1 file");
    s
}

/// Nothing moving, the three items still open: the footer says so in amber.
fn waiting_on_you(now: i64) -> Value {
    let mut s = busy(now);
    s["status"]["state"] = json!("Attention needed");
    s["status"]["transfers"] = json!([]);
    say(&mut s, 2, "up_to_date", "Up to date");
    s
}

fn up_to_date(now: i64) -> Value {
    let mut s = busy(now);
    s["status"]["state"] = json!("Up to date");
    s["status"]["transfers"] = json!([]);
    s["status"]["failed"] = json!(0);
    s["attention"] = json!({ "items": [], "dismissed_still_going_on": 0 });
    for id in [2, 3, 6] {
        say(&mut s, id, "up_to_date", "Up to date");
    }
    s
}

fn all_paused(now: i64) -> Value {
    let mut s = up_to_date(now);
    s["status"]["state"] = json!("Paused");
    for d in s["drive.list"].as_array_mut().unwrap() {
        d["paused"] = json!(true);
        d["status"] = json!("paused");
        d["status_text"] = json!("Paused");
    }
    s
}

/// Lettered tiles, a disconnected drive, one waiting for its service, and
/// an open drive with nothing in its activity.
fn odd_ones(now: i64) -> Value {
    let mut s = up_to_date(now);
    let mut boxd = said(drive(7, "Box", "box", "box"), "disconnected", "Disconnected");
    boxd["state"] = json!("disconnected");
    let mut koofr = said(drive(8, "Koofr", "koofr", "koofr"), "waiting", "Waiting for Koofr");
    koofr["waiting"] = json!("Koofr is busy; trying again in a minute.");
    s["drive.list"] = json!([
        drive(9, "Music archive", "alias", "music"),
        drive(10, "studio-nas", "webdav", "nas"),
        boxd,
        koofr,
        drive(11, "Backups", "b2", "b2"),
        drive(12, "MEGA", "mega", "mega"),
        drive(13, "Proton Drive", "protondrive", "proton"),
    ]);
    s
}

/// The frame "More drive states": a WebDAV drive waiting, a Box drive
/// disconnected, under the six of the story.
fn more_states(now: i64) -> Value {
    let mut s = busy(now);
    let mut nas = said(drive(7, "Home NAS", "webdav", "nas"), "waiting", "Waiting for Home NAS");
    nas["waiting"] = json!("The NAS does not answer; trying again in a minute.");
    let mut boxd = said(drive(8, "Box", "box", "box"), "disconnected", "Disconnected");
    boxd["state"] = json!("disconnected");
    s["drive.list"].as_array_mut().unwrap().extend([nas, boxd]);
    s
}

fn not_set_up(_now: i64) -> Value {
    json!({
        "status": { "state": "Not set up yet", "pending": 0, "failed": 0, "trash": { "count": 0, "total_size": 0 },
                    "transfers": [], "sync_root": ROOT, "trash_latest": 0 },
        "drive.list": [],
        "attention": { "items": [], "dismissed_still_going_on": 0 },
        "activity": [], "trash.list": [],
    })
}

// ------------------------------------------------------------ the driver

struct Driver(Child, u16);
impl Drop for Driver {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn tool(var: &str, default: &str) -> PathBuf {
    std::env::var_os(var)
        .map(PathBuf::from)
        .unwrap_or_else(|| repo().join(default))
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn start_driver(pipe: &str, tmp: &Path) -> Driver {
    start_driver_with(pipe, tmp, &[])
}

/// [`start_driver`] with more of the app's environment.
fn start_driver_with(pipe: &str, tmp: &Path, env: &[(&str, &str)]) -> Driver {
    let td = tool("TAURI_DRIVER", "target/tools/bin/tauri-driver.exe");
    let ed = tool("MSEDGEDRIVER", "target/tools/edgedriver/msedgedriver.exe");
    assert!(td.exists(), "tauri-driver missing at {}", td.display());
    let (port, native) = (free_port(), free_port());
    let child = Command::new(td)
        .args(["--port", &port.to_string(), "--native-port", &native.to_string()])
        .arg("--native-driver")
        .arg(ed)
        // Everything the app might touch is the test's own.
        .env("ARBORCLONE_SOCKET", pipe)
        .env("ARBORCLONE_STATE_DIR", tmp.join("state"))
        .env("RCLONE_CONFIG", tmp.join("rclone.conf"))
        .env("ARBORCLONE_DAEMON", tmp.join("no-such-service.exe"))
        .env("ARBORCLONE_NO_OPEN", "1")
        .env("ARBORCLONE_NO_BROWSER", "1")
        .env("ARBORCLONE_PANEL_PINNED", "1")
        .env("ARBORCLONE_PANEL_CLOCK", format!("{FIXED_NOW},0"))
        .envs(env.iter().copied())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("tauri-driver starts");
    let t = Instant::now();
    while std::net::TcpStream::connect(("127.0.0.1", port)).is_err() {
        assert!(t.elapsed() < Duration::from_secs(20), "tauri-driver listens on {port}");
        std::thread::sleep(Duration::from_millis(100));
    }
    Driver(child, port)
}

async fn session(driver: &Driver) -> Wd {
    session_with(driver, &["open=panel"]).await
}

async fn session_with(driver: &Driver, args: &[&str]) -> Wd {
    let app = PathBuf::from(env!("CARGO_BIN_EXE_Arborclone"));
    let mut caps = serde_json::Map::new();
    caps.insert("browserName".into(), json!("wry"));
    caps.insert("tauri:options".into(), json!({ "application": app, "args": args }));
    ClientBuilder::native()
        .capabilities(caps)
        .connect(&format!("http://127.0.0.1:{}", driver.1))
        .await
        .expect("WebDriver session")
}

async fn js(c: &Wd, script: &str) -> Value {
    c.execute(script, vec![])
        .await
        .unwrap_or_else(|e| panic!("{script}: {e}"))
}

async fn text(c: &Wd, css: &str) -> String {
    js(
        c,
        &format!("const e = document.querySelector({css:?}); return e ? e.textContent.trim() : null;"),
    )
    .await
    .as_str()
    .unwrap_or_default()
    .to_string()
}

async fn texts(c: &Wd, css: &str) -> Vec<String> {
    let v = js(
        c,
        &format!("return [...document.querySelectorAll({css:?})].map(e => e.textContent.trim());"),
    )
    .await;
    serde_json::from_value(v).unwrap()
}

async fn wait_until(what: &str, secs: u64, mut f: impl AsyncFnMut() -> bool) {
    let t = Instant::now();
    while !f().await {
        assert!(t.elapsed() < Duration::from_secs(secs), "timed out: {what}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Load a state into the service and let the page read it.
async fn show_state(c: &Wd, state: &Arc<Mutex<Value>>, s: Value, prep: &str) {
    *state.lock().unwrap() = s;
    let before = js(c, "return refreshes;").await.as_i64().unwrap();
    js(c, &format!("{prep}; refresh(); return true;")).await;
    wait_until("the page reads the service", 20, async || {
        js(c, "return refreshes;").await.as_i64().unwrap() > before
    })
    .await;
    let err = js(c, "return lastError;").await;
    assert_eq!(err, "", "the page's last read");
    // The fonts settle.
    tokio::time::sleep(Duration::from_millis(500)).await;
    fixed_size(c).await;
}

/// One size for every screen and state (DESIGN.md section 6): 400 x 640
/// (less on a short work area); the top bar, tabs and footer pinned, the
/// list between them taking the rest and scrolling.
async fn fixed_size(c: &Wd) {
    let v = js(
        c,
        r#"const r = (e) => e.getBoundingClientRect();
        const p = document.getElementById('panel');
        const page = [...document.querySelectorAll('.page')].find((e) => !e.classList.contains('hidden'));
        const sc = [...page.querySelectorAll('.scroll')].find((e) => !e.classList.contains('hidden'));
        const foot = document.getElementById('footer');
        let prev = sc.previousElementSibling;
        while (prev && getComputedStyle(prev).display === 'none') prev = prev.previousElementSibling;
        const above = prev ? r(prev).bottom : r(page).top;
        return { w: innerWidth, h: innerHeight, avail: screen.availHeight,
                 panelBottom: Math.round(r(p).bottom), footBottom: Math.round(r(foot).bottom),
                 gapAbove: Math.round(r(sc).top - above - (prev ? parseFloat(getComputedStyle(prev).marginBottom) : 0) - parseFloat(getComputedStyle(sc).marginTop)),
                 gapBelow: Math.round(r(foot).top - r(sc).bottom - parseFloat(getComputedStyle(sc).marginBottom)),
                 overflowY: getComputedStyle(sc).overflowY,
                 list: sc.id, above: prev ? prev.id : page.id,
                 aboveBox: prev ? [r(prev).top, r(prev).bottom] : null, listTop: r(sc).top };"#,
    )
    .await;
    let want_h = (v["avail"].as_f64().unwrap() - 16.0).min(640.0).floor();
    assert_eq!(v["w"], 400, "width: {v}");
    assert_eq!(v["h"].as_f64().unwrap(), want_h, "height: {v}");
    assert!(
        (v["panelBottom"].as_i64().unwrap() - v["h"].as_i64().unwrap()).abs() <= 1,
        "the panel fills the window: {v}"
    );
    assert!(
        (v["footBottom"].as_i64().unwrap() - v["panelBottom"].as_i64().unwrap()).abs() <= 1,
        "the footer is pinned to the bottom: {v}"
    );
    assert_eq!(
        v["gapAbove"], 0,
        "the list starts under the bars above it (margins aside): {v}"
    );
    assert_eq!(v["gapBelow"], 0, "the list reaches the footer (margins aside): {v}");
    assert_eq!(v["overflowY"], "auto", "the list scrolls: {v}");
}

async fn shot(c: &Wd, name: &str) {
    if let Some(dir) = std::env::var_os("ARBORCLONE_WEBDRIVER_SHOTS") {
        let png = c.screenshot().await.unwrap();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(Path::new(&dir).join(format!("{name}.png")), png).unwrap();
    }
}

fn called(calls: &Calls, method: &str) -> Vec<Value> {
    calls
        .lock()
        .unwrap()
        .iter()
        .filter(|(m, _)| m == method)
        .map(|(_, p)| p.clone())
        .collect()
}

const HOME: &str = "setPage('home'); setTab('drives'); closeMenu(); hideTip(); openDrives.clear()";

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "drives the tray panel: ARBORCLONE_WEBDRIVER=1, ARBORCLONE_WEBDRIVER_PANEL=1 and --include-ignored"]
async fn the_tray_panel_in_every_state_and_both_themes() {
    if !enabled() {
        return;
    }
    let tmp = arborclone_testdir::tempdir().unwrap();
    let pipe = format!(r"\\.\pipe\arborclone-panel-test-{}", std::process::id());
    let now = FIXED_NOW;
    let state = Arc::new(Mutex::new(busy(now)));
    let calls: Calls = Default::default();
    tokio::spawn(serve(pipe.clone(), state.clone(), calls.clone()));
    let driver = start_driver(&pipe, tmp.path());
    let c = session(&driver).await;
    wait_until("the panel's page", 30, async || {
        js(&c, "return typeof refresh === 'function' && !!model;").await == json!(true)
    })
    .await;

    // The top bar's mark is the tray's own drawing, at its own size.
    let mark = js(&c, "const m = document.getElementById('mark'); return [m.src.slice(0, 22), m.naturalWidth, Math.round(m.getBoundingClientRect().width * devicePixelRatio)];").await;
    assert_eq!(mark[0], "data:image/png;base64,", "{mark}");
    assert_eq!(mark[1], mark[2], "drawn and shown at the same number of pixels: {mark}");

    for theme in ["dark", "light"] {
        js(
            &c,
            &format!("localStorage.setItem('appearance', '{theme}'); applyTheme(); return true;"),
        )
        .await;

        // The ground: opaque in the dark theme, so the open drive's card
        // (#263232) stays lighter than the panel around it whatever is
        // behind the window (the owner's check of 18 Dec); 92 % over
        // Windows' acrylic in the light theme, whose card is white.
        let ground = js(
            &c,
            "return getComputedStyle(document.getElementById('panel')).backgroundColor;",
        )
        .await;
        let want = if theme == "dark" {
            "rgb(29, 40, 40)"
        } else {
            "color(srgb 0.968627 0.964706 0.94902 / 0.92)"
        };
        assert_eq!(ground, want, "the panel's ground in the {theme} theme");

        // ---- Cloud drives, one drive open (frame "Cloud drives").
        show_state(&c, &state, busy(now), &format!("{HOME}; openDrives.add(2)")).await;
        assert_eq!(
            texts(&c, ".drive-head .status-badge").await,
            [
                "Up to date",
                "Uploading 1 file",
                "Needs attention",
                "Paused",
                "Up to date",
                "Needs attention"
            ]
        );
        assert_eq!(text(&c, "#status-text").await, "Syncing 1 item");
        assert_eq!(text(&c, "#status-percent").await, "41%");
        assert_eq!(text(&c, "#pause").await, "Pause all");
        assert_eq!(text(&c, "#badge").await, "3");
        // UI batch 2: five buttons; the Trash is the third tab.
        assert_eq!(
            js(
                &c,
                "return [...document.querySelectorAll('.tools .icon-button')].map(b => b.id);"
            )
            .await,
            json!(["add", "folder", "bell", "settings", "more"])
        );
        assert_eq!(
            texts(&c, ".tab").await,
            ["Cloud drives", "All activity", "Trash \u{b7} 4"]
        );
        assert_eq!(
            texts(&c, ".drive.open .file-row .meta").await,
            [
                "Uploading · 41% of 612 MB",
                "Uploaded · 9 min ago · 2.4 MB",
                "Downloaded · 1 hr ago · 1.1 MB"
            ]
        );
        assert_eq!(text(&c, ".drive.open .link").await, "Show all OneDrive activity");
        let logos = js(&c, "return [...document.querySelectorAll('.drive-head .logo-tile')].map(i => i.complete && i.naturalWidth > 0);").await;
        assert_eq!(logos, json!([true, true, true, true, true, true]), "every logo loads");
        shot(&c, &format!("cloud-drives-{theme}")).await;

        // ---- All activity (frame "All activity").
        show_state(
            &c,
            &state,
            busy_two(now),
            &format!("{HOME}; tab = 'activity'; setTab('activity')"),
        )
        .await;
        let rows = texts(&c, "#list .file-row .meta").await;
        assert_eq!(rows[0], "Uploading · 41% of 612 MB · OneDrive");
        assert_eq!(rows[1], "Downloading · 68% of 4.1 MB · Drime");
        assert!(
            rows.iter()
                .any(|r| r.starts_with("Could not upload · ") && r.ends_with(" · OneDrive · Studio")),
            "{rows:?}"
        );
        assert!(
            rows.iter().any(|r| r.starts_with("Moved to Arborclone's Trash · ")),
            "{rows:?}"
        );
        assert_eq!(texts(&c, "#list .group").await[0], "In progress");
        assert_eq!(text(&c, "#status-text").await, "Syncing 2 items");
        shot(&c, &format!("all-activity-{theme}")).await;

        // The filters: one drive, one type.
        show_state(&c, &state, busy_two(now), "filter.drive_id = 2; filter.kind = 'doc'").await;
        let rows = texts(&c, "#list .file-row .file-name").await;
        assert_eq!(rows, ["Lesson notes, Dec 8.docx"]);
        show_state(&c, &state, busy_two(now), "filter.drive_id = null; filter.kind = null").await;

        // ---- Search (frame "Search results", SERVICE-BATCH 3.1): the
        // field over the tabs; typing shows Folders and Files in their
        // place; clearing brings the tabs back.
        let mut s = busy(now);
        s["search"] = recital_hits();
        s["search.place"] = json!({ "local_path": format!(r"{ROOT}\OneDrive\Recital 2027\Spring recital, full.mp4") });
        show_state(&c, &state, s, HOME).await;
        assert_eq!(
            js(&c, "return document.getElementById('search').placeholder;").await,
            json!("Search your files")
        );
        calls.lock().unwrap().clear();
        js(&c, "const s = document.getElementById('search'); s.value = 'recital'; s.dispatchEvent(new Event('input')); return true;").await;
        wait_until("the results", 10, async || {
            js(&c, "return document.querySelectorAll('#results .file-row').length;").await == json!(5)
        })
        .await;
        assert_eq!(called(&calls, "search"), [json!({ "q": "recital", "limit": 50 })]);
        assert_eq!(texts(&c, "#results .group").await, ["Folders", "Files"]);
        assert_eq!(
            texts(&c, "#results .file-row .file-name").await,
            [
                "Recital 2027",
                "Winter recital",
                "Winter recital order.docx",
                "Recital budget.xlsx",
                "Spring recital, full.mp4"
            ]
        );
        assert_eq!(
            texts(&c, "#results .file-row .meta").await,
            [
                "Folder · cloud only · OneDrive",
                "Folder · on this computer · Drime › Students",
                "On this computer · OneDrive · Studio",
                "On this computer · Google Drive · Audiobooks",
                "Cloud only · 2.4 GB · OneDrive › Recital 2027"
            ]
        );
        assert_eq!(
            js(&c, "return [...document.querySelectorAll('#results .file-row .mark')].map(m => m.getAttribute('aria-label'));").await,
            json!(["Cloud only", "On this computer", "Problem", "On this computer", "Cloud only"])
        );
        // No sentence around the results; the count is for a screen
        // reader only.
        assert_eq!(
            js(&c, "const r = document.getElementById('search-summary').getBoundingClientRect(); return r.width <= 1 && r.height <= 1;").await,
            json!(true),
            "the count is not shown"
        );
        assert_eq!(
            js(&c, "return document.getElementById('search-summary').textContent;").await,
            json!("5 files and folders on 4 drives")
        );
        assert_eq!(
            js(
                &c,
                "return ['tabs', 'list', 'filters'].map(id => document.getElementById(id).offsetParent === null);"
            )
            .await,
            json!([true, true, true]),
            "the tabs and lists give way to the results"
        );
        shot(&c, &format!("search-results-{theme}")).await;
        // A click shows the result in its folder: the service places it.
        js(
            &c,
            "document.querySelectorAll('#results .file-row')[4].click(); return true;",
        )
        .await;
        wait_until("search.place", 10, async || !called(&calls, "search.place").is_empty()).await;
        assert_eq!(
            called(&calls, "search.place"),
            [json!({ "drive_id": 2, "path": "Recital 2027/Spring recital, full.mp4" })]
        );
        // Clearing brings the tabs back.
        js(&c, "document.getElementById('search-clear').click(); return true;").await;
        wait_until("the tabs again", 10, async || {
            js(&c, "return document.getElementById('tabs').offsetParent !== null && document.getElementById('results').offsetParent === null;").await == json!(true)
        })
        .await;
        assert_eq!(
            js(&c, "return document.getElementById('search').value;").await,
            json!("")
        );

        // ---- Needs attention (frame "Needs attention").
        show_state(&c, &state, busy(now), &format!("{HOME}; setPage('attention')")).await;
        assert_eq!(
            texts(&c, ".notice-title").await,
            [
                "Could not upload \u{201c}Winter recital order.docx\u{201d}",
                "\u{201c}Recital budget.xlsx\u{201d} changed in two places",
                "Sign in to OneDrive again",
            ]
        );
        // The meta lines of the frame, from the items' fields and the
        // fixed clock (SERVICE-BATCH 2.3).
        assert_eq!(
            texts(&c, ".notice .meta").await,
            [
                "OneDrive · Studio · 8:05 PM",
                "Google Drive · Audiobooks · 7:37 PM",
                "OneDrive · Studio · 6:12 PM",
            ]
        );
        assert_eq!(text(&c, ".reassure").await, "Nothing has been deleted from the cloud.");
        // The page title as the frame has it: 16 px (--text-lg), Besley 600.
        let title = js(&c, "const s = getComputedStyle(document.querySelector('.page-head h1')); return [s.fontSize, s.fontFamily.split(',')[0].replace(/[\"']/g, '').trim(), s.fontWeight];").await;
        assert_eq!(title, json!(["16px", "Besley", "600"]), "the Needs attention title");
        assert_eq!(
            js(
                &c,
                "return [...document.querySelectorAll('.notice')].map(n => !!n.querySelector('.dismiss'));"
            )
            .await,
            json!([true, true, true]),
            "each conflict is dismissed on its own (SERVICE-BATCH 2.2)"
        );
        assert_eq!(
            texts(&c, ".notice:nth-child(2) .notice-actions .button").await,
            ["Show in folder", "Mark as done"]
        );
        shot(&c, &format!("needs-attention-{theme}")).await;
        // The app opens this page itself (a click on the "needs
        // attention" notification): from home, its hook shows the page.
        show_state(&c, &state, busy(now), HOME).await;
        let page = js(&c, "window.onOpenAttention(); return [document.getElementById('attention').classList.contains('hidden'), document.getElementById('home').classList.contains('hidden')];").await;
        assert_eq!(
            page,
            json!([false, true]),
            "the app's hook opens the Needs attention page"
        );
        // A click on a notification (SERVICE-BATCH 3.3): from the Needs
        // attention page, the panel at the tab the click names.
        for (t, id) in [
            ("trash", "tab-trash"),
            ("activity", "tab-activity"),
            ("nonsense", "tab-drives"),
        ] {
            js(&c, &format!("window.onOpenTab('{t}'); return 0;")).await;
            let got = js(
                &c,
                &format!("return [document.getElementById('home').classList.contains('hidden'), document.getElementById('{id}').getAttribute('aria-selected')];"),
            )
            .await;
            assert_eq!(got, json!([false, "true"]), "a click naming {t} opens {id}");
        }
        js(&c, "window.onOpenTab('drives'); return 0;").await;

        // ---- The More menu (frame "More menu with Quit").
        show_state(
            &c,
            &state,
            busy(now),
            &format!("{HOME}; document.getElementById('more').click()"),
        )
        .await;
        assert_eq!(
            texts(&c, "#menu .menu-item").await,
            ["Help and feedback", "Quit Arborclone\u{2026}"]
        );
        shot(&c, &format!("more-menu-{theme}")).await;

        // ---- A tooltip (frame "Top bar tooltips").
        show_state(
            &c,
            &state,
            busy(now),
            &format!("{HOME}; showTip(document.getElementById('folder'))"),
        )
        .await;
        assert_eq!(text(&c, "#tooltip").await, "Open Arborclone folder");
        shot(&c, &format!("tooltip-{theme}")).await;

        // ---- Not set up yet (frame "Not set up yet").
        show_state(&c, &state, not_set_up(now), HOME).await;
        // The card sits centred in the space between the bars.
        let mid = js(&c, "const r = (e) => e.getBoundingClientRect(); const sc = r(document.getElementById('first-run')); const card = r(document.querySelector('#first-run .card')); return [Math.round(card.top - sc.top), Math.round(sc.bottom - card.bottom)];").await;
        let (above, below) = (mid[0].as_i64().unwrap(), mid[1].as_i64().unwrap());
        assert!(
            above > 0 && (above - below).abs() <= 2,
            "the not-set-up card is centred: {mid}"
        );
        assert_eq!(text(&c, "#status-text").await, "Not set up yet");
        assert_eq!(
            js(&c, "return document.getElementById('pause').offsetParent === null;").await,
            json!(true),
            "no Pause all"
        );
        assert_eq!(
            js(
                &c,
                "return document.getElementById('badge').classList.contains('hidden');"
            )
            .await,
            json!(true)
        );
        assert!(text(&c, "#first-run-text").await.contains(ROOT));
        assert_eq!(
            js(
                &c,
                "const i = document.querySelector('.logo-leaf'); return i.complete && i.naturalWidth > 0;"
            )
            .await,
            json!(true)
        );
        shot(&c, &format!("not-set-up-{theme}")).await;

        // ---- Trash (frame "Trash").
        show_state(&c, &state, busy(now), &format!("{HOME}; setTab('trash')")).await;
        assert_eq!(
            text(&c, "#trash-intro").await,
            "Files you deleted on this computer. They are still in the cloud until you empty the Trash."
        );
        assert_eq!(text(&c, "#trash-summary").await, "4 items \u{b7} 1.3 GB");
        assert_eq!(
            texts(&c, "#trash-head .button").await,
            ["Restore all", "Empty Trash\u{2026}"]
        );
        assert_eq!(
            texts(&c, "#list .file-row .file-name").await,
            [
                "Spring 2027 handouts.zip",
                "Rehearsal take 3.m4a",
                "Old lesson plan.docx",
                "IMG_2041.jpg"
            ]
        );
        assert_eq!(
            texts(&c, "#list .file-row .meta").await[0],
            "Yesterday \u{b7} 48 MB \u{b7} pCloud"
        );
        assert_eq!(
            texts(&c, "#list .file-row .button").await,
            ["Restore", "Restore", "Restore", "Restore"]
        );
        assert_eq!(
            js(
                &c,
                "return document.querySelectorAll('#list .file-row .cloud-mark').length;"
            )
            .await,
            json!(4),
            "each row says it is still in the cloud"
        );
        shot(&c, &format!("trash-{theme}")).await;

        // ---- The Empty Trash question (frame "Empty Trash question").
        js(
            &c,
            "document.querySelector('#trash-head .button.danger').click(); return true;",
        )
        .await;
        wait_until("the Empty Trash question", 10, async || {
            js(
                &c,
                "return !document.getElementById('dialog').classList.contains('hidden');",
            )
            .await
                == json!(true)
        })
        .await;
        assert_eq!(text(&c, "#dialog h2").await, "Empty the Trash?");
        assert_eq!(
            texts(&c, "#dialog p").await,
            [
                "4 items (1.3 GB) will be removed from their clouds.",
                "Where a cloud has a trash of its own, they go there, and you can restore them on its website for a while."
            ]
        );
        assert_eq!(text(&c, "#dialog label.checkbox").await, "Don't ask again");
        assert_eq!(
            texts(&c, "#dialog .dialog-buttons .button").await,
            ["Empty Trash", "Cancel"],
            "Windows order: the main button, then Cancel"
        );
        let scrim = js(&c, "const r = document.getElementById('scrim').getBoundingClientRect(); return [r.width === innerWidth, r.height === innerHeight, getComputedStyle(document.getElementById('scrim')).backgroundColor];").await;
        assert_eq!(
            scrim,
            json!([true, true, "rgba(0, 0, 0, 0.45)"]),
            "the scrim covers the panel"
        );
        shot(&c, &format!("empty-trash-question-{theme}")).await;
        js(
            &c,
            "document.querySelector('#dialog .dialog-buttons .button:last-child').click(); return true;",
        )
        .await;
        assert_eq!(
            js(
                &c,
                "return document.getElementById('dialog').classList.contains('hidden');"
            )
            .await,
            json!(true),
            "Cancel closes the question"
        );

        // ---- The Trash, empty (frame "Trash, empty").
        show_state(&c, &state, empty_trash(now), &format!("{HOME}; setTab('trash')")).await;
        assert_eq!(texts(&c, ".tab").await[2], "Trash");
        assert_eq!(text(&c, ".empty-state h2").await, "The Trash is empty");
        assert_eq!(
            text(&c, ".empty-state p").await,
            "Files you delete in the Arborclone folder wait here, and stay in the cloud until you empty the Trash."
        );
        assert_eq!(
            js(
                &c,
                "return document.getElementById('trash-head').classList.contains('hidden');"
            )
            .await,
            json!(true),
            "nothing to restore or empty"
        );
        shot(&c, &format!("trash-empty-{theme}")).await;

        // ---- A long list fades where there is more (DESIGN.md section 12).
        show_state(&c, &state, long_trash(now), &format!("{HOME}; setTab('trash')")).await;
        let fades = "const l = document.getElementById('list'); return [l.classList.contains('fade-top'), l.classList.contains('fade-bottom')];";
        assert_eq!(
            js(&c, fades).await,
            json!([false, true]),
            "at the top: a fade at the bottom only"
        );
        js(&c, "const l = document.getElementById('list'); l.scrollTop = 120; l.dispatchEvent(new Event('scroll')); return true;").await;
        assert_eq!(js(&c, fades).await, json!([true, true]), "in the middle: both");
        js(&c, "const l = document.getElementById('list'); l.scrollTop = l.scrollHeight; l.dispatchEvent(new Event('scroll')); return true;").await;
        assert_eq!(js(&c, fades).await, json!([true, false]), "at the end: the top only");
        let mask = js(
            &c,
            "return getComputedStyle(document.getElementById('list')).webkitMaskImage;",
        )
        .await;
        assert!(
            mask.as_str().unwrap().contains("linear-gradient"),
            "the fade is a mask: {mask}"
        );
        shot(&c, &format!("trash-long-scrolled-{theme}")).await;

        // ---- The Quit question (frame "Quit question").
        show_state(&c, &state, busy(now), &format!("{HOME}; openDrives.add(2)")).await;
        js(&c, "document.getElementById('more').click(); [...document.querySelectorAll('#menu .menu-item')].pop().click(); return true;").await;
        assert_eq!(text(&c, "#dialog h2").await, "Quit Arborclone?");
        assert_eq!(
            texts(&c, "#dialog p").await,
            [
                "Syncing stops until you open Arborclone again, and cloud-only files won't open while it is closed.",
                "1 upload is in progress. It starts again from the beginning next time."
            ]
        );
        assert_eq!(
            texts(&c, "#dialog .dialog-buttons .button").await,
            ["Quit Arborclone", "Cancel"]
        );
        shot(&c, &format!("quit-question-{theme}")).await;
        js(
            &c,
            "document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' })); return true;",
        )
        .await;
        assert_eq!(
            js(
                &c,
                "return document.getElementById('dialog').classList.contains('hidden');"
            )
            .await,
            json!(true),
            "Esc closes the question, not the panel"
        );

        // ---- More drive states (frame "More drive states").
        show_state(&c, &state, more_states(now), HOME).await;
        assert_eq!(
            texts(&c, ".drive-head .status-badge").await[6..],
            ["Waiting for Home NAS", "Disconnected"]
        );
        assert_eq!(
            js(
                &c,
                "return [...document.querySelectorAll('.drive-head .status-badge')].slice(6).map(b => b.className);"
            )
            .await,
            json!(["status-badge tone-muted", "status-badge tone-hollow"])
        );
        assert_eq!(texts(&c, ".logo-tile.letter").await, ["W"]);
        assert_eq!(
            js(&c, "return document.querySelector('.drive.disconnected') !== null;").await,
            json!(true),
            "the disconnected drive is greyed"
        );
        shot(&c, &format!("more-drive-states-{theme}")).await;

        // ---- States without a frame.
        show_state(&c, &state, waiting_on_you(now), HOME).await;
        assert_eq!(
            text(&c, "#status-text").await,
            "Needs attention",
            "never Up to date while items are open"
        );
        assert_eq!(
            js(&c, "return document.getElementById('status').className;").await,
            "status tone-warn"
        );
        shot(&c, &format!("footer-needs-attention-{theme}")).await;

        show_state(&c, &state, up_to_date(now), &format!("{HOME}; openDrives.add(1)")).await;
        assert_eq!(text(&c, "#status-text").await, "Up to date");
        assert_eq!(
            js(
                &c,
                "return document.getElementById('badge').classList.contains('hidden');"
            )
            .await,
            json!(true)
        );
        shot(&c, &format!("up-to-date-{theme}")).await;

        show_state(&c, &state, all_paused(now), HOME).await;
        assert_eq!(text(&c, "#status-text").await, "Paused");
        assert_eq!(text(&c, "#pause").await, "Resume all");
        shot(&c, &format!("paused-{theme}")).await;

        show_state(&c, &state, odd_ones(now), &format!("{HOME}; openDrives.add(9)")).await;
        assert_eq!(
            texts(&c, ".drive-head .status-badge").await,
            [
                "Up to date",
                "Up to date",
                "Disconnected",
                "Waiting for Koofr",
                "Up to date",
                "Up to date",
                "Up to date"
            ]
        );
        assert_eq!(
            texts(&c, ".logo-tile.letter").await,
            ["A", "W"],
            "alias and WebDAV drives get their service's letter"
        );
        assert_eq!(text(&c, ".drive.open .empty").await, "No recent activity");
        shot(&c, &format!("other-drives-{theme}")).await;
    }

    // ---- The buttons make the right calls.
    calls.lock().unwrap().clear();
    show_state(&c, &state, busy(now), &format!("{HOME}; setPage('attention')")).await;
    js(
        &c,
        "document.querySelector('.notice:nth-child(2) .notice-actions .button:nth-child(2)').click(); return true;",
    )
    .await;
    js(
        &c,
        "document.querySelector('.notice:nth-child(1) .dismiss').click(); return true;",
    )
    .await;
    js(
        &c,
        "document.querySelector('.notice:nth-child(1) .notice-actions .button').click(); return true;",
    )
    .await;
    wait_until("the calls", 10, async || {
        !called(&calls, "conflicts.resolve").is_empty()
            && !called(&calls, "attention.dismiss").is_empty()
            && !called(&calls, "attention.retry").is_empty()
    })
    .await;
    assert_eq!(called(&calls, "conflicts.resolve"), [json!({ "id": 5 })]);
    assert_eq!(called(&calls, "attention.dismiss"), [json!({ "key": "failed:12" })]);
    assert_eq!(called(&calls, "attention.retry"), [json!({ "id": 12 })]);
    // A conflict's own X dismisses that conflict only (SERVICE-BATCH 2.2).
    js(
        &c,
        "document.querySelector('.notice:nth-child(2) .dismiss').click(); return true;",
    )
    .await;
    wait_until("the conflict's dismiss", 10, async || {
        called(&calls, "attention.dismiss").len() == 2
    })
    .await;
    assert_eq!(called(&calls, "attention.dismiss")[1], json!({ "key": "conflict:5" }));
    // All activity's drive filter asks the service for that drive's rows
    // (SERVICE-BATCH 2.4), and each drive's card its own newest files.
    calls.lock().unwrap().clear();
    show_state(
        &c,
        &state,
        busy(now),
        &format!("{HOME}; setTab('activity'); filter.drive_id = 2"),
    )
    .await;
    wait_until("activity for drive 2", 10, async || {
        called(&calls, "activity").iter().any(|p| p["drive_id"] == json!(2))
    })
    .await;
    assert!(
        called(&calls, "activity")
            .iter()
            .any(|p| p["per_drive"].is_number() && p["files_only"] == json!(true)),
        "{:?}",
        called(&calls, "activity")
    );
    js(&c, "filter.drive_id = null; return true;").await;
    show_state(&c, &state, busy(now), HOME).await;
    js(&c, "document.getElementById('pause').click(); return true;").await;
    wait_until("pause_all", 10, async || !called(&calls, "pause_all").is_empty()).await;
    show_state(&c, &state, all_paused(now), HOME).await;
    js(&c, "document.getElementById('pause').click(); return true;").await;
    wait_until("resume_all", 10, async || !called(&calls, "resume_all").is_empty()).await;
    // A drive's ••• menu: Pause goes to that drive.
    show_state(&c, &state, busy(now), &format!("{HOME}; openDrives.add(2)")).await;
    js(
        &c,
        "document.querySelector('.drive.open .drive-actions .icon-button').click(); return true;",
    )
    .await;
    assert_eq!(
        texts(&c, "#menu .menu-item").await,
        [
            "Refresh",
            "Pause",
            "Details\u{2026}",
            "Disconnect\u{2026}",
            "Remove\u{2026}"
        ]
    );
    js(
        &c,
        "[...document.querySelectorAll('#menu .menu-item')].find(b => b.textContent === 'Pause').click(); return true;",
    )
    .await;
    wait_until("drive.pause", 10, async || !called(&calls, "drive.pause").is_empty()).await;
    assert_eq!(called(&calls, "drive.pause"), [json!({ "drive_id": 2 })]);
    // Show all … activity: All activity for that drive.
    js(&c, "document.querySelector('.drive.open .link').click(); return true;").await;
    wait_until("All activity for OneDrive", 10, async || {
        js(&c, "return tab === 'activity' && filter.drive_id === 2 && document.getElementById('filter-drive').value === '2';").await == json!(true)
    })
    .await;

    // ---- Restore, Restore all, Empty Trash: the calls, with the items shown.
    calls.lock().unwrap().clear();
    *UI.lock().unwrap() = json!({});
    show_state(&c, &state, busy(now), &format!("{HOME}; setTab('trash')")).await;
    js(
        &c,
        "document.querySelectorAll('#list .file-row .button')[1].click(); return true;",
    )
    .await;
    wait_until("trash.restore", 10, async || {
        !called(&calls, "trash.restore").is_empty()
    })
    .await;
    assert_eq!(called(&calls, "trash.restore"), [json!({ "id": 22 })]);
    js(
        &c,
        "document.querySelector('#trash-head .button.secondary').click(); return true;",
    )
    .await;
    wait_until("Restore all", 10, async || called(&calls, "trash.restore").len() == 2).await;
    assert_eq!(called(&calls, "trash.restore")[1], json!({ "all": true }));
    // Empty Trash: asks; "Don't ask again" is kept; the items shown, only.
    js(
        &c,
        "document.querySelector('#trash-head .button.danger').click(); return true;",
    )
    .await;
    assert!(
        called(&calls, "trash.empty").is_empty(),
        "nothing is emptied before the answer"
    );
    js(&c, "document.querySelector('#dialog input[type=checkbox]').click(); document.querySelector('#dialog .dialog-buttons .button.primary').click(); return true;").await;
    wait_until("trash.empty", 10, async || !called(&calls, "trash.empty").is_empty()).await;
    assert_eq!(
        called(&calls, "trash.empty"),
        [json!({ "confirm": true, "ids": [21, 22, 23, 24] })]
    );
    wait_until("the choice is kept", 10, async || {
        !called(&calls, "settings.set").is_empty()
    })
    .await;
    assert_eq!(
        called(&calls, "settings.set"),
        [json!({ "ui": { "ask_before_empty": false } })]
    );
    // Next time, no question; the button says so.
    show_state(&c, &state, busy(now), &format!("{HOME}; setTab('trash')")).await;
    assert_eq!(texts(&c, "#trash-head .button").await, ["Restore all", "Empty Trash"]);
    js(
        &c,
        "document.querySelector('#trash-head .button.danger').click(); return true;",
    )
    .await;
    wait_until("trash.empty again", 10, async || {
        called(&calls, "trash.empty").len() == 2
    })
    .await;
    assert_eq!(
        js(
            &c,
            "return document.getElementById('dialog').classList.contains('hidden');"
        )
        .await,
        json!(true),
        "no question once the person said so"
    );
    // Settings > General turns the question back on; the panel asks again.
    *UI.lock().unwrap() = json!({ "ask_before_empty": true });
    show_state(&c, &state, busy(now), &format!("{HOME}; setTab('trash')")).await;
    js(
        &c,
        "document.querySelector('#trash-head .button.danger').click(); return true;",
    )
    .await;
    assert_eq!(text(&c, "#dialog h2").await, "Empty the Trash?");
    assert_eq!(called(&calls, "trash.empty").len(), 2);
    // A double click on the answer empties once (the old window's 700 ms guard).
    js(&c, "const b = document.querySelector('#dialog .dialog-buttons .button.primary'); b.click(); b.click(); return true;").await;
    wait_until("trash.empty a third time", 10, async || {
        called(&calls, "trash.empty").len() == 3
    })
    .await;
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert_eq!(called(&calls, "trash.empty").len(), 3, "one answer, one call");
    // The question never shows a list it did not empty: with the items
    // gone the Trash shows empty, no question left over.
    show_state(&c, &state, empty_trash(now), "").await;
    assert_eq!(
        js(
            &c,
            "return document.getElementById('dialog').classList.contains('hidden');"
        )
        .await,
        json!(true)
    );

    // ---- Quit asks first, in the panel; nothing stops before the answer.
    show_state(&c, &state, busy(now), HOME).await;
    let windows = c.windows().await.unwrap().len();
    js(&c, "document.getElementById('more').click(); [...document.querySelectorAll('#menu .menu-item')].pop().click(); return true;").await;
    assert_eq!(text(&c, "#dialog h2").await, "Quit Arborclone?");
    assert_eq!(c.windows().await.unwrap().len(), windows, "no Quit window");
    assert!(called(&calls, "shutdown").is_empty(), "nothing stops before the answer");
    js(
        &c,
        "document.querySelector('#dialog .dialog-buttons .button:last-child').click(); return true;",
    )
    .await;
    assert_eq!(
        js(
            &c,
            "return document.getElementById('dialog').classList.contains('hidden');"
        )
        .await,
        json!(true)
    );
    let _ = c.close().await;
}

// ------------------------------------------------- clicks at the very start

/// What the panel says and shows, for the tests of an early click.
async fn seen(c: &Wd) -> Value {
    js(
        c,
        "const v = (id) => !document.getElementById(id).classList.contains('hidden'); \
         return { attention: v('attention'), home: v('home'), dialog: v('dialog') && document.getElementById('dialog-title').textContent, \
                  tab: document.querySelector('[role=tab][aria-selected=true]')?.id, status: document.getElementById('status-text').textContent, \
                  told_shown: timer !== null, answered: !!model };",
    )
    .await
}

const NOT_RUNNING: &str = "background service is not running";

/// The app is started by a click (or clicked right after it starts) while
/// its service takes `slow` to answer. The click must be followed however
/// early it came, and the panel must not say that the service is not
/// running while it is being started.
async fn early_click(click: &str, slow: Duration, followed: impl Fn(&Value) -> bool) {
    let tmp = arborclone_testdir::tempdir().unwrap();
    let pipe = format!(r"\\.\pipe\arborclone-early-{click}-{}", std::process::id());
    // A program that starts and never answers: the stand-in service
    // answers in its place, once the time has passed.
    let program = Path::new(&std::env::var_os("SystemRoot").unwrap()).join(r"System32\where.exe");
    let driver = start_driver_with(
        &pipe,
        tmp.path(),
        &[
            ("ARBORCLONE_CLICK_AT_START", click),
            ("ARBORCLONE_DAEMON", program.to_str().unwrap()),
        ],
    );
    let c = session_with(&driver, &[]).await;
    wait_until("the panel's page", 30, async || {
        js(&c, "return typeof refresh === 'function';").await == json!(true)
    })
    .await;
    // Nothing answers yet: what the panel says in the meantime.
    let t = Instant::now();
    let mut said = Vec::new();
    while t.elapsed() < slow {
        let s = seen(&c).await["status"].as_str().unwrap_or_default().to_string();
        if said.last() != Some(&s) {
            said.push(s);
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let calls: Calls = Default::default();
    let state = Arc::new(Mutex::new(busy(FIXED_NOW)));
    tokio::spawn(serve(pipe, state, calls));
    // Nobody touches the panel: it finds out by itself.
    let t = Instant::now();
    loop {
        let s = seen(&c).await;
        if s["answered"] == true && s["told_shown"] == true && followed(&s) {
            break;
        }
        assert!(
            t.elapsed() < Duration::from_secs(10),
            "{click}: the click was not followed: {s}; before the service answered it said {said:?}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(
        !said.iter().any(|s| s.contains(NOT_RUNNING)),
        "{click}: said the service is not running while it was being started: {said:?}"
    );
    assert_eq!(
        said.last().map(String::as_str),
        Some("Starting Arborclone\u{2026}"),
        "{click}: {said:?}"
    );
    let _ = c.close().await;
}

/// D10c of the 22 Dec run: a notification clicked with Arborclone closed.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "drives the tray panel: ARBORCLONE_WEBDRIVER=1, ARBORCLONE_WEBDRIVER_PANEL=1 and --include-ignored"]
async fn a_notification_click_that_starts_the_app_opens_its_page() {
    if !enabled() {
        return;
    }
    early_click("attention", Duration::from_secs(4), |s| {
        s["attention"] == true && s["home"] == false
    })
    .await;
    early_click("trash", Duration::from_secs(1), |s| {
        s["home"] == true && s["tab"] == "tab-trash"
    })
    .await;
}

/// The tray icon clicked right after the start, and the tray menu's Quit.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "drives the tray panel: ARBORCLONE_WEBDRIVER=1, ARBORCLONE_WEBDRIVER_PANEL=1 and --include-ignored"]
async fn a_tray_click_right_after_the_start_is_followed() {
    if !enabled() {
        return;
    }
    early_click("tray", Duration::from_secs(4), |s| {
        s["home"] == true && s["attention"] == false && s["tab"] == "tab-drives"
    })
    .await;
    early_click("quit", Duration::from_secs(1), |s| s["dialog"] == "Quit Arborclone?").await;
}

/// The service that cannot be started: the panel says so, and stops saying
/// it by itself once a service answers.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "drives the tray panel: ARBORCLONE_WEBDRIVER=1, ARBORCLONE_WEBDRIVER_PANEL=1 and --include-ignored"]
async fn not_running_is_said_only_while_it_is_true() {
    if !enabled() {
        return;
    }
    let tmp = arborclone_testdir::tempdir().unwrap();
    let pipe = format!(r"\\.\pipe\arborclone-early-down-{}", std::process::id());
    let driver = start_driver_with(&pipe, tmp.path(), &[("ARBORCLONE_CLICK_AT_START", "tray")]);
    let c = session_with(&driver, &[]).await;
    wait_until("the panel says that the service is not running", 30, async || {
        js(&c, "return typeof refresh === 'function';").await == json!(true)
            && seen(&c).await["status"]
                .as_str()
                .unwrap_or_default()
                .contains(NOT_RUNNING)
    })
    .await;
    let state = Arc::new(Mutex::new(busy(FIXED_NOW)));
    let service = tokio::spawn(serve(pipe, state, Default::default()));
    wait_until("the panel notices the service by itself", 10, async || {
        let s = seen(&c).await;
        s["answered"] == true && !s["status"].as_str().unwrap_or_default().contains(NOT_RUNNING)
    })
    .await;
    service.abort();
    let _ = c.close().await;
}

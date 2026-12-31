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

use fantoccini::actions::{InputSource, MouseActions, PointerAction, MOUSE_BUTTON_LEFT, MOUSE_BUTTON_RIGHT};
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
                        // With "live", what is deleted is gone from the
                        // list, as in the service.
                        "trash.empty" if s["live"] == json!(true) => {
                            let mut s = s;
                            let ids = req["params"]["ids"].as_array().cloned().unwrap_or_default();
                            let list = s["trash.list"].as_array_mut().unwrap();
                            let before = list.len();
                            list.retain(|t| !ids.contains(&t["id"]));
                            json!({ "deleted": before - list.len(), "still_working": false })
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
    let service = match kind {
        "drime" => "Drime",
        "onedrive" => "OneDrive",
        "drive" => "Google Drive",
        "dropbox" => "Dropbox",
        "pcloud" => "pCloud",
        other => other,
    };
    json!({
        "id": id, "name": name, "type": kind, "remote": remote, "state": "connected",
        "service": service,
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
        "id": 1, "drive_id": 2, "drive": "OneDrive", "path": "Audiobooks/Project Hail Mary.m4b",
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
        // Where it is now (D-136): in the Trash, gone under its old name,
        // or still there.
        let now_at = match id {
            5 => json!({ "is": "trash", "trash_id": 21, "deleted_at": now - 26 * 60 * min }),
            4 => json!({ "is": "gone", "deleted_at": null }),
            _ => json!({ "is": "here" }),
        };
        json!({ "id": id, "at": now - ago, "drive_id": drive, "path": path, "kind": kind,
                "message": message, "is_error": err, "details": null, "size": size, "is_dir": false,
                "now_at": now_at })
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
              "at": now - 10 * min, "path": "Winter recital order.docx",
              "title": "Could not upload \u{201c}Winter recital order.docx\u{201d}",
              "text": "Arborclone tried several times. The file is safe on this computer.",
              "details": "HTTP 503 Service Unavailable" },
            // One item per conflict (SERVICE-BATCH 2.2).
            { "kind": "conflict", "key": "conflict:5", "conflict_id": 5, "drive_id": 3,
              "drive": "Google Drive · Audiobooks", "service": "Google Drive", "at": now - 38 * min,
              "path": "Budgets/Recital budget.xlsx",
              "local_path": format!(r"{ROOT}\Google Drive · Audiobooks\Budgets\Recital budget (conflict 2026-12-17).xlsx"),
              "title": "\u{201c}Recital budget.xlsx\u{201d} changed in two places",
              "text": "Arborclone kept both. Yours is next to it as a conflict copy." },
            { "kind": "sign_in", "key": "sign_in:studio", "drive_id": 6, "remote": "studio",
              "drive": "OneDrive · Studio", "service": "OneDrive", "at": now - 123 * min,
              "title": "Sign in to OneDrive again",
              "text": "This drive can't sync until the sign-in works again. What you change here is kept." },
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
        "id": 2, "drive_id": 1, "drive": "Drime", "path": "Scores/Bach, Cello Suite No. 1.pdf",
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
    nas["waiting"] = json!("Home NAS is not letting Arborclone in right now. Nothing is wrong with your files.");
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
        // What opens or slides has arrived (a move held still stays so).
        let t = Instant::now();
        while js(
            c,
            "return document.getAnimations().some((a) => a.playState === 'running');",
        )
        .await
            == json!(true)
            && t.elapsed() < Duration::from_secs(2)
        {
            tokio::time::sleep(Duration::from_millis(40)).await;
        }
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
            texts(&c, ".drive-head .words").await,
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
        assert_eq!(text(&c, ".drive.open .link").await, "Show all activity");
        assert_eq!(
            js(
                &c,
                "return document.querySelector('.drive.open .link').getAttribute('aria-label');"
            )
            .await,
            json!("Show all activity of OneDrive")
        );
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
            rows.iter().any(|r| r.starts_with("In Arborclone's Trash · ")),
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
            "Still in the cloud until you empty the Trash."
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
        // Two icons on each row, named for a screen reader (D-114). That
        // the items are still in the cloud, the line above the list says.
        assert_eq!(
            js(&c, "return [...document.querySelectorAll('#list .file-row')].map(r => [...r.querySelectorAll('button')].map(b => [b.textContent, b.getAttribute('aria-label')]));").await,
            json!(vec![json!([["", "Restore to File Explorer"], ["", "Delete from the cloud"]]); 4])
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
                "If a cloud has its own trash, you can restore them there for a while."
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
            "Files you delete wait here. They stay in the cloud until you empty the Trash."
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
                "Syncing stops, and cloud-only files won't open until you start it again.",
                "1 upload will start over next time."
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
            texts(&c, ".drive-head .words").await[6..],
            ["Waiting for Home NAS", "Disconnected"]
        );
        assert_eq!(
            js(
                &c,
                "return [...document.querySelectorAll('.drive-head .pt')].slice(6).map(b => b.className);"
            )
            .await,
            json!(["pt tone-muted", "pt tone-hollow"])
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
            texts(&c, ".drive-head .words").await,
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
        "document.querySelector('.drive.open .drive-head [data-part=more]').click(); return true;",
    )
    .await;
    assert_eq!(
        menu_shown(&c).await,
        [
            "Open folder",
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
        "document.querySelectorAll('#list .file-row [data-part=restore]')[1].click(); return true;",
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
    asks(&c, "Empty the Trash?").await;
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

// ------------------------------------------------- menus, the Trash's rows

/// A real press of a mouse button, `times` times (0: the pointer only goes
/// there), `dx` and `dy` from the middle of the thing.
async fn press(c: &Wd, css: &str, button: u64, times: usize, (dx, dy): (f64, f64)) {
    let at = js(c, &format!("const r = document.querySelector({css:?}).getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2];")).await;
    let at = |i: usize, d: f64| (at[i].as_f64().unwrap() + d).round();
    let mut m = MouseActions::new("mouse".into()).then(PointerAction::MoveTo {
        duration: Some(Duration::ZERO),
        x: at(0, dx),
        y: at(1, dy),
    });
    for _ in 0..times {
        m = m
            .then(PointerAction::Down { button })
            .then(PointerAction::Up { button });
    }
    c.perform_actions(m).await.unwrap();
}

/// Keys to what has the focus. A list drawn again just after that was looked
/// up has another element in its place, with the focus, and a question that
/// was just closed takes the looked up button with it: then nothing was
/// typed yet, and what has the focus is looked up again. A keyboard has no
/// such gap. The focus on something that stays hidden is a fault.
async fn keys(c: &Wd, k: &str) {
    let mut last = String::new();
    for _ in 0..5 {
        match c.active_element().await.unwrap().send_keys(k).await {
            Err(e) => {
                last = format!("{e:?}");
                let gap = ["StaleElementReference", "ElementNotInteractable"];
                assert!(gap.iter().any(|g| last.contains(g)), "{last}");
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            Ok(()) => return,
        }
    }
    let at = js(c, "return document.activeElement.outerHTML.slice(0, 300);").await;
    panic!("nothing could be typed five times in a row; the focus is on {at}\n{last}");
}
const ENTER: &str = "\u{e007}";
const SHIFT_F10: &str = "\u{e008}\u{e03a}\u{e000}";
const MENU_KEY_DOWN: &str = "\u{e015}";
const ESC: &str = "\u{e00c}";

async fn menu_shown(c: &Wd) -> Vec<String> {
    wait_until("the menu", 10, async || {
        js(c, "return menuOpen();").await == json!(true)
    })
    .await;
    let inside = js(c, "const r = document.getElementById('menu').getBoundingClientRect(); return r.left >= 0 && r.top >= 0 && r.right <= innerWidth && r.bottom <= innerHeight;").await;
    assert_eq!(inside, json!(true), "the menu is all inside the panel");
    texts(c, "#menu .menu-item").await
}

async fn choose(c: &Wd, label: &str) {
    let found = js(c, &format!("const b = [...document.querySelectorAll('#menu .menu-item')].find(b => b.textContent === {label:?}); if (b) b.click(); return !!b;")).await;
    assert_eq!(found, json!(true), "{label}");
}

async fn dialog_title(c: &Wd) -> Option<String> {
    js(
        c,
        "return dialogOpen() ? document.querySelector('#dialog h2').textContent : null;",
    )
    .await
    .as_str()
    .map(str::to_string)
}

/// A question of the Trash is open. The panel asks the service first, so it
/// comes a moment after the click.
async fn asks(c: &Wd, title: &str) {
    wait_until(title, 10, async || dialog_title(c).await.as_deref() == Some(title)).await;
}

/// The row a file's name stands on, as a selector.
async fn row(c: &Wd, name: &str) -> String {
    let key = js(c, &format!("const r = [...document.querySelectorAll('#list .file-row')].find(r => r.querySelector('.file-name').textContent === {name:?}); return r ? r.dataset.key : null;")).await;
    format!(
        "[data-key='{}']",
        key.as_str().unwrap_or_else(|| panic!("no row {name}"))
    )
}

/// What the menus need of the service, on top of a state.
fn with_menus(mut s: Value) -> Value {
    s["item.actions"] = json!({ "there": true, "is_dir": false, "download": false, "free": true, "web_url": "https://cloud.example/file" });
    s["item.free"] = json!({ "left": [] });
    s["item.download"] = json!({ "started": true });
    s["drive.web_url"] = json!({ "url": "https://cloud.example/drive" });
    s["trash.web_url"] = json!({ "url": "https://cloud.example/trashed" });
    s
}

/// D-114: the right-click menus, the Trash's two icons with "Delete from the
/// cloud?", and the one kind of tooltip, by mouse and by keys, in both
/// themes. Every action names the item that was clicked, whatever the list
/// shows by then.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "drives the tray panel: ARBORCLONE_WEBDRIVER=1, ARBORCLONE_WEBDRIVER_PANEL=1 and --include-ignored"]
async fn the_right_click_menus_and_the_trash_rows_act_on_what_was_clicked() {
    if !enabled() {
        return;
    }
    let tmp = arborclone_testdir::tempdir().unwrap();
    let pipe = format!(r"\\.\pipe\arborclone-panel-menus-{}", std::process::id());
    let now = FIXED_NOW;
    *UI.lock().unwrap() = json!({});
    let state = Arc::new(Mutex::new(with_menus(busy_two(now))));
    let calls: Calls = Default::default();
    tokio::spawn(serve(pipe.clone(), state.clone(), calls.clone()));
    let driver = start_driver(&pipe, tmp.path());
    let c = session(&driver).await;
    wait_until("the panel's page", 30, async || {
        js(&c, "return typeof refresh === 'function' && !!model;").await == json!(true)
    })
    .await;
    // Pages on the web: which one would open.
    js(
        &c,
        "window.opened = []; openPage = async (u) => { window.opened.push(u); }; return true;",
    )
    .await;

    for theme in ["dark", "light"] {
        js(
            &c,
            &format!("localStorage.setItem('appearance', '{theme}'); applyTheme(); return true;"),
        )
        .await;

        // ---- A drive (frame "Right click a drive").
        show_state(&c, &state, with_menus(busy(now)), &format!("{HOME}; openDrives.add(2)")).await;
        wait_until("the open drive's button", 10, async || {
            js(&c, "return [...document.querySelectorAll('.drive.open .drive-head .acts .icon-button:not(.unknown)')].map(b => b.getAttribute('aria-label'));").await
                == json!(["Open folder", "Open on the web", "More for OneDrive"])
        })
        .await;
        shot(&c, &format!("open-on-the-web-{theme}")).await;
        press(&c, "[data-key='drive:2']", MOUSE_BUTTON_RIGHT, 1, (-40.0, 6.0)).await;
        assert_eq!(
            menu_shown(&c).await,
            [
                "Open folder",
                "Open on the web",
                "Refresh",
                "Pause",
                "Details\u{2026}",
                "Disconnect\u{2026}",
                "Remove\u{2026}"
            ]
        );
        assert_eq!(
            js(
                &c,
                "return [...document.querySelectorAll('.marked')].map(e => e.dataset.key);"
            )
            .await,
            json!(["drive:2"])
        );
        shot(&c, &format!("right-click-a-drive-{theme}")).await;
        choose(&c, "Open on the web").await;
        assert_eq!(
            js(&c, "return window.opened.splice(0);").await,
            json!(["https://cloud.example/drive"])
        );
        assert_eq!(
            js(&c, "return document.querySelectorAll('.marked').length;").await,
            json!(0)
        );

        // ---- A file on this computer (frame "Right click a file on this
        // computer").
        show_state(
            &c,
            &state,
            with_menus(busy_two(now)),
            &format!("{HOME}; setTab('activity')"),
        )
        .await;
        let r = row(&c, "Lesson notes, Dec 8.docx").await;
        press(&c, &r, MOUSE_BUTTON_RIGHT, 1, (-60.0, 0.0)).await;
        assert_eq!(
            menu_shown(&c).await,
            ["Open", "Show in folder", "Open on the web", "Free up space"]
        );
        shot(&c, &format!("right-click-a-file-on-this-computer-{theme}")).await;
        js(&c, "closeMenu(); return true;").await;

        // ---- A file that is only in the cloud, with no page of its own.
        let mut s = with_menus(busy_two(now));
        s["item.actions"] = json!({ "there": true, "is_dir": false, "download": true, "free": false, "web_url": null });
        show_state(&c, &state, s, "").await;
        let r = row(&c, "PXL_20261206_160404.jpg").await;
        press(&c, &r, MOUSE_BUTTON_RIGHT, 1, (-60.0, 0.0)).await;
        assert_eq!(menu_shown(&c).await, ["Open", "Show in folder", "Download now"]);
        shot(&c, &format!("right-click-a-cloud-only-file-{theme}")).await;
        js(&c, "closeMenu(); return true;").await;

        // No room: nothing starts, and both sizes are said.
        state.lock().unwrap()["item.download"] =
            json!({ "started": false, "disk": "D:", "needed": 5_368_709_120u64, "free": 1_073_741_824u64 });
        press(&c, &r, MOUSE_BUTTON_RIGHT, 1, (-60.0, 0.0)).await;
        menu_shown(&c).await;
        choose(&c, "Download now").await;
        wait_until("the answer", 10, async || dialog_title(&c).await.is_some()).await;
        assert_eq!(dialog_title(&c).await.unwrap(), "There isn't enough space on D:");
        assert_eq!(
            texts(&c, "#dialog p").await,
            [
                "Downloading PXL_20261206_160404.jpg needs 5.0 GB, and D: has 1.0 GB free.",
                "The size needed includes room to spare, so that the disk doesn't fill up.",
                "Free up at least 4.0 GB there first. Nothing has been downloaded."
            ]
        );
        shot(&c, &format!("download-now-no-space-{theme}")).await;
        js(&c, "closeDialog(); return true;").await;

        // A file that stays when space is freed.
        let mut s = with_menus(busy_two(now));
        s["item.free"] = json!({ "left": ["Lessons/Lesson notes, Dec 8.docx"] });
        show_state(&c, &state, s, "").await;
        let r = row(&c, "Lesson notes, Dec 8.docx").await;
        press(&c, &r, MOUSE_BUTTON_RIGHT, 1, (-60.0, 0.0)).await;
        menu_shown(&c).await;
        choose(&c, "Free up space").await;
        wait_until("the answer", 10, async || dialog_title(&c).await.is_some()).await;
        assert_eq!(dialog_title(&c).await.unwrap(), "1 file stays on this computer");
        shot(&c, &format!("free-up-space-stays-{theme}")).await;
        js(&c, "closeDialog(); return true;").await;

        // ---- The Trash (frames "Right click an item in the Trash" and
        // "Delete from the cloud question").
        let mut s = with_menus(busy(now));
        s["live"] = json!(true);
        show_state(&c, &state, s, &format!("{HOME}; setTab('trash')")).await;
        press(&c, "[data-key='trash:23']", MOUSE_BUTTON_RIGHT, 1, (-60.0, 0.0)).await;
        assert_eq!(
            menu_shown(&c).await,
            ["Restore", "Open on the web", "Delete from the cloud\u{2026}"]
        );
        assert_eq!(
            texts(&c, "#menu .menu-item.danger").await,
            ["Delete from the cloud\u{2026}"]
        );
        shot(&c, &format!("right-click-an-item-in-the-trash-{theme}")).await;
        calls.lock().unwrap().clear();
        choose(&c, "Delete from the cloud\u{2026}").await;
        asks(&c, "Delete from the cloud?").await;
        assert_eq!(
            texts(&c, "#dialog p").await,
            [
                "Old lesson plan.docx (31 KB) will be removed from OneDrive \u{b7} Studio.",
                "If the cloud has its own trash, you can restore it there for a while."
            ]
        );
        assert_eq!(
            texts(&c, "#dialog .dialog-buttons .button").await,
            ["Delete from the cloud", "Cancel"]
        );
        shot(&c, &format!("delete-from-the-cloud-question-{theme}")).await;
        press(
            &c,
            "#dialog .dialog-buttons .button:last-child",
            MOUSE_BUTTON_LEFT,
            1,
            (0.0, 0.0),
        )
        .await;
        assert_eq!(dialog_title(&c).await, None);
        assert!(called(&calls, "trash.empty").is_empty(), "Cancel deletes nothing");

        // ---- Long names, and the tooltips (frames "Trash long names" and
        // "Tooltips").
        let long = "Lakeside Community Orchestra, winter recital 2026, full rehearsal with piano, second take, corrected tempo.m4a";
        let mut s = with_menus(busy(now));
        s["trash.list"][0]["path"] = json!(format!("Recitals/2026/{long}"));
        s["trash.list"][0]["drive_id"] = json!(1);
        s["trash.list"][0]["drive"] = json!("Drime");
        s["trash.list"][1]["path"] = json!("Spring 2027 handouts and practice sheets for everyone");
        s["trash.list"][1]["is_dir"] = json!(true);
        show_state(&c, &state, s, "").await;
        shot(&c, &format!("trash-long-names-{theme}")).await;
        for (css, says, name) in [
            (
                "[data-key='trash:21'] .file-text",
                json!([long, "Drime \u{203a} Recitals \u{203a} 2026"]),
                "tooltip-long-name",
            ),
            (
                "[data-key='trash:23'] [data-part=restore]",
                json!(["Restore to File Explorer"]),
                "tooltip-restore",
            ),
            (
                "[data-key='trash:24'] [data-part=delete]",
                json!(["Delete from the cloud"]),
                "tooltip-delete",
            ),
        ] {
            // A real pointer that rests there: on the place, as a list drawn
            // again takes the element away.
            press(&c, css, MOUSE_BUTTON_LEFT, 0, (0.0, 0.0)).await;
            let tip = "const t = document.getElementById('tooltip'); return t.classList.contains('hidden') ? null : [...t.children].map(e => e.textContent);";
            wait_until(name, 10, async || js(&c, tip).await == says).await;
            let inside = js(&c, "const r = document.getElementById('tooltip').getBoundingClientRect(); return [r.left >= 0 && r.top >= 0 && r.right <= innerWidth && r.bottom <= innerHeight, [Math.round(r.left), Math.round(r.top), Math.round(r.right), Math.round(r.bottom), innerHeight]];").await;
            assert_eq!(inside[0], json!(true), "{name} is inside the panel: {inside}");
            // Until it has faded in.
            tokio::time::sleep(Duration::from_millis(400)).await;
            shot(&c, &format!("{name}-{theme}")).await;
        }
        assert_eq!(
            js(&c, "return document.querySelectorAll('[title]').length;").await,
            json!(0),
            "never Windows' own tooltip"
        );
        js(&c, "hideTip(); return true;").await;
    }

    // ---- The list is drawn again, in another order, with the menu open:
    // the click is for the file that was right-clicked.
    show_state(
        &c,
        &state,
        with_menus(busy_two(now)),
        &format!("{HOME}; setTab('activity')"),
    )
    .await;
    let r = row(&c, "Lesson notes, Dec 8.docx").await;
    press(&c, &r, MOUSE_BUTTON_RIGHT, 1, (-60.0, 0.0)).await;
    menu_shown(&c).await;
    let mut s = with_menus(busy_two(now));
    let list = s["activity"].as_array_mut().unwrap();
    for i in 0..3 {
        list.insert(
            0,
            json!({ "id": 100 + i, "at": now - 1000, "drive_id": 1, "path": format!("New/{i}.txt"), "kind": "upload",
                    "message": format!("Uploaded New/{i}.txt"), "is_error": false, "details": null, "size": 5, "is_dir": false }),
        );
    }
    show_state(&c, &state, s, "").await;
    assert_eq!(js(&c, "return menuOpen();").await, json!(true), "the menu stays open");
    assert_eq!(
        js(
            &c,
            "return [...document.querySelectorAll('.marked .file-name')].map(e => e.textContent);"
        )
        .await,
        json!(["Lesson notes, Dec 8.docx"]),
        "the mark went with its row"
    );
    calls.lock().unwrap().clear();
    choose(&c, "Free up space").await;
    wait_until("item.free", 10, async || !called(&calls, "item.free").is_empty()).await;
    assert_eq!(
        called(&calls, "item.free"),
        [json!({ "drive_id": 2, "path": "Lessons/Lesson notes, Dec 8.docx" })]
    );
    assert_eq!(dialog_title(&c).await, None, "nothing stayed: nothing to say");

    // ---- By keys: Shift+F10 on a row, the arrows, Esc (which gives the
    // row the focus back and leaves the panel open), Enter.
    let r = row(&c, "Studio tour.mp4").await;
    js(&c, &format!("document.querySelector({r:?}).focus(); return true;")).await;
    keys(&c, SHIFT_F10).await;
    menu_shown(&c).await;
    let focus = "const e = document.activeElement; return e.dataset.key || e.textContent;";
    assert_eq!(js(&c, focus).await, json!("Open"));
    keys(&c, MENU_KEY_DOWN).await;
    assert_eq!(js(&c, focus).await, json!("Show in folder"));
    keys(&c, ESC).await;
    assert_eq!(js(&c, "return menuOpen();").await, json!(false));
    assert_eq!(
        js(
            &c,
            &format!("return document.activeElement === document.querySelector({r:?});")
        )
        .await,
        json!(true)
    );
    assert!(called(&calls, "search.place").is_empty());

    // An item that isn't there any more has no menu.
    let mut s = with_menus(busy_two(now));
    s["item.actions"] = json!({ "there": false, "is_dir": false, "download": false, "free": false, "web_url": null });
    show_state(&c, &state, s, "").await;
    calls.lock().unwrap().clear();
    let r = row(&c, "Lesson notes, Dec 8.docx").await;
    press(&c, &r, MOUSE_BUTTON_RIGHT, 1, (-60.0, 0.0)).await;
    wait_until("item.actions", 10, async || !called(&calls, "item.actions").is_empty()).await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(
        js(&c, "return [menuOpen(), document.querySelectorAll('.marked').length];").await,
        json!([false, 0])
    );

    // ---- A name with web code in it is text, wherever it stands.
    let code = "<img src=x onerror='window.hacked=1'>.docx";
    let mut s = with_menus(busy_two(now));
    s["activity"][0]["path"] = json!(format!("<b>x/{code}"));
    s["trash.list"][0]["path"] = json!(code);
    show_state(&c, &state, s, &format!("{HOME}; setTab('activity')")).await;
    assert!(texts(&c, "#list .file-name").await.contains(&code.to_string()));
    js(&c, &format!("showTip([...document.querySelectorAll('#list .file-text')].find(e => e.dataset.tip === {code:?})); return true;")).await;
    assert_eq!(
        js(
            &c,
            "return [...document.getElementById('tooltip').children].map(e => e.textContent);"
        )
        .await,
        json!([code, "OneDrive \u{203a} <b>x"])
    );
    js(&c, "setTab('trash'); return true;").await;
    wait_until("the Trash", 10, async || {
        js(&c, "return !!document.querySelector(\"[data-key='trash:21']\");").await == json!(true)
    })
    .await;
    js(
        &c,
        "document.querySelector(\"[data-key='trash:21'] [data-part=delete]\").click(); return true;",
    )
    .await;
    asks(&c, "Delete from the cloud?").await;
    assert!(texts(&c, "#dialog p").await[0].starts_with(&format!("{code} (48 MB) will be removed from ")));
    assert_eq!(
        js(&c, "return [window.hacked ?? null, document.querySelectorAll('#list img, #dialog img, #dialog b, #tooltip b').length];").await,
        json!([null, 0])
    );
    keys(&c, ESC).await;

    // ---- "Delete from the cloud": the question is open, the list is drawn
    // again with new items above; the answer is for the item asked about.
    let live = |now: i64| {
        let mut s = with_menus(busy(now));
        s["live"] = json!(true);
        s
    };
    show_state(&c, &state, live(now), "").await;
    calls.lock().unwrap().clear();
    press(
        &c,
        "[data-key='trash:22'] [data-part=delete]",
        MOUSE_BUTTON_LEFT,
        1,
        (0.0, 0.0),
    )
    .await;
    asks(&c, "Delete from the cloud?").await;
    let mut s = live(now);
    s["trash.list"].as_array_mut().unwrap().insert(
        0,
        json!({ "id": 40, "drive_id": 1, "drive": "Drime", "path": "Just deleted.txt", "is_dir": false,
                "size": 9u64, "deleted_at": now }),
    );
    show_state(&c, &state, s, "").await;
    // Twice, quickly: one deletion.
    press(
        &c,
        "#dialog .dialog-buttons .button.primary",
        MOUSE_BUTTON_LEFT,
        2,
        (0.0, 0.0),
    )
    .await;
    wait_until("the question closes", 10, async || dialog_title(&c).await.is_none()).await;
    tokio::time::sleep(Duration::from_millis(900)).await;
    assert_eq!(
        called(&calls, "trash.empty"),
        [json!({ "confirm": true, "ids": [22] })],
        "one deletion, of the item asked about"
    );
    assert_eq!(
        texts(&c, "#list .file-name").await,
        [
            "Just deleted.txt",
            "Spring 2027 handouts.zip",
            "Old lesson plan.docx",
            "IMG_2041.jpg"
        ]
    );
    let on_list = "return document.activeElement === document.getElementById('list');";
    assert_eq!(js(&c, on_list).await, json!(true), "the focus is on the list");

    // By keys: Enter on the bin asks, Enter answers, a third one does
    // nothing to the next row.
    calls.lock().unwrap().clear();
    js(
        &c,
        "document.querySelector(\"[data-key='trash:21'] [data-part=delete]\").focus(); return true;",
    )
    .await;
    keys(&c, ENTER).await;
    asks(&c, "Delete from the cloud?").await;
    assert!(called(&calls, "trash.empty").is_empty());
    keys(&c, ENTER).await;
    wait_until("the question closes", 10, async || dialog_title(&c).await.is_none()).await;
    keys(&c, ENTER).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(called(&calls, "trash.empty"), [json!({ "confirm": true, "ids": [21] })]);
    assert_eq!(js(&c, on_list).await, json!(true));

    // ---- "Ask before emptying the Trash" off: no question, by the icon
    // and by the menu; a double click deletes one item, not the next.
    *UI.lock().unwrap() = json!({ "ask_before_empty": false });
    show_state(&c, &state, live(now), "").await;
    calls.lock().unwrap().clear();
    press(
        &c,
        "[data-key='trash:22'] [data-part=delete]",
        MOUSE_BUTTON_LEFT,
        2,
        (0.0, 0.0),
    )
    .await;
    wait_until("trash.empty", 10, async || !called(&calls, "trash.empty").is_empty()).await;
    // Once more where the next row now stands, right after it moved up.
    wait_until("the row is gone", 10, async || {
        js(&c, "return !document.querySelector(\"[data-key='trash:22']\");").await == json!(true)
    })
    .await;
    js(
        &c,
        "document.querySelector(\"[data-key='trash:23'] [data-part=delete]\").click(); return true;",
    )
    .await;
    tokio::time::sleep(Duration::from_millis(1000)).await;
    assert_eq!(dialog_title(&c).await, None, "no question");
    assert_eq!(called(&calls, "trash.empty"), [json!({ "confirm": true, "ids": [22] })]);
    assert_eq!(js(&c, on_list).await, json!(true));
    press(&c, "[data-key='trash:24']", MOUSE_BUTTON_RIGHT, 1, (-60.0, 0.0)).await;
    assert_eq!(
        menu_shown(&c).await,
        ["Restore", "Open on the web", "Delete from the cloud"],
        "no question to come: no dots"
    );
    choose(&c, "Delete from the cloud").await;
    wait_until("trash.empty by the menu", 10, async || {
        called(&calls, "trash.empty").len() == 2
    })
    .await;
    assert_eq!(
        called(&calls, "trash.empty")[1],
        json!({ "confirm": true, "ids": [24] })
    );
    *UI.lock().unwrap() = json!({});

    // ---- It had changed in the cloud: put back, and said.
    let mut s = with_menus(busy(now));
    s["trash.empty"] = json!({ "deleted": 0, "still_working": false });
    show_state(&c, &state, s, "").await;
    tokio::time::sleep(Duration::from_millis(800)).await;
    js(
        &c,
        "document.querySelector(\"[data-key='trash:23'] [data-part=delete]\").click(); return true;",
    )
    .await;
    asks(&c, "Delete from the cloud?").await;
    state.lock().unwrap()["trash.list"]
        .as_array_mut()
        .unwrap()
        .retain(|t| t["id"] != json!(23));
    js(
        &c,
        "document.querySelector('#dialog .dialog-buttons .button.primary').click(); return true;",
    )
    .await;
    wait_until("what became of it", 10, async || {
        dialog_title(&c).await.as_deref() == Some("Old lesson plan.docx was put back")
    })
    .await;
    assert_eq!(
        texts(&c, "#dialog p").await,
        ["It has changed in the cloud since you deleted it, so it was not deleted there."]
    );
    // The loop above ended with the light theme.
    for theme in ["light", "dark"] {
        js(
            &c,
            &format!("localStorage.setItem('appearance', '{theme}'); applyTheme(); return true;"),
        )
        .await;
        shot(&c, &format!("was-put-back-{theme}")).await;
    }
    js(&c, "closeDialog(); return true;").await;

    // Restore, by the menu: this item.
    calls.lock().unwrap().clear();
    press(&c, "[data-key='trash:24']", MOUSE_BUTTON_RIGHT, 1, (-60.0, 0.0)).await;
    menu_shown(&c).await;
    choose(&c, "Restore").await;
    wait_until("trash.restore", 10, async || {
        !called(&calls, "trash.restore").is_empty()
    })
    .await;
    assert_eq!(called(&calls, "trash.restore"), [json!({ "id": 24 })]);
    assert!(called(&calls, "trash.empty").is_empty());

    // "Show in folder" by keys; it puts the panel away, so it comes last.
    show_state(
        &c,
        &state,
        with_menus(busy_two(now)),
        &format!("{HOME}; setTab('activity')"),
    )
    .await;
    let r = row(&c, "Studio tour.mp4").await;
    js(&c, &format!("document.querySelector({r:?}).focus(); return true;")).await;
    keys(&c, SHIFT_F10).await;
    menu_shown(&c).await;
    keys(&c, MENU_KEY_DOWN).await;
    keys(&c, ENTER).await;
    wait_until("search.place", 10, async || !called(&calls, "search.place").is_empty()).await;
    assert_eq!(
        called(&calls, "search.place"),
        [json!({ "drive_id": 4, "path": "Studio tour.mp4" })]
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

/// D-118: "251 files of Books were deleted" on Needs attention, its two
/// buttons and what they call; no x, since only a button answers it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "drives the tray panel: ARBORCLONE_WEBDRIVER=1, ARBORCLONE_WEBDRIVER_PANEL=1 and --include-ignored"]
async fn many_files_deleted_at_once_are_answered_with_one_of_two_buttons() {
    if !enabled() {
        return;
    }
    let tmp = arborclone_testdir::tempdir().unwrap();
    let pipe = format!(r"\\.\pipe\arborclone-panel-many-{}", std::process::id());
    let now = FIXED_NOW;
    *UI.lock().unwrap() = json!({});
    let asking = || {
        let mut s = busy_two(now);
        s["status"]["state"] = json!("Attention needed");
        s["attention"] = json!({ "items": [{
            "kind": "deleted", "key": "deleted:3", "mass_id": 3, "drive_id": 1, "drive": "Books", "service": "Drime",
            "title": "251 files of Books were deleted",
            "text": "They're in Arborclone's Trash and still in the cloud.",
            "at": now - 3 * 60_000,
        }], "dismissed_still_going_on": 0 });
        s["trash.put_back"] = json!({ "restored": 251 });
        s["trash.leave"] = json!({});
        s
    };
    let state = Arc::new(Mutex::new(asking()));
    let calls: Calls = Default::default();
    tokio::spawn(serve(pipe.clone(), state.clone(), calls.clone()));
    let driver = start_driver(&pipe, tmp.path());
    let c = session(&driver).await;
    wait_until("the panel's page", 30, async || {
        js(&c, "return typeof refresh === 'function' && !!model;").await == json!(true)
    })
    .await;
    for theme in ["dark", "light"] {
        js(
            &c,
            &format!("localStorage.setItem('appearance', '{theme}'); applyTheme(); return true;"),
        )
        .await;
        for (label, method) in [("Put them back", "trash.put_back"), ("Leave in Trash", "trash.leave")] {
            show_state(&c, &state, asking(), "setPage('attention')").await;
            wait_until("the item", 10, async || {
                texts(&c, ".notice .notice-title").await == ["251 files of Books were deleted"]
            })
            .await;
            assert_eq!(
                texts(&c, ".notice p").await,
                ["They're in Arborclone's Trash and still in the cloud."]
            );
            assert_eq!(
                texts(&c, ".notice .notice-actions button").await,
                ["Put them back", "Leave in Trash"]
            );
            assert_eq!(
                js(&c, "return document.querySelectorAll('.notice .dismiss').length;").await,
                json!(0)
            );
            if label == "Put them back" {
                shot(&c, &format!("many-files-deleted-{theme}")).await;
            }
            calls.lock().unwrap().clear();
            js(&c, &format!("[...document.querySelectorAll('.notice-actions button')].find(b => b.textContent === {label:?}).click(); return true;")).await;
            wait_until(method, 10, async || !called(&calls, method).is_empty()).await;
            assert_eq!(called(&calls, method), [json!({ "id": 3 })]);
        }

        // ---- Until it is answered, emptying asks, also with "Ask before
        // emptying the Trash" off.
        let includes = "This includes 251 files of Books that were deleted at once.";
        let waiting = || {
            let mut s = asking();
            for t in s["trash.list"].as_array_mut().unwrap() {
                t["always_ask"] = json!(t["id"] == json!(22));
            }
            s["trash.question"] = json!({ "always_ask": true, "includes": [includes] });
            s["trash.empty"] = json!({ "deleted": 4, "still_working": false });
            s
        };
        let empty = "document.querySelector('#trash-head .button.danger').click(); return true;";
        let cancel = "document.querySelector('#dialog .dialog-buttons .button:last-child').click(); return true;";
        for on in [false, true] {
            *UI.lock().unwrap() = json!({ "ask_before_empty": on });
            show_state(&c, &state, waiting(), "setPage('home'); setTab('trash')").await;
            calls.lock().unwrap().clear();
            assert_eq!(texts(&c, "#trash-head .button").await[1], "Empty Trash\u{2026}");
            js(&c, empty).await;
            asks(&c, "Empty the Trash?").await;
            assert_eq!(
                texts(&c, "#dialog p").await,
                [
                    "4 items (1.3 GB) will be removed from their clouds.",
                    includes,
                    "If a cloud has its own trash, you can restore them there for a while."
                ]
            );
            assert_eq!(
                js(&c, "return document.querySelectorAll('#dialog input').length;").await,
                json!(0),
                "no \"Don't ask again\""
            );
            if !on {
                shot(&c, &format!("empty-trash-deleted-at-once-{theme}")).await;
            }
            js(&c, cancel).await;
            // One of those files, by its icon and by its menu.
            js(
                &c,
                "document.querySelector(\"[data-key='trash:22'] [data-part=delete]\").click(); return true;",
            )
            .await;
            asks(&c, "Delete from the cloud?").await;
            js(&c, cancel).await;
            press(&c, "[data-key='trash:22']", MOUSE_BUTTON_RIGHT, 1, (-60.0, 0.0)).await;
            choose(&c, "Delete from the cloud\u{2026}").await;
            asks(&c, "Delete from the cloud?").await;
            js(&c, cancel).await;
            assert!(
                called(&calls, "trash.empty").is_empty(),
                "nothing is deleted without an answer"
            );
            // The answer empties what was shown and leaves the setting.
            js(&c, empty).await;
            asks(&c, "Empty the Trash?").await;
            js(
                &c,
                "document.querySelector('#dialog .dialog-buttons .button.primary').click(); return true;",
            )
            .await;
            wait_until("trash.empty", 10, async || !called(&calls, "trash.empty").is_empty()).await;
            assert_eq!(
                called(&calls, "trash.empty"),
                [json!({ "confirm": true, "ids": [21, 22, 23, 24] })]
            );
            assert!(called(&calls, "settings.set").is_empty());
            assert_eq!(*UI.lock().unwrap(), json!({ "ask_before_empty": on }));
        }
        // Rows that are a moment old don't know of it yet: the service does.
        let mut late = waiting();
        for t in late["trash.list"].as_array_mut().unwrap() {
            t["always_ask"] = json!(false);
        }
        *UI.lock().unwrap() = json!({ "ask_before_empty": false });
        show_state(&c, &state, late, "").await;
        calls.lock().unwrap().clear();
        js(&c, empty).await;
        asks(&c, "Empty the Trash?").await;
        assert!(called(&calls, "trash.empty").is_empty());
        js(&c, cancel).await;
        // Answered: the setting counts again.
        let mut s = waiting();
        for t in s["trash.list"].as_array_mut().unwrap() {
            t["always_ask"] = json!(false);
        }
        s["trash.question"] = json!({ "always_ask": false, "includes": [] });
        show_state(&c, &state, s, "").await;
        js(&c, empty).await;
        wait_until("trash.empty", 10, async || !called(&calls, "trash.empty").is_empty()).await;
        assert_eq!(dialog_title(&c).await, None, "no question");
        *UI.lock().unwrap() = json!({});
    }
    assert_eq!(js(&c, "return window.__errors || [];").await, json!([]));
    let _ = c.close().await;
}

#[path = "webdriver/feel.rs"]
mod feel;

// ------------------------------------------------------- the update card

/// D-137: the update card in each of its states, in both themes: what it
/// says and offers, that each button makes its one call, and that a redraw
/// each second neither moves the focus nor starts the card's motion again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "drives the tray panel: ARBORCLONE_WEBDRIVER=1, ARBORCLONE_WEBDRIVER_PANEL=1 and --include-ignored"]
async fn the_update_card_says_what_is_true_and_acts_only_when_clicked() {
    if !enabled() {
        return;
    }
    const V: &str = "0.1.0-alpha.12";
    let tmp = arborclone_testdir::tempdir().unwrap();
    let pipe = format!(r"\\.\pipe\arborclone-panel-update-{}", std::process::id());
    let now = FIXED_NOW;
    *UI.lock().unwrap() = json!({});
    let with = |u: Value| {
        let mut s = with_menus(busy_two(now));
        s["status"]["update"] = u;
        s["update.install"] = json!({ "started": true });
        s["update.cancel"] = json!({ "cancelled": true });
        s["update.later"] = json!({});
        s
    };
    let state = Arc::new(Mutex::new(with(Value::Null)));
    let calls: Calls = Default::default();
    tokio::spawn(serve(pipe.clone(), state.clone(), calls.clone()));
    let driver = start_driver(&pipe, tmp.path());
    let c = session(&driver).await;
    wait_until("the panel's page", 30, async || {
        js(&c, "return typeof refresh === 'function' && !!model;").await == json!(true)
    })
    .await;
    js(
        &c,
        "window.opened = []; openPage = async (u) => { window.opened.push(u); }; return true;",
    )
    .await;
    let made = |calls: &Calls| -> Vec<(String, Value)> {
        calls
            .lock()
            .unwrap()
            .iter()
            .filter(|(m, _)| m.starts_with("update."))
            .cloned()
            .collect()
    };
    let click = async |css: &str| {
        press(&c, css, 0, 1, (0.0, 0.0)).await;
    };
    let one_call = async |method: &str, p: Value| {
        wait_until(method, 10, async || !made(&calls).is_empty()).await;
        tokio::time::sleep(Duration::from_millis(150)).await;
        assert_eq!(made(&calls), [(method.to_string(), p)]);
        calls.lock().unwrap().clear();
    };
    let words = async || {
        // All of it can be read: nothing is cut off with an ellipsis.
        assert_eq!(
            js(&c, "return [...document.querySelectorAll('#update .update-title, #update .meta, #update button')].filter(e => e.scrollWidth > e.clientWidth + 1).map(e => e.textContent);").await,
            json!([])
        );
        (
            text(&c, "#update .update-title").await,
            text(&c, "#update .update-text .meta").await,
            texts(&c, "#update button").await,
        )
    };
    let v = || json!({ "version": V });

    for theme in ["dark", "light"] {
        js(
            &c,
            &format!("localStorage.setItem('appearance', '{theme}'); applyTheme(); return true;"),
        )
        .await;
        show_state(&c, &state, with(Value::Null), HOME).await;
        assert_eq!(
            js(&c, "return document.getElementById('update').offsetHeight;").await,
            0,
            "no card when there is nothing"
        );
        let badge = text(&c, "#badge").await;

        // ---- Ready: above the search, never on the bell.
        show_state(
            &c,
            &state,
            with(json!({"state": "ready", "version": V, "url": "u"})),
            HOME,
        )
        .await;
        assert_eq!(
            words().await,
            (
                "Update ready".into(),
                format!("Version {V}"),
                vec!["Update now".into(), String::new()]
            )
        );
        assert_eq!(text(&c, "#badge").await, badge);
        assert_eq!(
            js(&c, "const u = document.getElementById('update').getBoundingClientRect(); const s = document.getElementById('search-box').getBoundingClientRect(); return u.height > 40 && u.bottom <= s.top && document.querySelector('#update').scrollWidth <= document.querySelector('#update').clientWidth;").await,
            json!(true)
        );
        assert_eq!(
            js(
                &c,
                "return document.querySelector('#update .icon-button').getAttribute('aria-label');"
            )
            .await,
            "Later"
        );
        shot(&c, &format!("{theme}-update-ready")).await;
        assert_eq!(made(&calls), [], "nothing without a click");
        click("#update .button").await;
        one_call("update.install", v()).await;
        click("#update .icon-button").await;
        one_call("update.later", v()).await;

        // ---- Waiting, with Cancel, which the second click of a double
        // click on Update now doesn't press.
        js(&c, "updateAsked = performance.now() + 60000; return true;").await;
        let waiting =
            |u: usize, d: usize| with(json!({"state": "waiting", "version": V, "uploads": u, "downloads": d}));
        show_state(&c, &state, waiting(2, 0), HOME).await;
        assert_eq!(
            words().await,
            (
                format!("Updating to {V}"),
                "Finishing 2 uploads first".into(),
                vec!["Cancel".into()]
            )
        );
        shot(&c, &format!("{theme}-update-waiting")).await;
        click("#update .button").await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(made(&calls), []);
        js(&c, "updateAsked = -Infinity; document.querySelector('#update .button').focus(); window.moved = 0; document.getElementById('update').addEventListener('animationstart', () => { window.moved++; }); window.was = document.querySelector('#update .button'); return true;").await;
        for (u, d, says) in [
            (1, 0, "Finishing 1 upload first"),
            (1, 1, "Finishing 1 upload and 1 download first"),
            (0, 3, "Finishing 3 downloads first"),
            (0, 0, "Finishing the last changes first"),
        ] {
            show_state(&c, &state, waiting(u, d), "").await;
            assert_eq!(words().await.1, says);
        }
        assert_eq!(
            js(
                &c,
                "return [window.moved, document.activeElement === window.was, window.was.isConnected];"
            )
            .await,
            json!([0, true, true]),
            "redrawn in place"
        );
        click("#update .button").await;
        one_call("update.cancel", json!({})).await;

        // ---- Downloading, followed each second, and installing.
        let at = |p: u64| with(json!({"state": "downloading", "version": V, "percent": p}));
        show_state(&c, &state, at(41), HOME).await;
        assert_eq!(
            words().await,
            (format!("Updating to {V}"), "Downloading 41%".into(), vec![])
        );
        assert_eq!(
            js(
                &c,
                "return document.querySelector('#update > .bar').getAttribute('aria-valuenow');"
            )
            .await,
            "41"
        );
        shot(&c, &format!("{theme}-update-downloading")).await;
        *state.lock().unwrap() = at(77);
        let t = Instant::now();
        wait_until("the next percentage", 5, async || {
            text(&c, "#update .meta").await == "Downloading 77%"
        })
        .await;
        assert!(t.elapsed() < Duration::from_millis(2500), "{:?}", t.elapsed());
        show_state(&c, &state, with(json!({"state": "installing", "version": V})), HOME).await;
        assert_eq!(
            words().await,
            (
                format!("Updating to {V}"),
                "Arborclone closes and opens again.".into(),
                vec![]
            )
        );
        assert_eq!(
            js(&c, "return !!document.querySelector('#update > .bar');").await,
            json!(false)
        );
        shot(&c, &format!("{theme}-update-installing")).await;

        // ---- Failed: "Nothing was changed" only when that is so.
        for (unchanged, says) in [
            (true, "Nothing was changed.".to_string()),
            (false, "Version 0.1.0-alpha.11 is still in use.".to_string()),
        ] {
            let u = json!({"state": "failed", "version": V, "unchanged": unchanged, "current": "0.1.0-alpha.11"});
            show_state(&c, &state, with(u), HOME).await;
            assert_eq!(
                words().await,
                (
                    "The update didn't work".into(),
                    says,
                    vec!["Try again".into(), String::new()]
                )
            );
            shot(&c, &format!("{theme}-update-failed-{unchanged}")).await;
        }
        click("#update .button").await;
        one_call("update.install", v()).await;
        click("#update .icon-button").await;
        one_call("update.later", v()).await;

        // ---- Done: said once. Seen, it is gone when the panel closes.
        let done = with(json!({"state": "done", "version": V, "url": "https://example.com/new"}));
        show_state(
            &c,
            &state,
            done.clone(),
            "window.opened = []; onPanelShown(); setPage('attention')",
        )
        .await;
        js(&c, "onPanelHidden(); return true;").await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(made(&calls), [], "not seen yet, on the other page");
        show_state(&c, &state, done, "onPanelShown()").await;
        assert_eq!(
            words().await,
            (
                format!("Updated to {V}"),
                String::new(),
                vec!["What's new".into(), String::new()]
            )
        );
        shot(&c, &format!("{theme}-update-done")).await;
        click("#update .button").await;
        wait_until("the release's page", 5, async || {
            js(&c, "return window.opened;").await == json!(["https://example.com/new"])
        })
        .await;
        assert_eq!(made(&calls), []);
        js(&c, "onPanelHidden(); return true;").await;
        one_call("update.later", v()).await;
        js(&c, "onPanelShown(); return true;").await;
    }

    // Animation effects off: the card is simply there.
    let still = js(
        &c,
        "return [...document.styleSheets].flatMap(s => [...s.cssRules]).filter(r => r.media && r.media.mediaText.includes('reduced-motion')).some(r => [...r.cssRules].some(x => x.selectorText && x.selectorText.includes('.update') && x.style.animationName === 'none'));",
    )
    .await;
    assert_eq!(still, json!(true));
    c.close().await.unwrap();
}

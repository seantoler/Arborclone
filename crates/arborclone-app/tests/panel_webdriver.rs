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

use fantoccini::{Client as Wd, ClientBuilder, Locator};
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::windows::named_pipe::ServerOptions;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn enabled() -> bool {
    let on = std::env::var("ARBORCLONE_WEBDRIVER").as_deref() == Ok("1")
        && std::env::var("ARBORCLONE_WEBDRIVER_PANEL").as_deref() == Ok("1");
    if !on {
        eprintln!("SKIPPED: set ARBORCLONE_WEBDRIVER=1 and ARBORCLONE_WEBDRIVER_PANEL=1 to drive the tray panel");
    }
    on
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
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
                        "settings.get" => json!({ "first_run": false }),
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

fn drive(id: i64, name: &str, kind: &str, remote: &str) -> Value {
    json!({
        "id": id, "name": name, "type": kind, "remote": remote, "state": "connected",
        "paused": false, "folder": format!(r"{ROOT}\{name}"),
    })
}

/// The frames' story: six drives, one uploading, three items needing
/// attention (a failed upload, a conflict, a sign-in).
fn busy(now: i64) -> Value {
    let min = 60_000;
    let mut dropbox = drive(4, "Dropbox", "dropbox", "dropbox");
    dropbox["paused"] = json!(true);
    let drives = json!([
        drive(1, "Drime", "drime", "drime"),
        drive(2, "OneDrive", "onedrive", "onedrive"),
        drive(3, "Google Drive · Audiobooks", "drive", "gdrive"),
        dropbox,
        drive(5, "pCloud", "pcloud", "pcloud"),
        drive(6, "OneDrive · Studio", "onedrive", "studio"),
    ]);
    let up = json!({
        "drive_id": 2, "drive": "OneDrive", "path": "Audiobooks/Project Hail Mary.m4b",
        "name": "Project Hail Mary.m4b", "direction": "upload",
        "done": 263_108_690u64, "total": 641_728_512u64, "percent": 41, "state": "running",
    });
    let act = |id: i64, ago: i64, drive: i64, path: &str, kind: &str, message: &str, err: bool| {
        json!({ "id": id, "at": now - ago, "drive_id": drive, "path": path, "kind": kind,
                "message": message, "is_error": err, "details": null })
    };
    json!({
        "status": {
            "state": "Syncing", "pending": 0, "failed": 1, "conflicts": 1, "trash_latest": 0,
            "trash": { "count": 4, "total_size": 9_000_000 },
            "transfers": [up], "sync_root": ROOT,
        },
        "drive.list": drives,
        "attention": { "items": [
            { "kind": "failed", "id": 12, "key": "failed:12",
              "title": "Could not upload \u{201c}Winter recital order.docx\u{201d} in OneDrive · Studio",
              "text": "Arborclone tried several times and stopped. Nothing was deleted. Try again, for example once you are back online.",
              "details": "HTTP 503 Service Unavailable" },
            { "kind": "conflicts", "key": "conflicts",
              "title": "1 file changed in two places", "text": "" },
            { "kind": "sign_in", "key": "sign_in:studio", "drive_id": 6, "remote": "studio", "service": "OneDrive",
              "title": "Sign in to OneDrive again",
              "text": "OneDrive no longer accepts this computer's sign-in. Nothing has been changed or removed, and what you change here is kept. Sign in to OneDrive again and syncing carries on where it stopped." },
        ], "dismissed_still_going_on": 0 },
        "conflicts.list": [{
            "id": 5, "drive_id": 3, "path": "Budgets/Recital budget.xlsx",
            "conflict_copy_path": "Budgets/Recital budget (conflict 2026-12-17).xlsx",
            "detected_at": now - 38 * min, "resolved": false, "drive": "Google Drive · Audiobooks",
            "copy_local_path": format!(r"{ROOT}\Google Drive · Audiobooks\Budgets\Recital budget (conflict 2026-12-17).xlsx"),
        }],
        "activity": [
            act(10, 9 * min, 2, "Lessons/Lesson notes, Dec 8.docx", "upload", "Uploaded Lessons/Lesson notes, Dec 8.docx", false),
            act(9, 60 * min, 2, "Charts/Scale chart, two octaves.png", "download", "Downloaded Charts/Scale chart, two octaves.png", false),
            act(8, 63 * min, 1, "Photos/PXL_20261206_160404.jpg", "download", "Downloaded Photos/PXL_20261206_160404.jpg", false),
            act(7, 70 * min, 6, "Winter recital order.docx", "upload", "Could not upload. Arborclone stopped trying; see What needs attention.", true),
            act(6, 180 * min, 4, "Studio tour.mp4", "upload", "Uploaded Studio tour.mp4", false),
            act(5, 26 * 60 * min, 5, "Spring 2027 handouts.zip", "trash", "Spring 2027 handouts.zip moved to Arborclone's Trash (deleted on this computer)", false),
            act(4, 27 * 60 * min, 1, "Recital 2027/Programme.pdf", "rename", "Renamed Recital 2027/Programme.pdf", false),
        ],
        "ops": [{ "id": 12, "kind": "upload", "drive_id": 6, "path": "Winter recital order.docx", "state": "failed" }],
    })
}

/// All activity's frame: a download as well.
fn busy_two(now: i64) -> Value {
    let mut s = busy(now);
    s["status"]["transfers"].as_array_mut().unwrap().push(json!({
        "drive_id": 1, "drive": "Drime", "path": "Scores/Bach, Cello Suite No. 1.pdf",
        "name": "Bach, Cello Suite No. 1.pdf", "direction": "download",
        "done": 2_923_429u64, "total": 4_299_162u64, "percent": 68, "state": "running",
    }));
    s
}

/// Nothing moving, the three items still open: the footer says so in amber.
fn waiting_on_you(now: i64) -> Value {
    let mut s = busy(now);
    s["status"]["state"] = json!("Attention needed");
    s["status"]["transfers"] = json!([]);
    s
}

fn up_to_date(now: i64) -> Value {
    let mut s = busy(now);
    s["status"]["state"] = json!("Up to date");
    s["status"]["transfers"] = json!([]);
    s["status"]["failed"] = json!(0);
    s["attention"] = json!({ "items": [], "dismissed_still_going_on": 0 });
    s["conflicts.list"] = json!([]);
    s["ops"] = json!([]);
    s
}

fn all_paused(now: i64) -> Value {
    let mut s = up_to_date(now);
    s["status"]["state"] = json!("Paused");
    for d in s["drive.list"].as_array_mut().unwrap() {
        d["paused"] = json!(true);
    }
    s
}

/// Lettered tiles, a disconnected drive, one waiting for its service, and
/// an open drive with nothing in its activity.
fn odd_ones(now: i64) -> Value {
    let mut s = up_to_date(now);
    let mut boxd = drive(7, "Box", "box", "box");
    boxd["state"] = json!("disconnected");
    let mut koofr = drive(8, "Koofr", "koofr", "koofr");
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

fn not_set_up(_now: i64) -> Value {
    json!({
        "status": { "state": "Not set up yet", "pending": 0, "failed": 0, "trash": { "count": 0, "total_size": 0 },
                    "transfers": [], "sync_root": ROOT, "trash_latest": 0 },
        "drive.list": [],
        "attention": { "items": [], "dismissed_still_going_on": 0 },
        "conflicts.list": [], "activity": [], "ops": [],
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
    let app = PathBuf::from(env!("CARGO_BIN_EXE_Arborclone"));
    let mut caps = serde_json::Map::new();
    caps.insert("browserName".into(), json!("wry"));
    caps.insert(
        "tauri:options".into(),
        json!({ "application": app, "args": ["open=panel"] }),
    );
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
                 overflowY: getComputedStyle(sc).overflowY };"#,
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
async fn the_tray_panel_in_every_state_and_both_themes() {
    if !enabled() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let pipe = format!(r"\\.\pipe\arborclone-panel-test-{}", std::process::id());
    let now = now_ms();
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
        assert_eq!(
            js(&c, "return document.getElementById('trash').dataset.tip;").await,
            "Arborclone's Trash · 4 items"
        );
        assert_eq!(
            texts(&c, ".drive.open .file-row .meta").await,
            [
                "Uploading · 41% of 612 MB",
                "Uploaded · 9 min ago",
                "Downloaded · 1 hr ago"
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

        // ---- Needs attention (frame "Needs attention").
        show_state(&c, &state, busy(now), &format!("{HOME}; setPage('attention')")).await;
        assert_eq!(
            texts(&c, ".notice-title").await,
            [
                "Could not upload \u{201c}Winter recital order.docx\u{201d} in OneDrive · Studio",
                "\u{201c}Recital budget.xlsx\u{201d} changed in two places",
                "Sign in to OneDrive again",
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
            json!([true, false, true]),
            "conflict rows have no dismiss X (stopgap, D-087)"
        );
        assert_eq!(
            texts(&c, ".notice:nth-child(2) .notice-actions .button").await,
            ["Show in folder", "Mark as done"]
        );
        shot(&c, &format!("needs-attention-{theme}")).await;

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
            ["M", "S"],
            "alias and WebDAV drives get a letter"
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

    // ---- Quit asks first: the More menu opens the Quit window.
    show_state(&c, &state, busy(now), HOME).await;
    let base = c.window().await.unwrap();
    js(&c, "document.getElementById('more').click(); [...document.querySelectorAll('#menu .menu-item')].pop().click(); return true;").await;
    let t = Instant::now();
    let quit = loop {
        if let Some(h) = c.windows().await.unwrap().into_iter().find(|h| *h != base) {
            break h;
        }
        assert!(t.elapsed() < Duration::from_secs(15), "no Quit window");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    c.switch_to_window(quit).await.unwrap();
    wait_until("the Quit window", 15, async || {
        c.find(Locator::Css("#quit")).await.is_ok()
    })
    .await;
    assert!(c
        .find(Locator::Css("h1"))
        .await
        .unwrap()
        .text()
        .await
        .unwrap()
        .starts_with("Quit Arborclone?"));
    assert!(called(&calls, "shutdown").is_empty(), "nothing stops before the answer");
    c.find(Locator::Css("#cancel")).await.unwrap().click().await.unwrap();
    c.switch_to_window(base).await.unwrap();
    let _ = c.close().await;
}

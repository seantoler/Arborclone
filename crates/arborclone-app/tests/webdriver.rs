//! Layer 5 (PLAN.md §7): the real app's windows (the first-run window,
//! Settings, the tray panel) driven through WebDriver
//! (`tauri-driver` + `msedgedriver`), against a real daemon and rclone.
//!
//! Runs with ARBORCLONE_WEBDRIVER=1 and the drivers in place:
//!   cargo install --locked --root target/tools tauri-driver@2
//!   msedgedriver matching the installed Edge in target/tools/edgedriver/
//! (paths overridable with TAURI_DRIVER / MSEDGEDRIVER). See
//! scripts/webdriver-setup.ps1.
#![cfg(windows)]

mod common;
#[path = "webdriver/motion.rs"]
mod motion;
#[path = "webdriver/moving.rs"]
mod moving;
#[path = "webdriver/panel_order.rs"]
mod panel_order;

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use arborclone_daemon::PersonConfig;
use common::*;
use fantoccini::{Client as Wd, ClientBuilder, Locator};
use serde_json::json;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn tool(var: &str, default: &str) -> PathBuf {
    std::env::var_os(var)
        .map(PathBuf::from)
        .unwrap_or_else(|| repo().join(default))
}

/// tauri-driver, killed when dropped, and the port it serves.
struct Driver(Child, u16);
impl Drop for Driver {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn enabled() -> bool {
    arborclone_testdir::switched_on("ARBORCLONE_WEBDRIVER", "to run the WebDriver tests")
}

/// A port nothing uses. Windows reserves ranges for Hyper-V that can
/// include tauri-driver's defaults (4444, 4445), so they are not assumed.
fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn start_driver(d: &D) -> Driver {
    start_driver_with(d, &[])
}

/// [`start_driver`] with more of the app's environment (test stand-ins).
fn start_driver_with(d: &D, env: &[(&str, &std::ffi::OsStr)]) -> Driver {
    start_driver_on(&d.config.socket, &d.config.state_dir, env)
}

/// The app, sent to the service at `socket`.
fn start_driver_on(socket: &str, state_dir: &Path, env: &[(&str, &std::ffi::OsStr)]) -> Driver {
    let td = tool("TAURI_DRIVER", "target/tools/bin/tauri-driver.exe");
    let ed = tool("MSEDGEDRIVER", "target/tools/edgedriver/msedgedriver.exe");
    assert!(td.exists(), "tauri-driver missing at {}", td.display());
    assert!(ed.exists(), "msedgedriver missing at {}", ed.display());
    let (port, native) = (free_port(), free_port());
    let child = Command::new(td)
        .args(["--port", &port.to_string(), "--native-port", &native.to_string()])
        .arg("--native-driver")
        .arg(ed)
        // The app finds this test's daemon, and never starts one of its own.
        .env("ARBORCLONE_SOCKET", socket)
        .env("ARBORCLONE_STATE_DIR", state_dir)
        .env("ARBORCLONE_DAEMON", state_dir.join("no-such-daemon.exe"))
        .env("ARBORCLONE_NO_OPEN", "1")
        .env("ARBORCLONE_NO_BROWSER", "1")
        // Offers `alias`, which the test uses as its local cloud.
        .env("ARBORCLONE_ADVANCED", "1")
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

async fn session(driver: &Driver, page: &str) -> Wd {
    let app = PathBuf::from(env!("CARGO_BIN_EXE_Arborclone"));
    let mut caps = serde_json::Map::new();
    caps.insert("browserName".into(), json!("wry"));
    caps.insert(
        "tauri:options".into(),
        // WebDriver turns each argument into a `--switch`.
        json!({ "application": app, "args": [format!("open={page}")] }),
    );
    let c = ClientBuilder::native()
        .capabilities(caps)
        .connect(&format!("http://127.0.0.1:{}", driver.1))
        .await
        .expect("WebDriver session");
    // The tray panel is made at start, hidden: the session may begin on it.
    // It goes to the window asked for.
    let t = Instant::now();
    loop {
        for h in c.windows().await.unwrap_or_default() {
            if c.switch_to_window(h).await.is_err() {
                continue;
            }
            let href = c.execute("return location.href;", vec![]).await.unwrap_or_default();
            let on_panel = href.as_str().unwrap_or("").contains("panel.html");
            if on_panel == (page == "panel") && href.as_str().is_some_and(|h| h.contains(".html")) {
                // For the screenshot sheet: the theme asked for
                // (ARBORCLONE_WEBDRIVER_THEME=light or dark).
                if let Ok(theme) = std::env::var("ARBORCLONE_WEBDRIVER_THEME") {
                    let _ = c
                        .execute("setAppearance(arguments[0]); return true;", vec![json!(theme)])
                        .await;
                }
                return c;
            }
        }
        assert!(t.elapsed() < Duration::from_secs(20), "no window for {page}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// A stand-in for GitHub's list of releases (SERVICE-BATCH 3.4): answers
/// `body` to every request. Its address, for the service's config.
async fn github_standin(body: std::sync::Arc<std::sync::Mutex<String>>) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!(
        "http://{}/repos/seantoler/Arborclone/releases?per_page=10",
        l.local_addr().unwrap()
    );
    tokio::spawn(async move {
        while let Ok((mut c, _)) = l.accept().await {
            let mut buf = Vec::new();
            let mut b = [0u8; 4096];
            while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                match c.read(&mut b).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => buf.extend_from_slice(&b[..n]),
                }
            }
            let body = body.lock().unwrap().clone();
            let r = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = c.write_all(r.as_bytes()).await;
        }
    });
    url
}

/// An installed copy that can update itself (D-137). No test here gets as
/// far as its installer.
#[derive(Debug)]
struct InstalledCopy(std::path::PathBuf);
impl arborclone_daemon::update::job::Machine for InstalledCopy {
    fn installed(&self) -> Option<arborclone_daemon::update::job::Installed> {
        Some(arborclone_daemon::update::job::Installed {
            dir: self.0.clone(),
            everyone: false,
        })
    }
    fn checked(
        &self,
        _: &std::path::Path,
        _: &str,
        _: &mut dyn FnMut() -> anyhow::Result<arborclone_daemon::update::job::Ran>,
    ) -> anyhow::Result<arborclone_daemon::update::job::Ran> {
        unreachable!("no installer is downloaded")
    }
    fn start_helper(&self, _: &std::path::Path) -> anyhow::Result<arborclone_daemon::update::job::StillAtWork> {
        unreachable!("no installer is downloaded")
    }
    fn run_installer(&self, _: &std::path::Path, _: bool) -> anyhow::Result<arborclone_daemon::update::job::Ran> {
        unreachable!("no installer is downloaded")
    }
    fn version_of(&self, _: &std::path::Path) -> Option<String> {
        None
    }
    fn open_again(&self, _: &std::path::Path) -> anyhow::Result<()> {
        unreachable!("nothing was closed")
    }
    fn free_bytes(&self, _: &std::path::Path) -> Option<u64> {
        None
    }
}

fn releases_json(tags: &[&str]) -> String {
    serde_json::to_string(
        &tags
            .iter()
            .map(|t| json!({ "tag_name": t, "html_url": format!("https://github.com/seantoler/Arborclone/releases/tag/{t}"), "prerelease": t.contains('-'), "draft": false }))
            .collect::<Vec<_>>(),
    )
    .unwrap()
}

async fn visible(c: &Wd, css: &str) -> bool {
    match c.find(Locator::Css(css)).await {
        Ok(e) => e.is_displayed().await.unwrap_or(false),
        Err(_) => false,
    }
}

async fn wait_visible(c: &Wd, css: &str, secs: u64) {
    let t = Instant::now();
    while !visible(c, css).await {
        if t.elapsed() > Duration::from_secs(secs) {
            let err = match c.find(Locator::Css(".error:not(.hidden)")).await {
                Ok(e) => e.text().await.unwrap_or_default(),
                Err(_) => String::new(),
            };
            let page = c
                .execute(
                    "return [location.href, document.body ? document.body.innerText.slice(0, 400) : '', window.__errors || []];",
                    vec![],
                )
                .await
                .unwrap_or_default();
            panic!("{css} did not appear; error shown: {err:?}; page: {page}");
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// For a person to look at (ARBORCLONE_WEBDRIVER_SHOTS=<dir>); not asserted.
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
        if let Ok(png) = c.screenshot().await {
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(Path::new(&dir).join(format!("{name}.png")), png);
        }
    }
}

/// Clicks `css`; a page that redrew it meanwhile is tried again.
async fn click(c: &Wd, css: &str) {
    for _ in 0..20 {
        wait_visible(c, css, 15).await;
        if let Ok(e) = c.find(Locator::Css(css)).await {
            match e.click().await {
                Ok(()) => return,
                Err(err) if format!("{err:?}").contains("StaleElementReference") => {}
                Err(err) => panic!("clicking {css}: {err:?}"),
            }
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("{css} kept being redrawn");
}

async fn type_into(c: &Wd, css: &str, text: &str) {
    wait_visible(c, css, 15).await;
    let e = c.find(Locator::Css(css)).await.unwrap();
    e.clear().await.unwrap();
    e.send_keys(text).await.unwrap();
    let got = e.prop("value").await.unwrap().unwrap_or_default();
    assert_eq!(got, text, "typing into {css}");
}

/// The shown text of `css`, read in one go (a page may redraw it between
/// finding and reading).
async fn text(c: &Wd, css: &str) -> String {
    wait_visible(c, css, 15).await;
    let v = c
        .execute(
            "const e = document.querySelector(arguments[0]); return e ? e.innerText : '';",
            vec![json!(css)],
        )
        .await
        .unwrap();
    v.as_str().unwrap_or("").to_string()
}

async fn js(c: &Wd, script: &str) -> serde_json::Value {
    c.execute(script, vec![]).await.unwrap()
}

/// Waits until `script` returns true in the page.
async fn wait_js(c: &Wd, what: &str, script: &str, secs: u64) {
    let t = Instant::now();
    while js(c, script).await != json!(true) {
        assert!(t.elapsed() < Duration::from_secs(secs), "{what}: {script}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// The text of `css` once it ends the way wanted (pages fill in late).
async fn text_ending(c: &Wd, css: &str, want: &str) -> String {
    let t = Instant::now();
    loop {
        let got = text(c, css).await;
        if got.ends_with(want) || t.elapsed() > Duration::from_secs(10) {
            return got;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// Searches the Cloud step for `query` (the name shown) and picks the
/// service of rclone type `kind`.
async fn search_and_pick(c: &Wd, query: &str, kind: &str) {
    type_into(c, "#service-search", query).await;
    click(c, &format!(".service-option[data-type='{kind}']")).await;
    click(c, "#flow-next").await;
}

/// The test's local cloud, an rclone alias, as the search list shows it.
const LOCAL: &str = "folder on this computer";

/// The visible text of the page (the window's own words, not its source).
/// Its scrollbar is the app's thin one, not the browser's (white in the
/// dark theme).
async fn assert_thin_bar(c: &Wd, css: &str) {
    let bar = js(
        c,
        &format!(
            "const e = document.querySelector({css:?}); \
             return [getComputedStyle(e, '::-webkit-scrollbar').width, getComputedStyle(e, '::-webkit-scrollbar-track').backgroundColor];"
        ),
    )
    .await;
    assert_eq!(bar, json!(["6px", "rgba(0, 0, 0, 0)"]), "the scrollbar of {css}");
}

async fn page_text(c: &Wd) -> String {
    js(c, "return document.body.innerText;")
        .await
        .as_str()
        .unwrap_or("")
        .to_string()
}

/// No rclone type name in what the window shows (the owner's sheet
/// review, 19 Dec): "alias" above all, where "the cloud" is meant.
fn assert_no_type_names(said: &str) {
    for word in ["alias", "Remote or path"] {
        assert!(!said.contains(word), "{word:?} shown: {said}");
    }
}

/// The first-run window (UI batch 2): a fixed 720 x 640, five steps; then
/// adding a cloud later, inside Settings, four steps. Ports the old wizard
/// test (D-034 "Just one folder", one sign-in for two folders, retest item
/// 8 and PR #9 item 2 on the Folder step) to the new steps.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "drives the windows: ARBORCLONE_WEBDRIVER=1 and --include-ignored"]
async fn first_run_window_then_adding_inside_settings() {
    if !enabled() {
        return;
    }
    let d = daemon().await;
    // The folder picker stands in: what it "picks" is this file's text.
    let pick = d.tmp.path().join("picked.txt");
    let driver = start_driver_with(&d, &[("ARBORCLONE_PICK_FOLDER", pick.as_os_str())]);
    let cloud2 = d.tmp.path().join("cloud2");
    for (p, data) in [
        ("Work/Projects/inside.txt", "in"),
        ("Work/Other/o.txt", "o"),
        ("Work/secret.txt", "s"),
    ] {
        std::fs::create_dir_all(cloud2.join(p).parent().unwrap()).unwrap();
        std::fs::write(cloud2.join(p), data).unwrap();
    }

    let c = session(&driver, "wizard").await;
    wait_visible(&c, "#folder-path", 15).await;
    // A fixed size: 720 x 640, and the person cannot resize it.
    let size = js(&c, "return [innerWidth, innerHeight];").await;
    assert_eq!(size, json!([720, 640]), "the first-run window's size");
    let resizable = c
        .execute_async(
            "const done = arguments[arguments.length - 1]; window.__TAURI__.window.getCurrentWindow().isResizable().then(done, (e) => done(String(e)));",
            vec![],
        )
        .await
        .unwrap();
    assert_eq!(resizable, json!(false), "the first-run window is not resizable");
    assert_eq!(js(&c, "return document.title;").await, json!("Set up Arborclone"));
    let steps = js(
        &c,
        "return [...document.querySelectorAll('.leaf-step')].map((s) => s.textContent);",
    )
    .await;
    assert_eq!(steps, json!(["Folder", "Cloud", "Sign in", "What to sync", "Name"]));
    // ---- Folder: the default is shown; a folder with files in it gets a
    // new Arborclone folder inside it, said before Next.
    let default = text_ending(&c, "#folder-path", "root").await;
    assert_eq!(PathBuf::from(&default), d.root(), "the default is shown");
    shot(&c, "wizard-1-folder").await;
    let busy = arborclone_testdir::removed_at_the_end(
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("wd-busy-{}", std::process::id())),
    );
    std::fs::create_dir_all(&busy).unwrap();
    std::fs::write(busy.join("file.txt"), b"x").unwrap();
    std::fs::write(&pick, busy.display().to_string()).unwrap();
    click(&c, "#folder-change").await;
    let want = busy.join("Arborclone").display().to_string();
    let fin = text_ending(&c, "#folder-path", &want).await;
    assert!(fin.ends_with(&want), "the final folder is shown: {fin}");
    let inside = text(&c, "#folder-inside").await;
    assert!(
        inside.contains("so Arborclone makes its own folder inside."),
        "{inside}"
    );
    // Something that cannot be used is refused in plain words.
    std::fs::write(&pick, "Arborclone").unwrap();
    click(&c, "#folder-change").await;
    let err = text(&c, "#folder-error").await;
    assert!(err.contains("Type a full folder path"), "{err}");
    let _ = std::fs::remove_dir_all(&busy);
    std::fs::write(&pick, &default).unwrap();
    click(&c, "#folder-change").await;
    text_ending(&c, "#folder-path", "root").await;
    click(&c, "#flow-next").await;

    // ---- Cloud: nine Popular tiles, iCloud Drive not among them; Amazon
    // S3 asks with Amazon chosen.
    wait_visible(&c, "#tiles", 15).await;
    let tiles = js(
        &c,
        "return [...document.querySelectorAll('#tiles .service-tile')].map((t) => t.textContent);",
    )
    .await;
    assert_eq!(
        tiles,
        json!([
            "Google Drive",
            "OneDrive",
            "Dropbox",
            "Box",
            "MEGA",
            "pCloud",
            "Proton Drive",
            "Amazon S3",
            "Koofr"
        ])
    );
    assert_eq!(
        js(&c, "return document.getElementById('flow-next').disabled;").await,
        json!(true),
        "Next waits for a choice"
    );
    shot(&c, "wizard-2-cloud").await;
    assert_thin_bar(&c, "#service-list").await;
    assert!(
        visible(&c, "#popular-title").await,
        "the Popular heading over the tiles"
    );
    // The list is for what the field says now (the owner's sheet review of
    // 21 Dec: "drive" listed Drime, Dropbox and Pixeldrain). The services
    // are asked for on the first letters typed; an answer that comes late
    // must not put back the list for "dr" over the one for "drive".
    js(
        &c,
        "const w = window.chrome.webview; const inner = w.postMessage.bind(w); window.__heldBack = 0;
         const slow = (m) => {
           if (String(m).includes('drive.services') && window.__heldBack++ === 0) { setTimeout(() => inner(m), 1000); return; }
           inner(m);
         };
         w.postMessage = slow;
         window.__restoreSend = () => { try { w.postMessage = inner; } catch (e) {} };
         const s = document.getElementById('service-search');
         s.value = 'dr'; s.dispatchEvent(new Event('input'));
         s.value = 'drive'; s.dispatchEvent(new Event('input'));
         return window.__heldBack;",
    )
    .await;
    wait_visible(&c, "#service-list", 10).await;
    tokio::time::sleep(std::time::Duration::from_millis(2000)).await;
    let names = js(
        &c,
        "window.__restoreSend(); return [...document.querySelectorAll('#service-list .service-option')].map((o) => o.lastElementChild.textContent);",
    )
    .await;
    let held = js(&c, "return window.__heldBack;").await;
    assert!(
        held.as_u64().unwrap_or(0) >= 1,
        "the first answer could not be held back: {held}"
    );
    let names: Vec<String> = serde_json::from_value(names).unwrap();
    assert!(names.len() > 3, "{names:?}");
    for n in &names {
        assert!(
            n.to_lowercase().contains("drive"),
            "\u{201c}drive\u{201d} lists {n}: {names:?}"
        );
    }
    type_into(&c, "#service-search", "").await;
    type_into(&c, "#service-search", "drive").await;
    wait_visible(&c, "#service-list", 10).await;
    // The owner's follow-up of 20 Dec: no Popular heading just under the
    // open list.
    assert!(
        !visible(&c, "#popular-title").await,
        "Popular hidden while the list is open"
    );
    let found = js(
        &c,
        "return [...document.querySelectorAll('#service-list .service-option')].map((o) => o.dataset.type);",
    )
    .await;
    let found: Vec<String> = serde_json::from_value(found).unwrap();
    assert!(found.contains(&"drive".to_string()), "{found:?}");
    assert!(
        !found.contains(&"iclouddrive".to_string()),
        "iCloud Drive waits: {found:?}"
    );
    assert!(
        !found.contains(&"http".to_string()) && !found.contains(&"googlephotos".to_string()),
        "{found:?}"
    );
    // The thin scrollbar and the bottom fade of the panel's lists.
    assert_eq!(
        js(
            &c,
            "return document.getElementById('service-list').classList.contains('scroll');"
        )
        .await,
        json!(true)
    );
    let names = js(
        &c,
        "return [...document.querySelectorAll('#service-list .service-option')].map((o) => o.lastElementChild.textContent);",
    )
    .await;
    let names: Vec<String> = serde_json::from_value(names).unwrap();
    assert!(
        names.iter().all(|n| n.to_lowercase().contains("drive")),
        "in the picture: {names:?}"
    );
    shot(&c, "wizard-2-cloud-search").await;
    // Found by the name shown only: not by rclone's type or description.
    type_into(&c, "#service-search", "alias").await;
    assert_eq!(
        js(
            &c,
            "return document.querySelectorAll('#service-list .service-option').length;"
        )
        .await,
        json!(0),
        "found by its rclone type"
    );
    type_into(&c, "#service-search", "e").await;
    wait_js(
        &c,
        "the bottom fade",
        "return document.getElementById('service-list').classList.contains('fade-bottom');",
        10,
    )
    .await;
    // The list scrolls inside itself, at most 300 px tall.
    let tall = js(
        &c,
        "return document.getElementById('service-list').getBoundingClientRect().height;",
    )
    .await;
    assert!(tall.as_f64().unwrap() <= 300.5, "the search list is {tall} px tall");
    shot(&c, "wizard-2-cloud-search-scrolls").await;
    type_into(&c, "#service-search", "").await;
    js(
        &c,
        "const s = document.getElementById('service-search'); s.dispatchEvent(new Event('input')); return true;",
    )
    .await;
    wait_visible(&c, "#popular-title", 10).await;
    assert!(
        !visible(&c, "#service-list").await,
        "the list closes with the search empty"
    );
    click(&c, "#tiles .service-tile[data-provider='AWS']").await;
    assert_eq!(
        js(&c, "return document.querySelector('#tiles .service-tile[data-provider=\"AWS\"]').getAttribute('aria-pressed');").await,
        json!("true")
    );
    click(&c, "#flow-next").await;
    wait_visible(&c, "#form-fields", 15).await;
    assert_eq!(text(&c, "#step-title").await, "Sign in to Amazon S3");
    assert!(!visible(&c, "#opt-provider").await, "the provider is chosen already");
    assert!(visible(&c, "#opt-access_key_id").await);
    // Plain labels; everything else under More settings; no rclone help.
    let labels = js(
        &c,
        "return [...document.querySelectorAll('#form-fields > div > .field-label')].map((l) => l.textContent);",
    )
    .await;
    assert_eq!(labels, json!(["Access key ID", "Secret access key", "Region"]));
    let body = js(&c, "return document.getElementById('flow-body').textContent;").await;
    let body = body.as_str().unwrap();
    assert!(!body.contains("Get AWS credentials"), "rclone's help shown: {body}");
    assert!(!body.contains("AWS Access Key ID"), "rclone's help shown: {body}");
    assert!(visible(&c, ".more-settings").await);
    shot(&c, "wizard-3-sign-in-s3").await;
    click(&c, "#flow-buttons .button.secondary").await; // Back

    // ---- A local folder as the cloud (an rclone alias), one folder of it.
    search_and_pick(&c, LOCAL, "alias").await;
    type_into(&c, "#opt-remote", &cloud2.display().to_string()).await;
    click(&c, "#flow-next").await;
    wait_visible(&c, "#what-whole", 30).await;
    assert_eq!(
        js(
            &c,
            "return document.getElementById('what-whole').getAttribute('aria-checked');"
        )
        .await,
        json!("true"),
        "the whole cloud is the default"
    );
    assert!(!visible(&c, "#folder-box").await);
    click(&c, "#what-folder").await;
    click(&c, "#folders .folder-row[data-folder='Work'] .go").await;
    assert_thin_bar(&c, "#folders").await;
    click(&c, "#folders .folder-row[data-folder='Projects']").await;
    let connecting = text(&c, "#connecting").await;
    assert!(connecting.ends_with("/ Work / Projects"), "{connecting}");
    shot(&c, "wizard-4-what-to-sync").await;
    click(&c, "#flow-next").await;
    wait_visible(&c, "#name", 15).await;
    let name = c
        .find(Locator::Css("#name"))
        .await
        .unwrap()
        .prop("value")
        .await
        .unwrap();
    assert_eq!(name.as_deref(), Some("Projects"), "the default name is the folder's");
    let note = js(
        &c,
        "return document.querySelector('#flow-body .step-note').textContent;",
    )
    .await;
    assert!(note.as_str().unwrap().starts_with("You can change it later."), "{note}");
    assert!(visible(&c, "#canopy").await, "the faint leaves on the steps");
    shot(&c, "wizard-5-name").await;
    click(&c, "#finish").await;
    // ---- All set: the first drive's drawing.
    wait_visible(&c, "#all-set", 20).await;
    assert_eq!(
        js(&c, "return document.getElementById('all-set').dataset.art;").await,
        json!("1")
    );
    assert_eq!(text(&c, "#done-count").await, "Your first cloud drive is connected");
    assert_eq!(text(&c, "#done-text").await, "Projects is now a folder in Arborclone.");
    assert!(!visible(&c, "#canopy").await, "the arbor is All set's only artwork");
    shot(&c, "wizard-all-set-1").await;

    // ---- Same account, another folder; an overlapping one is refused.
    click(&c, "#add-another").await;
    search_and_pick(&c, LOCAL, "alias").await;
    wait_visible(&c, "#accounts-box .account-choice", 15).await;
    // The account signed in already is offered; the sign-in form (for
    // the test's cloud, rclone's "Remote" field) waits behind "Sign in
    // with another account", and What to sync picks the folder.
    assert!(!visible(&c, "#opt-remote").await, "the form shows beside the account");
    assert!(visible(&c, "#sign-in-another").await);
    assert_no_type_names(&page_text(&c).await);
    shot(&c, "wizard-same-account").await;
    click(&c, "#accounts-box .account-choice").await;
    click(&c, "#what-folder").await;
    click(&c, "#folders .folder-row[data-folder='Work'] .go").await;
    wait_visible(&c, "#folders .folder-row[data-folder='Other']", 15).await;
    click(&c, "#flow-next").await; // Work itself: holds Projects
    let err = text(&c, "#what-error").await;
    assert!(err.contains("already syncs"), "{err}");
    click(&c, "#folders .folder-row[data-folder='Other']").await;
    click(&c, "#flow-next").await;
    click(&c, "#finish").await;
    wait_visible(&c, "#all-set", 20).await;
    assert_eq!(
        js(&c, "return document.getElementById('all-set').dataset.art;").await,
        json!("2"),
        "the drawing for two drives"
    );
    assert_eq!(text(&c, "#done-count").await, "2 cloud drives connected");
    shot(&c, "wizard-all-set-2").await;
    click(&c, "#done-close").await;
    let drives = d.client.ui_call("drive.list", json!({})).await.unwrap();
    let shown: Vec<(String, String, String)> = drives
        .as_array()
        .unwrap()
        .iter()
        .map(|x| {
            (
                x["name"].as_str().unwrap().to_string(),
                x["cloud_folder"].as_str().unwrap().to_string(),
                x["remote"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(shown.len(), 2, "{shown:?}");
    assert_eq!(
        (shown[0].0.as_str(), shown[0].1.as_str()),
        ("Projects", "Work/Projects")
    );
    assert_eq!((shown[1].0.as_str(), shown[1].1.as_str()), ("Other", "Work/Other"));
    assert_eq!(shown[0].2, shown[1].2, "one sign-in for both");
    d.client.ui_call("sync", json!({})).await.unwrap();
    let projects = PathBuf::from(drives[0]["folder"].as_str().unwrap());
    assert!(projects.join("inside.txt.sclstub").exists());
    assert!(!projects.join("secret.txt.sclstub").exists());
    let _ = c.close().await;

    // ---- Later: adding opens Settings at "add", four steps, no Folder.
    std::fs::write(d.cloud().join("hello.txt"), b"hello").unwrap();
    let c = session(&driver, "add").await;
    wait_visible(&c, "#leaf-steps", 15).await;
    let steps = js(
        &c,
        "return [...document.querySelectorAll('.leaf-step')].map((s) => s.textContent);",
    )
    .await;
    assert_eq!(steps, json!(["Cloud", "Sign in", "What to sync", "Name"]));
    assert_eq!(
        js(&c, "return document.getElementById('page-crumbs').textContent;").await,
        json!("Cloud storage/Add cloud storage")
    );
    shot(&c, "settings-add").await;
    // Leaving with a cloud chosen asks first; Cancel stays.
    click(&c, "#tiles .service-tile[data-type='dropbox']").await;
    click(&c, "#flow-buttons .button.secondary").await; // Cancel
    wait_visible(&c, "#dialog", 5).await;
    assert_eq!(text(&c, "#dialog-title").await, "Discard changes?");
    let lines = js(
        &c,
        "return [...document.querySelectorAll('#dialog p')].map((p) => p.textContent);",
    )
    .await;
    assert_eq!(lines, json!(["This cloud drive won\u{2019}t be added."]));
    let order = js(
        &c,
        "return [...document.querySelectorAll('#dialog .dialog-buttons .button')].map((b) => b.textContent);",
    )
    .await;
    assert_eq!(
        order,
        json!(["Discard", "Cancel"]),
        "the main button first, then Cancel"
    );
    shot(&c, "discard-changes").await;
    click(&c, "#dialog .dialog-buttons .button.secondary").await;
    assert!(visible(&c, "#tiles").await, "Cancel stays on the step");
    search_and_pick(&c, LOCAL, "alias").await;
    // The accounts already signed in are offered; a new one is asked here.
    click(&c, "#sign-in-another").await;
    wait_visible(&c, "#opt-remote", 15).await;
    type_into(&c, "#opt-remote", &d.cloud().display().to_string()).await;
    click(&c, "#flow-next").await;
    wait_visible(&c, "#what-whole", 30).await;
    click(&c, "#flow-next").await;
    type_into(&c, "#name", "Test Local").await;
    click(&c, "#finish").await;
    wait_visible(&c, "#all-set", 20).await;
    assert_eq!(
        text(&c, "#done-text").await,
        "Test Local is now a folder in Arborclone."
    );
    assert_eq!(text(&c, "#done-count").await, "3 cloud drives connected");
    shot(&c, "settings-add-all-set").await;
    click(&c, "#done-close").await;
    wait_visible(&c, "#drive-rows", 15).await;
    let names = js(
        &c,
        "return [...document.querySelectorAll('#drive-rows .open-drive .title')].map((t) => t.textContent);",
    )
    .await;
    assert_eq!(names, json!(["Projects", "Other", "Test Local"]));
    let _ = c.close().await;
}

/// A stand-in for Backblaze B2 on this computer: it answers the sign-in
/// and lists one empty bucket, so a B2 drive can be made with no account.
async fn b2_standin() -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let url = base.clone();
    tokio::spawn(async move {
        while let Ok((mut c, _)) = l.accept().await {
            let base = base.clone();
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut b = [0u8; 4096];
                loop {
                    // One request: its head, then as much body as it says.
                    let head = loop {
                        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                            break Some(i + 4);
                        }
                        match c.read(&mut b).await {
                            Ok(0) | Err(_) => break None,
                            Ok(n) => buf.extend_from_slice(&b[..n]),
                        }
                    };
                    let Some(head) = head else { return };
                    let text = String::from_utf8_lossy(&buf[..head]).to_string();
                    let len: usize = text
                        .lines()
                        .find_map(|l| {
                            l.to_ascii_lowercase()
                                .strip_prefix("content-length:")
                                .map(|v| v.trim().parse().unwrap_or(0))
                        })
                        .unwrap_or(0);
                    while buf.len() < head + len {
                        match c.read(&mut b).await {
                            Ok(0) | Err(_) => return,
                            Ok(n) => buf.extend_from_slice(&b[..n]),
                        }
                    }
                    buf.drain(..head + len);
                    let path = text.split_whitespace().nth(1).unwrap_or("").to_string();
                    let caps = json!(["listBuckets", "listFiles", "readFiles", "writeFiles", "deleteFiles"]);
                    let body = if path.ends_with("b2_authorize_account") {
                        Some(json!({
                            "accountId": "acc", "authorizationToken": "tok",
                            "apiInfo": {"storageApi": {
                                "apiUrl": base, "downloadUrl": base, "s3ApiUrl": base, "infoType": "storageApi",
                                "absoluteMinimumPartSize": 5000000, "recommendedPartSize": 100000000,
                                "capabilities": caps, "namePrefix": null, "bucketId": null, "bucketName": null,
                                "allowed": {"buckets": null, "capabilities": caps, "namePrefix": null},
                            }},
                        }))
                    } else if path.ends_with("b2_list_buckets") {
                        Some(
                            json!({"buckets": [{"accountId": "acc", "bucketId": "b1", "bucketName": "photos", "bucketType": "allPrivate"}]}),
                        )
                    } else if path.contains("b2_list_file") {
                        Some(json!({"files": [], "nextFileName": null, "nextFileId": null}))
                    } else {
                        None
                    };
                    let (status, body) = match body {
                        Some(b) => ("200 OK", b.to_string()),
                        None => (
                            "404 Not Found",
                            json!({"status": 404, "code": "not_found", "message": "not in the stand-in"}).to_string(),
                        ),
                    };
                    let r = format!(
                        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                        body.len()
                    );
                    if c.write_all(r.as_bytes()).await.is_err() {
                        return;
                    }
                }
            });
        }
    });
    url
}

/// Backblaze B2 by its own name and logo in Settings (SERVICE-BATCH 2.6;
/// the owner's sheet review of 21 Dec), with a stand-in on this computer
/// for B2 itself: no account, nothing sent anywhere else.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "drives the windows: ARBORCLONE_WEBDRIVER=1 and --include-ignored"]
async fn a_backblaze_b2_drive_is_named_in_cloud_storage() {
    if !enabled() {
        return;
    }
    let b2 = b2_standin().await;
    let d = daemon().await;
    d.client
        .add_drive(
            json!({"type": "b2", "params": {"account": "test", "key": "test", "endpoint": b2}}),
            &mut |_| {},
        )
        .await
        .unwrap();
    d.client.ui_call("sync", json!({})).await.unwrap();
    let listed = d.client.ui_call("drive.list", json!({})).await.unwrap();
    assert_eq!(listed[0]["service"], json!("Backblaze B2"), "{listed}");
    let driver = start_driver(&d);
    let c = session(&driver, "settings").await;
    wait_visible(&c, "#drive-rows", 15).await;
    assert_eq!(text(&c, "#drive-rows .drive-row .title").await, "Backblaze B2");
    wait_js(
        &c,
        "B2's own logo",
        "const i = document.querySelector('#drive-rows .drive-row img.logo-tile'); return !!i && i.getAttribute('src') === 'logos/backblaze.svg' && i.naturalWidth > 0;",
        15,
    )
    .await;
    wait_js(
        &c,
        "up to date",
        "return document.querySelector('#drive-rows .status-line').textContent.startsWith('Up to date');",
        30,
    )
    .await;
    shot(&c, "settings-cloud-storage-b2").await;
    // Its page says the name too, never rclone's "b2".
    click(&c, "#drive-rows .open-drive").await;
    wait_visible(&c, ".crumbs", 15).await;
    let page = page_text(&c).await;
    assert!(page.contains("Backblaze B2"), "{page}");
    assert!(
        !page.replace("Backblaze B2", "").to_lowercase().contains("b2"),
        "rclone's own word for it shows: {page}"
    );
    shot(&c, "settings-drive-page-b2").await;
    c.close().await.unwrap();
}

/// Settings (UI batch 2): opens at 780 x 640 and never resizes itself; the
/// person may resize it and the size is kept. Six sections; each drive's
/// page; Rename, Disconnect (busy while it works: retest item 7) and Remove
/// saying what really happens; the limits as one rate for rclone.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "drives the windows: ARBORCLONE_WEBDRIVER=1 and --include-ignored"]
async fn settings_window_through_webdriver() {
    if !enabled() {
        return;
    }
    // A throwaway file stands for the person's own rclone settings (D-090),
    // a stand-in for GitHub's releases (SERVICE-BATCH 3.4).
    let releases = std::sync::Arc::new(std::sync::Mutex::new(releases_json(&[&format!(
        "v{}",
        env!("CARGO_PKG_VERSION")
    )])));
    let gh = github_standin(releases.clone()).await;
    let d = common::daemon_with(|c| {
        c.person_rclone_config = PersonConfig::Path(c.state_dir.parent().unwrap().join("person.conf"));
        c.update_url = Some(gh.clone());
        c.update_on = Some(std::sync::Arc::new(InstalledCopy(c.state_dir.clone())));
    })
    .await;
    std::fs::write(d.cloud().join("a.txt"), b"a").unwrap();
    let mut ids = vec![];
    let second = d.tmp.path().join("cloud-b");
    std::fs::create_dir_all(&second).unwrap();
    std::fs::write(second.join("b.txt"), b"b").unwrap();
    for (name, cloud) in [("Cloud", d.cloud()), ("Second", second)] {
        let added = d
            .client
            .add_drive(
                json!({"type": "alias", "name": name, "params": {"remote": cloud.display().to_string()}}),
                &mut |_| {},
            )
            .await
            .unwrap();
        ids.push(added["id"].as_i64().unwrap());
    }
    d.client.ui_call("sync", json!({})).await.unwrap();
    // Where Save report's dialog "saves" (SERVICE-BATCH 1.7).
    let report = d.tmp.path().join("saved report.zip");
    let driver = start_driver_with(&d, &[("ARBORCLONE_SAVE_FILE", report.as_os_str())]);
    let c = session(&driver, "settings").await;
    wait_visible(&c, "#drive-rows", 15).await;
    assert_eq!(js(&c, "return [innerWidth, innerHeight];").await, json!([780, 640]));
    let resizable = c
        .execute_async(
            "const done = arguments[arguments.length - 1]; window.__TAURI__.window.getCurrentWindow().isResizable().then(done, (e) => done(String(e)));",
            vec![],
        )
        .await
        .unwrap();
    assert_eq!(resizable, json!(true), "Settings can be resized");
    let nav = js(
        &c,
        "return [...document.querySelectorAll('.nav-item')].map((b) => b.textContent);",
    )
    .await;
    assert_eq!(
        nav,
        json!([
            "General",
            "Cloud storage",
            "Network",
            "Notifications",
            "Advanced",
            "About"
        ])
    );
    assert_eq!(text(&c, ".nav-item[aria-current='page']").await, "Cloud storage");
    shot(&c, "settings-cloud-storage").await;

    // ---- General.
    click(&c, ".nav-item[data-section='general']").await;
    wait_visible(&c, "#autostart", 10).await;
    let titles = js(
        &c,
        "return [...document.querySelectorAll('#page .row .title')].map((t) => t.textContent);",
    )
    .await;
    assert_eq!(
        titles,
        json!([
            "Start Arborclone when I sign in",
            "Appearance",
            "Arborclone folder",
            "Check each cloud for changes",
            "Files that never upload",
            "Ask before emptying the Trash",
            "Empty the Trash by itself"
        ])
    );
    // Empty the Trash by itself (SERVICE-BATCH 3.2): Never first, and the
    // default; the frame's words.
    let empty = js(
        &c,
        "const s = document.getElementById('auto-empty'); return [s.value, [...s.options].map((o) => o.textContent)];",
    )
    .await;
    assert_eq!(
        empty,
        json!(["never", ["Never", "After 7 days", "After 30 days", "After 90 days"]])
    );
    let page = text(&c, "#page").await;
    assert!(
        page.contains("Empty the Trash by itself\nThis also deletes the files from your clouds."),
        "{page}"
    );
    shot(&c, "settings-general").await;
    js(
        &c,
        "document.getElementById('auto-empty').scrollIntoView({block: 'center'}); return true;",
    )
    .await;
    shot(&c, "settings-general-auto-empty").await;
    js(&c, "const s = document.getElementById('auto-empty'); s.value = '30'; s.dispatchEvent(new Event('change')); return true;").await;
    wait_for("30 days kept", 10, || async {
        d.client.ui_call("settings.get", json!({})).await.unwrap()["trash_auto_empty_days"] == json!(30)
    })
    .await;
    js(&c, "const s = document.getElementById('auto-empty'); s.value = 'never'; s.dispatchEvent(new Event('change')); return true;").await;
    wait_for("Never kept", 10, || async {
        d.client.ui_call("settings.get", json!({})).await.unwrap()["trash_auto_empty_days"].is_null()
    })
    .await;
    // Ask before emptying: on by default, and kept in the service.
    assert_eq!(
        js(&c, "return document.getElementById('ask-before-empty').checked;").await,
        json!(true)
    );
    click(&c, "#ask-before-empty").await;
    wait_for("ask_before_empty kept", 10, || async {
        d.client.ui_call("settings.get", json!({})).await.unwrap()["ui"]["ask_before_empty"] == json!(false)
    })
    .await;
    // Files that never upload: add one, then take it away.
    click(&c, "#edit-ignore").await;
    wait_visible(&c, "#ignore-builtin", 5).await;
    shot(&c, "files-that-never-upload").await;
    type_into(&c, "#ignore-add", "*.bak").await;
    click(&c, "#ignore-add-button").await;
    wait_for("*.bak kept", 10, || async {
        d.client.ui_call("settings.get", json!({})).await.unwrap()["ignore"] == json!(["*.bak"])
    })
    .await;
    wait_visible(&c, "#ignore-mine .mine-row", 5).await;
    click(&c, "#ignore-mine .mine-row .icon-button").await;
    wait_for("*.bak gone", 10, || async {
        d.client.ui_call("settings.get", json!({})).await.unwrap()["ignore"] == json!([])
    })
    .await;
    click(&c, "#dialog .dialog-buttons .button.primary").await;

    // ---- Network: both limits make one rate for rclone.
    click(&c, ".nav-item[data-section='network']").await;
    wait_visible(&c, "#upload-speed", 10).await;
    js(&c, "const s = document.getElementById('upload-speed'); s.value = '1M'; s.dispatchEvent(new Event('change')); return true;").await;
    wait_for("upload limit", 10, || async {
        d.client.ui_call("settings.get", json!({})).await.unwrap()["bandwidth_limit"] == json!("1M:off")
    })
    .await;
    js(&c, "const s = document.getElementById('download-speed'); s.value = '4M'; s.dispatchEvent(new Event('change')); return true;").await;
    wait_for("both limits", 10, || async {
        d.client.ui_call("settings.get", json!({})).await.unwrap()["bandwidth_limit"] == json!("1M:4M")
    })
    .await;
    js(&c, "for (const id of ['upload-speed', 'download-speed']) { const s = document.getElementById(id); s.value = 'off'; s.dispatchEvent(new Event('change')); } return true;").await;
    wait_for("no limits", 10, || async {
        d.client.ui_call("settings.get", json!({})).await.unwrap()["bandwidth_limit"] == json!("off")
    })
    .await;
    // Keep this computer awake while syncing (SERVICE-BATCH 1.3): off, in a
    // group of its own; turned on, the service keeps it.
    assert_eq!(
        js(&c, "return document.getElementById('keep-awake').checked;").await,
        json!(false)
    );
    let page = text(&c, "#page").await;
    assert!(
        page.contains("Keep this computer awake while syncing\nUntil uploads and downloads finish."),
        "{page}"
    );
    assert_eq!(
        js(&c, "return document.getElementById('keep-awake').closest('.rows') !== document.getElementById('upload-speed').closest('.rows');").await,
        json!(true)
    );
    shot(&c, "settings-network").await;
    click(&c, "#keep-awake").await;
    wait_for("keep awake kept", 10, || async {
        d.client.ui_call("settings.get", json!({})).await.unwrap()["keep_awake"] == json!(true)
    })
    .await;

    // ---- Notifications: Windows sound or none.
    click(&c, ".nav-item[data-section='notifications']").await;
    wait_visible(&c, "#sound", 10).await;
    let sounds = js(
        &c,
        "return [...document.querySelectorAll('#sound option')].map((o) => o.textContent);",
    )
    .await;
    assert_eq!(sounds, json!(["Windows sound", "None"]));
    // Transfers finishing (SERVICE-BATCH 1.2): large ones on, bigger than
    // 1 GB; every one off.
    let state = js(
        &c,
        "return ['notify-large', 'notify-every'].map((id) => document.getElementById(id).checked).concat([document.getElementById('large-bytes').value, [...document.querySelectorAll('#large-bytes option')].map((o) => o.textContent)]);",
    )
    .await;
    assert_eq!(
        state,
        json!([true, false, "1073741824", ["100 MB", "500 MB", "1 GB", "5 GB", "10 GB"]])
    );
    // A new version is available (SERVICE-BATCH 3.4): on by default, the
    // frame's words; the switch is the service's.
    let page = text(&c, "#page").await;
    assert!(page.contains("A new version is available"), "{page}");
    assert!(
        page.contains("A new version is available\nEvery upload or download finishes\nThis can be a lot."),
        "{page}"
    );
    assert_eq!(
        js(&c, "return document.getElementById('notify-updates').checked;").await,
        json!(true)
    );
    shot(&c, "settings-notifications").await;
    click(&c, "#notify-updates").await;
    wait_for("update check off", 10, || async {
        d.client.ui_call("settings.get", json!({})).await.unwrap()["update_check"] == json!(false)
    })
    .await;
    click(&c, "#notify-updates").await;
    wait_for("update check on", 10, || async {
        d.client.ui_call("settings.get", json!({})).await.unwrap()["update_check"] == json!(true)
    })
    .await;
    js(&c, "const s = document.getElementById('large-bytes'); s.value = String(500 * 1024 * 1024); s.dispatchEvent(new Event('change')); document.getElementById('notify-every').click(); return true;").await;
    wait_for("transfer notices kept", 10, || async {
        let ui = d.client.ui_call("settings.get", json!({})).await.unwrap()["ui"].clone();
        ui["large_bytes"] == json!(524288000) && ui["notify_every"] == json!(true)
    })
    .await;
    js(&c, "const s = document.getElementById('sound'); s.value = 'none'; s.dispatchEvent(new Event('change')); return true;").await;
    wait_for("sound kept", 10, || async {
        d.client.ui_call("settings.get", json!({})).await.unwrap()["ui"]["sound"] == json!("none")
    })
    .await;

    // ---- Advanced, About, Licenses and credits.
    click(&c, ".nav-item[data-section='advanced']").await;
    let page = text(&c, "#page").await;
    assert!(page.contains("One you installed yourself is left alone."), "{page}");
    assert!(!page.contains("shares rclone's settings file"), "{page}");
    // The rclone version, the 14 days, and Detailed logging, off by itself
    // after 24 hours (SERVICE-BATCH 1.6).
    assert!(page.contains("Arborclone's own copy, version 1.76.0."), "{page}");
    assert!(page.contains("Kept on this computer for 14 days."), "{page}");
    assert!(page.contains("Turns itself off after 24 hours."), "{page}");
    assert_eq!(
        js(&c, "return document.getElementById('detailed-logging').checked;").await,
        json!(false)
    );
    shot(&c, "settings-advanced").await;
    // Save a report: a zip where the dialog said, nothing private in it
    // (the service's test reads it through).
    assert!(page.contains("No passwords, file names or file contents."), "{page}");
    click(&c, "#save-report").await;
    wait_for("the report", 30, || async { report.exists() }).await;
    let zip = std::fs::read(&report).unwrap();
    assert_eq!(&zip[..2], b"PK", "a zip");
    let raw = String::from_utf8_lossy(&zip);
    assert!(
        !raw.contains("[Cloud]") && !raw.contains("rclone.conf\u{0}"),
        "no rclone file"
    );
    wait_js(
        &c,
        "the button back",
        "return document.getElementById('save-report').textContent === 'Save report\\u2026';",
        10,
    )
    .await;
    click(&c, "#detailed-logging").await;
    wait_for("detailed logging on", 10, || async {
        d.client.ui_call("settings.get", json!({})).await.unwrap()["detailed_logging"] == json!(true)
    })
    .await;
    wait_js(
        &c,
        "the time it turns itself off",
        "return document.getElementById('detailed-logging-hint').textContent.includes('Turns itself off at ');",
        10,
    )
    .await;
    shot(&c, "settings-advanced-detailed-logging-on").await;
    click(&c, "#detailed-logging").await;
    wait_for("detailed logging off", 10, || async {
        d.client.ui_call("settings.get", json!({})).await.unwrap()["detailed_logging"] == json!(false)
    })
    .await;

    // Cloud drives from your own rclone setup (D-090): a sign-in to tick,
    // and Box, which is listed without a box and with why.
    let theirs = d.tmp.path().join("their-cloud");
    std::fs::create_dir_all(&theirs).unwrap();
    std::fs::write(theirs.join("t.txt"), b"t").unwrap();
    let person = d.tmp.path().join("person.conf");
    let person_text = format!(
        "[theirs]\ntype = alias\nremote = {}\n\n[theirbox]\ntype = box\ntoken = {{\"access_token\":\"x\"}}\n",
        theirs.display()
    );
    std::fs::write(&person, &person_text).unwrap();
    click(&c, "#bring-in").await;
    wait_visible(&c, "#bring-in-list", 10).await;
    assert_thin_bar(&c, "#bring-in-list").await;
    let rows = js(
        &c,
        "return [...document.querySelectorAll('#bring-in-list .choose-row')].map((r) => [r.querySelector('.name').textContent, !!r.querySelector('input[type=checkbox]'), r.textContent]);",
    )
    .await;
    assert_eq!(rows[0][0], json!("theirs"), "{rows}");
    assert_eq!(rows[0][1], json!(true), "{rows}");
    assert_eq!(rows[1][0], json!("theirbox"), "{rows}");
    assert_eq!(rows[1][1], json!(false), "Box has no box: {rows}");
    assert!(rows[1][2].as_str().unwrap().contains("one program at a time"), "{rows}");
    assert!(text(&c, "#bring-in-file").await.contains("person.conf"));
    shot(&c, "settings-bring-in").await;
    click(&c, "#bring-in-list input[value='theirs']").await;
    click(&c, "#dialog .dialog-buttons .button.primary").await;
    wait_js(
        &c,
        "the drives-added dialog",
        "const h = document.getElementById('dialog-title'); return !!h && h.textContent === 'Cloud drives added';",
        30,
    )
    .await;
    assert!(text(&c, "#dialog").await.contains("Added: theirs."));
    click(&c, "#dialog .dialog-buttons .button.primary").await;
    let names: Vec<String> = d
        .client
        .ui_call("drive.list", json!({}))
        .await
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["name"].as_str().unwrap().to_string())
        .collect();
    assert!(names.iter().any(|n| n == "theirs"), "{names:?}");
    assert_eq!(
        std::fs::read_to_string(&person).unwrap(),
        person_text,
        "the person's file is only read"
    );
    // Remove on a brought-in drive: Arborclone's copy of the sign-in goes,
    // the person's stays (service batch PR 2).
    let theirs_id = d
        .client
        .ui_call("drive.list", json!({}))
        .await
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["name"] == "theirs")
        .unwrap()["id"]
        .as_i64()
        .unwrap();
    js(
        &c,
        &format!("window.goTo('drive={theirs_id}&ask=remove'); return true;"),
    )
    .await;
    wait_visible(&c, "#dialog", 10).await;
    let said = text(&c, "#dialog").await;
    assert!(
        said.contains("copy of the sign-in is deleted. The one in your own rclone stays."),
        "{said}"
    );
    shot(&c, "remove-a-brought-in-drive").await;
    click(&c, "#dialog .dialog-buttons .button.secondary").await;
    click(&c, ".nav-item[data-section='about']").await;
    wait_visible(&c, "#view-licenses", 10).await;
    assert_eq!(
        js(
            &c,
            "return document.querySelector('.about-card img').getAttribute('src');"
        )
        .await,
        json!("img/app-icon.png"),
        "the app icon (panel_assets checks the picture)"
    );
    // Check for updates (SERVICE-BATCH 3.4): asks at once.
    assert_eq!(text(&c, "#check-updates").await, "Check for updates");
    click(&c, "#check-updates").await;
    wait_js(
        &c,
        "the latest version",
        "return document.getElementById('update-line').textContent === 'You have the latest version';",
        10,
    )
    .await;
    shot(&c, "settings-about").await;
    // The page draws itself again every few seconds: the answer stays, and
    // one that comes while it is drawn again is shown as well.
    for script in [
        "refresh().then(() => arguments[0](1));",
        "document.getElementById('check-updates').click(); refresh().then(refresh).then(() => arguments[0](1));",
    ] {
        c.execute_async(script, vec![]).await.unwrap();
        wait_js(
            &c,
            "the answer on the page drawn again",
            "return document.getElementById('update-line').textContent === 'You have the latest version' && !document.getElementById('check-updates').disabled;",
            5,
        )
        .await;
    }
    *releases.lock().unwrap() = releases_json(&["v99.0.0-alpha.1"]);
    click(&c, "#check-updates").await;
    wait_js(
        &c,
        "the new version named",
        "return document.getElementById('update-line').textContent.startsWith('99.0.0-alpha.1 is available');",
        10,
    )
    .await;
    assert_eq!(text(&c, "#update-open").await, "What's new");
    // From here the button installs it (D-137).
    wait_js(
        &c,
        "Update now",
        "return document.getElementById('check-updates').textContent === 'Update now';",
        10,
    )
    .await;
    shot(&c, "settings-about-new-version").await;
    // This release has no installer: said as it is, and nothing changed.
    click(&c, "#check-updates").await;
    wait_js(
        &c,
        "the update failed",
        "return document.getElementById('update-line').textContent === \"The update didn't work. Nothing was changed.\" && !document.getElementById('check-updates').disabled;",
        15,
    )
    .await;
    shot(&c, "settings-about-update-failed").await;
    d.client
        .ui_call("update.later", json!({ "version": "99.0.0-alpha.1" }))
        .await
        .unwrap();
    // Put off on the panel, About keeps Update now.
    wait_js(
        &c,
        "the new version again",
        "return document.getElementById('update-line').textContent.startsWith('99.0.0-alpha.1 is available') && document.getElementById('check-updates').textContent === 'Update now';",
        15,
    )
    .await;
    // Shown again when About opens anew, from what the service found.
    click(&c, ".nav-item[data-section='general']").await;
    click(&c, ".nav-item[data-section='about']").await;
    wait_visible(&c, "#update-open", 10).await;
    click(&c, "#view-licenses").await;
    wait_visible(&c, "#built-with", 10).await;
    let built = js(
        &c,
        "return [...document.querySelectorAll('#built-with .row .title')].map((t) => t.textContent);",
    )
    .await;
    assert_eq!(
        built,
        json!([
            "rclone",
            "Tauri",
            "Figtree",
            "Besley",
            "OpenCfDrive",
            "All other open-source libraries"
        ])
    );
    shot(&c, "settings-licenses").await;
    // Every library of the list, with its version and license, in two
    // groups; and one library's license text (alpha.4).
    click(&c, "#view-libraries").await;
    wait_visible(&c, "#libraries-app", 15).await;
    let list: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(repo().join("crates/arborclone-app/ui/licenses/open-source.json")).unwrap(),
    )
    .unwrap();
    for (program, group) in [("app", "app"), ("rclone", "rclone")] {
        let want: Vec<_> = list["libraries"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|x| x["program"] == program)
            .map(|x| {
                json!([
                    x["name"],
                    format!("Version {}", x["version"].as_str().unwrap().trim_start_matches('v'))
                ])
            })
            .collect();
        let shown = js(&c, &format!(
            "return [...document.querySelectorAll('#libraries-{group} .row')].map((r) => [r.querySelector('.title').textContent, r.querySelector('.desc').textContent]);"
        ))
        .await;
        assert_eq!(shown, json!(want), "{program}");
    }
    shot(&c, "settings-libraries").await;
    click(&c, "#libraries-app .row:first-child .button").await;
    wait_js(
        &c,
        "a library's license",
        "const p = document.querySelector('#dialog pre'); return !!p && p.textContent.length > 100;",
        10,
    )
    .await;
    // Its scrollbar is the app's thin one, not the browser's (white in the
    // dark theme).
    let bar = js(
        &c,
        "const p = document.querySelector('#dialog pre'); \
         return [p.offsetWidth - p.clientWidth <= 8, p.scrollHeight > p.clientHeight, getComputedStyle(p, '::-webkit-scrollbar').width, \
                 getComputedStyle(p, '::-webkit-scrollbar-track').backgroundColor];",
    )
    .await;
    assert_eq!(
        bar,
        json!([true, true, "6px", "rgba(0, 0, 0, 0)"]),
        "the license's scrollbar"
    );
    shot(&c, "settings-library-license").await;
    click(&c, "#dialog .dialog-buttons .button.primary").await;
    // Kept where it was scrolled while the page refreshes by itself.
    js(&c, "document.getElementById('page').scrollTop = 4000; return true;").await;
    js(&c, "return refresh().then(() => true);").await;
    assert_eq!(
        js(&c, "return document.getElementById('page').scrollTop;").await,
        json!(4000)
    );
    assert_eq!(
        js(&c, "return document.getElementById('page-crumbs').textContent;").await,
        json!("About/Licenses and credits/All other open-source libraries")
    );
    js(
        &c,
        "document.querySelectorAll('#page-crumbs .crumb')[1].click(); return true;",
    )
    .await;
    wait_visible(&c, "#built-with", 10).await;
    click(&c, "#built-with .row:first-child .button").await;
    wait_js(&c, "rclone's license", "const p = document.querySelector('#dialog pre'); return !!p && p.textContent.includes('Permission is hereby granted');", 10).await;
    click(&c, "#dialog .dialog-buttons .button.primary").await;

    // ---- A drive's page, and Rename.
    click(&c, ".nav-item[data-section='cloud']").await;
    click(&c, &format!("#drive-rows .open-drive[data-drive='{}']", ids[0])).await;
    assert_eq!(text(&c, "#drive-title").await, "Cloud");
    let page = text_ending(&c, "#page", "").await;
    assert!(page.contains("All of the cloud"), "{page}");
    assert_no_type_names(&page);
    assert_eq!(
        js(&c, "return document.getElementById('page-crumbs').textContent;").await,
        json!("Cloud storage/Cloud")
    );
    // "checked … ago" and Cloud storage used (service batch 1.4): the
    // drive is a folder on this disk, whose size rclone reports.
    assert!(
        text(&c, "#drive-checked")
            .await
            .trim_start()
            .starts_with("\u{b7} checked "),
        "the time of the last full look"
    );
    wait_visible(&c, "#storage-row", 15).await;
    let figure = text(&c, "#storage-figure").await;
    let size_like = |t: &str| {
        let (n, u) = t.split_once(' ').unwrap_or(("", ""));
        n.parse::<f64>().is_ok() && ["bytes", "KB", "MB", "GB", "TB", "PB"].contains(&u)
    };
    let (used, total) = figure.split_once(" of ").unwrap_or(("", ""));
    assert!(size_like(used) && size_like(total), "{figure}");
    // Open on the web (SERVICE-BATCH 1.1): a folder on this computer has
    // no page, so no button.
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!visible(&c, "#drive-web").await, "no page, no button");
    shot(&c, "settings-drive-page").await;
    // Check for changes, per drive (service batch 1.5): Same as General
    // first; a drive's own value; and back.
    let opts = js(
        &c,
        "return [...document.querySelectorAll('#drive-interval option')].map((o) => o.textContent);",
    )
    .await;
    assert_eq!(opts[0], json!("Same as General"), "{opts}");
    assert_eq!(
        js(&c, "return document.getElementById('drive-interval').value;").await,
        json!("general")
    );
    let interval = |v: &'static str| {
        let c = c.clone();
        async move {
            js(&c, &format!("const s = document.getElementById('drive-interval'); s.value = '{v}'; s.dispatchEvent(new Event('change')); return true;")).await;
        }
    };
    interval("2").await;
    wait_for("its own interval", 10, || async {
        d.client.ui_call("drive.list", json!({})).await.unwrap()[0]["interval_minutes"] == json!(2)
    })
    .await;
    interval("general").await;
    wait_for("Same as General again", 10, || async {
        d.client.ui_call("drive.list", json!({})).await.unwrap()[0]["interval_minutes"].is_null()
    })
    .await;
    click(&c, "#drive-rename").await;
    wait_visible(&c, "#dialog input", 5).await;
    let lines = js(
        &c,
        "return [...document.querySelectorAll('#dialog p')].map((p) => p.textContent);",
    )
    .await;
    let said = lines[0].as_str().unwrap_or("");
    assert!(
        said.starts_with("Its folder on this computer is renamed too. Nothing changes in ") && said.ends_with('.'),
        "{lines}"
    );
    shot(&c, "rename-a-drive").await;
    type_into(&c, "#dialog input", "Renamed").await;
    click(&c, "#dialog .dialog-buttons .button.primary").await;
    wait_for("renamed", 15, || async {
        d.client.ui_call("drive.list", json!({})).await.unwrap()[0]["name"] == json!("Renamed")
    })
    .await;
    assert_eq!(text_ending(&c, "#drive-title", "Renamed").await, "Renamed");
    // An older refresh that finishes after a newer one does not put back
    // what it read (the 5-second refresh read the name before a rename and
    // answered after it, so Disconnect asked about the old name).
    js(
        &c,
        "const orig = window.rpc; let slow = true; \
         window.rpc = (m, p) => { \
           const r = orig(m, p); \
           if (m !== 'drive.list' || !slow) return r; \
           slow = false; \
           return r.then((v) => new Promise((ok) => setTimeout(() => ok(v), 1500))); \
         }; \
         window.__older = refresh(); return true;",
    )
    .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    d.client
        .ui_call("drive.rename", json!({"drive_id": ids[0], "new_name": "Renamed again"}))
        .await
        .unwrap();
    js(&c, "refresh(); return true;").await;
    assert_eq!(text_ending(&c, "#drive-title", "Renamed again").await, "Renamed again");
    // Read the moment the older one is done, before the next timed refresh.
    let after = c
        .execute_async(
            "const done = arguments[arguments.length - 1]; \
             window.__older.then(() => done(document.getElementById('drive-title').textContent), (e) => done(String(e)));",
            vec![],
        )
        .await
        .unwrap();
    assert_eq!(
        after,
        json!("Renamed again"),
        "the older refresh, answered last, put the old name back"
    );
    d.client
        .ui_call("drive.rename", json!({"drive_id": ids[0], "new_name": "Renamed"}))
        .await
        .unwrap();
    js(&c, "refresh(); return true;").await;
    assert_eq!(text_ending(&c, "#drive-title", "Renamed").await, "Renamed");

    // ---- Remove: what really happens, asked from outside (the panel's
    // menu opens Settings at the drive, asking).
    let c2 = c.clone();
    js(
        &c2,
        &format!("window.goTo('drive={}&ask=remove'); return true;", ids[1]),
    )
    .await;
    wait_visible(&c, "#dialog", 10).await;
    assert_eq!(text(&c, "#dialog-title").await, "Remove Second?");
    let said = text(&c, "#dialog").await;
    // Nothing was opened, so nothing was downloaded: no Recycle Bin.
    assert!(
        said.contains("Its folder is removed from this computer. It has no downloaded files."),
        "{said}"
    );
    assert!(said.contains("Nothing is deleted from"), "{said}");
    assert!(said.contains("To add it again, you sign in again."), "{said}");
    assert_no_type_names(&said);
    let order = js(
        &c,
        "return [...document.querySelectorAll('#dialog .dialog-buttons .button')].map((b) => b.textContent);",
    )
    .await;
    assert_eq!(order, json!(["Remove", "Cancel"]));
    shot(&c, "remove-a-drive").await;
    click(&c, "#dialog .dialog-buttons .button.secondary").await;

    // A drive whose page is known (as the service keeps it once found):
    // the button, with that page.
    d.daemon
        .engine
        .db
        .set_setting(
            &format!("web_url:{}", ids[0]),
            "https://drive.google.com/drive/my-drive",
        )
        .unwrap();
    js(&c, "refresh(); return true;").await;
    click(&c, ".nav-item[data-section='cloud']").await;
    click(&c, &format!("#drive-rows .open-drive[data-drive='{}']", ids[0])).await;
    wait_visible(&c, "#drive-web", 10).await;
    assert_eq!(
        js(&c, "return document.getElementById('drive-web').dataset.url;").await,
        json!("https://drive.google.com/drive/my-drive")
    );
    let order = js(
        &c,
        "return [...document.querySelectorAll('.actions-line .button')].map((b) => b.textContent);",
    )
    .await;
    assert_eq!(order[1], json!("Open on the web"), "{order}");
    shot(&c, "settings-drive-page-open-on-the-web").await;

    // ---- Disconnect: busy while it works, then says it is done.
    click(&c, ".nav-item[data-section='cloud']").await;
    click(&c, &format!("#drive-rows .open-drive[data-drive='{}']", ids[0])).await;
    click(&c, "#drive-disconnect").await;
    wait_visible(&c, "#dialog", 5).await;
    assert_eq!(text(&c, "#dialog-title").await, "Disconnect Renamed?");
    shot(&c, "disconnect-a-drive").await;
    let v = js(
        &c,
        "document.querySelector('#dialog .dialog-buttons .button.primary').click(); \
         return [...document.querySelectorAll('#dialog .dialog-buttons .button')].map((b) => b.disabled);",
    )
    .await;
    assert_eq!(v, json!([true, true]), "nothing can be pressed while it works");
    wait_visible(&c, "#dialog-busy", 5).await;
    wait_js(
        &c,
        "disconnected",
        "return document.getElementById('dialog-title').textContent === 'Renamed is disconnected';",
        30,
    )
    .await;
    click(&c, "#dialog .dialog-buttons .button.primary").await;
    let dl = d.client.ui_call("drive.list", json!({})).await.unwrap();
    assert_ne!(dl[0]["state"], json!("connected"), "{dl}");

    // ---- The size the person gives it is kept for next time.
    c.set_window_size(900, 700).await.unwrap();
    wait_for("the size kept", 10, || async {
        d.client.ui_call("settings.get", json!({})).await.unwrap()["ui"]["settings_size"].is_array()
    })
    .await;
    let kept = d.client.ui_call("settings.get", json!({})).await.unwrap()["ui"]["settings_size"].clone();
    let now = js(&c, "return [innerWidth, innerHeight];").await;
    assert_eq!(kept, now, "the inner size is kept");
    let _ = c.close().await;
}

/// The tray panel against the real service: Trash restore and Empty Trash
/// (ports of the old Trash window's tests), then Quit asks, Cancel keeps it
/// running and Quit stops the service (port of retest item 6).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "drives the windows: ARBORCLONE_WEBDRIVER=1 and --include-ignored"]
async fn panel_trash_and_quit_against_the_service() {
    if !enabled() {
        return;
    }
    let d = daemon().await;
    std::fs::write(d.cloud().join("hello.txt"), b"hello").unwrap();
    std::fs::write(d.cloud().join("old.txt"), b"old").unwrap();
    let added = d
        .client
        .add_drive(
            json!({"type": "alias", "name": "Cloud", "params": {"remote": d.cloud().display().to_string()}}),
            &mut |_| {},
        )
        .await
        .unwrap();
    let folder = PathBuf::from(added["folder"].as_str().unwrap());
    d.client.ui_call("sync", json!({})).await.unwrap();
    let stub = folder.join("old.txt.sclstub");
    assert!(stub.exists());
    std::fs::remove_file(&stub).unwrap();
    let in_trash = |n: usize| {
        let d = &d;
        move || async move {
            d.client
                .ui_call("trash.list", json!({}))
                .await
                .unwrap()
                .as_array()
                .unwrap()
                .len()
                == n
        }
    };
    wait_for("trash entry", 20, in_trash(1)).await;
    let driver = start_driver(&d);
    let c = session(&driver, "panel").await;
    wait_visible(&c, "#tab-trash", 15).await;
    // As the tray's click does (the panel hides when it loses focus, and
    // reads the service only while shown).
    js(&c, "window.onPanelShown(); return true;").await;
    // Its row in the activity says where the file is now, and gives it back
    // from there (D-136).
    click(&c, "#tab-activity").await;
    wait_js(
        &c,
        "the row of the deleted file",
        "return [...document.querySelectorAll('#list .file-row')].some((r) => r.querySelector('.file-name').textContent === 'old.txt' \
            && r.querySelector('.meta').textContent.startsWith(\"In Arborclone's Trash\") && r.querySelector('[data-part=restore]'));",
        15,
    )
    .await;
    js(
        &c,
        "document.querySelector('#list .file-row [data-part=restore]').click(); return true;",
    )
    .await;
    wait_for("restored from the activity", 20, || async { stub.exists() }).await;
    wait_js(
        &c,
        "the row of the file that is there again",
        "refresh(); return !document.querySelector('#list .file-row [data-part=restore]') && !!document.querySelector('#list .file-row [data-part=folder]');",
        15,
    )
    .await;
    std::fs::remove_file(&stub).unwrap();
    wait_for("trash entry once more", 20, in_trash(1)).await;
    click(&c, "#tab-trash").await;
    wait_visible(&c, "#list .file-row[data-key^='trash:']", 15).await;
    assert_eq!(text(&c, "#tab-trash").await, "Trash \u{b7} 1");
    click(&c, "#list .file-row [data-part=restore]").await;
    wait_for("restored", 20, || async { stub.exists() }).await;
    assert!(d.cloud().join("old.txt").exists());

    std::fs::remove_file(&stub).unwrap();
    wait_for("trash entry again", 20, in_trash(1)).await;
    wait_visible(&c, "#list .file-row", 15).await;
    click(&c, "#empty-trash").await;
    wait_visible(&c, "#dialog", 5).await;
    let said = text(&c, "#dialog").await;
    assert!(said.contains("1 item"), "{said}");
    shot(&c, "panel-empty-trash").await;
    // A click right as the question appears is not a yes (bug 8).
    tokio::time::sleep(Duration::from_millis(700)).await;
    click(&c, "#dialog .dialog-buttons .button.primary").await;
    wait_for("deleted from the cloud", 20, || async {
        !d.cloud().join("old.txt").exists()
    })
    .await;
    assert!(d.cloud().join("hello.txt").exists());
    wait_visible(&c, "#list .empty-state", 15).await;
    assert_eq!(text(&c, "#tab-trash").await, "Trash");

    // ---- Quit: asks in the panel; Cancel quits nothing.
    js(&c, "window.onAskQuit(); return true;").await;
    wait_visible(&c, "#dialog", 5).await;
    assert_eq!(text(&c, "#dialog-title").await, "Quit Arborclone?");
    click(&c, "#dialog .dialog-buttons .button.secondary").await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(
        arborclone_app::daemon::is_running(&d.client).await,
        "Cancel quits nothing"
    );
    js(&c, "window.onAskQuit(); return true;").await;
    wait_visible(&c, "#dialog", 5).await;
    click(&c, "#dialog .dialog-buttons .button.primary").await;
    wait_for("the service stopped", 30, || async {
        !arborclone_app::daemon::is_running(&d.client).await
    })
    .await;
    let _ = c.close().await;
}

/// All set for every number of drives (alpha.4): the drawing for exactly
/// that many, 24 for more, and the badge beside the newest leaf, inside the
/// picture however long the folder's name is, in both windows.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "drives the windows: ARBORCLONE_WEBDRIVER=1 and --include-ignored"]
async fn all_set_has_a_drawing_for_every_number_of_drives() {
    if !enabled() {
        return;
    }
    let d = daemon().await;
    let badge: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(repo().join("docs/design/arbor/badge.json")).unwrap()).unwrap();
    let driver = start_driver(&d);
    let long = "Photos and videos from the family reunion in Vermont and the long drive home ".repeat(3);
    let one_word = "Familienzusammenkunft".repeat(12);
    // A page of Settings that is still loading when the add steps are opened
    // does not take their place when it is done.
    {
        let c = session(&driver, "settings").await;
        wait_js(&c, "Settings", "return !!document.getElementById('page');", 15).await;
        js(&c, "window.slowDone = false; const was = SECTIONS.general; \
                SECTIONS.general = async () => { const p = await was(); await new Promise((r) => setTimeout(r, 1000)); setTimeout(() => { window.slowDone = true; }, 100); return p; }; \
                navigate('general', true); navigate('add'); return true;")
        .await;
        wait_js(&c, "the slow page", "return window.slowDone;", 10).await;
        assert_eq!(
            js(
                &c,
                "return [!!document.getElementById('flow-buttons'), !!document.getElementById('page')];"
            )
            .await,
            json!([true, false]),
            "the add steps stay"
        );
        let _ = c.close().await;
    }
    // The first-run window; then Settings at its first and smallest size.
    for (page, size) in [("wizard", None), ("settings", None), ("settings", Some((640, 480)))] {
        let c = session(&driver, page).await;
        if page == "settings" {
            // Once its first page is drawn: before that, Settings opens the
            // place asked for again.
            wait_js(&c, "Settings", "return !!document.getElementById('page');", 15).await;
            js(&c, "navigate('add'); return true;").await;
        }
        if let Some((w, h)) = size {
            c.set_window_size(w, h).await.unwrap();
        }
        wait_js(&c, "the first step", "return !!flow && !!flow.state.step;", 15).await;
        for n in 1..=25u32 {
            for (kind, folder) in [
                ("short", "Recital 2027"),
                ("long", long.trim()),
                ("one word", &one_word),
            ] {
                let at = format!("{page} {size:?}, {n} drives, {kind} name");
                js(&c, &format!(
                    "Object.assign(flow.state, {{ drives: {n}, pick: {{ type: 'onedrive', name: 'OneDrive' }}, service: {{ type: 'onedrive' }}, chosen: {{ root_path: {f} }}, created: {{ name: {f}, folder: '' }} }}); flow.go('done'); return true;",
                    f = json!(folder)
                ))
                .await;
                let seen = c
                    .execute_async(
                        "const done = arguments[arguments.length - 1]; const img = document.querySelector('#all-set img.arbor'); \
                         img.decode().then(() => { const box = (e) => { const r = e.getBoundingClientRect(); return [r.left, r.top, r.right, r.bottom]; }; \
                         const a = document.querySelector('#all-set .art'), b = document.getElementById('done-badge'), t = b.querySelector('.b-title'); \
                         done({ art: document.getElementById('all-set').dataset.art, src: img.getAttribute('src'), drawn: img.naturalWidth > 0, left: b.style.left, top: b.style.top, \
                         picture: box(a), badge: box(b), title: box(t), count: document.getElementById('done-count').textContent }); }, (e) => done(String(e)));",
                        vec![],
                    )
                    .await
                    .unwrap();
                let art = n.min(24).to_string();
                assert_eq!(seen["art"], json!(art), "{at}: {seen}");
                assert_eq!(seen["src"], json!(format!("img/arbor/arbor-{art}.svg")), "{at}");
                assert_eq!(seen["drawn"], json!(true), "{at}: {seen}");
                assert_eq!(seen["left"], json!(format!("{}%", badge[&art][0])), "{at}");
                assert_eq!(seen["top"], json!(format!("{}%", badge[&art][1])), "{at}");
                let count = if n == 1 {
                    "Your first cloud drive is connected".to_string()
                } else {
                    format!("{n} cloud drives connected")
                };
                assert_eq!(seen["count"], json!(count), "{at}");
                let inside = |inner: &serde_json::Value, outer: &serde_json::Value| {
                    let v = |x: &serde_json::Value, i: usize| x[i].as_f64().unwrap();
                    v(inner, 0) >= v(outer, 0) - 0.5
                        && v(inner, 1) >= v(outer, 1) - 0.5
                        && v(inner, 2) <= v(outer, 2) + 0.5
                        && v(inner, 3) <= v(outer, 3) + 0.5
                };
                assert!(
                    inside(&seen["badge"], &seen["picture"]),
                    "{at}: out of the picture: {seen}"
                );
                assert!(
                    inside(&seen["title"], &seen["badge"]),
                    "{at}: the name leaves the badge: {seen}"
                );
                if page == "wizard" && [1, 2, 3, 5, 8, 12, 16, 20, 24].contains(&n) && kind == "short" {
                    shot(&c, &format!("all-set-{n}")).await;
                }
                if page == "wizard" && n == 24 && kind == "long" {
                    shot(&c, "all-set-24-long-name").await;
                }
            }
        }
        let _ = c.close().await;
    }
}

/// Screens the tests above do not reach, for the screenshot sheet only
/// (ARBORCLONE_WEBDRIVER_SHEET=1 with ARBORCLONE_WEBDRIVER_SHOTS): the
/// search list open, a browser sign-in waiting (no browser opens:
/// ARBORCLONE_NO_BROWSER), Drime's token step, All set at 20 drives.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "drives the windows: ARBORCLONE_WEBDRIVER=1 and --include-ignored"]
async fn screens_for_the_sheet() {
    if !enabled() || !arborclone_testdir::switched_on("ARBORCLONE_WEBDRIVER_SHEET", "to make the screenshot sheet") {
        return;
    }
    let d = daemon().await;
    let driver = start_driver(&d);
    let c = session(&driver, "wizard").await;
    click(&c, "#flow-next").await;
    type_into(&c, "#service-search", "dr").await;
    wait_visible(&c, "#service-list", 10).await;
    shot(&c, "wizard-2-cloud-search-list-open").await;
    // The field's own x: the popular ones are back.
    click(&c, "#service-search-clear").await;
    wait_js(
        &c,
        "the search is empty and its list closed",
        "return document.getElementById('service-search').value === '' && document.getElementById('service-list').classList.contains('hidden');",
        5,
    )
    .await;
    click(&c, "#tiles .service-tile[data-type='onedrive']").await;
    click(&c, "#flow-next").await;
    wait_visible(&c, "#signin-waiting", 15).await;
    shot(&c, "wizard-3-sign-in-in-the-browser").await;
    click(&c, "#flow-buttons .button.secondary").await; // Back: cancels it
    type_into(&c, "#service-search", "drime").await;
    click(&c, ".service-option[data-type='drime']").await;
    click(&c, "#flow-next").await;
    wait_visible(&c, "#token", 15).await;
    // Drime's three steps and note, in the owner's words (19 Dec).
    let steps = js(
        &c,
        "return [...document.querySelectorAll('.numbered .num-row')].map((r) => [r.querySelector('.title').textContent, r.querySelector('.desc').textContent]);",
    )
    .await;
    assert_eq!(
        steps,
        json!([
            ["Open Drime in your browser", "Sign in, click your profile picture, then choose Settings and Developers. Turn on Developer mode if it is off."],
            ["Create a token and copy it", "Choose Create token and name it \u{201c}Arborclone\u{201d}."],
            ["Paste your Drime token", ""]
        ])
    );
    assert!(visible(&c, "#token-help").await, "the Open Drime button");
    assert_eq!(text(&c, "#token-help").await, "Open Drime");
    assert_eq!(
        text(&c, "#token-note").await,
        "The token stays on this computer and is only sent to Drime. You can revoke it there at any time."
    );
    shot(&c, "wizard-3-sign-in-drime-token").await;
    let _ = c.close().await;

    // A drive whose sign-in the move did not copy (D-090): Box lets a
    // sign-in be used by one program at a time. A folder stands for Box.
    d.client
        .add_drive(
            json!({"type": "alias", "name": "Box", "params": {"remote": d.cloud().display().to_string()}}),
            &mut |_| {},
        )
        .await
        .unwrap();
    let list = d.client.ui_call("drive.list", json!({})).await.unwrap();
    let remote = list
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["name"] == json!("Box"))
        .unwrap()["remote"]
        .as_str()
        .unwrap()
        .to_string();
    d.daemon
        .engine
        .db
        .set_setting(
            "signins_not_copied",
            &json!([{ "remote": remote, "kind": "box", "reason": "one_copy" }]).to_string(),
        )
        .unwrap();
    let _ = d.client.ui_call("sync", json!({})).await;
    wait_for("the sign-in item", 30, || async {
        d.client.ui_call("attention", json!({})).await.unwrap()["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["kind"] == json!("sign_in"))
    })
    .await;
    let c = session(&driver, "panel").await;
    js(&c, "window.onPanelShown(); return true;").await;
    js(&c, "setPage('attention'); return true;").await;
    wait_visible(&c, ".notice-title", 15).await;
    shot(&c, "panel-sign-in-not-copied").await;
    let _ = c.close().await;
}

/// The missing Arborclone folder (D-092), in Settings and in the panel:
/// said with where it should be; Try again; the question names the file not
/// uploaded yet; Cancel changes nothing; a new folder disconnects the
/// drive; nothing is deleted from the cloud.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "drives the windows: ARBORCLONE_WEBDRIVER=1 and --include-ignored"]
async fn a_missing_folder_is_said_and_a_new_one_only_after_the_question() {
    if !enabled() {
        return;
    }
    let mut d = daemon().await;
    // Chosen on a first run, so a start again finds the new choice.
    std::fs::write(d.config.state_dir.join("folder.txt"), d.root().display().to_string()).unwrap();
    std::fs::write(d.cloud().join("plan.txt"), b"from the cloud").unwrap();
    d.client
        .add_drive(
            json!({"type": "alias", "name": "Cloud", "params": {"remote": d.cloud().display().to_string()}}),
            &mut |_| {},
        )
        .await
        .unwrap();
    d.client.ui_call("sync", json!({})).await.unwrap();
    let id = d.client.ui_call("drive.list", json!({})).await.unwrap()[0]["id"].clone();
    d.client
        .ui_call("drive.pause", json!({ "drive_id": id }))
        .await
        .unwrap();
    std::fs::write(d.root().join("Cloud").join("Letter.txt"), b"only here").unwrap();
    wait_for("the new file waits", 20, || async {
        !d.daemon.engine.db.ops(None).unwrap().is_empty()
    })
    .await;
    let away = d.tmp.path().join("unplugged");
    std::fs::rename(d.root(), &away).unwrap();
    wait_for("the service says so", 20, || async {
        !d.client.ui_call("status", json!({})).await.unwrap()["folder_missing"].is_null()
    })
    .await;

    // ---- The panel.
    let pick = d.tmp.path().join("pick.txt");
    // Not under Temp, which is refused: that is tried first.
    let place = arborclone_testdir::removed_at_the_end(
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("new-folder-{}", std::process::id())),
    );
    let _ = std::fs::remove_dir_all(&place);
    std::fs::create_dir_all(&place).unwrap();
    let new = place.join("Arborclone");
    std::fs::write(&pick, d.tmp.path().join("New place").display().to_string()).unwrap();
    let driver = start_driver_with(&d, &[("ARBORCLONE_PICK_FOLDER", pick.as_os_str())]);
    let c = session(&driver, "panel").await;
    js(&c, "window.onPanelShown(); setPage('attention'); return true;").await;
    wait_visible(&c, ".notice-title", 15).await;
    assert_eq!(text(&c, ".notice-title").await, "Can't find the Arborclone folder");
    let words = format!(
        "It should be at {}. Syncing is paused, and nothing has been deleted.",
        d.root().display()
    );
    assert_eq!(text(&c, ".notice-text").await, words);
    assert!(!visible(&c, ".notice .dismiss").await, "it cannot be put away");
    click(&c, ".notice-actions .button.secondary").await;
    wait_visible(&c, "#folder-not-found", 10).await;
    shot(&c, "panel-folder-missing").await;
    let _ = c.close().await;

    // ---- Settings.
    let c = session(&driver, "settings").await;
    wait_visible(&c, "#folder-missing", 15).await;
    assert_eq!(
        text(&c, "#folder-missing .title").await,
        "Can't find the Arborclone folder"
    );
    assert_eq!(text(&c, "#folder-missing .desc").await, words);
    shot(&c, "settings-folder-missing").await;
    click(&c, "#folder-retry").await;
    wait_visible(&c, "#folder-not-found", 10).await;
    shot(&c, "settings-folder-still-missing").await;
    click(&c, "#folder-new").await;
    wait_visible(&c, "#dialog", 5).await;
    assert_eq!(text(&c, "#dialog-title").await, "Start with a new folder?");
    let said = text(&c, "#dialog").await;
    assert!(said.contains("Nothing is deleted from a cloud."), "{said}");
    assert!(said.contains("1 file has changes that were not uploaded yet"), "{said}");
    assert!(said.contains("Cloud \u{203a} Letter.txt"), "{said}");
    shot(&c, "settings-new-folder-question").await;
    click(&c, "#dialog .dialog-buttons .button.secondary").await; // Cancel
    assert!(!new.exists(), "Cancel makes nothing");
    assert_eq!(
        d.daemon.engine.drives().unwrap()[0].state,
        arborclone_core::DriveState::Connected
    );
    // The panel's button opens the same question here.
    js(&c, "window.goTo('general&ask=new_folder'); return true;").await;
    wait_visible(&c, "#dialog", 5).await;
    tokio::time::sleep(Duration::from_millis(700)).await;
    click(&c, "#dialog .dialog-buttons .button.primary").await;
    wait_visible(&c, "#dialog .error", 10).await;
    shot(&c, "settings-new-folder-refused").await;
    assert_eq!(
        d.daemon.engine.drives().unwrap()[0].state,
        arborclone_core::DriveState::Connected,
        "a refused place changes nothing"
    );
    std::fs::write(&pick, new.display().to_string()).unwrap();
    click(&c, "#dialog .dialog-buttons .button.primary").await;
    // The service starts again on the new folder (here, as `run_from_env`
    // does in the program).
    wait_for("the service starts again", 20, || async {
        d.daemon.restart_requested()
    })
    .await;
    d.daemon.shutdown();
    let mut config = d.config.clone();
    config.sync_root = new.clone();
    assert_eq!(
        std::fs::read_to_string(config.state_dir.join("folder.txt")).unwrap(),
        new.display().to_string()
    );
    let t = Instant::now();
    let next = loop {
        match arborclone_daemon::Daemon::start(config.clone()).await {
            Ok(n) => break n,
            Err(e) => assert!(t.elapsed() < Duration::from_secs(20), "{e:#}"),
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    };
    tokio::spawn(next.clone().run());
    d.daemon = next;
    wait_js(
        &c,
        "the new folder is ready",
        "const t = document.getElementById('dialog-title'); return !!t && t.textContent === 'Your new folder is ready';",
        30,
    )
    .await;
    shot(&c, "settings-new-folder-ready").await;
    click(&c, "#dialog .dialog-buttons .button.primary").await;
    wait_js(
        &c,
        "the message is gone",
        "return !document.getElementById('folder-missing');",
        10,
    )
    .await;
    assert_eq!(
        d.daemon.engine.drives().unwrap()[0].state,
        arborclone_core::DriveState::Disconnected
    );
    assert_eq!(std::fs::read(d.cloud().join("plan.txt")).unwrap(), b"from the cloud");
    assert!(!d.cloud().join("Letter.txt").exists());
    assert_eq!(
        std::fs::read(away.join("Cloud").join("Letter.txt")).unwrap(),
        b"only here"
    );
    let _ = c.close().await;
    let _ = std::fs::remove_dir_all(&place);
}

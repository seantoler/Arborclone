//! Moving the Arborclone folder in the windows (D-101, DESIGN.md section
//! 12). First against a real service on the stand-in disk, which starts
//! again in the middle of a move as the real one does; then every screen,
//! dark and light, against fixed answers with the frames' own numbers, for
//! the exact words and the sheet of pictures.

use std::sync::{Arc, Mutex};

use arborclone_daemon::{location_file, Config, Daemon, ProviderKind};
use arborclone_provider_stub::moving::StubDisk;
use serde_json::Value;

use super::*;

/// A service in this process that starts again by itself.
struct Service {
    base: PathBuf,
    disk: StubDisk,
    socket: String,
    now: Arc<Mutex<Option<Arc<Daemon>>>>,
}

impl Drop for Service {
    fn drop(&mut self) {
        // Nothing waits for a step any more.
        let _ = std::fs::remove_dir_all(self.base.join("steps"));
        if let Some(d) = self.now.lock().unwrap().as_ref() {
            d.shutdown();
        }
    }
}

impl Service {
    /// A drive "OneDrive" with two downloaded files and one in the cloud.
    /// `new` is another disk.
    async fn start(name: &str) -> Self {
        // Windows refuses an Arborclone folder under %TEMP%.
        let mut tmp = env!("CARGO_TARGET_TMPDIR").to_string();
        tmp[..1].make_ascii_uppercase();
        let base = arborclone_testdir::removed_at_the_end(
            PathBuf::from(tmp).join(format!("wd-{}-{name}", std::process::id())),
        );
        let _ = std::fs::remove_dir_all(&base);
        for d in ["cloud/Books", "state", "old", "new", "steps"] {
            std::fs::create_dir_all(base.join(d)).unwrap();
        }
        for f in ["Books/Dune.m4b", "Books/Emma.m4b", "Lesson notes.docx"] {
            std::fs::write(base.join("cloud").join(f), vec![7u8; 300_000]).unwrap();
        }
        std::fs::write(
            base.join("rclone.conf"),
            format!("[OneDrive]\ntype = alias\nremote = {}\n", base.join("cloud").display()),
        )
        .unwrap();
        let disk = StubDisk::new(base.join("state/recycle"));
        disk.another_disk(base.join("new"));
        let socket = format!(r"\\.\pipe\arborclone-wd-{}-{name}", std::process::id());
        let s = Self {
            base,
            disk,
            socket,
            now: Default::default(),
        };
        std::fs::write(location_file(&s.state()), s.old().display().to_string()).unwrap();
        // These tests run one at a time.
        std::env::set_var("ARBORCLONE_MOVE_TEST_DIR", s.base.join("steps"));
        let (base, socket, disk, now) = (s.base.clone(), s.socket.clone(), s.disk.clone(), s.now.clone());
        tokio::spawn(arborclone_daemon::run_service(
            move || {
                let mut c = Config::from_env();
                c.state_dir = base.join("state");
                c.sync_root = arborclone_daemon::chosen_location(&c.state_dir).unwrap();
                c.first_run = false;
                c.root_given = false;
                c.stub_disk = Some(disk.clone());
                c.socket = socket.clone();
                c.rclone_config = Some(base.join("rclone.conf"));
                c.person_rclone_config = PersonConfig::None;
                c.rclone = Some(arborclone_rclone::locate::find_rclone().expect("rclone: run scripts/fetch-rclone"));
                c.rclone_args = Vec::new();
                c.provider = ProviderKind::Stub;
                c.sync_root_account = "test-unused".into();
                c.scan_interval = Duration::from_millis(500);
                c.update_url = None;
                c.settings.only_remotes = None;
                c.settings.debounce_ms = 200;
                c
            },
            |_| Ok(()),
            move |d| *now.lock().unwrap() = Some(d.clone()),
        ));
        wait_for("the drive is there", 60, || async {
            s.call("drive.list", json!({})).await[0]["state"] == "connected"
        })
        .await;
        for f in ["Books/Dune.m4b", "Books/Emma.m4b"] {
            wait_for("a file is downloaded", 60, || async {
                s.call("download", json!({ "drive": "OneDrive", "path": f })).await;
                s.old().join("OneDrive").join(f).exists()
            })
            .await;
        }
        s
    }
    fn state(&self) -> PathBuf {
        self.base.join("state")
    }
    fn old(&self) -> PathBuf {
        self.base.join("old").join("Arborclone")
    }
    fn target(&self) -> PathBuf {
        self.base.join("new").join("Arborclone")
    }
    /// Null while it starts again.
    async fn call(&self, m: &str, p: Value) -> Value {
        arborclone_daemon::rpc::call(&self.socket, m, p, &mut |_| {})
            .await
            .unwrap_or_default()
    }
    async fn moving(&self) -> bool {
        self.call("status", json!({})).await["move"].is_object()
    }
    async fn over(&self) {
        wait_for("the move is over", 60, || async {
            let s = self.call("status", json!({})).await;
            s.is_object() && s["move"].is_null()
        })
        .await;
    }
    fn step(&self, name: &str, on: bool) {
        let p = self.base.join("steps").join(name);
        if on {
            std::fs::write(p, "").unwrap();
        } else {
            let _ = std::fs::remove_file(p);
        }
    }
    fn driver(&self) -> Driver {
        start_driver_on(
            &self.socket,
            &self.state(),
            &[("ARBORCLONE_PICK_FOLDER", self.base.join("pick.txt").as_os_str())],
        )
    }
    fn pick(&self, dir: &Path) {
        std::fs::write(self.base.join("pick.txt"), dir.display().to_string()).unwrap();
    }
}

async fn general(driver: &Driver) -> Wd {
    let c = session(driver, "settings").await;
    click(&c, ".nav-item[data-section='general']").await;
    c
}

async fn dialog(c: &Wd, title: &str) -> String {
    wait_js(
        c,
        title,
        &format!("const t = document.getElementById('dialog-title'); return !!t && t.textContent === {title:?};"),
        60,
    )
    .await;
    text(c, "#dialog").await
}

async fn no_dialog(c: &Wd) {
    wait_js(c, "no dialog", "return !dialogOpen();", 20).await;
}

async fn buttons(c: &Wd) -> Value {
    js(
        c,
        "return [...document.querySelectorAll('#dialog .dialog-buttons .button')].map((b) => b.textContent);",
    )
    .await
}

/// From now on `cancel_taken` knows when the service has answered a click on
/// Cancel move. The move is held at a step meanwhile: let go before the
/// click has arrived, it would be done instead of cancelled.
async fn watch_cancel(c: &Wd) {
    js(
        c,
        "window.cancelTaken = null; const was = rpc; rpc = async (m, p) => { const v = await was(m, p); if (m === 'location.move_cancel') window.cancelTaken = v.cancelled; return v; };",
    )
    .await;
}

async fn cancel_taken(c: &Wd) {
    wait_js(
        c,
        "the move takes the cancel",
        "return window.cancelTaken === true;",
        20,
    )
    .await;
}

async fn press(c: &Wd, label: &str) {
    let done = c
        .execute(
            "const b = [...document.querySelectorAll('#dialog .dialog-buttons .button')].find((b) => b.textContent === arguments[0]); if (b) b.click(); return !!b;",
            vec![json!(label)],
        )
        .await
        .unwrap();
    assert_eq!(done, json!(true), "no button {label:?}");
}

/// Hide and Esc never stop a move; closing Settings doesn't either; Cancel
/// move does; a result that came meanwhile is shown once.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "drives the windows: ARBORCLONE_WEBDRIVER=1 and --include-ignored"]
async fn a_move_is_hidden_cancelled_and_told_of_once() {
    if !enabled() {
        return;
    }
    let s = Service::start("hide").await;
    let driver = s.driver();
    let c = general(&driver).await;

    // ---- The question, and Cancel.
    s.pick(&s.base.join("new"));
    click(&c, "#move-root").await;
    let said = dialog(&c, "Move the Arborclone folder?").await;
    assert!(
        said.contains(&format!("From {} to {}.", s.old().display(), s.target().display())),
        "{said}"
    );
    assert!(
        said.contains("KB will be copied and checked, then the old copies are deleted."),
        "{said}"
    );
    press(&c, "Cancel").await;
    no_dialog(&c).await;
    assert!(!s.moving().await && !s.target().exists());

    // ---- Copying: Esc hides it, the card carries on.
    s.step("wait-copying", true);
    click(&c, "#move-root").await;
    dialog(&c, "Move the Arborclone folder?").await;
    press(&c, "Move folder").await;
    let said = dialog(&c, "Moving the Arborclone folder").await;
    wait_visible(&c, "#dialog .bar", 20).await;
    assert!(said.contains("Syncing is paused until it's done."), "{said}");
    assert_eq!(buttons(&c).await, json!(["Hide", "Cancel move"]));
    c.active_element().await.unwrap().send_keys("\u{e00c}").await.unwrap();
    no_dialog(&c).await;
    assert!(s.moving().await, "Esc never cancels a move");
    wait_visible(&c, "#move-card .bar", 10).await;
    assert!(text(&c, "#move-card").await.contains("Cancel move"));
    assert!(!visible(&c, "#move-root").await, "no second move");
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(js(&c, "return dialogOpen();").await, json!(false), "it stays hidden");

    // ---- Settings closed and opened again: the card, then Cancel move.
    let _ = c.close().await;
    assert!(s.moving().await, "closing Settings never stops a move");
    let c = general(&driver).await;
    wait_visible(&c, "#move-card .bar", 20).await;
    assert_eq!(js(&c, "return dialogOpen();").await, json!(false));
    watch_cancel(&c).await;
    click(&c, "#move-cancel").await;
    cancel_taken(&c).await;
    s.step("wait-copying", false);
    s.over().await;
    wait_visible(&c, "#move-root", 20).await;
    assert_eq!(
        js(&c, "return dialogOpen();").await,
        json!(false),
        "cancelled: nothing to tell"
    );
    assert!(s.old().join("OneDrive/Books/Dune.m4b").exists() && !s.target().exists());

    // ---- Cancel move in the dialog.
    s.step("wait-copying", true);
    click(&c, "#move-root").await;
    dialog(&c, "Move the Arborclone folder?").await;
    press(&c, "Move folder").await;
    dialog(&c, "Moving the Arborclone folder").await;
    wait_visible(&c, "#dialog .bar", 20).await;
    watch_cancel(&c).await;
    press(&c, "Cancel move").await;
    cancel_taken(&c).await;
    s.step("wait-copying", false);
    s.over().await;
    no_dialog(&c).await;
    assert!(!s.target().exists());

    // ---- Hidden, and it ends while Settings is open. No Cancel move
    // during the switch, in the card and in the dialog's place.
    s.step("wait-copying", true);
    s.step("wait-started", true);
    click(&c, "#move-root").await;
    dialog(&c, "Move the Arborclone folder?").await;
    press(&c, "Move folder").await;
    dialog(&c, "Moving the Arborclone folder").await;
    wait_visible(&c, "#dialog .bar", 20).await;
    press(&c, "Hide").await;
    no_dialog(&c).await;
    s.step("wait-copying", false);
    wait_js(
        &c,
        "the switch",
        "const l = document.querySelector('#move-card .move-line'); return !!l && l.textContent === 'Switching to the new folder. This can take a minute.';",
        30,
    )
    .await;
    assert!(!visible(&c, "#move-cancel").await);
    s.step("wait-started", false);
    let said = dialog(&c, "The Arborclone folder has moved").await;
    assert!(
        said.contains(&format!(
            "It is now at {}, and syncing has started again. The old copies were deleted.",
            s.target().display()
        )),
        "{said}"
    );
    assert_eq!(buttons(&c).await, json!(["Open folder", "Close"]));
    press(&c, "Close").await;
    no_dialog(&c).await;
    wait_js(
        &c,
        "the new place in the card",
        &format!(
            "return document.getElementById('page').innerText.includes({:?});",
            s.target().display().to_string()
        ),
        20,
    )
    .await;
    assert!(!s.old().exists());

    // ---- Back, on the way out of Settings: told at the next opening, once.
    s.pick(&s.base.join("old"));
    s.step("wait-copying", true);
    click(&c, "#move-root").await;
    dialog(&c, "Move the Arborclone folder?").await;
    press(&c, "Move folder").await;
    dialog(&c, "Moving the Arborclone folder").await;
    let _ = c.close().await;
    s.step("wait-copying", false);
    s.over().await;
    let c = session(&driver, "settings").await;
    let said = dialog(&c, "The Arborclone folder has moved").await;
    assert!(said.contains(&s.old().display().to_string()), "{said}");
    press(&c, "Close").await;
    let _ = c.close().await;
    let c = general(&driver).await;
    wait_visible(&c, "#move-root", 20).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(js(&c, "return dialogOpen();").await, json!(false), "shown once");
    assert_eq!(js(&c, "return window.__errors;").await, json!([]));
    let _ = c.close().await;
}

/// Places that can't be used, a file that is open, a failure with Try
/// again from Needs attention, files left behind, and the same disk.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "drives the windows: ARBORCLONE_WEBDRIVER=1 and --include-ignored"]
async fn a_move_that_meets_trouble_says_so_and_goes_on() {
    if !enabled() {
        return;
    }
    let s = Service::start("trouble").await;
    let driver = s.driver();
    let c = general(&driver).await;

    // ---- A refused place, then too little space, then a good one: one
    // dialog all the way.
    s.pick(&s.old().join("OneDrive"));
    click(&c, "#move-root").await;
    let said = dialog(&c, "This folder can't be used").await;
    assert!(said.contains("inside"), "{said}");
    assert_eq!(buttons(&c).await, json!(["Choose another folder\u{2026}", "Cancel"]));
    s.pick(&s.base.join("new"));
    s.disk.set_free(5_000_000);
    press(&c, "Choose another folder\u{2026}").await;
    let said = dialog(&c, "There isn't enough space on C:").await;
    assert!(said.contains("and C: has 4.8 MB free."), "{said}");
    assert!(
        said.contains("or choose another folder. Nothing has been moved."),
        "{said}"
    );
    s.disk.set_free(1 << 40);
    press(&c, "Choose another folder\u{2026}").await;
    dialog(&c, "Move the Arborclone folder?").await;

    // ---- A file that a program writes.
    let open = s.old().join("OneDrive/Books/Dune.m4b");
    s.disk.set_writing(&open, true);
    press(&c, "Move folder").await;
    let said = dialog(&c, "A file is open in another program").await;
    assert!(
        said.contains("Dune.m4b") && said.contains("Save and close it, then try again."),
        "{said}"
    );
    assert!(
        said.contains(&format!("Your folder is still at {}.", s.old().display())),
        "{said}"
    );
    assert_eq!(buttons(&c).await, json!(["Try again", "Cancel move"]));
    // Hidden, the card asks too.
    c.active_element().await.unwrap().send_keys("\u{e00c}").await.unwrap();
    no_dialog(&c).await;
    assert!(s.moving().await);
    wait_visible(&c, "#move-retry", 10).await;
    // Still open: said again. Then closed, and the new folder can't be
    // connected.
    click(&c, "#move-retry").await;
    dialog(&c, "A file is open in another program").await;
    s.step("fail-connect", true);
    s.disk.set_writing(&open, false);
    press(&c, "Try again").await;
    let said = dialog(&c, "The folder could not be moved").await;
    assert!(said.contains("Windows could not connect the new folder."), "{said}");
    assert!(
        said.contains(&format!(
            "Your folder is still at {} with everything in it, and syncing has started again.",
            s.old().display()
        )),
        "{said}"
    );
    press(&c, "Close").await;
    no_dialog(&c).await;
    assert!(open.exists() && !s.target().exists());
    let _ = c.close().await;

    // ---- Needs attention has it, with Try again: Settings opens on it.
    let c = session(&driver, "panel").await;
    js(&c, "window.onPanelShown(); setPage('attention'); return true;").await;
    wait_visible(&c, ".notice-title", 15).await;
    assert_eq!(
        text(&c, ".notice-title").await,
        "The Arborclone folder could not be moved"
    );
    let _ = c.close().await;
    s.step("fail-connect", false);
    // A changed file that the Recycle Bin can't take stays behind.
    s.call("pause_all", json!({})).await;
    std::fs::write(&open, "edited, not uploaded").unwrap();
    wait_for("the edit waits", 20, || async {
        s.call("status", json!({})).await["pending"].as_u64() > Some(0)
    })
    .await;
    s.disk.bin_refuses(true);
    let c = general(&driver).await;
    wait_visible(&c, "#move-root", 20).await;
    js(&c, "window.goTo('general&ask=move_again'); return true;").await;
    let said = dialog(&c, "The Arborclone folder has moved").await;
    assert!(
        said.contains("1 file was left in the old folder, because the Recycle Bin could not take it:"),
        "{said}"
    );
    assert!(said.contains("Dune.m4b") && !said.contains("were deleted"), "{said}");
    assert!(!said.contains("syncing has started"), "every drive is paused: {said}");
    assert_eq!(buttons(&c).await, json!(["Open old folder", "Close"]));
    press(&c, "Close").await;
    assert!(open.exists(), "it is still there");
    assert_eq!(js(&c, "return window.__errors;").await, json!([]));

    // ---- The same disk: nothing about sizes, no bar at any time.
    std::fs::create_dir_all(s.base.join("new/shelf")).unwrap();
    s.pick(&s.base.join("new/shelf"));
    // Here the service starts again and does not answer at all.
    s.step("wait-settling", true);
    click(&c, "#move-root").await;
    let said = dialog(&c, "Move the Arborclone folder?").await;
    assert!(said.contains("Nothing is copied, so it is usually quick."), "{said}");
    assert!(!said.contains("KB") && !said.contains("will be copied"), "{said}");
    press(&c, "Move folder").await;
    wait_js(
        &c,
        "the switch",
        "const l = document.querySelector('#dialog .move-line'); return !!l && l.textContent === 'Switching to the new folder. This can take a minute.';",
        30,
    )
    .await;
    assert!(!visible(&c, "#dialog .bar").await, "nothing is copied");
    assert_eq!(buttons(&c).await, json!(["Hide"]));
    s.step("wait-settling", false);
    let said = dialog(&c, "The Arborclone folder has moved").await;
    assert!(!said.contains("old copies"), "{said}");
    assert!(s.base.join("new/shelf/Arborclone/OneDrive/Books/Dune.m4b").exists());
    let _ = c.close().await;
}

// ------------------------------------------- every screen, with fixed answers

/// What each method answers; `calls` keeps the ones asked for.
pub(super) type Answers = Arc<Mutex<Value>>;

/// A stand-in service with the frames' own story.
pub(super) async fn stand_in(name: String, answers: Answers, calls: Arc<Mutex<Vec<String>>>) {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::net::windows::named_pipe::ServerOptions;
    let mut server = ServerOptions::new().first_pipe_instance(true).create(&name).unwrap();
    loop {
        if server.connect().await.is_err() {
            continue;
        }
        let conn = std::mem::replace(&mut server, ServerOptions::new().create(&name).unwrap());
        let (answers, calls) = (answers.clone(), calls.clone());
        tokio::spawn(async move {
            let (r, mut w) = tokio::io::split(conn);
            let mut lines = BufReader::new(r).lines();
            while let Ok(Some(l)) = lines.next_line().await {
                let q: Value = serde_json::from_str(&l).unwrap_or_default();
                let method = q["method"].as_str().unwrap_or("").to_string();
                let result = answers.lock().unwrap().get(&method).cloned().unwrap_or(Value::Null);
                calls.lock().unwrap().push(method);
                let line = json!({ "jsonrpc": "2.0", "id": q["id"], "result": result }).to_string() + "\n";
                if w.write_all(line.as_bytes()).await.is_err() {
                    break;
                }
            }
        });
    }
}

const OLD: &str = r"C:\Users\Sean\Arborclone";
const NEW: &str = r"D:\Arborclone";
const GB: u64 = 1 << 30;

pub(super) fn story(theme: &str) -> Value {
    let d = |id: i64, name: &str, kind: &str, service: &str| {
        json!({
            "id": id, "name": name, "type": kind, "service_type": kind, "service": service, "remote": format!("r{id}"),
            "state": "connected", "paused": false, "folder": format!(r"{OLD}\{name}"),
            "status": "up_to_date", "status_text": "Up to date",
        })
    };
    json!({
        "status": {
            "state": "Up to date", "version": "0.1.0-alpha.4", "pending": 0, "transfers": [], "sync_root": OLD,
            "trash": {"count": 4, "total_size": 0}, "move": null, "move_result": null, "folder_missing": null,
        },
        "drive.list": [
            d(1, "Drime", "drime", "Drime"), d(2, "OneDrive", "onedrive", "OneDrive"),
            d(3, "Google Drive \u{b7} Audiobooks", "drive", "Google Drive"), d(4, "Dropbox", "dropbox", "Dropbox"),
            d(5, "pCloud", "pcloud", "pCloud"), d(6, "OneDrive \u{b7} Studio", "onedrive", "OneDrive"),
        ],
        "settings.get": {
            "first_run": false, "sync_root": OLD, "poll_minutes": 5, "ignore": ["*.bak"],
            "builtin_ignore": arborclone_core::ignore::DEFAULT_PATTERNS, "trash_auto_empty_days": null,
            "ui": {"appearance": theme},
        },
        "attention": {"items": [], "dismissed_still_going_on": 0},
        "activity": [], "trash.list": [],
        "location.move_seen": {"seen": true},
    })
}

fn going(stage: &str, same_disk: bool) -> Value {
    json!({
        "stage": stage, "from": OLD, "to": NEW, "same_disk": same_disk, "done": 124 * GB / 40, "total": 124 * GB / 10,
        "files": [], "can_cancel": stage != "switching",
    })
}

struct Screens {
    answers: Answers,
    theme: &'static str,
}

impl Screens {
    fn set(&self, at: &str, v: Value) {
        *self.answers.lock().unwrap().pointer_mut(at).unwrap() = v;
    }
    fn answer(&self, method: &str, v: Value) {
        self.answers.lock().unwrap()[method] = v;
    }
    /// A move under way, with the drives as the service then gives them.
    fn moving(&self, m: Value) {
        let mut a = self.answers.lock().unwrap();
        for d in a["drive.list"].as_array_mut().unwrap() {
            let (s, t) = if m.is_null() {
                ("up_to_date", "Up to date")
            } else {
                ("paused", "Paused")
            };
            d["status"] = json!(s);
            d["status_text"] = json!(t);
        }
        a["status"]["state"] = json!(if m.is_null() { "Up to date" } else { "Syncing" });
        a["status"]["move"] = m;
        a["status"]["move_result"] = Value::Null;
    }
    fn ended(&self, id: &str, o: Value) {
        self.moving(Value::Null);
        let mut whole = json!({
            "id": id, "ok": true, "from": OLD, "to": NEW, "same_disk": false, "why": null, "left": [],
            "recycled": 0, "not_cleared": false, "seen": false,
        });
        for (k, v) in o.as_object().unwrap() {
            whole[k] = v.clone();
        }
        self.set("/status/move_result", whole);
    }
    async fn shot(&self, c: &Wd, name: &str) {
        // Drawn, and its fonts there.
        tokio::time::sleep(Duration::from_millis(250)).await;
        shot(c, &format!("{name}-{}", self.theme)).await;
    }
    /// The dialog's title, lines and buttons, as they are read.
    async fn says(&self, c: &Wd, name: &str, title: &str, lines: &[&str], want: &[&str]) {
        dialog(c, title).await;
        let read = "return [...document.querySelectorAll('#dialog p, #dialog .bar-line span, #dialog .file-name, #dialog .meta')].map((e) => e.textContent);";
        let t = Instant::now();
        loop {
            let got = js(c, read).await;
            if got == json!(lines) {
                break;
            }
            assert!(t.elapsed() < Duration::from_secs(10), "{name}: {got}\nnot: {lines:?}");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert_eq!(buttons(c).await, json!(want), "{name}");
        self.shot(c, name).await;
    }
}

/// Every screen of the move as DESIGN.md section 12 and the frames have
/// it, word for word, dark and light.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "drives the windows: ARBORCLONE_WEBDRIVER=1 and --include-ignored"]
async fn every_move_screen_says_what_its_frame_says() {
    if !enabled() {
        return;
    }
    let tmp = arborclone_testdir::tempdir().unwrap();
    let answers: Answers = Arc::new(Mutex::new(story("dark")));
    let calls: Arc<Mutex<Vec<String>>> = Default::default();
    let socket = format!(r"\\.\pipe\arborclone-wd-screens-{}", std::process::id());
    tokio::spawn(stand_in(socket.clone(), answers.clone(), calls.clone()));
    let pick = tmp.path().join("pick.txt");
    std::fs::write(&pick, r"D:\").unwrap();
    let driver = start_driver_on(&socket, tmp.path(), &[("ARBORCLONE_PICK_FOLDER", pick.as_os_str())]);
    for theme in ["dark", "light"] {
        *answers.lock().unwrap() = story(theme);
        let s = Screens {
            answers: answers.clone(),
            theme,
        };
        settings_screens(&s, &general(&driver).await, &calls).await;
        *answers.lock().unwrap() = story(theme);
        panel_screens(&s, &session(&driver, "panel").await).await;
    }
}

/// Whether each paragraph of the dialog is ordinary body text: the size and
/// the color of the first.
async fn plain_paragraphs(c: &Wd) -> Value {
    js(
        c,
        "const p = [...document.querySelectorAll('#dialog p')].map((e) => getComputedStyle(e)); return p.map((s) => s.fontSize === p[0].fontSize && s.color === p[0].color);",
    )
    .await
}

async fn settings_screens(s: &Screens, c: &Wd, calls: &Mutex<Vec<String>>) {
    let another = ["Choose another folder\u{2026}", "Cancel"];
    wait_visible(c, "#move-root", 20).await;
    s.shot(c, "settings-general").await;

    // ---- The question.
    let plan = |same_disk: bool, bytes: u64| json!({"ok": true, "from": OLD, "path": NEW, "same_disk": same_disk, "bytes": bytes, "long_paths": false, "recycles": 0});
    let title = "Move the Arborclone folder?";
    let from_to = format!("From {OLD} to {NEW}.");
    let stay = "Files that are only in the cloud stay there. Nothing in your clouds changes.";
    s.answer("location.move_check", plan(false, 124 * GB / 10));
    click(c, "#move-root").await;
    s.says(
        c,
        "move-question-another-disk",
        title,
        &[
            &from_to,
            "12.4 GB will be copied and checked, then the old copies are deleted. Syncing pauses until it's done.",
            stay,
        ],
        &["Move folder", "Cancel"],
    )
    .await;
    assert_eq!(plain_paragraphs(c).await, json!([true, true, true]));
    press(c, "Cancel").await;
    // Some go to the Recycle Bin: nothing false about it.
    let mut p = plan(false, 124 * GB / 10);
    p["recycles"] = json!(2);
    p["long_paths"] = json!(true);
    s.answer("location.move_check", p);
    click(c, "#move-root").await;
    s.says(
        c,
        "move-question-not-uploaded-and-long-paths",
        title,
        &[
            &from_to,
            "12.4 GB will be copied and checked, then the old copies are removed. Syncing pauses until it's done.",
            stay,
            "Some files will have a path longer than 260 characters there. Some programs can\u{2019}t open those.",
        ],
        &["Move folder", "Cancel"],
    )
    .await;
    assert_eq!(plain_paragraphs(c).await, json!([true, true, true, true]));
    press(c, "Cancel").await;
    s.answer("location.move_check", plan(true, 124 * GB / 10));
    click(c, "#move-root").await;
    s.says(
        c,
        "move-question-same-disk",
        title,
        &[
            &from_to,
            "Nothing is copied, so it is usually quick.",
            "Syncing pauses until it's done. Nothing in your clouds changes.",
        ],
        &["Move folder", "Cancel"],
    )
    .await;
    assert_eq!(plain_paragraphs(c).await, json!([true, true, true]));
    press(c, "Cancel").await;

    // ---- Refused.
    s.answer(
        "location.move_check",
        json!({"ok": false, "kind": "space", "disk": "D:", "needed": 134 * GB / 10, "free": 82 * GB / 10}),
    );
    click(c, "#move-root").await;
    s.says(
        c,
        "move-not-enough-space",
        "There isn't enough space on D:",
        &[
            "The move needs 13.4 GB, and D: has 8.2 GB free.",
            "The size needed includes room to spare, so that the disk doesn't fill up.",
            "Free up at least 5.2 GB there, or choose another folder. Nothing has been moved.",
        ],
        &another,
    )
    .await;
    let why = "This is a USB or memory card drive. Your files would leave with it. Choose a folder on a disk that stays in this computer.";
    s.answer(
        "location.move_check",
        json!({"ok": false, "kind": "place", "title": "This folder can't be used", "reason": why}),
    );
    press(c, "Choose another folder\u{2026}").await;
    s.says(c, "move-refused-place", "This folder can't be used", &[why], &another)
        .await;

    // ---- On the way: the one dialog changes in place.
    s.answer("location.move_check", plan(false, 124 * GB / 10));
    s.answer("location.move", plan(false, 124 * GB / 10));
    press(c, "Choose another folder\u{2026}").await;
    dialog(c, title).await;
    let up = |id: i64, name: &str, percent: u64, total: u64| {
        json!({"id": id, "drive_id": id, "drive": "", "name": name, "path": name, "direction": "upload",
            "done": total * percent / 100, "total": total, "percent": percent, "state": "running"})
    };
    let two = json!([
        up(2, "Project Hail Mary.m4b", 41, 612 << 20),
        up(1, "Lesson notes, Dec 8.docx", 80, 24 * (1 << 20) / 10),
    ]);
    s.moving(going("waiting", false));
    s.set("/status/transfers", two.clone());
    press(c, "Move folder").await;
    s.says(
        c,
        "move-waiting-for-uploads",
        "Waiting for 2 uploads to finish",
        &[
            "The move to D:\\Arborclone starts by itself when they are done.",
            "Project Hail Mary.m4b",
            "OneDrive \u{b7} 41% of 612 MB",
            "Lesson notes, Dec 8.docx",
            "Drime \u{b7} 80% of 2.4 MB",
        ],
        &["Hide", "Cancel move"],
    )
    .await;
    s.set("/status/transfers", json!([]));
    let to = "To D:\\Arborclone. Syncing is paused until it's done.";
    let moving = "Moving the Arborclone folder";
    let hide = "You can hide this and keep working. The move carries on.";
    s.says(
        c,
        "move-getting-ready",
        moving,
        &[to, "Getting ready"],
        &["Hide", "Cancel move"],
    )
    .await;
    s.moving(going("copying", false));
    s.says(
        c,
        "move-copying",
        moving,
        &[to, "3.1 GB of 12.4 GB copied", "25%", hide],
        &["Hide", "Cancel move"],
    )
    .await;
    let mut open = going("open", false);
    open["files"] = json!([format!(
        r"{OLD}\Google Drive {} Audiobooks\Recital budget.xlsx",
        '\u{b7}'
    )]);
    s.moving(open.clone());
    let still =
        "Your folder is still at C:\\Users\\Sean\\Arborclone. Syncing stays paused until you try again or cancel.";
    s.says(
        c,
        "move-a-file-is-open",
        "A file is open in another program",
        &[
            "Save and close it, then try again.",
            "Recital budget.xlsx",
            "Google Drive \u{b7} Audiobooks",
            still,
        ],
        &["Try again", "Cancel move"],
    )
    .await;
    s.moving(going("open", false));
    s.says(
        c,
        "move-something-is-open",
        "Something in the folder is open in another program",
        &["Save and close it, then try again.", still],
        &["Try again", "Cancel move"],
    )
    .await;
    open["changing"] = json!(true);
    s.moving(open.clone());
    s.says(
        c,
        "move-a-file-keeps-changing",
        "A file keeps changing",
        &[
            "Another program keeps saving to it. Close that program, then try again.",
            "Recital budget.xlsx",
            "Google Drive \u{b7} Audiobooks",
            still,
        ],
        &["Try again", "Cancel move"],
    )
    .await;
    open["changing"] = json!(false);
    open["files"] = json!([
        format!(r"{OLD}\Google Drive {} Audiobooks\Recital budget.xlsx", '\u{b7}'),
        format!(r"{OLD}\OneDrive\Scale chart, two octaves.png"),
        format!(r"{OLD}\OneDrive\New idea.docx"),
        format!(r"{OLD}\Drime\d.txt"),
    ]);
    s.moving(open.clone());
    s.says(
        c,
        "move-several-files-are-open",
        "4 files are open in another program",
        &[
            "Save and close them, then try again.",
            "Recital budget.xlsx",
            "Google Drive \u{b7} Audiobooks",
            "Scale chart, two octaves.png",
            "OneDrive",
            "New idea.docx",
            "OneDrive",
            "and 1 more",
            still,
        ],
        &["Try again", "Cancel move"],
    )
    .await;
    let mut all = going("checking", false);
    all["done"] = all["total"].clone();
    s.moving(all);
    s.says(
        c,
        "move-checking-the-copies",
        moving,
        &[to, "Checking the copies", "100%", hide],
        &["Hide", "Cancel move"],
    )
    .await;
    s.moving(going("switching", false));
    let switching = "Switching to the new folder. This can take a minute.";
    s.says(c, "move-switching", moving, &[to, switching], &["Hide"]).await;

    // ---- Hidden: the card.
    press(c, "Hide").await;
    no_dialog(c).await;
    s.shot(c, "settings-general-folder-moving-switching").await;
    assert_eq!(text(c, "#move-card .move-line").await, switching);
    assert!(!visible(c, "#move-cancel").await);
    s.moving(going("copying", false));
    wait_visible(c, "#move-card .bar", 10).await;
    assert_eq!(
        text(c, "#move-card .desc").await,
        "Moving to D:\\Arborclone. Syncing is paused until it's done."
    );
    assert_eq!(
        text(c, "#move-card .bar-line").await.replace('\n', " "),
        "3.1 GB of 12.4 GB copied 25%"
    );
    assert_eq!(text(c, "#move-cancel").await, "Cancel move");
    s.shot(c, "settings-general-folder-moving").await;
    s.moving(going("waiting", false));
    s.set("/status/transfers", two);
    wait_js(
        c,
        "what it waits for",
        "return document.querySelector('#move-card .move-line').textContent === 'Waiting for 2 uploads to finish';",
        10,
    )
    .await;
    s.shot(c, "settings-general-folder-moving-waiting").await;
    s.set("/status/transfers", json!([]));

    // ---- How it ended, each shown though the dialog is hidden, and once.
    let shortcuts = "Shortcuts and recent files in other programs may still point to the old place.";
    let moved = "The Arborclone folder has moved";
    let at = "It is now at D:\\Arborclone, and syncing has started again.";
    s.ended("1", json!({}));
    s.says(
        c,
        "move-done",
        moved,
        &[&format!("{at} The old copies were deleted."), shortcuts],
        &["Open folder", "Close"],
    )
    .await;
    assert!(calls.lock().unwrap().iter().any(|m| m == "location.move_seen"));
    press(c, "Close").await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    js(c, "return refresh();").await;
    assert_eq!(js(c, "return dialogOpen();").await, json!(false), "once");
    let end = |id: &str, o: Value| {
        s.ended(id, o);
    };
    let next = "refresh(); return true;";
    end("2", json!({"same_disk": true}));
    js(c, next).await;
    s.says(
        c,
        "move-done-same-disk",
        moved,
        &[at, shortcuts],
        &["Open folder", "Close"],
    )
    .await;
    press(c, "Close").await;
    end("2b", json!({"recycled": 2}));
    js(c, next).await;
    s.says(
        c,
        "move-done-some-to-the-recycle-bin",
        moved,
        &[&format!("{at} The old copies were removed."), shortcuts],
        &["Open folder", "Close"],
    )
    .await;
    press(c, "Close").await;
    let left = |list: &[(&str, &str)]| json!({"left": list.iter().map(|(p, w)| json!({"path": p, "why": w})).collect::<Vec<_>>()});
    let audio = "Google Drive \u{b7} Audiobooks\\Recital budget.xlsx";
    end(
        "3",
        left(&[
            (audio, "changed"),
            ("OneDrive\\Scale chart, two octaves.png", "changed"),
        ]),
    );
    js(c, next).await;
    let look = "Look through them before you delete the old folder.";
    s.says(
        c,
        "move-done-with-files-left",
        moved,
        &[
            at,
            "2 files were left in the old folder, because they changed after they were copied:",
            "Recital budget.xlsx",
            "Google Drive \u{b7} Audiobooks",
            "Scale chart, two octaves.png",
            "OneDrive",
            look,
        ],
        &["Open old folder", "Close"],
    )
    .await;
    press(c, "Close").await;
    end(
        "4",
        left(&[
            (audio, "changed"),
            ("OneDrive\\Scale chart, two octaves.png", "recycle"),
            ("OneDrive\\New idea.docx", "new"),
            ("Drime\\d.txt", "changed"),
            ("Drime\\e.txt", "changed"),
        ]),
    );
    js(c, next).await;
    s.says(
        c,
        "move-done-with-files-left-several-reasons",
        moved,
        &[
            at,
            "5 files were left in the old folder:",
            "Recital budget.xlsx",
            "Google Drive \u{b7} Audiobooks \u{b7} changed after it was copied",
            "Scale chart, two octaves.png",
            "OneDrive \u{b7} the Recycle Bin could not take it",
            "New idea.docx",
            "OneDrive \u{b7} added after the others were copied",
            "and 2 more",
            look,
        ],
        &["Open old folder", "Close"],
    )
    .await;
    press(c, "Close").await;
    end("5", json!({"not_cleared": true}));
    js(c, next).await;
    s.says(
        c,
        "move-done-old-folder-not-reached",
        moved,
        &[
            at,
            "The old folder at C:\\Users\\Sean\\Arborclone could not be reached. The old copies may still be there.",
            shortcuts,
        ],
        &["Open folder", "Close"],
    )
    .await;
    press(c, "Close").await;
    let kept =
        "Your folder is still at C:\\Users\\Sean\\Arborclone with everything in it, and syncing has started again.";
    for (id, name, why) in [
        ("6", "move-failed", "D: was disconnected while files were being copied."),
        (
            "7",
            "move-undone-after-a-restart",
            "Arborclone or this computer was restarted during the move.",
        ),
    ] {
        end(id, json!({"ok": false, "why": why}));
        js(c, next).await;
        s.says(
            c,
            name,
            "The folder could not be moved",
            &[why, kept],
            &["Try again", "Close"],
        )
        .await;
        press(c, "Close").await;
    }

    // ---- The folder can't be found: nothing to open or to move.
    s.moving(Value::Null);
    s.set("/status/folder_missing", json!({"path": NEW, "unsynced": []}));
    s.set("/settings.get/sync_root", json!(NEW));
    js(c, next).await;
    wait_visible(c, "#folder-missing", 10).await;
    assert_eq!(
        js(
            c,
            "return ['open-root', 'move-root'].map((b) => document.getElementById(b).disabled);"
        )
        .await,
        json!([true, true])
    );
    s.shot(c, "settings-cant-find-the-arborclone-folder").await;
    assert_eq!(js(c, "return window.__errors;").await, json!([]));
    let _ = c.clone().close().await;
}

async fn panel_screens(s: &Screens, c: &Wd) {
    s.moving(going("copying", false));
    js(c, "window.onPanelShown(); refresh(); return true;").await;
    wait_js(
        c,
        "the footer",
        "return document.getElementById('status-text').textContent === 'Moving the Arborclone folder';",
        15,
    )
    .await;
    assert_eq!(text(c, "#status-figure").await, "3.1 of 12.4 GB");
    assert!(visible(c, "#status-bar .bar").await);
    assert!(!visible(c, "#pause").await, "no Pause all during a move");
    assert_eq!(
        js(
            c,
            "return [...document.querySelectorAll('.drive-head .words')].map((b) => b.textContent.trim());"
        )
        .await,
        json!(vec!["Paused"; 6])
    );
    s.shot(c, "tray-panel-folder-moving").await;
    s.moving(going("switching", false));
    js(c, "refresh(); return true;").await;
    wait_js(
        c,
        "no bar",
        "return document.getElementById('status-bar').classList.contains('hidden');",
        10,
    )
    .await;
    s.shot(c, "tray-panel-folder-moving-switching").await;

    // ---- It waits for a file: said in the footer and on Needs attention.
    s.moving(going("open", false));
    let item = |kind: &str, title: &str, text: String| {
        json!({"items": [{"kind": kind, "key": format!("{kind}:1"), "title": title, "text": text, "to": NEW, "at": 0}],
            "dismissed_still_going_on": 0})
    };
    s.answer(
        "attention",
        item(
            "move_open",
            "Recital budget.xlsx is open in another program",
            format!("Save and close it, then try again. Your folder is still at {OLD}. Syncing stays paused until you try again or cancel."),
        ),
    );
    js(c, "refresh().then(() => setPage('attention')); return true;").await;
    wait_visible(c, ".notice-title", 10).await;
    let labels = "return [...document.querySelectorAll('.notice-actions .button')].map((b) => b.textContent);";
    assert_eq!(js(c, labels).await, json!(["Try again", "Cancel move"]));
    assert!(!visible(c, ".notice .dismiss").await);
    s.shot(c, "tray-panel-move-a-file-is-open").await;
    s.answer(
        "attention",
        item(
            "move_open",
            "4 files are open in another program",
            format!("Recital budget.xlsx, Scale chart, two octaves.png, New idea.docx and 1 more. Save and close them, then try again. Your folder is still at {OLD}. Syncing stays paused until you try again or cancel."),
        ),
    );
    js(c, "refresh(); return true;").await;
    wait_js(
        c,
        "several files",
        "const t = document.querySelector('.notice-title'); return !!t && t.textContent.startsWith('4 files');",
        10,
    )
    .await;
    s.shot(c, "tray-panel-move-several-files-are-open").await;
    s.moving(Value::Null);
    s.answer(
        "attention",
        item(
            "move",
            "The Arborclone folder could not be moved",
            format!("D: was disconnected while files were being copied. Your folder is still at {OLD}."),
        ),
    );
    js(c, "refresh(); return true;").await;
    wait_js(
        c,
        "the failure",
        "const t = document.querySelector('.notice-title'); return !!t && t.textContent.endsWith('could not be moved');",
        10,
    )
    .await;
    assert_eq!(js(c, labels).await, json!(["Try again"]));
    assert!(visible(c, ".notice .dismiss").await);
    s.shot(c, "tray-panel-move-failed").await;

    // ---- As #70 built it.
    s.set("/status/folder_missing", json!({"path": NEW, "unsynced": []}));
    s.answer(
        "attention",
        item(
            "folder",
            "Can't find the Arborclone folder",
            format!("It should be at {NEW}. Syncing is paused, and nothing has been deleted."),
        ),
    );
    js(c, "refresh(); return true;").await;
    wait_js(
        c,
        "the missing folder",
        "const t = document.querySelector('.notice-title'); return !!t && t.textContent.startsWith(\"Can't find\");",
        10,
    )
    .await;
    s.shot(c, "tray-panel-cant-find-the-arborclone-folder").await;
    assert_eq!(js(c, "return window.__errors;").await, json!([]));
    let _ = c.clone().close().await;
}

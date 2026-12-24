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
    fn new(&self) -> PathBuf {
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
        said.contains(&format!("From {} to {}.", s.old().display(), s.new().display())),
        "{said}"
    );
    assert!(
        said.contains("KB will be copied and checked, then the old copies are deleted."),
        "{said}"
    );
    press(&c, "Cancel").await;
    no_dialog(&c).await;
    assert!(!s.moving().await && !s.new().exists());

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
    click(&c, "#move-cancel").await;
    s.step("wait-copying", false);
    s.over().await;
    wait_visible(&c, "#move-root", 20).await;
    assert_eq!(
        js(&c, "return dialogOpen();").await,
        json!(false),
        "cancelled: nothing to tell"
    );
    assert!(s.old().join("OneDrive/Books/Dune.m4b").exists() && !s.new().exists());

    // ---- Cancel move in the dialog.
    s.step("wait-copying", true);
    click(&c, "#move-root").await;
    dialog(&c, "Move the Arborclone folder?").await;
    press(&c, "Move folder").await;
    dialog(&c, "Moving the Arborclone folder").await;
    wait_visible(&c, "#dialog .bar", 20).await;
    press(&c, "Cancel move").await;
    s.step("wait-copying", false);
    s.over().await;
    no_dialog(&c).await;
    assert!(!s.new().exists());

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
            s.new().display()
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
            s.new().display().to_string()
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
    assert!(open.exists() && !s.new().exists());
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

//! The feel batch (D-136) in the tray panel: what the rows of drives and
//! files show at rest, pointed at and open, where their links lead, and
//! that nothing which moves is cut short, doubled or left behind.

use super::*;

#[path = "../common/media.rs"]
mod media;

/// An answer that takes the page a moment: `body` is the inside of an async
/// function, with these to wait by.
async fn js_later(c: &Wd, body: &str) -> Value {
    let script = format!(
        "const done = arguments[arguments.length - 1]; \
         const frame = () => new Promise((r) => requestAnimationFrame(r)); \
         const sleep = (ms) => new Promise((r) => setTimeout(r, ms)); \
         const until = async (f) => {{ const t = performance.now(); while (!f()) {{ if (performance.now() - t > 8000) throw new Error('waited 8 s for ' + f); await frame(); }} }}; \
         const $$ = (css) => [...document.querySelectorAll(css)]; \
         (async () => {{ {body} }})().then((v) => done(v === undefined ? null : v), (e) => done('failed: ' + e));"
    );
    let v = c
        .execute_async(&script, vec![])
        .await
        .unwrap_or_else(|e| panic!("{body}: {e}"));
    assert!(!v.as_str().unwrap_or("").starts_with("failed: "), "{body}: {v}");
    v
}

const LONG: &str = "Lakeside Community Orchestra, winter recital recordings";

/// Every kind of drive, one with a name that is cut off, and every kind of
/// file row in the first one.
fn rows(now: i64) -> Value {
    let min = 60_000;
    let mut s = with_menus(more_states(now));
    let drives = s["drive.list"].as_array_mut().unwrap();
    drives.insert(0, drive(20, LONG, "onedrive", "lakeside"));
    let act = |id: i64, ago: i64, path: &str, kind: &str, message: &str, err: bool, now_at: Value| {
        json!({ "id": id, "at": now - ago * min, "drive_id": 1, "path": path, "kind": kind, "message": message,
                "is_error": err, "details": null, "size": null, "is_dir": false, "now_at": now_at })
    };
    let list = s["activity"].as_array_mut().unwrap();
    list.retain(|a| a["drive_id"] != json!(1));
    list.extend([
        act(
            41,
            1,
            "Lessons/Scale chart.pdf",
            "upload",
            "Uploaded Lessons/Scale chart.pdf",
            false,
            json!({ "is": "here" }),
        ),
        act(
            42,
            2,
            "Lessons/Rehearsal take 3.m4a",
            "trash",
            "Lessons/Rehearsal take 3.m4a moved to Arborclone's Trash (deleted on this computer)",
            false,
            json!({ "is": "trash", "trash_id": 22, "deleted_at": now - 61 * min }),
        ),
        act(
            43,
            3,
            "Old/Programme draft.docx",
            "upload",
            "Uploaded Old/Programme draft.docx",
            false,
            json!({ "is": "gone", "deleted_at": now - 61 * min }),
        ),
    ]);
    s
}

/// Which icons can be seen and clicked on a row, and its other parts.
async fn on_row(c: &Wd, key: &str) -> Value {
    js(
        c,
        &format!(
            "const h = document.querySelector('[data-key=\"{key}\"]'); \
             const seen = (e) => {{ for (let n = e; n; n = n.parentElement) {{ const s = getComputedStyle(n); if (s.opacity === '0' || s.visibility === 'hidden' || s.display === 'none') return false; }} \
               const r = e.getBoundingClientRect(); return h.contains(document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2)); }}; \
             const words = h.querySelector('.words') || h.querySelector('.meta'); \
             const icons = [...h.querySelectorAll('.acts button, .edge')].filter((b) => seen(b) && getComputedStyle(b).pointerEvents !== 'none').map((b) => b.getAttribute('aria-label') || b.textContent); \
             return {{ icons, words: seen(words) ? words.textContent : null, dot: seen(h.querySelector('.pt, .mark') || document.createElement('i')), \
                       height: Math.round(h.getBoundingClientRect().height), name: Math.round((h.querySelector('.drive-name') || h.querySelector('.file-name')).getBoundingClientRect().width) }};"
        ),
    )
    .await
}

/// The pointer goes to the row's name and rests there.
async fn point_at(c: &Wd, key: &str) {
    press(
        c,
        &format!("[data-key='{key}'] .drive-name, [data-key='{key}'] .file-name"),
        MOUSE_BUTTON_LEFT,
        0,
        (0.0, 0.0),
    )
    .await;
    tokio::time::sleep(Duration::from_millis(250)).await;
}

/// The pointer on nothing.
async fn point_away(c: &Wd) {
    press(c, "#footer", MOUSE_BUTTON_LEFT, 0, (30.0, 0.0)).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
}

async fn panel(name: &str, first: Value) -> (Wd, Driver, Arc<Mutex<Value>>, Calls, arborclone_testdir::TempDir) {
    let tmp = arborclone_testdir::tempdir().unwrap();
    let pipe = format!(r"\\.\pipe\arborclone-panel-{name}-{}", std::process::id());
    *UI.lock().unwrap() = json!({});
    let state = Arc::new(Mutex::new(first));
    let calls: Calls = Default::default();
    tokio::spawn(serve(pipe.clone(), state.clone(), calls.clone()));
    let driver = start_driver(&pipe, tmp.path());
    let c = session(&driver).await;
    wait_until("the panel's page", 30, async || {
        js(&c, "return typeof refresh === 'function' && !!model;").await == json!(true)
    })
    .await;
    // Pages on the web: which one would open. Whatever goes wrong is kept.
    js(
        &c,
        "window.opened = []; openPage = async (u) => { window.opened.push(u); }; \
         window.wrong = []; addEventListener('error', (e) => window.wrong.push(e.message)); \
         addEventListener('unhandledrejection', (e) => window.wrong.push(String(e.reason))); return true;",
    )
    .await;
    (c, driver, state, calls, tmp)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "drives the tray panel: ARBORCLONE_WEBDRIVER=1, ARBORCLONE_WEBDRIVER_PANEL=1 and --include-ignored"]
async fn the_rows_show_their_icons_links_and_menus() {
    if !enabled() {
        return;
    }
    let now = FIXED_NOW;
    let (c, driver, state, calls, _tmp) = panel("rows", rows(now)).await;
    for theme in ["dark", "light"] {
        js(
            &c,
            &format!("localStorage.setItem('appearance', '{theme}'); applyTheme(); return true;"),
        )
        .await;

        // ---- Folded, at rest: words and dot, no icons.
        show_state(&c, &state, rows(now), HOME).await;
        point_away(&c).await;
        let rest = on_row(&c, "drive:20").await;
        assert_eq!(rest["icons"], json!([]), "{rest}");
        assert_eq!(
            (rest["words"].as_str(), rest["dot"].as_bool()),
            (Some("Up to date"), Some(true))
        );
        assert_eq!(rest["height"], json!(44));
        shot(&c, &format!("drives-folded-{theme}")).await;

        // ---- Pointed at: the three icons in the place of the words.
        point_at(&c, "drive:20").await;
        wait_until("the globe", 10, async || {
            on_row(&c, "drive:20").await["icons"]
                == json!(["Open folder", "Open on the web", format!("More for {LONG}")])
        })
        .await;
        let hover = on_row(&c, "drive:20").await;
        assert_eq!(
            (&hover["words"], hover["dot"].as_bool()),
            (&Value::Null, Some(true)),
            "{hover}"
        );
        assert_eq!(hover["name"], rest["name"], "the name is cut at the same place");
        tokio::time::sleep(Duration::from_millis(700)).await;
        assert_eq!(
            texts(&c, "#tooltip > div").await[0],
            LONG,
            "the whole name in the tooltip"
        );
        shot(&c, &format!("drive-hovered-{theme}")).await;

        // ---- Open: the status under the name, the icons there to stay.
        press(
            &c,
            "[data-key='drive:20'] .drive-name",
            MOUSE_BUTTON_LEFT,
            1,
            (0.0, 0.0),
        )
        .await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        point_away(&c).await;
        let open = on_row(&c, "drive:20").await;
        assert_eq!(open["icons"].as_array().unwrap().len(), 3, "{open}");
        assert_eq!(
            (open["height"].as_i64(), &open["name"]),
            (Some(56), &rest["name"]),
            "{open}"
        );
        assert_eq!(text(&c, "[data-box='drive:20'] .sub").await, "Up to date");
        shot(&c, &format!("drive-open-long-name-{theme}")).await;
        press(
            &c,
            "[data-key='drive:20'] .drive-name",
            MOUSE_BUTTON_LEFT,
            1,
            (0.0, 0.0),
        )
        .await;

        // ---- By the keyboard the same: the row, then its icons.
        show_state(&c, &state, rows(now), HOME).await;
        point_away(&c).await;
        js(&c, "document.getElementById('tab-trash').focus(); return true;").await;
        let row_of = "const r = document.activeElement.closest('[data-key]'); return r && r.dataset.key;";
        // (The list itself may take the focus on the way: it scrolls.)
        for _ in 0..2 {
            if js(&c, row_of).await.is_null() {
                keys(&c, "\u{e004}").await;
            }
        }
        assert_eq!(js(&c, row_of).await, json!("drive:20"));
        tokio::time::sleep(Duration::from_millis(250)).await;
        assert_eq!(on_row(&c, "drive:20").await["icons"].as_array().unwrap().len(), 3);
        for part in ["folder", "web", "more"] {
            keys(&c, "\u{e004}").await;
            assert_eq!(js(&c, "return document.activeElement.dataset.part;").await, json!(part));
        }
        // ••• by the keyboard: Esc gives it the focus back.
        keys(&c, ENTER).await;
        menu_shown(&c).await;
        keys(&c, ESC).await;
        assert_eq!(
            js(&c, "return document.activeElement.dataset.part;").await,
            json!("more")
        );
        js(&c, "document.activeElement.blur(); return true;").await;

        // ---- ••• is the menu of a right click, on every drive and file.
        for (key, part) in [("drive:20", "more"), ("drive:3", "edge"), ("drive:8", "edge")] {
            js(&c, &format!("document.querySelector(\"[data-key='{key}']\").scrollIntoView({{ block: 'center' }}); return true;")).await;
            point_at(&c, key).await;
            press(
                &c,
                &format!("[data-key='{key}'] [data-part={part}]"),
                MOUSE_BUTTON_LEFT,
                1,
                (0.0, 0.0),
            )
            .await;
            let by_button = menu_shown(&c).await;
            shot(&c, &format!("menu-{}-{theme}", key.replace(':', "-"))).await;
            js(&c, "closeMenu(); return true;").await;
            press(
                &c,
                &format!("[data-key='{key}'] .drive-name"),
                MOUSE_BUTTON_RIGHT,
                1,
                (0.0, 0.0),
            )
            .await;
            assert_eq!(menu_shown(&c).await, by_button, "{key}");
            js(&c, "closeMenu(); return true;").await;
            if key == "drive:3" {
                assert_eq!(by_button[0], "See what needs attention");
            }
            if key == "drive:8" {
                assert_eq!(by_button, ["Connect again", "Remove\u{2026}"]);
            }
        }

        // ---- A folded drive that needs attention keeps its words; ••• in
        // the place of the dot. The words lead to its items, without folding
        // the drive out.
        js(&c, "document.getElementById('list').scrollTop = 0; return true;").await;
        point_at(&c, "drive:3").await;
        let needs = on_row(&c, "drive:3").await;
        assert_eq!(needs["icons"], json!(["More for Google Drive · Audiobooks"]), "{needs}");
        assert_eq!(
            (needs["words"].as_str(), needs["dot"].as_bool()),
            (Some("Needs attention"), Some(false))
        );
        shot(&c, &format!("drive-needs-attention-hovered-{theme}")).await;
        press(&c, "[data-key='drive:3'] .words .see", MOUSE_BUTTON_LEFT, 1, (0.0, 0.0)).await;
        wait_until("Needs attention", 10, async || {
            js(&c, "return page;").await == json!("attention")
        })
        .await;
        assert_eq!(
            texts(&c, "#notices .notice-title").await[0],
            "\u{201c}Recital budget.xlsx\u{201d} changed in two places",
            "the drive's own item first"
        );
        assert_eq!(
            js(
                &c,
                "return [...document.querySelectorAll('#notices .lit')].map(n => n.dataset.key);"
            )
            .await,
            json!(["notice:conflict:5"])
        );
        assert_eq!(
            js(&c, "return openDrives.size;").await,
            json!(0),
            "the drive did not fold out"
        );
        tokio::time::sleep(Duration::from_millis(400)).await;
        // (Held still while the border is lit, for the picture.)
        js(&c, "document.querySelector('#notices .lit').getAnimations().forEach((a) => { a.pause(); a.currentTime = 300; }); return true;").await;
        shot(&c, &format!("needs-attention-from-the-drive-{theme}")).await;
        js(&c, "document.querySelectorAll('#notices .notice').forEach((n) => n.getAnimations().forEach((a) => a.play())); return true;").await;
        // The order and the page stay when it is read again; the light goes.
        show_state(&c, &state, rows(now), "").await;
        assert_eq!(
            text(&c, "#notices .notice-title").await,
            "\u{201c}Recital budget.xlsx\u{201d} changed in two places"
        );
        tokio::time::sleep(Duration::from_millis(1200)).await;
        assert_eq!(
            js(&c, "return document.querySelectorAll('.lit').length;").await,
            json!(0)
        );

        // ---- Disconnected: one thing to do.
        show_state(&c, &state, rows(now), HOME).await;
        js(
            &c,
            "document.querySelector(\"[data-key='drive:8']\").scrollIntoView({ block: 'center' }); return true;",
        )
        .await;
        point_at(&c, "drive:8").await;
        let off = on_row(&c, "drive:8").await;
        assert_eq!(off["icons"], json!(["Connect again", "More for Box"]), "{off}");
        assert_eq!((&off["words"], off["dot"].as_bool()), (&Value::Null, Some(false)));
        shot(&c, &format!("drive-disconnected-hovered-{theme}")).await;
        // ---- Waiting: why.
        point_at(&c, "drive:7").await;
        wait_until("why it waits", 10, async || {
            texts(&c, "#tooltip > div")
                .await
                .first()
                .is_some_and(|t| t == "Home NAS")
        })
        .await;
        let why = texts(&c, "#tooltip > div").await;
        assert!(
            why[1].starts_with("Home NAS is not letting Arborclone in right now. Arborclone asks again"),
            "{why:?}"
        );
        shot(&c, &format!("drive-waiting-tooltip-{theme}")).await;

        // ---- File rows: here, in the Trash, gone.
        show_state(&c, &state, rows(now), &format!("{HOME}; openDrives.add(1)")).await;
        point_away(&c).await;
        assert_eq!(
            texts(&c, ".drive.open .file-row .meta").await,
            [
                "Uploaded · 1 min ago",
                "In Arborclone's Trash · 1 hr ago",
                "No longer available · deleted 1 hr ago"
            ]
        );
        shot(&c, &format!("file-rows-{theme}")).await;
        let keys_of = js(
            &c,
            "return [...document.querySelectorAll('.drive.open .file-row')].map(r => r.dataset.key);",
        )
        .await;
        let key = |i: usize| keys_of[i].as_str().unwrap().to_string();
        assert_eq!(on_row(&c, &key(0)).await["icons"], json!([]));
        point_at(&c, &key(0)).await;
        let here = on_row(&c, &key(0)).await;
        assert_eq!(
            here["icons"],
            json!(["Show in folder", "More for Scale chart.pdf"]),
            "{here}"
        );
        assert_eq!(here["dot"], json!(false), "the icons take the mark's place");
        shot(&c, &format!("file-hovered-{theme}")).await;
        point_at(&c, &key(1)).await;
        let trashed = on_row(&c, &key(1)).await;
        assert_eq!(
            trashed["icons"],
            json!(["Restore to File Explorer", "More for Rehearsal take 3.m4a"]),
            "{trashed}"
        );
        shot(&c, &format!("file-in-the-trash-hovered-{theme}")).await;
        point_at(&c, &key(2)).await;
        assert_eq!(on_row(&c, &key(2)).await["icons"], json!([]), "a gone file has none");
        for (i, want) in [
            (0, vec!["Open", "Show in folder", "Open on the web", "Free up space"]),
            (1, vec!["Restore to File Explorer", "Show in Trash"]),
        ] {
            point_at(&c, &key(i)).await;
            press(
                &c,
                &format!("[data-key='{}'] [data-part=more]", key(i)),
                MOUSE_BUTTON_LEFT,
                1,
                (0.0, 0.0),
            )
            .await;
            assert_eq!(menu_shown(&c).await, want);
            js(&c, "closeMenu(); return true;").await;
            press(
                &c,
                &format!("[data-key='{}'] .file-name", key(i)),
                MOUSE_BUTTON_RIGHT,
                1,
                (0.0, 0.0),
            )
            .await;
            assert_eq!(menu_shown(&c).await, want);
            if i == 1 {
                shot(&c, &format!("file-in-the-trash-menu-{theme}")).await;
            }
            js(&c, "closeMenu(); return true;").await;
        }
        press(
            &c,
            &format!("[data-key='{}'] .file-name", key(2)),
            MOUSE_BUTTON_RIGHT,
            1,
            (0.0, 0.0),
        )
        .await;
        wait_until("the menu", 10, async || {
            js(&c, "return menuOpen();").await == json!(true)
        })
        .await;
        assert_eq!(texts(&c, "#menu > *").await, ["This file is no longer available"]);
        assert_eq!(
            js(&c, "return document.querySelectorAll('#menu button').length;").await,
            json!(0)
        );
        shot(&c, &format!("file-gone-menu-{theme}")).await;
        js(&c, "closeMenu(); return true;").await;
        // Restore, and Show in Trash: that item, lit.
        calls.lock().unwrap().clear();
        point_at(&c, &key(1)).await;
        press(
            &c,
            &format!("[data-key='{}'] [data-part=restore]", key(1)),
            MOUSE_BUTTON_LEFT,
            1,
            (0.0, 0.0),
        )
        .await;
        wait_until("trash.restore", 10, async || {
            called(&calls, "trash.restore") == [json!({ "id": 22 })]
        })
        .await;
        press(
            &c,
            &format!("[data-key='{}'] .file-name", key(1)),
            MOUSE_BUTTON_RIGHT,
            1,
            (0.0, 0.0),
        )
        .await;
        menu_shown(&c).await;
        choose(&c, "Show in Trash").await;
        wait_until("the item in the Trash", 10, async || {
            js(
                &c,
                "const r = document.querySelector('#list > .lit'); return [tab, r && r.dataset.key];",
            )
            .await
                == json!(["trash", "trash:22"])
        })
        .await;

        // ---- "Could not …" leads to its item, and says so without a link
        // once that is settled.
        show_state(&c, &state, rows(now), &format!("{HOME}; setTab('activity')")).await;
        assert_eq!(texts(&c, "#list .meta .see").await, ["Could not upload"]);
        js(
            &c,
            "document.querySelector('#list .meta .see').scrollIntoView({ block: 'center' }); return true;",
        )
        .await;
        press(&c, "#list .meta .see", MOUSE_BUTTON_LEFT, 1, (0.0, 0.0)).await;
        wait_until("its item", 10, async || {
            js(
                &c,
                "return [page, ...[...document.querySelectorAll('#notices .lit')].map(n => n.dataset.key)];",
            )
            .await
                == json!(["attention", "notice:failed:12"])
        })
        .await;
        let mut settled = rows(now);
        settled["attention"]["items"].as_array_mut().unwrap().remove(0);
        show_state(&c, &state, settled, &format!("{HOME}; setTab('activity')")).await;
        assert_eq!(texts(&c, "#list .see").await, Vec::<String>::new());
        assert!(texts(&c, "#list .meta")
            .await
            .iter()
            .any(|m| m.starts_with("Could not upload · ")));

        // ---- The footer's words lead there too.
        let mut waiting = rows(now);
        waiting["status"]["state"] = json!("Attention needed");
        waiting["status"]["transfers"] = json!([]);
        show_state(&c, &state, waiting, HOME).await;
        press(&c, "#status-text .see", MOUSE_BUTTON_LEFT, 1, (0.0, 0.0)).await;
        wait_until("Needs attention", 10, async || {
            js(&c, "return page;").await == json!("attention")
        })
        .await;

        // ---- A contrast theme: the chosen tab and the dots can be told.
        show_state(&c, &state, rows(now), HOME).await;
        let session = c.session_id().await.unwrap().unwrap();
        media::emulate(driver.1, &session, &[("forced-colors", "active")]);
        let line = js(&c, "const l = document.querySelector('#tabs .tab-line'); const s = getComputedStyle(l); const t = document.getElementById('tab-drives').getBoundingClientRect(); const r = l.getBoundingClientRect(); \
            return [matchMedia('(forced-colors: active)').matches, r.height >= 2, Math.abs(r.left - t.left) < 2, s.backgroundColor !== getComputedStyle(document.getElementById('panel')).backgroundColor && s.backgroundColor !== 'rgba(0, 0, 0, 0)'];").await;
        assert_eq!(line, json!([true, true, true, true]));
        shot(&c, &format!("contrast-theme-{theme}")).await;
        media::emulate(driver.1, &session, &[]);
    }
    assert_eq!(js(&c, "return window.wrong;").await, json!([]));
    let _ = c.close().await;
}

/// Everything that is on its way out, or still moving, in the page.
const LEFT_OVER: &str =
    "[...document.querySelectorAll('.going, .page-leaving, .tab-leaving, .step-leaving')].map((n) => n.className)";

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "drives the tray panel: ARBORCLONE_WEBDRIVER=1, ARBORCLONE_WEBDRIVER_PANEL=1 and --include-ignored"]
async fn what_moves_is_never_cut_short_doubled_or_left_behind() {
    if !enabled() {
        return;
    }
    let now = FIXED_NOW;
    let (c, driver, state, _calls, _tmp) = panel("motion", rows(now)).await;
    show_state(&c, &state, rows(now), HOME).await;
    point_away(&c).await;

    // ---- The page reads the service again in the middle of a slide: the
    // slide goes on from where it was, and there is one of it.
    let v = js_later(
        &c,
        "setTab('activity'); await until(() => $$('.tab-leaving').length === 1); \
         const list = document.getElementById('list'); const slide = () => list.getAnimations()[0]; \
         const a = slide(); await until(() => a.currentTime > 60); \
         const before = a.currentTime; await refresh(); render(); render(); \
         const same = slide() === a && a.playState === 'running' && a.currentTime >= before; \
         const one = $$('.tab-leaving').length; \
         const off = $$('.tab-leaving').every((n) => n.inert && n.getAttribute('aria-hidden') === 'true'); \
         await until(() => a.playState === 'finished'); await sleep(350); \
         return [same, one, off, $$('.tab-leaving').length, getComputedStyle(list).transform, tab];",
    )
    .await;
    assert_eq!(v, json!([true, 1, true, 0, "none", "activity"]));

    // ---- Quick clicks through the tabs, and to Needs attention and back:
    // it ends on the last one, with nothing left over.
    let v = js_later(
        &c,
        &format!(
            "for (const t of ['trash', 'drives', 'activity', 'trash', 'drives', 'trash']) {{ document.getElementById('tab-' + t).click(); await sleep(35); }} \
             await sleep(1200); const first = [tab, drawnTab, $$('.tab[aria-selected=true]').map((t) => t.id), $$('#list > [data-key]')[0].dataset.key, {LEFT_OVER}]; \
             for (const b of ['bell', 'back', 'bell', 'back', 'bell']) {{ document.getElementById(b).click(); await sleep(30); }} \
             await sleep(900); return [first, page, $$('.page:not(.hidden)').map((p) => p.id), {LEFT_OVER}];"
        ),
    )
    .await;
    assert_eq!(
        v,
        json!([
            ["trash", "trash", ["tab-trash"], "trash:21", []],
            "attention",
            ["attention"],
            []
        ])
    );

    // ---- A drive folds out over a redraw, once, and the scroll, the focus
    // and an open menu stay where they are.
    show_state(&c, &state, rows(now), HOME).await;
    let v = js_later(
        &c,
        "const box = document.querySelector(\"[data-box='drive:1']\"); const fold = box.querySelector('.fold'); \
         box.querySelector('.open-it').click(); await frame(); await frame(); \
         const moves = () => fold.getAnimations().filter((a) => a.transitionProperty === 'grid-template-rows'); \
         const a = moves()[0]; await until(() => a.currentTime > 40); const at = a.currentTime; \
         await refresh(); render(); \
         const kept = [document.querySelector(\"[data-box='drive:1']\") === box, moves()[0] === a && a.currentTime >= at]; \
         await sleep(700); const tall = fold.offsetHeight; let started = 0; \
         fold.addEventListener('transitionrun', () => started++); await refresh(); await sleep(150); \
         return [...kept, tall > 100, started, moves().length];",
    )
    .await;
    assert_eq!(v, json!([true, true, true, 0, 0]));
    let v = js_later(
        &c,
        "const list = document.getElementById('list'); list.scrollTop = 40; \
         const b = document.querySelector(\"[data-key='drive:1'] [data-part=more]\"); b.focus(); b.click(); \
         await until(() => menuOpen()); const on = document.activeElement; const top = list.scrollTop; \
         await refresh(); const r = [menuOpen(), document.activeElement === on, list.scrollTop === top, document.querySelectorAll('.marked').length]; \
         closeMenu(); b.focus(); await refresh(); return [...r, document.activeElement === b];",
    )
    .await;
    assert_eq!(v, json!([true, true, true, 1, true]));

    // ---- The panel closes in the middle of a slide, with a question open:
    // nothing is left for the next time.
    let v = js_later(
        &c,
        &format!(
            "document.getElementById('bell').click(); await sleep(40); askQuit(); await sleep(30); window.onPanelHidden(); \
             const now = [{LEFT_OVER}, dialogOpen(), document.getAnimations().filter((a) => a.playState === 'running').length]; \
             window.onPanelShown(); await sleep(600); return [...now, page, $$('.page:not(.hidden)').map((p) => p.id), {LEFT_OVER}];"
        ),
    )
    .await;
    assert_eq!(v, json!([[], false, 0, "home", ["home"], []]));

    // ---- A question: the focus goes to it at once and comes back; the
    // picture of it that shrinks away can't answer; another one right after
    // it is the only one.
    let v = js_later(
        &c,
        &format!(
            "window.answers = []; const ask = (n) => openDialog({{ title: n, lines: [{{ text: n }}], buttons: [{{ label: 'Yes', kind: 'primary', run: async () => {{ window.answers.push(n); }} }}, {{ label: 'Cancel' }}] }}); \
             const from = document.getElementById('more'); from.focus(); ask('One'); \
             const inside = document.getElementById('dialog').contains(document.activeElement); await sleep(300); \
             const yes = document.querySelector('#dialog .primary'); const no = $$('#dialog .button').pop(); no.click(); \
             const back = document.activeElement === from; \
             const g = document.querySelector('.dialog.going'); const at = yes.getBoundingClientRect(); \
             const under = document.elementFromPoint(at.left + 5, at.top + 5); \
             const deaf = g.inert && !g.contains(under); \
             ask('Two'); const two = [document.querySelector('#dialog h2').textContent, document.activeElement.textContent, {LEFT_OVER}]; \
             await sleep(400); $$('#dialog .button')[0].click(); await sleep(400); \
             return [inside, back, deaf, two, window.answers, dialogOpen(), document.activeElement === from, {LEFT_OVER}];"
        ),
    )
    .await;
    assert_eq!(
        v,
        json!([true, true, true, ["Two", "Yes", []], ["Two"], false, true, []])
    );

    // ---- The tooltip: after 300 ms, out of its square corner; the next one
    // is just there; it fades.
    press(&c, "#bell", MOUSE_BUTTON_LEFT, 0, (0.0, 0.0)).await;
    let v = js_later(
        &c,
        "hideTip(); await sleep(150); const t = document.getElementById('tooltip'); const over = (id) => document.getElementById(id).dispatchEvent(new PointerEvent('pointerover', { bubbles: true })); \
         over('add'); await sleep(200); const early = t.classList.contains('hidden'); await until(() => !t.classList.contains('hidden')); \
         const opens = t.getAnimations().length; await sleep(400); over('folder'); await sleep(40); \
         const next = [t.textContent, t.getAnimations().length]; hideTip(); const fades = t.getAnimations().length; await sleep(250); \
         return [early, opens, next, fades, t.classList.contains('hidden')];",
    )
    .await;
    assert_eq!(v, json!([true, 1, ["Open Arborclone folder", 0], 1, true]));

    // ---- Halfway pictures, for the sheet: a tab and a question.
    for theme in ["dark", "light"] {
        js(
            &c,
            &format!("localStorage.setItem('appearance', '{theme}'); applyTheme(); return true;"),
        )
        .await;
        show_state(&c, &state, rows(now), HOME).await;
        point_away(&c).await;
        for (name, start, what, at) in [
            ("halfway-tab", "setTab('activity')", ".tab-leaving", 110),
            (
                "halfway-needs-attention",
                "setPage('attention', true)",
                ".page-leaving",
                110,
            ),
            ("halfway-question", "askQuit()", "#dialog:not(.hidden)", 35),
        ] {
            // Held still there; nothing may be tidied away meanwhile.
            js_later(
                &c,
                &format!(
                    "const real = window.setTimeout; window.held = []; {start}; \
                     window.setTimeout = (f, ms, ...a) => (ms > 100 ? (window.held.push(f), 0) : real(f, ms, ...a)); \
                     await until(() => document.querySelector('{what}')); await frame(); \
                     for (const a of document.getAnimations()) {{ a.pause(); a.currentTime = {at}; }} window.setTimeout = real; await frame();"
                ),
            )
            .await;
            shot(&c, &format!("{name}-{theme}")).await;
            js_later(&c, "stopMotion(); for (const f of window.held) f(); if (dialogOpen()) closeDialog(); stopMotion(); setPage('home'); setTab('drives', false); await sleep(300);").await;
        }
    }

    // ---- Animation effects off: all of it is there at once.
    show_state(&c, &state, rows(now), HOME).await;
    let session = c.session_id().await.unwrap().unwrap();
    media::emulate(driver.1, &session, &[("prefers-reduced-motion", "reduce")]);
    let v = js_later(
        &c,
        &format!(
            "const still = () => document.getAnimations().filter((a) => a.playState === 'running' && a.effect.getComputedTiming().duration > 0).map((a) => (a.effect.target.className || a.effect.target.id) + ' ' + (a.animationName || a.transitionProperty || 'moved')); \
             const seen = []; const look = (n) => {{ const s = still(); if (s.length || {LEFT_OVER}.length) seen.push([n, s, {LEFT_OVER}]); }}; \
             const had = refreshes; setTab('activity'); await until(() => refreshes > had); look('tab'); \
             setPage('attention', true); look('page'); await frame(); look('page'); \
             setPage('home', true); look('back'); setTab('drives'); await sleep(200); \
             document.querySelector(\"[data-key='drive:5'] .open-it\").click(); await frame(); look('fold'); \
             const open = document.querySelector(\"[data-box='drive:5'] .fold\").offsetHeight > 30; \
             askQuit(); look('question'); await frame(); look('question'); closeDialog(); look('answered'); \
             showTip(document.getElementById('bell')); look('tooltip'); hideTip(); look('no tooltip'); \
             const gone = document.getElementById('tooltip').classList.contains('hidden'); \
             seeAttention(['conflict:5']); look('link'); const lit = getComputedStyle(document.querySelector('.notice.lit')).borderTopColor; \
             const rest = getComputedStyle(document.querySelector('.notice:not(.lit)')).borderTopColor; \
             return [matchMedia('(prefers-reduced-motion: reduce)').matches, seen, open, gone, lit !== rest];"
        ),
    )
    .await;
    assert_eq!(v, json!([true, [], true, true, true]));
    media::emulate(driver.1, &session, &[]);
    assert_eq!(js(&c, "return window.wrong;").await, json!([]));
    let _ = c.close().await;
}

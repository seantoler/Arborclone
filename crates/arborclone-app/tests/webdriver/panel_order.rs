//! The panel can have several questions to the service open at once: one
//! every 3 seconds while it is shown, and one after each click. Their
//! answers can come in another order than they were asked for, and an
//! older answer must never replace a newer one (seen 26 Dec 2026: the
//! footer went back from "Moving the Arborclone folder" to "Up to date").
//!
//! The real panel.html and panel.js run in a frame whose `invoke` is this
//! test's: each question waits until the test answers it, in the order the
//! test wants. The state it answers with is the app's own, with other words.

use std::sync::{Arc, Mutex};

use serde_json::Value;

use super::moving::{stand_in, story, Answers};
use super::*;

/// Loads the panel once more, in a frame.
const FRAME: &str = r#"
const args = { utcOffsetMin: 0, driveId: null, kind: null, scale: 1 };
Promise.all([invoke('panel_state', args), fetch('panel.html').then((r) => r.text())]).then(([base, page]) => {
  const from = new DOMParser().parseFromString(page, 'text/html');
  const f = document.createElement('iframe');
  document.body.append(f);
  const w = f.contentWindow;
  const d = f.contentDocument;
  w.__APP_NAME__ = window.__APP_NAME__;
  w.base = base;
  w.held = [];
  w.heldSettings = [];
  w.holdSettings = false;
  w.settingsRead = 0;
  w.__TAURI__ = { core: { invoke: (cmd, a) => {
    if (cmd === 'panel_state') return new Promise((yes, no) => w.held.push({ yes, no }));
    if (cmd === 'panel_wanted') return Promise.resolve({ shown: false, shows: 0, hides: 0, open: null });
    if (cmd === 'rpc' && a.method === 'settings.get') {
      w.settingsRead++;
      if (w.holdSettings) return new Promise((yes, no) => w.heldSettings.push({ yes, no }));
      return Promise.resolve({ ui: { ask_before_empty: true } });
    }
    return Promise.resolve(null);
  } } };
  const to = d.createElement('base');
  to.href = location.href;
  d.head.append(to);
  const scripts = [...from.querySelectorAll('script[src]')].map((s) => s.getAttribute('src'));
  for (const s of from.querySelectorAll('script')) s.remove();
  d.body.className = from.body.className;
  d.body.append(...[...from.body.childNodes].map((n) => d.importNode(n, true)));
  for (const src of scripts) {
    const s = d.createElement('script');
    s.src = src;
    s.async = false;
    d.body.append(s);
  }
  f.id = 'in-order';
}).catch((e) => window.__errors.push(`the frame: ${e}`));
return true;
"#;

/// What the panel shows, has read and is about to ask.
const SHOWN: &str = r#"
const of = (id) => document.getElementById(id);
return {
  footer: of('status-text').textContent,
  tone: of('status').className,
  trash_tab: of('tab-trash').textContent,
  list: of('list').textContent,
  mark: of('mark').getAttribute('src'),
  settings_read: settingsRead,
  asks_before_emptying: asksBeforeEmptying(),
  asks_again: again,
  error: lastError,
};
"#;

/// Asks the service, as a click or the timer does. Its place in `held`.
async fn ask(c: &Wd) -> i64 {
    js(c, "refresh(); return held.length - 1;").await.as_i64().unwrap()
}

/// Answers question `n`, and waits until the panel is done with it.
async fn answer(c: &Wd, n: i64, kind: &str, words: &str) {
    let give = match kind {
        "state" => {
            "const a = JSON.parse(JSON.stringify(base));
             a.model.footer.text = words;
             a.model.trash_tab = words;
             a.model.drives.forEach((d) => { d.name = words; });
             a.mark = `img/arborclone-leaf.svg?${encodeURIComponent(words)}`;
             held[n].yes(a);"
        }
        "starting" => "held[n].yes({ starting: words });",
        "failure" => "held[n].no(words);",
        _ => unreachable!(),
    };
    done(c, &format!("const n = {n}, words = {}; {give}", json!(words))).await;
}

/// Runs `script` and waits until one more question counts as answered.
async fn done(c: &Wd, script: &str) {
    let before = js(c, &format!("const b = refreshes; {script} return b;")).await;
    wait_js(
        c,
        "every answer counts, a late one too",
        &format!("return refreshes > {before};"),
        10,
    )
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "drives the windows: ARBORCLONE_WEBDRIVER=1 and --include-ignored"]
async fn an_older_answer_never_replaces_a_newer_one_in_the_panel() {
    if !enabled() {
        return;
    }
    let tmp = arborclone_testdir::tempdir().unwrap();
    let answers: Answers = Arc::new(Mutex::new(story("light")));
    let socket = format!(r"\\.\pipe\arborclone-wd-order-{}", std::process::id());
    tokio::spawn(stand_in(socket.clone(), answers, Default::default()));
    let driver = start_driver_on(&socket, tmp.path(), &[]);
    let c = &session(&driver, "panel").await;
    js(c, FRAME).await;
    wait_js(c, "the frame", "return !!document.getElementById('in-order');", 15).await;
    let frame = js(
        c,
        "return [...document.querySelectorAll('iframe')].findIndex((f) => f.id === 'in-order');",
    )
    .await;
    c.enter_frame(u16::try_from(frame.as_i64().unwrap()).unwrap())
        .await
        .unwrap();
    // The page's own first question.
    wait_js(c, "the first question", "return window.held.length === 1;", 15).await;
    answer(c, 0, "state", "first").await;
    // Shown, so that it asks again after a failure; without the 3-second
    // timer, so that only this test asks.
    js(c, "shown = true; clearInterval(timer); return true;").await;

    let mut wrong: Vec<String> = Vec::new();
    for tab in ["drives", "trash"] {
        js(c, &format!("tab = '{tab}'; return true;")).await;
        for new in ["state", "starting", "failure"] {
            for old in ["state", "starting", "failure"] {
                js(c, "clearTimeout(again); again = null; return true;").await;
                let case = format!("{tab}: an old {old} after a new {new}");
                let first = ask(c).await;
                let second = ask(c).await;
                answer(c, second, new, &format!("new {new}")).await;
                let want: Value = js(c, SHOWN).await;
                assert_eq!(want["footer"], format!("new {new}"), "{case}");
                assert_eq!(want["asks_again"].is_null(), new == "state", "{case}");
                answer(c, first, old, &format!("old {old}")).await;
                let got = js(c, SHOWN).await;
                if got != want {
                    wrong.push(format!("{case}:\n  shows {got}\n  not   {want}"));
                }
                // In the right order each one is shown.
                let first = ask(c).await;
                let second = ask(c).await;
                for (n, kind, words) in [(first, old, "earlier"), (second, new, "later")] {
                    answer(c, n, kind, words).await;
                    assert_eq!(js(c, SHOWN).await["footer"], words, "{case}, in order");
                }
            }
        }
    }

    // On the Trash tab an answer reads the settings before it is shown: a
    // newer one can overtake it there.
    js(
        c,
        "clearTimeout(again); again = null; tab = 'trash'; holdSettings = true; return true;",
    )
    .await;
    let first = ask(c).await;
    let second = ask(c).await;
    for (n, words, reads) in [(first, "old state", 1), (second, "new state", 2)] {
        // Not done yet: its settings are waited for.
        js(
            c,
            &format!(
                "const a = JSON.parse(JSON.stringify(base)); a.model.footer.text = {0}; a.mark = {0}; held[{n}].yes(a); return true;",
                json!(words)
            ),
        )
        .await;
        wait_js(
            c,
            "the settings are read",
            &format!("return heldSettings.length === {reads};"),
            10,
        )
        .await;
    }
    done(c, "heldSettings[1].yes({ ui: { ask_before_empty: false } });").await;
    let want = js(c, SHOWN).await;
    assert_eq!(want["footer"], "new state");
    assert_eq!(want["asks_before_emptying"], false);
    done(c, "heldSettings[0].yes({ ui: { ask_before_empty: true } });").await;
    let got = js(c, SHOWN).await;
    if got != want {
        wrong.push(format!(
            "settings read for an old state after a new one:\n  shows {got}\n  not   {want}"
        ));
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
    assert_eq!(js(c, "return window.__errors;").await, json!([]));
    let _ = c.clone().close().await;
}

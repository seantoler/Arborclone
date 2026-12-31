//! What slides in Settings and in the steps to add a cloud (D-136): a page
//! drawn again in the middle of its slide, quick clicks, the keyboard's
//! place, and Animation effects off.

use super::*;

#[path = "../common/media.rs"]
mod media;

/// `body` is the inside of an async function, with these to wait by.
async fn js_later(c: &Wd, body: &str) -> serde_json::Value {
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

/// Held still at 110 ms, for a picture of it halfway.
async fn halfway(c: &Wd, name: &str, start: &str, what: &str) {
    js_later(
        c,
        &format!(
            "const real = window.setTimeout; window.held = []; {start}; \
             window.setTimeout = (f, ms, ...a) => (ms > 100 ? (window.held.push(f), 0) : real(f, ms, ...a)); \
             await until(() => document.querySelector('{what}')); await frame(); \
             for (const a of document.getAnimations()) {{ a.pause(); a.currentTime = 110; }} window.setTimeout = real; await frame();"
        ),
    )
    .await;
    shot(c, name).await;
    js_later(c, "stopMotion(); for (const f of window.held) f(); await sleep(50);").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "drives the windows: ARBORCLONE_WEBDRIVER=1 and --include-ignored"]
async fn settings_and_the_steps_slide_without_leaving_anything_behind() {
    if !enabled() {
        return;
    }
    let d = daemon().await;
    let driver = start_driver(&d);
    let c = session(&driver, "settings").await;
    wait_visible(&c, "#page", 15).await;

    // ---- A section, drawn again in the middle of its slide: it goes on
    // from where it was, there is one of it, and the page is the right one.
    let v = js_later(
        &c,
        "navigate('cloud'); await sleep(700); navigate('notifications'); \
         await until(() => $$('.leaving').length === 1); const slide = () => pageShown().getAnimations()[0]; \
         await until(() => slide().currentTime > 60); const before = slide().currentTime; await render(); \
         const on = slide() && slide().playState === 'running' && slide().currentTime >= before; \
         const one = $$('.leaving').length; const deaf = $$('.leaving').every((n) => n.inert && n.getAttribute('aria-hidden') === 'true'); \
         await sleep(700); return [on, one, deaf, $$('.leaving').length, content.children.length, place, pageShown().dataset.place];",
    )
    .await;
    assert_eq!(v, json!([true, 1, true, 0, 1, "notifications", "notifications"]));

    // ---- Quick clicks through the sections end on the last one, also the
    // mark beside it.
    let v = js_later(
        &c,
        "for (const s of ['general', 'about', 'network', 'advanced', 'cloud', 'general', 'notifications', 'about']) { \
           document.querySelector(`.nav-item[data-section=${s}]`).click(); await sleep(35); } \
         await sleep(900); const item = document.querySelector('.nav-item[aria-current=page]'); \
         const m = document.querySelector('.nav-mark').getBoundingClientRect(); const r = item.getBoundingClientRect(); \
         return [place, item.dataset.section, pageShown().dataset.place, content.children.length, $$('.leaving').length, Math.abs(m.top - r.top) < 2];",
    )
    .await;
    assert_eq!(v, json!(["about", "about", "about", 1, 0, true]));

    // ---- The keyboard stays on its control when the page is drawn again.
    let v = js_later(
        &c,
        "navigate('about'); await sleep(500); const b = document.getElementById('check-updates'); b.focus(); await refresh(); \
         return [document.activeElement.id, document.activeElement !== b];",
    )
    .await;
    assert_eq!(v[0], json!("check-updates"));

    halfway(&c, "halfway-section", "navigate('network')", ".leaving").await;

    // ---- The steps: quick Next and Back, a double click on Next, and an
    // answer that comes when the step was left already.
    let v = js_later(
        &c,
        "navigate('add'); await until(() => document.querySelector('#tiles .service-tile[data-provider=AWS]')); await sleep(600); \
         document.querySelector('#tiles .service-tile[data-provider=AWS]').click(); \
         const next = document.getElementById('flow-next'); next.click(); next.click(); \
         await until(() => document.getElementById('form-fields')); \
         const slides = document.getElementById('flow-body').getAnimations().length; await sleep(700); \
         const one = [slides, $$('.step-leaving').length, document.getElementById('step-title').textContent]; \
         for (let i = 0; i < 3; i++) { flow.go('cloud'); await sleep(30); flow.go('signin'); await sleep(i * 20); } \
         flow.go('cloud'); await sleep(900); \
         return [one, flow.state.step, document.getElementById('step-title').textContent, $$('.step-leaving').length, $$('#flow-body').length, $$('#flow-next').length];",
    )
    .await;
    assert_eq!(
        v,
        json!([
            [1, 0, "Sign in to Amazon S3"],
            "cloud",
            "Which cloud do you want to add?",
            0,
            1,
            1
        ])
    );
    halfway(&c, "halfway-step", "flow.go('signin')", ".step-leaving").await;

    // ---- Animation effects off: the next page is just there.
    let session = c.session_id().await.unwrap().unwrap();
    media::emulate(driver.1, &session, &[("prefers-reduced-motion", "reduce")]);
    let v = js_later(
        &c,
        "const seen = []; const look = (n) => { const s = document.getAnimations().filter((a) => a.playState === 'running' && a.effect.getComputedTiming().duration > 0).length + $$('.leaving, .step-leaving, .going').length; if (s) seen.push(n); }; \
         flow.go('cloud'); look('step'); await sleep(200); flow.leave(); look('question'); await frame(); look('question'); \
         closeDialog(); look('answered'); navigate('general', true); await until(() => pageShown().dataset.place === 'general'); look('section'); \
         navigate('about'); await until(() => pageShown().dataset.place === 'about'); look('section'); await frame(); look('section'); \
         return [matchMedia('(prefers-reduced-motion: reduce)').matches, seen];",
    )
    .await;
    assert_eq!(v, json!([true, []]));
    // ---- A contrast theme still marks the section.
    media::emulate(driver.1, &session, &[("forced-colors", "active")]);
    let v = js(
        &c,
        "const cs = (e) => getComputedStyle(e); const on = document.querySelector('.nav-item[aria-current=page]'); const off = document.querySelector('.nav-item:not([aria-current=page])'); const m = cs(document.querySelector('.nav-mark')); \
         return [matchMedia('(forced-colors: active)').matches, m.backgroundColor !== cs(document.body).backgroundColor || m.borderStyle !== 'none' || cs(on).outlineStyle !== cs(off).outlineStyle || cs(on).color !== cs(off).color];",
    )
    .await;
    assert_eq!(v, json!([true, true]));
    shot(&c, "settings-contrast-theme").await;
    media::emulate(driver.1, &session, &[]);
    assert_eq!(js(&c, "return window.__errors;").await, json!([]));
    let _ = c.close().await;
}

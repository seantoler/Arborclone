//! The tray panel's window (D-087): opened by a left click on the tray icon,
//! placed above the clock, hidden when the focus leaves it or Esc is
//! pressed. Its rules are in `arborclone_app::panel_window` (tested there);
//! what it shows comes from `arborclone_app::panel`.

use std::sync::atomic::Ordering;
use std::sync::Arc;

use arborclone_app::panel::{self, Clock, Filter};
use arborclone_app::panel_window::{self as pw, Open, Rect};
use arborclone_core::APP_NAME;
use serde_json::{json, Value};
use tauri::{
    AppHandle, Manager, PhysicalPosition, PhysicalSize, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};

use crate::gui::{app_name_script, AppState};

pub(crate) const LABEL: &str = "panel";

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// The panel's window, made hidden the first time. Only ever off the main
/// thread (as `open_page_now`: building a window in an event handler
/// deadlocks WebView2).
fn ensure(app: &AppHandle) -> Option<WebviewWindow> {
    // One build at a time: the early build at start-up and a first click
    // (or `--open=panel`) could otherwise make two pages under one label,
    // and the answers to one page's calls go to the other.
    static BUILDING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = BUILDING.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(w) = app.get_webview_window(LABEL) {
        return Some(w);
    }
    let b = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("panel.html".into()))
        .initialization_script(app_name_script())
        .title(APP_NAME)
        .inner_size(pw::PANEL_WIDTH, pw::PANEL_HEIGHT)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .decorations(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .visible(false)
        .shadow(true);
    // Windows' acrylic behind a slightly see-through ground (DESIGN.md
    // section 8); the page paints the ground itself where acrylic is
    // missing (Windows 10, or transparency effects turned off).
    #[cfg(windows)]
    let b = b.transparent(true).effects(tauri::utils::config::WindowEffectsConfig {
        effects: vec![tauri::window::Effect::Acrylic],
        state: None,
        radius: None,
        color: None,
        ..Default::default()
    });
    match b.build() {
        Ok(w) => {
            let app2 = app.clone();
            w.on_window_event(move |e| {
                // Tests that look at the panel keep it open
                // (ARBORCLONE_PANEL_PINNED; never in a released build).
                if let tauri::WindowEvent::Focused(false) = e {
                    if arborclone_core::dev_env_os("ARBORCLONE_PANEL_PINNED").is_none() {
                        hide_now(&app2, true);
                    }
                }
            });
            Some(w)
        }
        Err(e) => {
            tracing::warn!("opening the panel: {e}");
            None
        }
    }
}

/// Make the panel's window ahead of the first click, so it opens at once.
pub(crate) fn prepare(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        ensure(&app);
    });
}

/// A left click on the tray icon at `icon` (physical pixels).
pub(crate) fn on_click(app: &AppHandle, icon: Rect) {
    let st = app.state::<Arc<AppState>>().inner().clone();
    *st.tray_rect.lock().unwrap() = Some(icon);
    let visible = app
        .get_webview_window(LABEL)
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false);
    if st.panel_toggle.lock().unwrap().clicked(now_ms(), visible) {
        show(app);
    } else if visible {
        hide_now(app, false);
    }
}

/// Show the panel at `page` ("home", "attention", "trash" or "activity").
pub(crate) fn show_page(app: &AppHandle, page: &str) {
    match Open::from_word(page) {
        Open::Home => show(app),
        open => show_at(app, Some(open)),
    }
}

/// Show the panel above the tray icon (or where it was last clicked).
pub(crate) fn show(app: &AppHandle) {
    show_at(app, None);
}

/// [`show`], at a page or with the Quit question. What is wanted is kept
/// for the page to ask for (D-093): it may not have loaded yet.
pub(crate) fn show_at(app: &AppHandle, open: Option<Open>) {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let Some(w) = ensure(&app) else { return };
        app.state::<Arc<AppState>>().panel_wanted.lock().unwrap().show(open);
        place(&app, &w);
        let _ = w.show();
        let _ = w.set_focus();
        #[cfg(windows)]
        crate::gui::force_foreground(&w);
        nudge(&w);
    });
}

/// Tells the page that there is something to ask for. Nothing is lost when
/// the page has not loaded: it asks by itself then.
fn nudge(w: &WebviewWindow) {
    let _ = w.eval("window.onPanelNews && window.onPanelNews()");
}

fn hide_now(app: &AppHandle, by_blur: bool) {
    let Some(w) = app.get_webview_window(LABEL) else { return };
    if !w.is_visible().unwrap_or(false) {
        return;
    }
    let st = app.state::<Arc<AppState>>();
    if by_blur {
        st.panel_toggle.lock().unwrap().blurred(now_ms());
    }
    let _ = w.hide();
    st.panel_wanted.lock().unwrap().hide();
    nudge(&w);
}

/// The tray icon's place: from the last click, else from the tray itself,
/// else the corner of the main screen by the clock.
fn icon_rect(app: &AppHandle) -> Option<Rect> {
    let st = app.state::<Arc<AppState>>();
    if let Some(r) = *st.tray_rect.lock().unwrap() {
        return Some(r);
    }
    let r = app.tray_by_id(crate::gui::TRAY)?.rect().ok()??;
    Some(to_rect(&r))
}

pub(crate) fn to_rect(r: &tauri::Rect) -> Rect {
    let p = r.position.to_physical::<i32>(1.0);
    let s = r.size.to_physical::<i32>(1.0);
    Rect {
        x: p.x,
        y: p.y,
        w: s.width,
        h: s.height,
    }
}

fn place(app: &AppHandle, w: &WebviewWindow) {
    let icon = icon_rect(app);
    let monitor = match icon {
        Some(i) => app
            .monitor_from_point((i.x + i.w / 2) as f64, (i.y + i.h / 2) as f64)
            .ok()
            .flatten(),
        None => None,
    }
    .or_else(|| app.primary_monitor().ok().flatten());
    let Some(m) = monitor else { return };
    let scale = m.scale_factor();
    let mon = Rect {
        x: m.position().x,
        y: m.position().y,
        w: m.size().width as i32,
        h: m.size().height as i32,
    };
    let wa = m.work_area();
    let work = Rect {
        x: wa.position.x,
        y: wa.position.y,
        w: wa.size.width as i32,
        h: wa.size.height as i32,
    };
    // No icon known: as if it sat in the corner by the clock.
    let icon = icon.unwrap_or(Rect {
        x: mon.x + mon.w - 1,
        y: mon.y + mon.h - 1,
        w: 1,
        h: 1,
    });
    // One size for every screen and state (DESIGN.md section 6), less on
    // a work area too short for it.
    let css_h = pw::panel_height(work.h as f64 / scale);
    let (pw_px, ph_px) = ((pw::PANEL_WIDTH * scale).round() as i32, (css_h * scale).round() as i32);
    let gap = (pw::PANEL_GAP * scale).round() as i32;
    let (x, y) = pw::place(icon, mon, work, pw_px, ph_px, gap);
    let _ = w.set_size(PhysicalSize::new(pw_px as u32, ph_px as u32));
    let _ = w.set_position(PhysicalPosition::new(x, y));
}

/// Now and the time zone for the panel's times. Development builds take
/// a fixed "now in ms,minutes east of UTC" from `ARBORCLONE_PANEL_CLOCK`,
/// so the panel's tests show the same times on any machine.
fn panel_clock(utc_offset_min: i32) -> Clock {
    let fixed = arborclone_core::dev_env_os("ARBORCLONE_PANEL_CLOCK").and_then(|v| {
        let v = v.to_string_lossy().to_string();
        let (now, off) = v.split_once(',')?;
        Some(Clock {
            now_ms: now.trim().parse().ok()?,
            utc_offset_min: off.trim().parse().ok()?,
        })
    });
    fixed.unwrap_or(Clock {
        now_ms: now_ms(),
        utc_offset_min,
    })
}

// ---------------------------------------------------------------- commands

/// What the app wants of the page: asked once it has loaded, and at each
/// nudge.
#[tauri::command]
pub(crate) async fn panel_wanted(state: State<'_, Arc<AppState>>) -> Result<pw::Answer, String> {
    Ok(state.panel_wanted.lock().unwrap().ask())
}

/// A move of the Arborclone folder, for Settings' dialog and card, which
/// ask more often than the rest is needed.
#[tauri::command]
pub(crate) async fn move_state(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    let ask = |m| state.client.call(m, json!({}));
    let (status, drives) = tokio::try_join!(ask("status"), ask("drive.list")).map_err(|e| format!("{e:#}"))?;
    serde_json::to_value(arborclone_app::move_view::view(&status, &drives)).map_err(|e| e.to_string())
}

/// Everything the panel shows, worked out from the service's answers.
#[tauri::command]
pub(crate) async fn panel_state(
    state: State<'_, Arc<AppState>>,
    utc_offset_min: i32,
    drive_id: Option<i64>,
    kind: Option<String>,
    scale: f64,
) -> Result<Value, String> {
    let starting = state.service_starting.load(Ordering::SeqCst);
    let inputs = match panel::gather(&state.client, drive_id).await {
        Ok(i) => i,
        // The app is still starting its service: not a fault.
        Err(e) if starting && arborclone_daemon::rpc::is_not_running(&e) => {
            return Ok(json!({ "starting": format!("Starting {APP_NAME}\u{2026}") }));
        }
        Err(e) => return Err(arborclone_app::window_error(&e)),
    };
    let model = panel::model(&inputs, &panel_clock(utc_offset_min), &Filter { drive_id, kind });
    // The logo mark: the tray's own drawing for this scaling (DESIGN.md
    // section 12, item 9).
    let px = pw::mark_px(if scale.is_finite() && scale > 0.0 { scale } else { 1.0 });
    #[cfg(windows)]
    let mark = Some(pw::png_data_uri(arborclone_app::tray_icons::png(
        arborclone_app::tray_icons::TrayState::UpToDate,
        px,
    )));
    #[cfg(not(windows))]
    let mark: Option<String> = None;
    Ok(json!({ "model": model, "mark": mark, "mark_px": px, "help_url": pw::HELP_URL }))
}

/// Esc, or an action that opens a window or Explorer.
#[tauri::command]
pub(crate) async fn panel_hide(app: AppHandle) {
    hide_now(&app, false);
}

/// "Open folder" and "Open Arborclone folder": Explorer on that folder.
#[tauri::command]
pub(crate) async fn panel_open_folder(app: AppHandle, path: String) -> Result<(), String> {
    hide_now(&app, false);
    if arborclone_core::dev_env_os("ARBORCLONE_NO_OPEN").is_some() {
        return Ok(());
    }
    #[cfg(windows)]
    {
        let _ = &app;
        arborclone_provider_windows::open_folder(std::path::Path::new(&path)).map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        use tauri_plugin_opener::OpenerExt;
        app.opener().open_path(path, None::<&str>).map_err(|e| e.to_string())
    }
}

/// "Show in folder": Explorer on the file's folder, the file selected.
#[tauri::command]
pub(crate) async fn panel_show_in_folder(app: AppHandle, path: String) -> Result<(), String> {
    hide_now(&app, false);
    if arborclone_core::dev_env_os("ARBORCLONE_NO_OPEN").is_some() {
        return Ok(());
    }
    #[cfg(windows)]
    {
        arborclone_provider_windows::show_in_folder(std::path::Path::new(&path)).map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        use tauri_plugin_opener::OpenerExt;
        app.opener().reveal_item_in_dir(path).map_err(|e| e.to_string())
    }
}

/// Search of file and folder names (SERVICE-BATCH 3.1), from the
/// service's index: no cloud call.
#[tauri::command]
pub(crate) async fn panel_search(state: State<'_, Arc<AppState>>, q: String) -> Result<Value, String> {
    let hits = state
        .client
        .ui_call("search", json!({ "q": q, "limit": 50 }))
        .await
        .map_err(|e| arborclone_app::window_error(&e))?;
    Ok(json!(panel::search_rows(&hits)))
}

/// A search result's place on this computer: the service makes the
/// placeholders on its path (nothing is downloaded) and says where.
async fn place_result(state: &AppState, drive_id: i64, path: &str) -> Result<String, String> {
    let r = state
        .client
        .ui_call("search.place", json!({ "drive_id": drive_id, "path": path }))
        .await
        .map_err(|e| arborclone_app::window_error(&e))?;
    r["local_path"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| "the service did not say where it is".to_string())
}

/// A click on a search result: Explorer on its folder, the result selected.
#[tauri::command]
pub(crate) async fn panel_show_result(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    drive_id: i64,
    path: String,
) -> Result<(), String> {
    let local = place_result(&state, drive_id, &path).await?;
    panel_show_in_folder(app, local).await
}

/// A double click on a search result: a folder opens in Explorer, a file
/// in its program (which downloads it, as opening it in Explorer does).
#[tauri::command]
pub(crate) async fn panel_open_result(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    drive_id: i64,
    path: String,
    is_dir: bool,
) -> Result<(), String> {
    let local = place_result(&state, drive_id, &path).await?;
    if is_dir {
        return panel_open_folder(app, local).await;
    }
    hide_now(&app, false);
    if arborclone_core::dev_env_os("ARBORCLONE_NO_OPEN").is_some() {
        return Ok(());
    }
    use tauri_plugin_opener::OpenerExt;
    app.opener().open_path(local, None::<&str>).map_err(|e| e.to_string())
}

/// A drive's ••• menu: Refresh, Pause, Resume, Connect again, Details…,
/// Disconnect…, Remove… (what the old tray menu's drive submenus offered).
#[tauri::command]
pub(crate) async fn panel_drive(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    drive_id: i64,
    action: String,
) -> Result<Value, String> {
    if matches!(action.as_str(), "details" | "disconnect" | "remove") {
        hide_now(&app, false);
    }
    crate::gui::drive_action(&app, &state, &format!("drive:{drive_id}:{action}"))
        .await
        .map_err(|e| arborclone_app::window_error(&e))
}

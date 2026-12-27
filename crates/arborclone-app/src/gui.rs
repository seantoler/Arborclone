//! Tray menu, windows and the commands they call. Everything that talks to
//! the daemon goes through `arborclone_app::Client`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use arborclone_app::toast::Target;
use arborclone_app::tray_icons::{self, TrayState};
use arborclone_app::{daemon, Client};
use arborclone_core::APP_NAME;
use serde_json::{json, Value};
use tauri::image::Image;
use tauri::menu::{Menu, MenuBuilder, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tauri_plugin_autostart::ManagerExt as _;
use tauri_plugin_opener::OpenerExt;

pub(crate) struct AppState {
    pub(crate) client: Client,
    quitting: AtomicBool,
    /// The last menu shown, to rebuild it only when something changed.
    menu_key: std::sync::Mutex<String>,
    /// The newest trash entry already told about (None: not read yet).
    trash_seen: std::sync::Mutex<Option<i64>>,
    /// The last main folder kept that was told of (D-117).
    kept_seen: std::sync::Mutex<Option<i64>>,
    /// Attention items already told in a notification (UI batch 2).
    attention_seen: std::sync::Mutex<arborclone_app::notify::AttentionWatch>,
    /// When the service last said that it moves its folder.
    move_seen: std::sync::Mutex<Option<std::time::Instant>>,
    /// The last finished transfer asked about (None: not asked yet), for
    /// the transfer notifications (SERVICE-BATCH 1.2).
    finished_seen: std::sync::Mutex<Option<u64>>,
    /// The tray picture shown: its state and drawn size (D-083).
    #[cfg_attr(not(windows), allow(dead_code))]
    tray_shown: std::sync::Mutex<Option<(TrayState, u32)>>,
    /// The tray panel (D-087): its clicks, where the tray icon was last
    /// clicked, and its content's height in CSS pixels.
    pub(crate) panel_toggle: std::sync::Mutex<arborclone_app::panel_window::Toggle>,
    pub(crate) tray_rect: std::sync::Mutex<Option<arborclone_app::panel_window::Rect>>,
    /// What the panel's page is to show, until it asks (D-093).
    pub(crate) panel_wanted: std::sync::Mutex<arborclone_app::panel_window::Wanted>,
    /// From the app's start until its service answered or could not be
    /// started: the panel says "Starting", not "not running".
    pub(crate) service_starting: AtomicBool,
}

pub(crate) const TRAY: &str = "main";

pub fn run() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        // Color codes are for a terminal; anywhere else they are "[2m".
        .with_ansi(false)
        .try_init();
    let open_at_start = page_arg(std::env::args());
    let state = Arc::new(AppState {
        client: Client::from_env(),
        quitting: AtomicBool::new(false),
        menu_key: Default::default(),
        trash_seen: Default::default(),
        kept_seen: Default::default(),
        attention_seen: Default::default(),
        move_seen: Default::default(),
        finished_seen: Default::default(),
        tray_shown: Default::default(),
        panel_toggle: Default::default(),
        tray_rect: Default::default(),
        panel_wanted: Default::default(),
        service_starting: AtomicBool::new(true),
    });
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            // Started by a notification click while the class was not
            // served here: nothing to open (SERVICE-BATCH 3.3).
            if args.iter().any(|a| a.eq_ignore_ascii_case("-Embedding")) {
                return;
            }
            // A second start (e.g. from the Start menu) shows a window instead.
            let page = page_arg(args.into_iter()).unwrap_or_else(|| "settings".into());
            open_page(app, &page, None);
        }))
        .plugin(autostart_plugin())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .manage(state.clone())
        .invoke_handler(tauri::generate_handler![
            rpc,
            sign_in,
            sign_in_again,
            open_path,
            reveal_path,
            open_url,
            autostart_get,
            autostart_set,
            open_window,
            close_self,
            quit_app,
            pick_folder,
            pick_save_file,
            wait_service,
            advanced_mode,
            crate::panel_gui::panel_state,
            crate::panel_gui::move_state,
            crate::panel_gui::panel_wanted,
            crate::panel_gui::panel_hide,
            crate::panel_gui::panel_open_folder,
            crate::panel_gui::panel_show_in_folder,
            crate::panel_gui::panel_search,
            crate::panel_gui::panel_show_result,
            crate::panel_gui::panel_open_result,
            crate::panel_gui::panel_drive,
            notify_test,
            free_space
        ])
        .setup(move |app| {
            // A left click opens the tray panel (D-087); a right click
            // gives the short menu (the owner's list, 17 Dec).
            let menu = build_menu(app.handle(), false, false)?;
            TrayIconBuilder::with_id(TRAY)
                .icon(first_tray_picture(&state)?)
                .tooltip(first_tray_tooltip())
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, ev| on_menu(app, ev.id().as_ref()))
                .on_tray_icon_event(|tray, ev| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        rect,
                        ..
                    } = ev
                    {
                        crate::panel_gui::on_click(tray.app_handle(), crate::panel_gui::to_rect(&rect));
                    }
                })
                .build(app)?;
            // At once: a start by a click in the notification centre
            // (`-Embedding`) waits for the class.
            #[cfg(windows)]
            take_notification_clicks(app.handle());
            #[cfg(windows)]
            click_at_start(app.handle());
            let handle = app.handle().clone();
            let st = state.clone();
            tauri::async_runtime::spawn(async move {
                let started = daemon::ensure_running(&st.client).await;
                st.service_starting.store(false, Ordering::SeqCst);
                if let Err(e) = &started {
                    tracing::error!("{e:#}");
                }
                let first_run = st
                    .client
                    .call("drive.list", json!({}))
                    .await
                    .map(|v| v.as_array().map(|a| a.is_empty()).unwrap_or(false))
                    .unwrap_or(false);
                // A new install (no Arborclone folder chosen yet): start at
                // sign-in by default (finding 10 of the 4 Dec retest); the
                // Settings window turns it off. An existing choice is kept,
                // with the entry pointing at this copy of the program (an
                // update can move it, D-044).
                let new_install = st
                    .client
                    .call("settings.get", json!({}))
                    .await
                    .map(|s| s["first_run"] == true)
                    .unwrap_or(false);
                // After an uninstall that kept the settings: as it was then
                // (the uninstaller removes the entry itself).
                let kept = st
                    .client
                    .call("settings.take_start_at_sign_in", json!({}))
                    .await
                    .ok()
                    .and_then(|v| v.as_bool());
                let al = handle.autolaunch();
                if autostart_entry_wanted(new_install, al.is_enabled().unwrap_or(false), kept) {
                    if let Err(e) = al.enable() {
                        tracing::warn!("starting {APP_NAME} at sign-in: {e}");
                    } else if new_install {
                        tracing::info!("new install: {APP_NAME} starts when you sign in to this computer");
                    }
                }
                crate::panel_gui::prepare(&handle);
                match open_at_start {
                    // `--open=disconnect?id=3` takes a query too.
                    Some(p) => match p.split_once('?') {
                        Some((page, q)) => open_page(&handle, page, Some(q)),
                        None => open_page(&handle, &p, None),
                    },
                    None if first_run => open_page(&handle, "add", None),
                    None => {}
                }
                loop {
                    refresh_menu(&handle, &st).await;
                    tokio::time::sleep(Duration::from_secs(3)).await;
                }
            });
            Ok(())
        })
        .build(context())
        .expect("building the app");
    app.run(move |app, ev| {
        if let RunEvent::ExitRequested { api, code, .. } = ev {
            // Closing the last window keeps the tray; only Quit exits.
            let st = app.state::<Arc<AppState>>();
            if code.is_none() && !st.quitting.load(Ordering::SeqCst) {
                api.prevent_exit();
            }
        }
    });
}

/// Tauri's description of the app. A developer build has an identifier of
/// its own, so that it and an installed copy are two programs to Windows:
/// the lock that allows one running copy, and the windows' data folder in
/// `%LOCALAPPDATA%`, go by the identifier (D-097).
fn context() -> tauri::Context<tauri::Wry> {
    let mut c = tauri::generate_context!();
    let own = arborclone_app::own_identifier(&c.config().identifier, arborclone_core::DISTRIBUTION);
    c.config_mut().identifier = own;
    c
}

/// Start at sign-in. The entry goes by the app's name: a developer build
/// has its own, or it would point an installed copy's entry at itself, or
/// remove it (D-097).
fn autostart_plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    let b = tauri_plugin_autostart::Builder::new()
        .args(["--background"])
        .app_name(arborclone_app::own_name(arborclone_core::DISTRIBUTION));
    #[cfg(target_os = "macos")]
    let b = b.macos_launcher(tauri_plugin_autostart::MacosLauncher::LaunchAgent);
    b.build()
}

/// `--open=<page>` or `--open <page>` (tests, a second start). WebDriver
/// passes arguments as switches, so `--open --wizard` works too.
fn page_arg(args: impl Iterator<Item = String>) -> Option<String> {
    let args: Vec<String> = args.collect();
    for (i, a) in args.iter().enumerate() {
        if let Some(p) = a.strip_prefix("--open=") {
            return Some(p.to_string());
        }
        if a == "--open" {
            return args.get(i + 1).map(|p| p.trim_start_matches('-').to_string());
        }
    }
    None
}

/// Show one window per page, reusing it if it is open.
///
/// Never built on the calling thread: callers are the tray's menu handler
/// and window commands, and building a WebView2 window inside an event
/// handler or a synchronous command deadlocks on Windows (Tauri's own
/// warning on `WebviewWindowBuilder::build`). That was retest bug 1: a
/// blank Conflicts window, and the whole app frozen once it was closed.
fn open_page(app: &AppHandle, page: &str, query: Option<&str>) {
    let (app, page, query) = (app.clone(), page.to_string(), query.map(str::to_string));
    tauri::async_runtime::spawn_blocking(move || open_page_now(&app, &page, query.as_deref()));
}

/// [`open_page`] on the current thread; only ever off the main thread.
/// The rules (which window, its size) are `arborclone_app::windows`.
fn open_page_now(app: &AppHandle, page: &str, at: Option<&str>) {
    if let Some(p) = arborclone_app::windows::panel_page(page) {
        // The tray panel (D-087): `--open=panel` in tests; `--open=attention`
        // and a click on that notification, on its Needs attention page.
        return crate::panel_gui::show_page(app, p);
    }
    let st = app.state::<Arc<AppState>>().inner().clone();
    // What the service says: the first run, and the size Settings was given.
    let settings = tauri::async_runtime::block_on(st.client.call("settings.get", json!({}))).unwrap_or(Value::Null);
    // The first-run window until a cloud is added: the folder can still be
    // chosen then (retest item 8), as the old wizard did.
    let first_run = settings["first_run"] == true || settings["sync_root_can_change"] == true;
    let kept = settings["ui"]["settings_size"]
        .as_array()
        .and_then(|a| Some((a.first()?.as_f64()?, a.get(1)?.as_f64()?)));
    let Some(spec) = arborclone_app::windows::window_for(page, at, first_run, kept) else {
        tracing::warn!("no window {page:?}");
        return;
    };
    if let Some(w) = app.get_webview_window(spec.label) {
        // Open already: it goes to the place asked for.
        let place = spec.url.split_once('#').map(|(_, p)| p).unwrap_or("");
        let _ = w.eval(format!("window.goTo && window.goTo({})", Value::from(place)));
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
        return;
    }
    let mut b = WebviewWindowBuilder::new(app, spec.label, WebviewUrl::App(spec.url.clone().into()))
        // The pages take the name from here (D-078): `{app}` and `APP`.
        .initialization_script(app_name_script())
        .title(&spec.title)
        .inner_size(spec.width, spec.height)
        .resizable(spec.resizable)
        .maximizable(spec.resizable)
        .center();
    if let Some((w, h)) = spec.min {
        b = b.min_inner_size(w, h);
    }
    match b.build() {
        Ok(_window) => {
            #[cfg(windows)]
            set_window_icons(&_window);
        }
        Err(e) => tracing::warn!("opening {page}: {e}"),
    }
}

/// The drawn icon of each size the window shows (D-085), now and whenever
/// its scaling changes.
#[cfg(windows)]
fn set_window_icons(window: &WebviewWindow) {
    if let Ok(h) = window.hwnd() {
        arborclone_app::window_icon::apply(h.0 as isize);
    }
    let w = window.clone();
    window.on_window_event(move |e| {
        if let tauri::WindowEvent::ScaleFactorChanged { .. } = e {
            if let Ok(h) = w.hwnd() {
                arborclone_app::window_icon::apply(h.0 as isize);
            }
        }
    });
}

/// Run in every window before its page: the product's name, defined once in
/// Rust, for the pages' `{app}` and scripts' `APP` (D-078).
pub(crate) fn app_name_script() -> String {
    format!("window.__APP_NAME__ = {};", serde_json::Value::from(APP_NAME))
}

fn on_menu(app: &AppHandle, id: &str) {
    let st = app.state::<Arc<AppState>>().inner().clone();
    let app2 = app.clone();
    let id = id.to_string();
    match id.as_str() {
        // The right-click menu (D-087).
        "open" => crate::panel_gui::show(app),
        "folder" => {
            tauri::async_runtime::spawn(async move {
                let root = st
                    .client
                    .call("status", json!({}))
                    .await
                    .ok()
                    .and_then(|s| s["sync_root"].as_str().map(str::to_string));
                if let Some(root) = root {
                    if let Err(e) = crate::panel_gui::panel_open_folder(app2, root).await {
                        tracing::warn!("opening the {APP_NAME} folder: {e}");
                    }
                }
            });
        }
        "settings" => open_page(app, "settings", None),
        // Asks first, in the panel (retest item 6, UI batch 2). Signing out
        // of Windows or shutting down never comes through here.
        "quit" => crate::panel_gui::show_at(app, Some(arborclone_app::panel_window::Open::Quit)),
        _ => {
            tauri::async_runtime::spawn(async move {
                let r = match id.as_str() {
                    "pause_all" | "resume_all" => st.client.call(&id, json!({})).await,
                    other => drive_action(&app2, &st, other).await,
                };
                if let Err(e) = r {
                    tracing::warn!("{id}: {e:#}");
                }
                refresh_menu(&app2, &st).await;
            });
        }
    }
}

/// `drive:<id>:<action>` from a drive's submenu.
pub(crate) async fn drive_action(app: &AppHandle, st: &AppState, id: &str) -> anyhow::Result<Value> {
    let mut parts = id.splitn(3, ':');
    let (Some("drive"), Some(n), Some(action)) = (parts.next(), parts.next(), parts.next()) else {
        return Ok(Value::Null);
    };
    let drive_id: i64 = n.parse()?;
    let p = json!({ "drive_id": drive_id });
    match action {
        "open" => {
            let drives = st.client.call("drive.list", json!({})).await?;
            if let Some(f) = drives
                .as_array()
                .and_then(|a| a.iter().find(|d| d["id"] == drive_id))
                .and_then(|d| d["folder"].as_str())
            {
                app.opener().open_path(f, None::<&str>)?;
            }
            Ok(Value::Null)
        }
        "refresh" => st.client.call("sync", p).await,
        "pause" => st.client.call("drive.pause", p).await,
        "resume" => st.client.call("drive.resume", p).await,
        "connect" => arborclone_app::tray::connect_again(&st.client, drive_id).await,
        // The drive's page in Settings, with the question asked.
        "disconnect" | "remove" => {
            open_page(app, "settings", Some(&format!("drive={drive_id}&ask={action}")));
            Ok(Value::Null)
        }
        "details" => {
            open_page(app, "settings", Some(&format!("drive={drive_id}")));
            Ok(Value::Null)
        }
        _ => Ok(Value::Null),
    }
}

/// The tray picture, tooltip and right-click menu from the daemon's status
/// (PLAN.md §6.1); the panel asks for its own view (D-087).
async fn refresh_menu(app: &AppHandle, st: &AppState) {
    let status = st.client.call("status", json!({})).await;
    // In the middle of a move the service starts again, on the new folder
    // (D-101): what is shown stays until it answers.
    {
        let mut moving = st.move_seen.lock().unwrap();
        match &status {
            Ok(s) => *moving = s["move"].is_object().then(std::time::Instant::now),
            Err(_) if moving.is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(60)) => return,
            Err(_) => {}
        }
    }
    let drives = st.client.call("drive.list", json!({})).await.unwrap_or(json!([]));
    // The tooltip's words (D-083).
    let headline = match &status {
        Ok(s) => {
            let state = s["state"].as_str().unwrap_or("");
            let pending = s["pending"].as_i64().unwrap_or(0);
            match state {
                _ if s["move"].is_object() => format!("{APP_NAME} — {}", arborclone_app::move_view::MOVING_TITLE),
                // Bytes moving: what and how far (D-062).
                "Syncing" if s["transfer_line"].is_string() => {
                    format!("{APP_NAME} — {}", s["transfer_line"].as_str().unwrap_or(""))
                }
                "Syncing" => format!(
                    "{APP_NAME} — Syncing {pending} item{}…",
                    if pending == 1 { "" } else { "s" }
                ),
                other => format!("{APP_NAME} — {other}"),
            }
        }
        Err(_) => format!("{APP_NAME} — not running"),
    };
    if let Ok(s) = &status {
        let ui = st
            .client
            .call("settings.get", json!({}))
            .await
            .map(|v| v["ui"].clone())
            .unwrap_or(Value::Null);
        notify_new_trash(app, st, s["trash_latest"].as_i64().unwrap_or(0), &ui);
        let kept = arborclone_app::notify::kept_notice(&s["kept"], &mut st.kept_seen.lock().unwrap());
        if let Some(text) = kept {
            notify(app, &ui, &text, Target::Home);
        }
        if let Ok(a) = st.client.call("attention", json!({})).await {
            let told = st.attention_seen.lock().unwrap().new_items(&a, &ui);
            for title in told {
                notify(app, &ui, &title, Target::Attention);
            }
        }
        // Uploads and downloads that finished since the last look, asked
        // by number so a quick one between two looks is not missed.
        let after = *st.finished_seen.lock().unwrap();
        if let Ok(f) = st.client.call("transfers.finished", json!({ "after": after })).await {
            *st.finished_seen.lock().unwrap() = f["last"].as_u64();
            for body in arborclone_app::notify::transfer_notices(&f["items"], &ui) {
                notify(app, &ui, &body, Target::Activity);
            }
        }
        // A new version (SERVICE-BATCH 3.4): once for each; the service
        // keeps which was told, and gives none with the switch off.
        if let Some(v) = s["update_notice"]["version"].as_str() {
            notify(app, &ui, &format!("{APP_NAME} {v} is available"), Target::About);
            let _ = st.client.call("update.noted", json!({ "version": v })).await;
        }
    }
    // The picture, every time round: the state, and the scaling, which can
    // change without anything else changing (D-083).
    #[cfg(windows)]
    show_tray_picture(
        app,
        st,
        TrayState::for_service(status.as_ref().ok().map(|s| s["state"].as_str().unwrap_or(""))),
    );
    let list = drives.as_array().cloned().unwrap_or_default();
    let set_up = !list.is_empty() && status.as_ref().is_ok_and(|s| s["state"] != "Not set up yet");
    let all_paused = !list.is_empty() && list.iter().all(|d| d["paused"].as_bool().unwrap_or(false));
    let key = format!("{headline}|{set_up}|{all_paused}");
    {
        let mut last = st.menu_key.lock().unwrap();
        if *last == key {
            return;
        }
        *last = key;
    }
    match build_menu(app, set_up, all_paused) {
        Ok(menu) => {
            if let Some(t) = app.tray_by_id(TRAY) {
                let _ = t.set_menu(Some(menu));
                let _ = t.set_tooltip(Some(&tray_tooltip(&headline)));
            }
        }
        Err(e) => tracing::warn!("tray menu: {e}"),
    }
}

/// The tray's first picture, before the service has answered: grey ("not
/// set up"), never "up to date" (D-083). macOS keeps its one icon.
fn first_tray_picture(st: &AppState) -> tauri::Result<Image<'static>> {
    #[cfg(windows)]
    {
        let px = tray_icons::drawn_px_for(tray_icons::current_tray_px());
        *st.tray_shown.lock().unwrap() = Some((TrayState::STARTING, px));
        Image::from_bytes(tray_icons::png(TrayState::STARTING, px))
    }
    #[cfg(not(windows))]
    {
        let _ = st;
        Image::from_bytes(include_bytes!("../icons/32x32.png"))
    }
}

fn first_tray_tooltip() -> String {
    if cfg!(windows) {
        tray_tooltip(&format!("{APP_NAME} — starting…"))
    } else {
        APP_NAME.to_string()
    }
}

/// The tooltip says the status in words (D-083); Windows keeps 127
/// characters of it.
fn tray_tooltip(headline: &str) -> String {
    if cfg!(windows) {
        tray_icons::tooltip(headline)
    } else {
        headline.to_string()
    }
}

/// Show the picture for `state` at the size the notification area uses now,
/// if it is not the one shown already (D-083).
#[cfg(windows)]
fn show_tray_picture(app: &AppHandle, st: &AppState, state: TrayState) {
    let px = tray_icons::drawn_px_for(tray_icons::current_tray_px());
    let mut shown = st.tray_shown.lock().unwrap();
    if *shown == Some((state, px)) {
        return;
    }
    let Some(tray) = app.tray_by_id(TRAY) else { return };
    match Image::from_bytes(tray_icons::png(state, px)).and_then(|img| tray.set_icon(Some(img))) {
        Ok(()) => {
            tracing::info!("tray picture: {} at {px} px", state.name());
            *shown = Some((state, px));
        }
        Err(e) => tracing::warn!("tray picture {} at {px} px: {e}", state.name()),
    }
}

/// A notification: Arborclone's name, `body`, and Windows' sound unless
/// Settings turned it off. It carries its page (SERVICE-BATCH 3.3), which a
/// click opens whether Arborclone is still running or not.
#[cfg(windows)]
fn notify(app: &AppHandle, ui: &Value, body: &str, target: Target) {
    use arborclone_app::toast;
    let sound = arborclone_app::notify::sound_for(ui);
    if installed() {
        // The click comes back through the class served at start.
        if let Err(e) = toast::show(toast::APP_USER_MODEL_ID, &toast::toast_xml(body, target, sound)) {
            tracing::warn!("a notification: {e:?}");
        }
        return;
    }
    // A build run from target\ has no identity registered and borrows
    // PowerShell's, as the notification plugin does; its click is taken
    // here while it runs.
    use std::str::FromStr;
    use tauri_winrt_notification::{Duration, Sound, Toast};
    let app2 = app.clone();
    let shown = Toast::new(Toast::POWERSHELL_APP_ID)
        .title(APP_NAME)
        .text1("")
        .text2(body)
        .sound(sound.and_then(|s| Sound::from_str(s).ok()))
        .duration(Duration::Short)
        .on_activated(move |_| {
            open_target(&app2, target);
            Ok(())
        })
        .show();
    if let Err(e) = shown {
        tracing::warn!("a notification: {e:?}");
    }
}

#[cfg(not(windows))]
fn notify(app: &AppHandle, ui: &Value, body: &str, _target: Target) {
    use tauri_plugin_notification::NotificationExt;
    let mut n = app.notification().builder().title(APP_NAME).body(body);
    if let Some(sound) = arborclone_app::notify::sound_for(ui) {
        n = n.sound(sound);
    }
    if let Err(e) = n.show() {
        tracing::warn!("a notification: {e}");
    }
}

/// Where a click on a notification goes: the panel at its page or tab, or
/// Settings > About for a new version. Only Windows hands Arborclone the
/// click; the other systems' notifications have no such call.
#[cfg(windows)]
fn open_target(app: &AppHandle, target: Target) {
    match target {
        Target::About => open_page(app, "settings", Some("about")),
        t => crate::panel_gui::show_page(app, t.word()),
    }
}

/// For tests (never in a released build): a click that comes as early as
/// one can, before the service and the panel's page are there. The value
/// is a notification's word, `tray` for the tray icon, or `quit` for the
/// tray menu's Quit; each goes the way the real click goes.
#[cfg(windows)]
fn click_at_start(app: &AppHandle) {
    let Some(what) = arborclone_core::dev_env("ARBORCLONE_CLICK_AT_START") else {
        return;
    };
    match what.as_str() {
        "quit" => on_menu(app, "quit"),
        "tray" => {
            // As if the icon sat in the corner by the clock.
            let at = arborclone_app::panel_window::Rect { x: 0, y: 0, w: 1, h: 1 };
            crate::panel_gui::on_click(app, at);
        }
        word => {
            if let Some(t) = arborclone_app::toast::target_for(word) {
                open_target(app, t);
            }
        }
    }
}

/// An installed copy: a build for users, not run from `target\` (which has
/// no identity of its own with Windows).
#[cfg(windows)]
fn installed() -> bool {
    if !arborclone_core::DISTRIBUTION {
        return false;
    }
    let dir = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|p| p.to_path_buf()));
    !dir.is_some_and(|d| d.ends_with(r"target\debug") || d.ends_with(r"target\release"))
}

/// At each start of an installed copy (SERVICE-BATCH 3.3): serve the class
/// a notification click comes through, register it for the person (the
/// installer did too; a moved install is followed) and name it on the Start
/// menu shortcut. A failure costs only clicks from the notification centre.
#[cfg(windows)]
fn take_notification_clicks(app: &AppHandle) {
    use arborclone_app::toast;
    if !installed() {
        return;
    }
    let a = app.clone();
    if let Err(e) = toast::serve(toast::ACTIVATOR_CLSID, move |t| open_target(&a, t)) {
        tracing::warn!("taking notification clicks: {e:#}");
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Err(e) = toast::register(&toast::clsid_text(), &exe, toast::APP_USER_MODEL_ID) {
            tracing::warn!("registering notification clicks: {e:#}");
        }
    }
    for lnk in start_menu_shortcuts() {
        if let Err(e) = toast::set_shortcut_activator(&lnk, toast::ACTIVATOR_CLSID) {
            tracing::debug!("{}: {e:#}", lnk.display());
        }
    }
}

/// The Start menu shortcuts Tauri's installer makes, for this person or
/// for everyone.
#[cfg(windows)]
fn start_menu_shortcuts() -> Vec<std::path::PathBuf> {
    let name = format!("{APP_NAME}.lnk");
    ["APPDATA", "ProgramData"]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(|b| std::path::PathBuf::from(b).join(r"Microsoft\Windows\Start Menu\Programs"))
        .flat_map(|p| [p.join(&name), p.join(APP_NAME).join(&name)])
        .filter(|p| p.is_file())
        .collect()
}

/// Settings > Notifications > Try it.
#[tauri::command]
async fn notify_test(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    let ui = state
        .client
        .call("settings.get", json!({}))
        .await
        .map(|v| v["ui"].clone())
        .unwrap_or(Value::Null);
    notify(
        &app,
        &ui,
        &format!("This is how {APP_NAME} tells you something."),
        Target::Home,
    );
    Ok(())
}

/// The room on the drive of `path` (the wizard's Folder step).
#[tauri::command]
fn free_space(path: String) -> Option<u64> {
    arborclone_app::disk::free_bytes(std::path::Path::new(&path))
}

fn notify_new_trash(app: &AppHandle, st: &AppState, latest: i64, ui: &Value) {
    let mut seen = st.trash_seen.lock().unwrap();
    let next = latest.max(seen.unwrap_or(0));
    let before = seen.replace(next);
    if let Some(b) = before {
        if latest > b {
            drop(seen);
            notify(
                app,
                ui,
                &format!(
                    "Moved to {}. Nothing has been deleted from the cloud.",
                    arborclone_core::trash_name()
                ),
                Target::Trash,
            );
        }
    }
}

/// The tray icon's right-click menu (D-087), from
/// `arborclone_app::panel_window::tray_menu`.
fn build_menu(app: &AppHandle, set_up: bool, all_paused: bool) -> tauri::Result<Menu<tauri::Wry>> {
    let mut m = MenuBuilder::new(app);
    for (i, e) in arborclone_app::panel_window::tray_menu(set_up, all_paused)
        .into_iter()
        .enumerate()
    {
        // Open Arborclone and its folder, then Pause all, then the rest.
        if i == 2 || i == 3 {
            m = m.separator();
        }
        m = m.item(&MenuItem::with_id(app, e.id, e.label, e.enabled, None::<&str>)?);
    }
    m.build()
}

// ---------------------------------------------------------------- commands

#[tauri::command]
async fn rpc(state: State<'_, Arc<AppState>>, method: String, params: Option<Value>) -> Result<Value, String> {
    state
        .client
        .ui_call(&method, params.unwrap_or(json!({})))
        .await
        .map_err(|e| arborclone_app::window_error(&e))
}

/// Sign in to a service; the sign-in page, if any, opens in the browser and
/// is also sent to the window ("signin-url") so it can offer a link. The
/// window connects the drive afterwards (whole cloud or one folder).
#[tauri::command]
async fn sign_in(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, Arc<AppState>>,
    params: Value,
) -> Result<Value, String> {
    browser_sign_in(app, window, state, params, false).await
}

/// Sign in again for a connected cloud (What needs attention, D-056):
/// the same browser sign-in; the cloud's folder carries on afterwards.
#[tauri::command]
async fn sign_in_again(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, Arc<AppState>>,
    params: Value,
) -> Result<Value, String> {
    browser_sign_in(app, window, state, params, true).await
}

async fn browser_sign_in(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, Arc<AppState>>,
    params: Value,
    again: bool,
) -> Result<Value, String> {
    let no_browser = arborclone_core::dev_env_os("ARBORCLONE_NO_BROWSER").is_some();
    let (app2, window2) = (app.clone(), window.clone());
    let mut on_browser = move |url: String| {
        let _ = window.emit("signin-url", url.clone());
        if !no_browser {
            let _ = app.opener().open_url(url, None::<&str>);
        }
    };
    let r = if again {
        state.client.sign_in_again(params, &mut on_browser).await
    } else {
        state.client.sign_in(params, &mut on_browser).await
    }
    .map_err(|e| format!("{e:#}"));
    // Back from the browser: bring the wizard to the front (the owner's
    // decision, 29 Nov). Windows lets a background app only flash its
    // taskbar button, so it goes on top for a moment as well.
    if let Some(w) = app2.get_webview_window(window2.label()) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_always_on_top(true);
        let _ = w.set_focus();
        let _ = w.set_always_on_top(false);
        // Windows refuses to bring a background program's window forward
        // (finding 6 of the 4 Dec retest: the wizard stayed behind the
        // browser); joining the input of the window in front lets it.
        #[cfg(windows)]
        {
            let w2 = w.clone();
            let _ = app2.run_on_main_thread(move || force_foreground(&w2));
        }
        tracing::info!(
            "sign-in finished ({}); the window is brought to the front",
            if r.is_ok() { "signed in" } else { "not signed in" }
        );
    }
    r
}

/// Whether to write the start-at-sign-in entry at start: on by default for
/// a new install (finding 10), and rewritten when it is on so it points at
/// this copy of the program. Off stays off.
fn autostart_entry_wanted(new_install: bool, enabled: bool, kept: Option<bool>) -> bool {
    match kept {
        Some(on) => on,
        None => new_install || enabled,
    }
}

/// Bring `w` in front of the window that has the keyboard (the browser,
/// after a sign-in): Windows allows `SetForegroundWindow` to a thread that
/// shares the foreground thread's input for the moment.
#[cfg(windows)]
pub(crate) fn force_foreground(w: &WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
    use windows::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, SetForegroundWindow, ShowWindow, SW_RESTORE,
    };
    let Ok(h) = w.hwnd() else { return };
    let hwnd = HWND(h.0 as _);
    unsafe {
        let fg = GetForegroundWindow();
        if fg == hwnd {
            return;
        }
        let fg_thread = GetWindowThreadProcessId(fg, None);
        let me = GetCurrentThreadId();
        let attached = fg_thread != 0
            && fg_thread != me
            && windows::Win32::System::Threading::AttachThreadInput(me, fg_thread, true).as_bool();
        let _ = ShowWindow(hwnd, SW_RESTORE);
        let _ = BringWindowToTop(hwnd);
        let ok = SetForegroundWindow(hwnd).as_bool();
        let _ = SetFocus(Some(hwnd));
        if attached {
            let _ = windows::Win32::System::Threading::AttachThreadInput(me, fg_thread, false);
        }
        tracing::info!(
            "bringing the window to the front: {}",
            if ok { "done" } else { "Windows refused" }
        );
    }
}

#[tauri::command]
fn open_path(app: AppHandle, path: String) -> Result<(), String> {
    // Tests drive the windows without Explorer popping up.
    if arborclone_core::dev_env_os("ARBORCLONE_NO_OPEN").is_some() {
        return Ok(());
    }
    app.opener().open_path(path, None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
fn reveal_path(app: AppHandle, path: String) -> Result<(), String> {
    if arborclone_core::dev_env_os("ARBORCLONE_NO_OPEN").is_some() {
        return Ok(());
    }
    app.opener().reveal_item_in_dir(path).map_err(|e| e.to_string())
}

#[tauri::command]
fn open_url(app: AppHandle, url: String) -> Result<(), String> {
    if !url.starts_with("https://") {
        return Err("only https links open from here".into());
    }
    if arborclone_core::dev_env_os("ARBORCLONE_NO_OPEN").is_some() {
        return Ok(());
    }
    app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
fn autostart_get(app: AppHandle) -> Result<bool, String> {
    app.autolaunch().is_enabled().map_err(|e| e.to_string())
}

#[tauri::command]
fn autostart_set(app: AppHandle, on: bool) -> Result<bool, String> {
    let al = app.autolaunch();
    if on { al.enable() } else { al.disable() }.map_err(|e| e.to_string())?;
    al.is_enabled().map_err(|e| e.to_string())
}

/// "Quit" in the Quit window: stop the service, then the app.
#[tauri::command]
async fn quit_app(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    state.quitting.store(true, Ordering::SeqCst);
    daemon::stop(&state.client).await;
    app.exit(0);
    Ok(())
}

/// Windows' own folder picker (the wizard's first-run step, item 8).
/// `None` when the user cancels it.
#[tauri::command]
async fn pick_folder(app: AppHandle, start: Option<String>) -> Option<String> {
    use tauri_plugin_dialog::DialogExt;
    // Tests (never in a distributed build): the folder "picked" is the text
    // of this file, so WebDriver can drive the Folder step.
    if let Some(f) = arborclone_core::dev_env_os("ARBORCLONE_PICK_FOLDER") {
        return std::fs::read_to_string(f).ok().map(|s| s.trim().to_string());
    }
    let mut d = app
        .dialog()
        .file()
        .set_title(format!("Where should the {APP_NAME} folder be?"));
    if let Some(dir) = start
        .map(std::path::PathBuf::from)
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
    {
        d = d.set_directory(dir);
    }
    tauri::async_runtime::spawn_blocking(move || d.blocking_pick_folder())
        .await
        .ok()
        .flatten()
        .and_then(|p| p.into_path().ok())
        .map(|p| p.display().to_string())
}

/// Windows' own save dialog, for a report (SERVICE-BATCH 1.7). `None`
/// when the person cancels it.
#[tauri::command]
async fn pick_save_file(app: AppHandle, name: String) -> Option<String> {
    use tauri_plugin_dialog::DialogExt;
    // Tests (never in a distributed build): saved to this path.
    if let Some(f) = arborclone_core::dev_env_os("ARBORCLONE_SAVE_FILE") {
        return Some(std::path::PathBuf::from(f).display().to_string());
    }
    let mut d = app
        .dialog()
        .file()
        .set_title("Save a report for troubleshooting")
        .set_file_name(name)
        .add_filter("Zip file", &["zip"]);
    if let Some(dir) = dirs::download_dir().or_else(dirs::document_dir) {
        d = d.set_directory(dir);
    }
    tauri::async_runtime::spawn_blocking(move || d.blocking_save_file())
        .await
        .ok()
        .flatten()
        .and_then(|p| p.into_path().ok())
        .map(|p| p.display().to_string())
}

/// After a new Arborclone folder was chosen: the service moves onto it by
/// itself, in the same process (D-039). Wait until it answers from there.
/// The error, if any, is in plain words for the window.
#[tauri::command]
async fn wait_service(state: State<'_, Arc<AppState>>, path: String) -> Result<(), String> {
    arborclone_app::daemon::wait_for_folder(&state.client, &path).await
}

// Async, so neither runs on the main thread inside WebView2's callback.
/// `section`: where Settings opens ("cloud", "drive=3&ask=remove").
#[tauri::command]
async fn open_window(app: AppHandle, page: String, section: Option<String>) {
    open_page(&app, &page, section.as_deref());
}

#[tauri::command]
async fn close_self(window: WebviewWindow) {
    let _ = window.close();
}

/// ARBORCLONE_ADVANCED=1 also offers rclone's wrapper services (alias, crypt,
/// union...) in the wizard: the start of advanced mode (§6.4).
#[tauri::command]
fn advanced_mode() -> bool {
    arborclone_core::dev_env("ARBORCLONE_ADVANCED").as_deref() == Some("1")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_at_sign_in_is_on_for_new_installs_and_off_stays_off() {
        assert!(
            autostart_entry_wanted(true, false, None),
            "a new install starts at sign-in"
        );
        assert!(
            autostart_entry_wanted(false, true, None),
            "kept on, pointing at this copy"
        );
        assert!(!autostart_entry_wanted(false, false, None), "turned off stays off");
    }

    /// After an uninstall that kept the settings, the uninstaller has
    /// removed the entry: the choice the uninstall recorded decides
    /// (reinstall check of the alpha.3 upgrade round, 13 Dec).
    #[test]
    fn start_at_sign_in_after_installing_again_is_as_it_was() {
        assert!(autostart_entry_wanted(false, false, Some(true)), "was on: on again");
        assert!(!autostart_entry_wanted(false, false, Some(false)), "was off: stays off");
    }
}

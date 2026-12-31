//! The Arborclone tray / menu bar app (PLAN.md §6). The windows are thin
//! views over the daemon's JSON-RPC; this library is the part that does not
//! need a GUI, so tests can drive exactly what the windows call:
//!
//! - [`Client`]: the daemon connection, limited to the methods the UI uses;
//! - [`daemon`]: start the background service when the app starts, stop it
//!   on Quit.

pub mod daemon;
pub mod disk;
pub mod move_view;
pub mod notify;
pub mod panel;
pub mod panel_window;
pub mod pending;
pub mod toast;
pub mod tray;
pub mod tray_icons;
pub mod uninstall;
#[cfg(windows)]
pub mod window_icon;
pub mod windows;

use anyhow::{bail, Result};
use arborclone_core::APP_NAME;
use serde_json::Value;

/// The name this build uses with Windows where names must differ between
/// programs (the startup entry): a developer build is not the installed
/// copy, and must not write or remove its entries (D-097).
pub fn own_name(distribution: bool) -> String {
    if distribution {
        APP_NAME.to_string()
    } else {
        format!("{APP_NAME} (developer build)")
    }
}

/// The app's identifier for this build, from the one in `tauri.conf.json`.
pub fn own_identifier(configured: &str, distribution: bool) -> String {
    if distribution {
        configured.to_string()
    } else {
        format!("{configured}.dev")
    }
}

/// The RPC methods windows may call. Anything else (e.g. `shutdown`, which
/// only the app's Quit uses) is refused, so the web view cannot reach it.
pub const UI_METHODS: &[&str] = &[
    "status",
    "drive.list",
    "location.check",
    "location.set",
    // Moving it to another place (D-101).
    "location.move_check",
    "location.move",
    "location.move_cancel",
    "location.move_retry",
    "location.move_seen",
    // The Arborclone folder is missing (D-092).
    "folder.retry",
    "folder.start_new",
    "drive.services",
    "drive.service_options",
    "drive.suggest_name",
    "drive.cancel_signin",
    "drive.accounts",
    "drive.folders",
    "drive.check_folder",
    "drive.connect",
    "drive.remove",
    "drive.remove_preview",
    "drive.remove_for_good",
    "drive.emptied_ok",
    "drive.pause",
    "drive.resume",
    "drive.rename",
    "drive.bring_in_candidates",
    "drive.bring_in",
    "drive.about",
    "drive.set_interval",
    "report.save",
    "drive.web_url",
    // The panel's search (SERVICE-BATCH 3.1).
    "search",
    "search.place",
    // The panel's menus (D-114).
    "item.actions",
    "item.download",
    "item.free",
    "trash.web_url",
    // The new-version check (SERVICE-BATCH 3.4).
    "update.check",
    "update.noted",
    // The update card (docs/plans/updater.md); nothing without a click.
    "update.install",
    "update.cancel",
    "update.later",
    "transfers.finished",
    "pause_all",
    "resume_all",
    "sync",
    "trash.list",
    "trash.question",
    "trash.restore",
    "trash.put_back",
    "trash.leave",
    "trash.empty",
    "conflicts.list",
    "conflicts.resolve",
    "activity",
    "transfers",
    "unsyncable",
    "settings.get",
    "settings.set",
    "attention",
    "attention.retry",
    "attention.dismiss",
    "attention.dismiss_all",
];

/// An error as a window shows it. The service not answering is said in
/// plain words: no pipe names, log paths or commands in the default UI
/// (PLAN.md section 6.4, retest item 2).
pub fn window_error(e: &anyhow::Error) -> String {
    if arborclone_daemon::rpc::is_not_running(e) {
        arborclone_daemon::rpc::NOT_RUNNING_TEXT.to_string()
    } else {
        format!("{e:#}")
    }
}

/// A connection to the daemon (socket path or pipe name).
#[derive(Debug, Clone)]
pub struct Client {
    pub socket: String,
}

impl Client {
    pub fn new(socket: impl Into<String>) -> Self {
        Self { socket: socket.into() }
    }

    /// The daemon's address from the same environment it reads.
    pub fn from_env() -> Self {
        Self::new(arborclone_daemon::Config::from_env().socket)
    }

    /// Any method (the app itself).
    pub async fn call(&self, method: &str, params: Value) -> Result<Value> {
        arborclone_daemon::rpc::call(&self.socket, method, params, &mut |_| {}).await
    }

    /// A method a window asked for.
    pub async fn ui_call(&self, method: &str, params: Value) -> Result<Value> {
        if !UI_METHODS.contains(&method) {
            bail!("{method} is not available to windows");
        }
        self.call(method, params).await
    }

    /// Add a cloud drive in one step (sign in, then connect). `on_browser`
    /// gets the sign-in page to open for services that sign in in the browser.
    pub async fn add_drive(&self, params: Value, on_browser: &mut (dyn FnMut(String) + Send)) -> Result<Value> {
        self.with_browser("drive.add", params, on_browser).await
    }

    /// Sign in only (the wizard): returns `{"remote": ...}`; the window then
    /// connects the whole cloud or one folder with `drive.connect` (D-034).
    pub async fn sign_in(&self, params: Value, on_browser: &mut (dyn FnMut(String) + Send)) -> Result<Value> {
        self.with_browser("drive.sign_in", params, on_browser).await
    }

    /// Sign in again for a connected cloud whose sign-in is no longer
    /// accepted (the button in What needs attention, D-056).
    pub async fn sign_in_again(&self, params: Value, on_browser: &mut (dyn FnMut(String) + Send)) -> Result<Value> {
        self.with_browser("drive.sign_in_again", params, on_browser).await
    }

    async fn with_browser(
        &self,
        method: &str,
        params: Value,
        on_browser: &mut (dyn FnMut(String) + Send),
    ) -> Result<Value> {
        arborclone_daemon::rpc::call(&self.socket, method, params, &mut |ev| {
            if let Some(url) = ev.get("open_browser").and_then(Value::as_str) {
                on_browser(url.to_string());
            }
        })
        .await
    }
}

#[cfg(test)]
mod own_names {
    use super::*;

    /// The names an installed copy uses with Windows are never a developer
    /// build's (D-097): the startup entry, the lock that allows one running
    /// copy and the windows' data folder.
    #[test]
    fn a_developer_build_is_another_program_to_windows() {
        let installed = toast::APP_USER_MODEL_ID;
        assert_eq!(own_name(true), APP_NAME);
        assert_eq!(own_identifier(installed, true), installed);
        assert_ne!(own_name(false), APP_NAME);
        assert_ne!(own_identifier(installed, false), installed);
        // As scripts/desktop-run-lib.ps1 knows them, to clean them up.
        assert!(own_name(false).ends_with("(developer build)"));
        assert!(own_identifier(installed, false).ends_with(".desktop.dev"));
    }
}

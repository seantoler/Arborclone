//! `Arborclone`: the tray / menu bar app (PLAN.md §6).
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(any(windows, target_os = "macos"))]
mod gui;
#[cfg(any(windows, target_os = "macos"))]
mod panel_gui;

/// Take over from the previous name (D-078) before anything opens the
/// data folder; a no-op once done, and in developer builds. `false` when
/// it failed: the person is told, and nothing may start, since running on
/// without the moved data would look like a first run.
fn take_over(rt: &tokio::runtime::Runtime, tell: bool) -> bool {
    match rt.block_on(arborclone_daemon::take_over::take_over_if_installed()) {
        Ok(Some(r)) => {
            r.log();
            true
        }
        Ok(None) => true,
        Err(e) => {
            tracing::error!("taking over from {}: {e:#}", arborclone_core::PREVIOUS_APP_NAME);
            if tell {
                arborclone_app::uninstall::tell_titled(
                    arborclone_core::APP_NAME,
                    &format!(
                        "{app} could not move {old}'s settings and sync history, so it has not started. \
                         Nothing was changed: {old}'s data is where it was.\n\n{e:#}\n\n\
                         Close any window that shows files from %LOCALAPPDATA%\\{old}, then start {app} again.",
                        app = arborclone_core::APP_NAME,
                        old = arborclone_core::PREVIOUS_APP_NAME
                    ),
                );
            }
            false
        }
    }
}

/// A developer build without names of its own stops here, before it
/// touches anything of the installed copy (D-097).
fn keep_to_own_names(config: &arborclone_daemon::Config) {
    if let Err(e) = arborclone_daemon::installed::check(config) {
        eprintln!("{e:#}");
        std::process::exit(2);
    }
}

/// Run the installer that the service has checked, look at what is there
/// afterward and start the app again.
#[cfg(windows)]
fn finish_update(folder: &std::path::Path) -> i32 {
    use arborclone_daemon::update::{job, windows};
    if !arborclone_core::DISTRIBUTION {
        eprintln!("Only an installed copy updates itself.");
        return 2;
    }
    arborclone_daemon::init_logging();
    arborclone_daemon::log_update_to_files(&arborclone_daemon::Config::from_env().state_dir.join("logs"));
    let machine = windows::Windows {
        publisher: windows::Publisher::ours(),
    };
    match job::help(folder, &machine, env!("CARGO_PKG_VERSION")) {
        Ok(_) => 0,
        Err(e) => {
            tracing::error!("the update's helper: {e:#}");
            1
        }
    }
}

fn main() {
    // The installer runs `Arborclone --take-over` once the program files
    // are in place (D-078).
    if std::env::args().any(|a| a == "--take-over") {
        arborclone_daemon::init_logging();
        let rt = tokio::runtime::Runtime::new().expect("starting the take-over runtime");
        std::process::exit(if take_over(&rt, false) { 0 } else { 1 });
    }
    // The installer, for everyone, right after that (D-102).
    #[cfg(windows)]
    if std::env::args().any(|a| a == "--keep-program-files") {
        arborclone_daemon::init_logging();
        std::process::exit(match arborclone_app::pending::keep_program_files() {
            Ok(n) => {
                tracing::info!("{n} program file(s) will not be removed at the restart after all");
                0
            }
            Err(e) => {
                tracing::error!("looking at what Windows removes at the restart: {e:#}");
                1
            }
        });
    }
    // The update's helper, a copy of this program (docs/plans/updater.md).
    // Only an installed copy updates itself, so no other build has it.
    #[cfg(windows)]
    if let Some(folder) = std::env::args_os()
        .skip_while(|a| a != arborclone_daemon::update::HELPER_ARG)
        .nth(1)
    {
        std::process::exit(finish_update(std::path::Path::new(&folder)));
    }
    // The app starts its background service as `Arborclone --service`.
    if std::env::args().any(|a| a == "--service") {
        arborclone_daemon::init_logging();
        let rt = tokio::runtime::Runtime::new().expect("starting the service runtime");
        if !take_over(&rt, false) {
            std::process::exit(1);
        }
        if let Err(e) = rt.block_on(arborclone_daemon::run_from_env()) {
            tracing::error!("{e:#}");
            std::process::exit(1);
        }
        return;
    }
    // The Windows uninstaller runs `Arborclone --uninstall` first (D-036),
    // with `--delete-data` when its box is ticked and `--all-users` for the
    // copy installed for everyone (D-044).
    if std::env::args().any(|a| a == "--uninstall") {
        arborclone_daemon::init_logging();
        let config = arborclone_daemon::Config::from_env();
        keep_to_own_names(&config);
        let opts = arborclone_app::uninstall::Options::from_args(std::env::args());
        let rt = tokio::runtime::Runtime::new().expect("starting the uninstall runtime");
        let out = rt.block_on(arborclone_app::uninstall::run(&config, opts));
        tracing::info!("uninstall: {out:?}");
        if out.refused {
            if let Some(m) = &out.message {
                if !std::env::args().any(|a| a == "--quiet") {
                    arborclone_app::uninstall::tell(m);
                }
            }
            std::process::exit(arborclone_app::uninstall::REFUSED);
        }
        // The notification class registered for this person (SERVICE-BATCH
        // 3.3); an update keeps it (the installer then skips this step). A
        // developer build never registers one, so what is there belongs to
        // the installed copy (D-097).
        #[cfg(windows)]
        if arborclone_core::DISTRIBUTION {
            if let Err(e) = arborclone_app::toast::unregister(
                &arborclone_app::toast::clsid_text(),
                arborclone_app::toast::APP_USER_MODEL_ID,
            ) {
                tracing::warn!("removing the notification registration: {e:#}");
            }
        }
        // What needs the person's attention, said plainly; never in a
        // silent uninstall.
        if let Some(m) = &out.message {
            if !std::env::args().any(|a| a == "--quiet") {
                arborclone_app::uninstall::tell(m);
            }
        }
        return;
    }
    #[cfg(any(windows, target_os = "macos"))]
    {
        keep_to_own_names(&arborclone_daemon::Config::from_env());
        let rt = tokio::runtime::Runtime::new().expect("starting the take-over runtime");
        if !take_over(&rt, true) {
            std::process::exit(1);
        }
        drop(rt);
        gui::run();
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        eprintln!(
            "The {} app runs on Windows and macOS. Use arborclonectl here.",
            arborclone_core::APP_NAME
        );
        std::process::exit(2);
    }
}

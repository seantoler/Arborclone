//! `Arborclone --uninstall [--delete-data] [--all-users]`: what the Windows
//! uninstaller runs before it removes the program files (D-036, D-044). It
//! never starts rclone, so it cannot write to or delete anything in a cloud.
//!
//! 1. Stop the running service, if any (the tray app is closed by the
//!    uninstaller itself).
//! 2. Release the Arborclone folder Windows has registered for the person
//!    running it: files with content on this computer stay as ordinary
//!    files, cloud-only placeholders go, and the registration is removed.
//!    Only a registered folder is ever touched (finding 3 of the 4 Dec
//!    retest).
//! 3. `--all-users` (an install for everyone, run as administrator): the
//!    same for every other person's registered folder, as administrator.
//!    What could not be done is said plainly.
//! 4. Arborclone's own data (settings, database, logs) is kept, so a later
//!    install carries on with the same drives, unless `--delete-data`
//!    (the uninstaller's checkbox) asks to delete it (finding 1). The
//!    Recovered folder is always kept.
//!
//! Arborclone's sign-ins are in its own rclone file, in its data (D-090):
//! kept with it, and deleted with it by `--delete-data`. The person's own
//! rclone file, and the backup the sign-ins move made of it, are never
//! touched.

use arborclone_core::APP_NAME;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::Client;

/// What the uninstaller asked for.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    /// The uninstaller's "Also delete settings and sync
    /// history" box was ticked.
    pub delete_data: bool,
    /// The copy installed for everyone is being removed (as administrator).
    pub all_users: bool,
}

impl Options {
    pub fn from_args(args: impl IntoIterator<Item = String>) -> Self {
        let mut o = Self::default();
        for a in args {
            match a.as_str() {
                "--delete-data" => o.delete_data = true,
                "--all-users" => o.all_users = true,
                _ => {}
            }
        }
        o
    }
}

/// What `--uninstall` ends with when nothing was uninstalled: the
/// uninstaller stops (installer-hooks.nsh).
pub const REFUSED: i32 = 3;

/// What was done, for the uninstall log and tests.
#[derive(Debug, Default)]
pub struct Outcome {
    pub service_stopped: bool,
    /// Programs still running from the install folder that were stopped
    /// (another person's Arborclone and its rclone, in an uninstall of the
    /// copy for everyone).
    pub programs_stopped: Vec<String>,
    /// The folder released for the person running the uninstall.
    pub released: Option<PathBuf>,
    pub files_kept: usize,
    pub placeholders_removed: usize,
    /// Other people's folders released as administrator.
    pub others_released: Vec<PathBuf>,
    pub data_deleted: bool,
    /// Drives a later install connects again (data kept).
    pub drives_to_resume: usize,
    pub problems: Vec<String>,
    /// The folder is being moved: nothing was done, and the uninstaller
    /// stops ([`REFUSED`]).
    pub refused: bool,
    /// Plain words for the person, if something needs their attention.
    pub message: Option<String>,
}

/// What a later install needs from an uninstall that keeps Arborclone's
/// data: whether Arborclone started at sign-in (`start_at_sign_in`, when
/// known), and that dismissed items stay dismissed.
pub fn keep_for_reinstall(state_dir: &Path, start_at_sign_in: Option<bool>) -> anyhow::Result<()> {
    let db_path = state_dir.join("state.db");
    if !db_path.exists() {
        return Ok(());
    }
    let db = arborclone_core::db::Db::open(&db_path)?;
    if let Some(on) = start_at_sign_in {
        db.set_setting(
            arborclone_core::engine::drives::START_AT_SIGN_IN_KEPT,
            if on { "on" } else { "off" },
        )?;
    }
    arborclone_daemon::attention::keep_over_reinstall_in(&db)?;
    Ok(())
}

/// Whether Arborclone starts at sign-in for the person running the
/// uninstall: its value in HKCU's Run key, which the uninstaller removes
/// right after this program ends. Read only.
#[cfg(windows)]
fn starts_at_sign_in() -> Option<bool> {
    use windows::core::HSTRING;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(r"Software\Microsoft\Windows\CurrentVersion\Run"),
            &HSTRING::from(arborclone_core::APP_NAME),
            RRF_RT_REG_SZ,
            None,
            None,
            None,
        )
    };
    Some(r.is_ok())
}

#[cfg(not(windows))]
fn starts_at_sign_in() -> Option<bool> {
    None
}

/// Run the uninstall steps. Never fails: the uninstaller goes on regardless,
/// and anything that went wrong is in `problems` (and the returned text).
pub async fn run(config: &arborclone_daemon::Config, opts: Options) -> Outcome {
    let mut out = Outcome::default();
    if let Err(e) = arborclone_daemon::installed::check(config) {
        out.problems.push(format!("{e:#}"));
        return out;
    }
    tracing::info!("uninstall: starting ({opts:?})");
    let client = Client::new(config.socket.clone());
    // A move of the folder is finished or cancelled first (D-101).
    if matches!(client.call("status", serde_json::json!({})).await, Ok(s) if !s["move"].is_null()) {
        tracing::warn!("uninstall: refused, the {APP_NAME} folder is being moved");
        out.refused = true;
        out.message = Some(format!(
            "The {APP_NAME} folder is being moved. Wait until that is done, or cancel the move in Settings, then uninstall {APP_NAME}.\n\nNothing was removed."
        ));
        return out;
    }
    if crate::daemon::is_running(&client).await {
        crate::daemon::stop(&client).await;
        let t = Instant::now();
        while crate::daemon::is_running(&client).await && t.elapsed() < Duration::from_secs(20) {
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        out.service_stopped = !crate::daemon::is_running(&client).await;
        if !out.service_stopped {
            out.problems
                .push(format!("the {} service did not stop", arborclone_core::APP_NAME));
        }
        // Let the process exit and Windows drop its connection to the folder.
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    // Whatever still runs from the install folder is stopped now, and has
    // exited before anything is released or deleted (N6 of the 6 Dec
    // retest): the service of another person who uses this copy, which
    // the request above cannot reach, and every rclone.
    if let Some(dir) = program_dir() {
        stop_programs(&dir, &mut out);
    }
    release_own(config, opts, &mut out).await;
    if opts.all_users {
        release_others(config, opts, &mut out);
    }
    if opts.delete_data {
        // The service stops answering before its process has exited and
        // let go of the database: retry while files are still in use.
        let t = Instant::now();
        loop {
            let mut problems = Vec::new();
            clean_state_dir(&config.state_dir, &mut problems);
            remove_if_empty(&config.state_dir);
            // The previous name's data, kept after the move (D-078).
            for k in config
                .state_dir
                .parent()
                .map(arborclone_core::previous::kept_dirs)
                .unwrap_or_default()
            {
                clean_state_dir(&k, &mut problems);
                remove_if_empty(&k);
            }
            if problems.is_empty() || t.elapsed() > Duration::from_secs(30) {
                out.data_deleted = problems.is_empty();
                out.problems.extend(problems);
                break;
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        tracing::info!(
            "uninstall: {APP_NAME}'s settings and sync history deleted: {}",
            out.data_deleted
        );
    } else {
        if let Err(e) = keep_for_reinstall(&config.state_dir, starts_at_sign_in()) {
            out.problems
                .push(format!("keeping settings for the next install: {e:#}"));
        }
        tracing::info!(
            "uninstall: {APP_NAME}'s settings and sync history kept in {}",
            config.state_dir.display()
        );
    }
    let text = format!("{out:#?}\n");
    // The uninstaller hides this program's output: leave a log where a
    // person can find it, and with the kept data.
    let _ = std::fs::write(
        std::env::temp_dir().join(format!(
            "{} uninstall.log",
            crate::own_name(arborclone_core::DISTRIBUTION)
        )),
        &text,
    );
    if !out.data_deleted && config.state_dir.is_dir() {
        let logs = config.state_dir.join("logs");
        let _ = std::fs::create_dir_all(&logs);
        let _ = std::fs::write(logs.join("uninstall.log"), &text);
    }
    out
}

/// Release the folder registered for the person running the uninstall.
async fn release_own(config: &arborclone_daemon::Config, opts: Options, out: &mut Outcome) {
    // The service stops answering before its process has exited and let go
    // of the folder: retry the release while that fails (up to 30 s).
    let t = Instant::now();
    loop {
        match release_registered(&config.sync_root_account) {
            Ok(None) => return,
            Ok(Some(r)) if r.problems.is_empty() || t.elapsed() > Duration::from_secs(30) => {
                out.files_kept = r.kept.len();
                out.placeholders_removed += r.removed.len();
                out.problems.extend(r.problems);
                if !opts.delete_data {
                    match mark_for_resume(&config.state_dir, &r.root, &r.removed) {
                        Ok(n) => out.drives_to_resume = n,
                        Err(e) => out
                            .problems
                            .push(format!("recording the drives to connect again: {e:#}")),
                    }
                }
                out.released = Some(r.root);
                return;
            }
            Ok(Some(r)) => out.placeholders_removed += r.removed.len(),
            Err(e) if t.elapsed() > Duration::from_secs(30) => {
                out.problems.push(format!("releasing the {APP_NAME} folder: {e:#}"));
                return;
            }
            Err(_) => {}
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

/// One released folder.
struct Released {
    root: PathBuf,
    kept: Vec<PathBuf>,
    removed: Vec<PathBuf>,
    problems: Vec<String>,
}

#[cfg(windows)]
fn release_registered(account: &str) -> anyhow::Result<Option<Released>> {
    let Some((root, r)) = arborclone_provider_windows::uninstall::release_own(account)? else {
        return Ok(None);
    };
    if !r.kept.is_empty() {
        write_note(&root);
    }
    Ok(Some(Released {
        problems: r
            .left_alone
            .iter()
            .map(|(p, why)| format!("left as it was: {} ({why})", p.display()))
            .collect(),
        root,
        kept: r.kept,
        removed: r.removed,
    }))
}

#[cfg(not(windows))]
fn release_registered(_account: &str) -> anyhow::Result<Option<Released>> {
    Ok(None)
}

/// Everyone else's registered folders (an all-users uninstall).
#[cfg(windows)]
fn release_others(config: &arborclone_daemon::Config, opts: Options, out: &mut Outcome) {
    use arborclone_provider_windows::uninstall as u;
    let me = u::current_user_sid().unwrap_or_default();
    let others: Vec<u::Registration> = u::registrations()
        .into_iter()
        .filter(|r| r.account == config.sync_root_account && !r.sid.eq_ignore_ascii_case(&me))
        .collect();
    if others.is_empty() {
        return;
    }
    let who = |r: &u::Registration| {
        r.path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| r.sid.clone())
    };
    if !u::is_elevated() {
        let list: Vec<String> = others.iter().map(who).collect();
        out.problems.push(format!(
            "not run as administrator: other people's {APP_NAME} folders were not released: {}",
            list.join(", ")
        ));
        out.message = Some(format!(
            "{APP_NAME} could not release the {APP_NAME} folders of other people on this computer:\n\n{}\n\n\
             Each of them can sign in and run this in Windows PowerShell to remove theirs:\n\
             [Windows.Storage.Provider.StorageProviderSyncRootManager,Windows.Storage.Provider,ContentType=WindowsRuntime]::Unregister('<id>')\n\
             (see Troubleshooting in {APP_NAME}'s README).",
            list.join("\n")
        ));
        return;
    }
    let mut failed = Vec::new();
    for r in others {
        let res = u::release_as_administrator(&r);
        if let Some(p) = &r.path {
            if !res.report.kept.is_empty() {
                write_note(p);
            }
            out.others_released.push(p.clone());
        }
        out.placeholders_removed += res.report.removed.len();
        for (p, why) in &res.report.left_alone {
            out.problems.push(format!("left as it was: {} ({why})", p.display()));
        }
        // Their own data: the Arborclone folder under their profile.
        // Theirs may still be under the previous name, if they have not
        // started this product since it took its place (D-078).
        let local = profile_of(&r.sid).map(|p| p.join(r"AppData\Local"));
        if let Some(state) = local.as_deref().map(arborclone_core::previous::data_dir_in_use) {
            if opts.delete_data {
                clean_state_dir(&state, &mut out.problems);
                remove_if_empty(&state);
                for k in local
                    .as_deref()
                    .map(arborclone_core::previous::kept_dirs)
                    .unwrap_or_default()
                {
                    clean_state_dir(&k, &mut out.problems);
                    remove_if_empty(&k);
                }
            } else if let Some(root) = &r.path {
                if let Err(e) = mark_for_resume(&state, root, &res.report.removed) {
                    out.problems
                        .push(format!("recording {}'s drives to connect again: {e:#}", who(&r)));
                }
            }
        }
        if !res.problems.is_empty() {
            failed.push(format!("{} ({})", who(&r), r.id));
            out.problems.extend(res.problems);
        }
    }
    if !failed.is_empty() {
        out.message = Some(format!(
            "{APP_NAME} could not completely remove these {APP_NAME} folders from Windows:\n\n{}\n\n\
             The files in them are usable. To remove what is left, the person it belongs to can sign in and run \
             the command under Troubleshooting in {APP_NAME}'s README.",
            failed.join("\n")
        ));
    }
}

#[cfg(not(windows))]
fn release_others(_config: &arborclone_daemon::Config, _opts: Options, _out: &mut Outcome) {}

/// A person's profile folder, from Windows' list of profiles.
#[cfg(windows)]
fn profile_of(sid: &str) -> Option<PathBuf> {
    let out = std::process::Command::new("reg.exe")
        .args([
            "query",
            &format!(r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList\{sid}"),
            "/v",
            "ProfileImagePath",
        ])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().find(|l| l.contains("ProfileImagePath"))?;
    let raw = line
        .split("REG_EXPAND_SZ")
        .nth(1)
        .or_else(|| line.split("REG_SZ").nth(1))?
        .trim();
    let mut p = raw.to_string();
    if let Some(rest) = p.strip_prefix("%SystemDrive%") {
        p = format!("{}{rest}", std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into()));
    }
    Some(PathBuf::from(p))
}

#[cfg(windows)]
fn write_note(root: &Path) {
    let note = root.join(format!("Read me - {} was removed.txt", arborclone_core::APP_NAME));
    let _ = std::fs::write(
        note,
        format!(
            "{app} was uninstalled.\r\n\r\nThe files in this folder had content on this computer (files you \
             downloaded, or saved here), so they were kept as ordinary files. They no longer sync. Files \
             that were only in the cloud were removed from this folder; they are still in the cloud.\r\n\r\n\
             Nothing was deleted from any cloud. Files that were still in {app}'s Trash are still \n             in the cloud too.\r\n\r\nIf you install {app} again, it carries on \
             with this folder. Otherwise copy anything you need, then you can delete this folder.\r\n",
            app = arborclone_core::APP_NAME
        ),
    );
}

/// Record the released drives so the next start connects them again.
/// Returns how many there are.
fn mark_for_resume(state_dir: &Path, root: &Path, removed: &[PathBuf]) -> anyhow::Result<usize> {
    let db_path = state_dir.join("state.db");
    if !db_path.exists() {
        return Ok(0);
    }
    let db = arborclone_core::db::Db::open(&db_path)?;
    let ids = arborclone_core::engine::drives::mark_released_by_uninstall(&db, root, removed)?;
    tracing::info!(
        "uninstall: {} drive(s) recorded to connect again on the next install",
        ids.len()
    );
    Ok(ids.len())
}

/// Delete everything in the state folder except `Recovered`.
fn clean_state_dir(dir: &Path, problems: &mut Vec<String>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if e.file_name().eq_ignore_ascii_case("Recovered") {
            continue;
        }
        // Installs before 0.1.0-alpha.2 put the program here too (D-036);
        // the installer removes those files itself.
        if is_program_file(&p) {
            continue;
        }
        let r = if p.is_dir() {
            std::fs::remove_dir_all(&p)
        } else {
            std::fs::remove_file(&p)
        };
        if let Err(err) = r {
            problems.push(format!("removing {}: {err}", p.display()));
        }
    }
}

/// Remove the data folder when nothing is left in it: an empty folder
/// stayed after an uninstall that deleted the settings (N5 of the 6 Dec
/// retest). An empty `Recovered` folder is nothing to keep either. Only
/// ever removes empty folders.
fn remove_if_empty(dir: &Path) {
    let _ = std::fs::remove_dir(dir.join("Recovered"));
    let _ = std::fs::remove_dir(dir);
}

/// The folder Arborclone is installed in: where this program is. Developer
/// and test builds run from the build folder, next to programs of other
/// tests, so there it is only what `ARBORCLONE_UNINSTALL_PROGRAM_DIR` names.
fn program_dir() -> Option<PathBuf> {
    if arborclone_core::DISTRIBUTION {
        return std::env::current_exe().ok()?.parent().map(Path::to_path_buf);
    }
    arborclone_core::dev_env_os("ARBORCLONE_UNINSTALL_PROGRAM_DIR").map(PathBuf::from)
}

#[cfg(windows)]
fn stop_programs(dir: &Path, out: &mut Outcome) {
    let app = format!("{}.exe", arborclone_core::APP_NAME);
    let stopped =
        arborclone_provider_windows::uninstall::stop_programs_in(dir, &[&app, "rclone.exe"], Duration::from_secs(20));
    for s in stopped {
        if !s.gone {
            out.problems
                .push(format!("still running: {} (process {})", s.exe.display(), s.pid));
        }
        out.programs_stopped
            .push(format!("{} (process {})", s.exe.display(), s.pid));
    }
}

#[cfg(not(windows))]
fn stop_programs(_dir: &Path, _out: &mut Outcome) {}

/// Files the installer put next to the app (it deletes them itself).
fn is_program_file(p: &Path) -> bool {
    let name = p
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    name.ends_with(".exe")
        || name.ends_with(".dll")
        || name.starts_with("license")
        || name.starts_with("third-party")
        || name.starts_with("rclone-copying")
        || name == "licenses"
}

/// Show `text` to the person (the uninstaller hides this program's
/// output). Not in tests or silent uninstalls.
#[cfg(windows)]
pub fn tell(text: &str) {
    tell_titled(&format!("{APP_NAME} uninstall"), text);
}

/// A plain message box with `title` (Windows).
#[cfg(windows)]
pub fn tell_titled(title: &str, text: &str) {
    use windows::core::HSTRING;
    use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND};
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(text),
            &HSTRING::from(title),
            MB_OK | MB_ICONWARNING | MB_SETFOREGROUND,
        );
    }
}

#[cfg(not(windows))]
pub fn tell(text: &str) {
    eprintln!("{text}");
}

#[cfg(not(windows))]
pub fn tell_titled(_title: &str, text: &str) {
    eprintln!("{text}");
}

//! What the previous name's install left on Windows, and taking it over
//! (D-078): its running programs, its startup entry, and its install (the
//! entry in "Installed apps", the Start menu and desktop shortcuts, the
//! program files). The data folder is moved by `arborclone_core::previous`;
//! the sync folder and its registration are not touched here (the
//! registration keeps its id and is updated in place when the provider
//! starts).
//!
//! The previous version's own uninstaller is never run: it would release
//! the sync folder (cloud-only files would go).
//!
//! Every place is in [`Places`], so tests use their own registry keys and
//! folders.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::Result;
use arborclone_core::{APP_NAME, PREVIOUS_APP_NAME};

use crate::reg;
use crate::uninstall::{stop_programs_in, Stopped};

/// Where to look. [`Places::real`] for the product; tests make their own.
#[derive(Debug, Clone)]
pub struct Places {
    /// Under HKEY_CURRENT_USER (and HKEY_LOCAL_MACHINE for `machine_too`).
    pub run_key: String,
    pub startup_approved_key: String,
    pub uninstall_key: String,
    /// Tauri's `Software\<publisher>\<product>` record of the install folder.
    pub publisher_key: String,
    /// Also look in HKEY_LOCAL_MACHINE (the real places; tests stay in
    /// HKEY_CURRENT_USER).
    pub machine_too: bool,
    /// Folders a copy may be installed in, besides what its uninstall entry
    /// says.
    pub program_dirs: Vec<PathBuf>,
    /// The data folder: an install before 0.1.0-alpha.2 kept its programs
    /// there (D-044), next to the data, so only its program files go.
    pub data_dir: Option<PathBuf>,
    /// Start menu "Programs" folders and desktops.
    pub shortcut_dirs: Vec<PathBuf>,
}

impl Places {
    pub fn real() -> Self {
        let local = dirs::data_local_dir();
        let mut shortcut_dirs = Vec::new();
        if let Some(d) = dirs::data_dir() {
            shortcut_dirs.push(d.join(r"Microsoft\Windows\Start Menu\Programs"));
        }
        if let Some(d) = std::env::var_os("ProgramData") {
            shortcut_dirs.push(PathBuf::from(d).join(r"Microsoft\Windows\Start Menu\Programs"));
        }
        if let Some(d) = dirs::desktop_dir() {
            shortcut_dirs.push(d);
        }
        if let Some(d) = std::env::var_os("PUBLIC") {
            shortcut_dirs.push(PathBuf::from(d).join("Desktop"));
        }
        let mut program_dirs = Vec::new();
        if let Some(l) = &local {
            program_dirs.push(l.join("Programs").join(PREVIOUS_APP_NAME));
        }
        for v in ["ProgramFiles", "ProgramW6432"] {
            if let Some(d) = std::env::var_os(v) {
                program_dirs.push(PathBuf::from(d).join(PREVIOUS_APP_NAME));
            }
        }
        Self {
            run_key: r"Software\Microsoft\Windows\CurrentVersion\Run".into(),
            startup_approved_key: r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run".into(),
            uninstall_key: r"Software\Microsoft\Windows\CurrentVersion\Uninstall".into(),
            publisher_key: format!(r"Software\{PREVIOUS_APP_NAME} contributors"),
            machine_too: true,
            program_dirs,
            data_dir: local.map(|l| l.join(PREVIOUS_APP_NAME)),
            shortcut_dirs,
        }
    }

    fn roots(&self) -> Vec<(windows::Win32::System::Registry::HKEY, &'static str)> {
        let mut r = vec![(reg::HKEY_CURRENT_USER, "HKCU")];
        if self.machine_too {
            r.push((reg::HKEY_LOCAL_MACHINE, "HKLM"));
        }
        r
    }

    fn previous_uninstall_key(&self) -> String {
        format!(r"{}\{PREVIOUS_APP_NAME}", self.uninstall_key)
    }

    /// Where the previous version is installed: its uninstall entries'
    /// folders, then the usual places. Only folders that exist.
    pub fn install_dirs(&self) -> Vec<PathBuf> {
        let mut dirs = Vec::new();
        for (root, _) in self.roots() {
            if let Some(loc) = reg::string(root, &self.previous_uninstall_key(), "InstallLocation") {
                let loc = PathBuf::from(loc.trim().trim_matches('"'));
                if !loc.as_os_str().is_empty() {
                    dirs.push(loc);
                }
            }
        }
        dirs.extend(self.program_dirs.iter().cloned());
        dirs.extend(self.data_dir.iter().cloned());
        let mut seen = Vec::new();
        dirs.retain(|d| {
            let k = d.to_string_lossy().to_lowercase();
            let keep = d.is_dir() && !seen.contains(&k);
            seen.push(k);
            keep
        });
        dirs
    }

    /// Whether anything of the previous install is still here.
    pub fn previous_installed(&self) -> bool {
        self.roots()
            .iter()
            .any(|(root, _)| reg::string(*root, &self.previous_uninstall_key(), "UninstallString").is_some())
            || self
                .install_dirs()
                .iter()
                .any(|d| d.join(format!("{PREVIOUS_APP_NAME}.exe")).is_file())
    }
}

/// The previous version's program file name.
pub fn previous_exe() -> String {
    format!("{PREVIOUS_APP_NAME}.exe")
}

/// Stop every copy of the previous version (and the rclone it started),
/// whoever runs it, waiting up to `wait` for each.
pub fn stop_previous(places: &Places, wait: Duration) -> Vec<Stopped> {
    let exe = previous_exe();
    let mut stopped = Vec::new();
    for d in places.install_dirs() {
        stopped.extend(stop_programs_in(&d, &[&exe, "rclone.exe"], wait));
    }
    stopped
}

/// What the previous version's startup entry was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupMoved {
    /// "HKCU" or "HKLM".
    pub root: &'static str,
    /// Whether it was on (not turned off in Task Manager's Startup apps).
    pub enabled: bool,
}

/// Move the previous version's startup entry to this product: its `Run`
/// value goes, and one for this product takes its place, in the form the
/// app's own setting writes (`<exe> --background`). Its on/off state in
/// Task Manager's Startup apps comes along, so an entry turned off stays
/// off. Nothing is added when the previous version had no entry.
pub fn move_startup_entry(places: &Places, new_command: &str) -> Result<Vec<StartupMoved>> {
    let mut moved = Vec::new();
    for (root, name) in places.roots() {
        let Some(_old) = reg::string(root, &places.run_key, PREVIOUS_APP_NAME) else {
            continue;
        };
        let approved = reg::binary(root, &places.startup_approved_key, PREVIOUS_APP_NAME);
        // On unless Task Manager turned it off (it then writes a time in
        // the last eight bytes, as the startup setting reads it).
        let enabled = approved
            .as_deref()
            .map(|b| b.len() < 8 || b.iter().rev().take(8).all(|v| *v == 0))
            .unwrap_or(true);
        if let Err(e) = reg::set_string(root, &places.run_key, APP_NAME, new_command) {
            // HKLM without administrator rights: leave the old entry, which
            // starts nothing once the old program is gone.
            tracing::warn!("moving the startup entry ({name}): {e:#}");
            continue;
        }
        if let Some(b) = &approved {
            reg::set_binary(root, &places.startup_approved_key, APP_NAME, b)?;
        }
        reg::delete_value(root, &places.run_key, PREVIOUS_APP_NAME)?;
        reg::delete_value(root, &places.startup_approved_key, PREVIOUS_APP_NAME)?;
        moved.push(StartupMoved { root: name, enabled });
    }
    Ok(moved)
}

/// What [`remove_previous_install`] did.
#[derive(Debug, Default)]
pub struct Removed {
    pub done: Vec<String>,
    pub problems: Vec<String>,
}

/// Remove the previous version's install: its uninstall entries, its
/// publisher record, its shortcuts and its program files. Call it with the
/// previous version stopped. Data, the sync folder and rclone's
/// configuration are not touched.
pub fn remove_previous_install(places: &Places) -> Removed {
    let mut out = Removed::default();
    let exe = previous_exe();
    // Program files first: an uninstall entry is only taken away once what
    // it would uninstall is gone, so a failure leaves a way back.
    let mut files_left = false;
    for d in places.install_dirs() {
        let is_data = places
            .data_dir
            .as_ref()
            .is_some_and(|dd| dd.to_string_lossy().eq_ignore_ascii_case(&d.to_string_lossy()));
        if is_data {
            for f in [exe.as_str(), "rclone.exe", "uninstall.exe"] {
                let p = d.join(f);
                if p.is_file() {
                    match std::fs::remove_file(&p) {
                        Ok(()) => out.done.push(format!("removed {}", p.display())),
                        Err(e) => {
                            files_left = true;
                            out.problems.push(format!("removing {}: {e}", p.display()))
                        }
                    }
                }
            }
            continue;
        }
        // Only a folder that is plainly the previous version's install.
        if !(d.join(&exe).is_file() && d.join("uninstall.exe").is_file()) {
            if d.join(&exe).is_file() {
                files_left = true;
                out.problems.push(format!(
                    "{} holds {exe} but no uninstall.exe; left as it is",
                    d.display()
                ));
            }
            continue;
        }
        match remove_dir_all_retrying(&d) {
            Ok(()) => out.done.push(format!("removed {}", d.display())),
            Err(e) => {
                files_left = true;
                out.problems.push(format!("removing {}: {e}", d.display()));
            }
        }
    }
    for dir in &places.shortcut_dirs {
        for p in [
            dir.join(format!("{PREVIOUS_APP_NAME}.lnk")),
            dir.join(PREVIOUS_APP_NAME).join(format!("{PREVIOUS_APP_NAME}.lnk")),
        ] {
            if is_shortcut_to(&p, &exe) {
                match std::fs::remove_file(&p) {
                    Ok(()) => {
                        out.done.push(format!("removed {}", p.display()));
                        if let Some(parent) = p
                            .parent()
                            .filter(|f| f.file_name().is_some_and(|n| n == PREVIOUS_APP_NAME))
                        {
                            let _ = std::fs::remove_dir(parent);
                        }
                    }
                    Err(e) => out.problems.push(format!("removing {}: {e}", p.display())),
                }
            }
        }
    }
    if files_left {
        out.problems
            .push("the entry in Installed apps is kept, as its program files are".into());
        return out;
    }
    for (root, name) in places.roots() {
        let key = places.previous_uninstall_key();
        if reg::string(root, &key, "UninstallString").is_some() || !reg::subkeys(root, &key).is_empty() {
            match reg::delete_tree(root, &key) {
                Ok(()) => out.done.push(format!(r"removed {name}\{key}")),
                Err(e) => out.problems.push(format!("{e:#}")),
            }
        }
        let product = format!(r"{}\{PREVIOUS_APP_NAME}", places.publisher_key);
        if reg::string(root, &product, "").is_some() || reg::string(root, &product, "Installer Language").is_some() {
            match reg::delete_tree(root, &product) {
                Ok(()) => out.done.push(format!(r"removed {name}\{product}")),
                Err(e) => out.problems.push(format!("{e:#}")),
            }
        }
        if reg::subkeys(root, &places.publisher_key).is_empty() {
            let _ = reg::delete_empty_key(root, &places.publisher_key);
        }
    }
    out
}

/// A `.lnk` that points at `exe`: the target's name is in the file (as
/// UTF-16 and, in older links, ANSI). Any other file of that name stays.
fn is_shortcut_to(p: &Path, exe: &str) -> bool {
    let Ok(bytes) = std::fs::read(p) else {
        return false;
    };
    if !bytes.starts_with(&[0x4C, 0, 0, 0]) {
        return false;
    }
    let lower = exe.to_lowercase();
    let wide: Vec<u8> = lower.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let hay: Vec<u8> = bytes.iter().map(|b| b.to_ascii_lowercase()).collect();
    hay.windows(wide.len()).any(|w| w == wide.as_slice()) || hay.windows(lower.len()).any(|w| w == lower.as_bytes())
}

fn remove_dir_all_retrying(p: &Path) -> std::io::Result<()> {
    let mut wait = Duration::from_millis(200);
    for _ in 0..8 {
        match std::fs::remove_dir_all(p) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(_) => {
                std::thread::sleep(wait);
                wait = (wait * 2).min(Duration::from_secs(2));
            }
        }
    }
    std::fs::remove_dir_all(p)
}

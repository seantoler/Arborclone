//! Which folder the service starts on, and whether it is really the
//! Arborclone folder (D-092). Decided before anything touches the disk or
//! Windows: with drives set up, a folder that is missing, or that is
//! another one, is waited for, never made again.

use std::path::{Path, PathBuf};

use anyhow::Result;
use arborclone_core::db::Db;
use arborclone_core::engine::drives::RESUME_AFTER_UNINSTALL;
use arborclone_core::folder::{is_same_folder, known_folder};
use arborclone_core::*;

use crate::Config;
#[cfg(windows)]
use crate::ProviderKind;

/// What a start found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// Use this folder; make it if it is not there.
    Use(PathBuf),
    /// Hold everything. The folder should be at the path, where known.
    Missing(Option<PathBuf>),
}

/// The folder to start on. `config.first_run`: none is written down
/// (`folder.txt` missing, empty or unreadable).
pub fn find(config: &Config, db: &Db) -> Result<Found> {
    let drives = db.drives()?;
    if drives.is_empty() {
        // Nothing to lose and nothing to wait for.
        return Ok(Found::Use(config.sync_root.clone()));
    }
    let known = known_folder(db)?;
    let path = if config.first_run {
        // Never the default folder: where Windows has it registered, or
        // where it was last used.
        registered(config).or_else(|| known.as_ref().map(|k| k.path.clone()))
    } else {
        Some(config.sync_root.clone())
    };
    let Some(path) = path else {
        return Ok(Found::Missing(None));
    };
    let ours = match &known {
        Some(k) => is_same_folder(&path, k.id.as_deref()),
        // Last used by a version that did not write down which one it is.
        None => released_by_uninstall(db, &drives)? || looks_like_ours(config, &path, &drives),
    };
    Ok(if ours {
        Found::Use(path)
    } else {
        Found::Missing(Some(path))
    })
}

/// An uninstall that kept the settings released the folder, and removed it
/// if nothing was left in it: a new one is right.
fn released_by_uninstall(db: &Db, drives: &[Drive]) -> Result<bool> {
    let waiting: Vec<DriveId> = db
        .setting(RESUME_AFTER_UNINSTALL)?
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    Ok(!waiting.is_empty() && drives.iter().all(|d| d.state != DriveState::Connected))
}

/// Windows' own mark on the folder, or a drive's folder in it. An empty or
/// another folder at the same path has neither (Windows' list of sync
/// folders does not tell: it goes by the path alone, E1b).
fn looks_like_ours(config: &Config, path: &Path, drives: &[Drive]) -> bool {
    path.is_dir() && (marked(config, path) || drives.iter().any(|d| path.join(&d.display_name).is_dir()))
}

#[cfg(windows)]
fn marked(config: &Config, path: &Path) -> bool {
    config.provider == ProviderKind::Native && arborclone_provider_windows::is_marked_as_ours(path)
}

#[cfg(not(windows))]
fn marked(_: &Config, _: &Path) -> bool {
    false
}

/// The folder Windows has registered for this person.
#[cfg(windows)]
fn registered(config: &Config) -> Option<PathBuf> {
    if config.provider != ProviderKind::Native {
        return None;
    }
    arborclone_provider_windows::WindowsProvider::registered_path(&config.sync_root_account)
        .ok()
        .flatten()
}

#[cfg(not(windows))]
fn registered(_: &Config) -> Option<PathBuf> {
    None
}

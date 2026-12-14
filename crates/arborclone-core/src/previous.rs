//! Taking over the data folder the previous name left (D-078).
//!
//! Up to 0.1.0-alpha.2 the product was called Synclone and kept its data in
//! `%LOCALAPPDATA%\Synclone` (`~/Library/Application Support/Synclone` on
//! macOS): the state database with every item's synced state, the journal
//! of operations, the Trash and conflict records, settings, the drive list,
//! dismissed attention items and the record of the sign-ins it made, plus
//! `folder.txt` (where the sync folder is), `Recovered`, `logs` and
//! `staging`. The database holds paths relative to each drive only, so the
//! folder can be copied as it is.
//!
//! The move, with the previous version stopped:
//! 1. copy everything into `<new>.copying` next to it;
//! 2. compare every file with its original (size and SHA-256), and run
//!    SQLite's integrity check on the copied database;
//! 3. write a note into the copy, then rename `<new>.copying` to `<new>` in
//!    one step: until then nothing called `<new>` holds a database, so a
//!    start that is cut short anywhere before this point copies again from
//!    the start (a leftover `.copying` folder is removed first);
//! 4. rename the old folder to `<old> (kept after the move to <new>)`. It is
//!    never deleted here. A start cut short between 3 and 4 finishes 4 at
//!    the next start.
//!
//! Nothing is ever written into the old folder.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use anyhow::{bail, Context, Result};
use sha2::{Digest, Sha256};

use crate::{APP_NAME, PREVIOUS_APP_NAME};

/// The note left in the new data folder after a move.
pub const MOVED_NOTE: &str = "moved-from-previous-name.txt";

/// What [`take_over_data`] found and did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DataTakeOver {
    /// No data of the previous name: nothing to do.
    NothingThere,
    /// This product's data is already there (moved before, or its own).
    AlreadyHere,
    /// Moved now.
    Moved(Moved),
    /// The copy had been made by an earlier start that stopped before the
    /// old folder was set aside; now it has been.
    FinishedEarlierMove { kept_as: PathBuf },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moved {
    pub from: PathBuf,
    pub to: PathBuf,
    /// Where the old folder is now; `None` if it could not be renamed yet
    /// (something still had a file in it open): the next start does it.
    pub kept_as: Option<PathBuf>,
    pub files: u64,
    pub bytes: u64,
}

/// The data folders under `parent` (`%LOCALAPPDATA%`): the previous name's
/// and this product's.
pub fn data_dirs(parent: &Path) -> (PathBuf, PathBuf) {
    (parent.join(PREVIOUS_APP_NAME), parent.join(APP_NAME))
}

/// What the old folder is renamed to once its data has moved.
pub fn kept_name(old_name: &str, new_name: &str) -> String {
    format!("{old_name} (kept after the move to {new_name})")
}

/// The previous name's folders kept under `parent` after moves
/// (`... (kept after the move to ...)`, `... 2`, ...).
pub fn kept_dirs(parent: &Path) -> Vec<PathBuf> {
    let name = kept_name(PREVIOUS_APP_NAME, APP_NAME);
    let Ok(rd) = std::fs::read_dir(parent) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = rd
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            n == name
                || n.strip_prefix(&name)
                    .and_then(|r| r.strip_prefix(' '))
                    .is_some_and(|r| !r.is_empty() && r.chars().all(|c| c.is_ascii_digit()))
        })
        .map(|e| e.path())
        .collect();
    out.sort();
    out
}

/// The data folder in use under `parent`: this product's, or the previous
/// name's while it has not been moved yet (a person who has not started
/// this product since it was installed for everyone).
pub fn data_dir_in_use(parent: &Path) -> PathBuf {
    let (old, new) = data_dirs(parent);
    if !new.join("state.db").is_file() && old.join("state.db").is_file() {
        old
    } else {
        new
    }
}

/// Move the previous name's data folder under `parent` to this product's,
/// as described in the module documentation. Call it before anything opens
/// or creates this product's data folder, with the previous version
/// stopped.
pub fn take_over_data(parent: &Path) -> Result<DataTakeOver> {
    take_over_data_between(parent, PREVIOUS_APP_NAME, APP_NAME, None)
}

/// [`take_over_data`] with the names given. `stop_after_files`: tests only,
/// to stand for a start that is cut short (power cut, killed) after copying
/// that many files: it returns an error there, leaving what a real
/// interruption leaves.
#[doc(hidden)]
pub fn take_over_data_between(
    parent: &Path,
    old_name: &str,
    new_name: &str,
    stop_after_files: Option<u64>,
) -> Result<DataTakeOver> {
    let old = parent.join(old_name);
    let new = parent.join(new_name);
    let copying = parent.join(format!("{new_name}.copying"));
    let _lock = Lock::take(&parent.join(format!("{new_name}.moving.lock")))?;

    if new.join("state.db").is_file() {
        if copying.exists() {
            remove_dir_all_retrying(&copying)?;
        }
        // A start that stopped between the last two steps.
        if new.join(MOVED_NOTE).is_file() && old.join("state.db").is_file() {
            let kept = set_aside(parent, &old, &kept_name(old_name, new_name))?;
            return Ok(DataTakeOver::FinishedEarlierMove { kept_as: kept });
        }
        return Ok(DataTakeOver::AlreadyHere);
    }
    if !old.join("state.db").is_file() {
        if copying.exists() {
            remove_dir_all_retrying(&copying)?;
        }
        return Ok(DataTakeOver::NothingThere);
    }
    // A copy an earlier start did not finish: start again.
    if copying.exists() {
        remove_dir_all_retrying(&copying).context("removing an unfinished copy")?;
    }
    std::fs::create_dir_all(&copying)?;
    let mut copied = Vec::new();
    copy_tree(&old, &copying, Path::new(""), &mut copied, stop_after_files)
        .with_context(|| format!("copying {} to {}", old.display(), copying.display()))?;
    // Every file as it was.
    let mut bytes = 0u64;
    for rel in &copied {
        let (a, b) = (old.join(rel), copying.join(rel));
        let (sa, sb) = (std::fs::metadata(&a)?.len(), std::fs::metadata(&b)?.len());
        if sa != sb || sha256(&a)? != sha256(&b)? {
            let _ = remove_dir_all_retrying(&copying);
            bail!(
                "the copy of {} differs from the original (was it still in use?); nothing was changed",
                a.display()
            );
        }
        bytes += sa;
    }
    integrity_check(&copying.join("state.db")).inspect_err(|_| {
        let _ = remove_dir_all_retrying(&copying);
    })?;
    std::fs::write(
        copying.join(MOVED_NOTE),
        format!(
            "This folder was copied from {} on {} (UTC), when {old_name} became {new_name}.\n\
             The original is kept as {}.\n",
            old.display(),
            chrono::Utc::now().format("%Y-%m-%d %H:%M:%S"),
            parent.join(kept_name(old_name, new_name)).display()
        ),
    )?;
    // Something of this product's own, made before the move (its first log
    // lines): kept inside the moved folder rather than lost.
    if new.exists() {
        let aside = copying.join(format!(
            "from before the move {}",
            chrono::Utc::now().format("%Y%m%d-%H%M%S")
        ));
        std::fs::create_dir_all(&aside)?;
        for e in std::fs::read_dir(&new)? {
            let e = e?;
            rename_retrying(&e.path(), &aside.join(e.file_name()))?;
        }
        std::fs::remove_dir(&new).with_context(|| format!("removing the empty {}", new.display()))?;
    }
    rename_retrying(&copying, &new).with_context(|| format!("renaming {} to {}", copying.display(), new.display()))?;
    let kept_as = set_aside(parent, &old, &kept_name(old_name, new_name)).ok();
    Ok(DataTakeOver::Moved(Moved {
        from: old,
        to: new,
        kept_as,
        files: copied.len() as u64,
        bytes,
    }))
}

/// Rename `dir` to `name` under `parent`, or `name 2`, `name 3`, ... if
/// that is taken. Never deletes anything.
fn set_aside(parent: &Path, dir: &Path, name: &str) -> Result<PathBuf> {
    let mut to = parent.join(name);
    let mut n = 2;
    while to.exists() {
        to = parent.join(format!("{name} {n}"));
        n += 1;
    }
    rename_retrying(dir, &to).with_context(|| format!("renaming {} to {}", dir.display(), to.display()))?;
    Ok(to)
}

/// Program files an install before 0.1.0-alpha.2 kept in the data folder
/// (D-044): not data, not copied.
fn is_program_file(rel: &Path) -> bool {
    rel.parent().is_some_and(|p| p.as_os_str().is_empty())
        && rel
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("exe") || e.eq_ignore_ascii_case("dll"))
}

fn copy_tree(from: &Path, to: &Path, rel: &Path, copied: &mut Vec<PathBuf>, stop_after: Option<u64>) -> Result<()> {
    for e in std::fs::read_dir(from.join(rel))? {
        let e = e?;
        let r = rel.join(e.file_name());
        let ty = e.file_type()?;
        if ty.is_dir() {
            std::fs::create_dir_all(to.join(&r))?;
            copy_tree(from, to, &r, copied, stop_after)?;
        } else if ty.is_file() {
            if is_program_file(&r) {
                continue;
            }
            if stop_after.is_some_and(|n| copied.len() as u64 >= n) {
                bail!("stopped on purpose after {} file(s) (a test)", copied.len());
            }
            std::fs::copy(from.join(&r), to.join(&r)).with_context(|| format!("copying {}", r.display()))?;
            copied.push(r);
        }
        // Links: none are made in the data folder; not followed.
    }
    Ok(())
}

fn sha256(p: &Path) -> Result<[u8; 32]> {
    let mut f = std::fs::File::open(p)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().into())
}

/// SQLite's own check of the copied database (with its journal).
fn integrity_check(db: &Path) -> Result<()> {
    let c = rusqlite::Connection::open(db).with_context(|| format!("opening the copied {}", db.display()))?;
    let r: String = c.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    if r != "ok" {
        bail!("the copied database failed SQLite's integrity check: {r}");
    }
    Ok(())
}

/// Windows refuses to rename or remove a folder while anything (an
/// antivirus scan, the search indexer) has a file in it open; that passes.
fn rename_retrying(from: &Path, to: &Path) -> std::io::Result<()> {
    retrying(|| std::fs::rename(from, to))
}

fn remove_dir_all_retrying(p: &Path) -> std::io::Result<()> {
    retrying(|| match std::fs::remove_dir_all(p) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        r => r,
    })
}

fn retrying(mut f: impl FnMut() -> std::io::Result<()>) -> std::io::Result<()> {
    let mut wait = Duration::from_millis(100);
    for _ in 0..8 {
        match f() {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied || e.raw_os_error() == Some(32) => {
                std::thread::sleep(wait);
                wait = (wait * 2).min(Duration::from_secs(2));
            }
            Err(e) => return Err(e),
        }
    }
    f()
}

/// One move at a time (the installer, the app and its service can each
/// start one). A lock left by a start that was cut short is taken over
/// once it is ten minutes old.
struct Lock(PathBuf);

impl Lock {
    fn take(p: &Path) -> Result<Self> {
        let until = SystemTime::now() + Duration::from_secs(300);
        loop {
            match std::fs::OpenOptions::new().write(true).create_new(true).open(p) {
                Ok(_) => return Ok(Self(p.to_path_buf())),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    let age = std::fs::metadata(p)
                        .and_then(|m| m.modified())
                        .ok()
                        .and_then(|m| SystemTime::now().duration_since(m).ok());
                    if age.is_some_and(|a| a > Duration::from_secs(600)) {
                        let _ = std::fs::remove_file(p);
                        continue;
                    }
                    if SystemTime::now() > until {
                        bail!("another start of {APP_NAME} is still moving its data ({})", p.display());
                    }
                    std::thread::sleep(Duration::from_millis(250));
                }
                Err(e) => return Err(e).with_context(|| format!("creating {}", p.display())),
            }
        }
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

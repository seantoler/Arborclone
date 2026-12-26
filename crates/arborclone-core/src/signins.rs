//! Sign-ins move to Arborclone's own rclone settings file (D-090).
//!
//! Before 0.1.0-alpha.4, Arborclone kept its sign-ins in the person's own
//! rclone settings file. At the first start of a version with this module,
//! before rclone starts, [`move_signins`] moves them once:
//!
//! 1. Copy the sign-ins of every drive, and of every sign-in Arborclone
//!    made (`created_remotes`), with whatever they wrap, into Arborclone's
//!    own file. A sign-in that is the person's (not made by Arborclone) of
//!    a service where one copy cancels the other ([`ONE_COPY_ONLY`]) is not
//!    copied: its drives wait for the person to sign in again.
//! 2. Check that Arborclone's file reads back with each copied sign-in as
//!    it is in the person's file.
//! 3. Only when something will be taken out: a backup of the person's file,
//!    byte for byte, next to it.
//! 4. Take out of the person's file the sign-ins Arborclone made, and only
//!    those still exactly as copied, used by no drive the person brought in
//!    and named by none of the person's own sign-ins. Every other byte of
//!    the file is kept.
//!
//! **Crash safety.** Each file is written beside its place and then renamed
//! over it (written through to the disk on Windows), so a file is always
//! either as it was or as it ends. Which step is done is kept in the
//! database, written only after the files of that step are in place. Until
//! step 3 is recorded nothing of the person's has changed, and the next
//! start does it all again. After it, Arborclone's file is the one rclone
//! uses, and the next start only finishes step 4. A half-written file of
//! ours left by a crash is removed at the next start. The person's file is
//! never written in place: if it changed while step 4 was being written
//! (another rclone renewing a token), nothing is taken out this time.
//!
//! After the move nothing here writes to the person's file again.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use crate::db::Db;
use crate::rclone_file::{is_encrypted, RcloneFile};

/// rclone types where using one copy of a sign-in cancels the other
/// (D-090; checked against rclone v1.76.0's documentation and code):
/// Box (a refresh token works once), Jottacloud and the services built on
/// it (refresh token rotation with reuse detection), Proton Drive (rclone
/// writes a new token pair back at every renewal) and iCloud Drive (a
/// trust token rclone renews; not offered today).
pub const ONE_COPY_ONLY: &[&str] = &["box", "jottacloud", "protondrive", "iclouddrive"];

const STATE: &str = "signins_move";
const NOT_COPIED: &str = "signins_not_copied";
const CREATED: &str = "created_remotes";
/// The person's sign-ins Arborclone copied into its own file (by the move,
/// or brought in from Settings > Advanced), with whatever they wrap: copies
/// it may delete again with the last drive that uses them.
const COPIED: &str = "copied_remotes";
const NEW: &str = ".arborclone-new";
const BACKUP: &str = ".arborclone-backup-";

/// Points in the move a test can stop the process at, as a crash would.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Step {
    /// Arborclone's file written beside its place, not yet renamed.
    OursWritten,
    OursInPlace,
    BackupWritten,
    BackupInPlace,
    /// The copy recorded as done in the database.
    Copied,
    /// The person's file without Arborclone's sign-ins written beside it.
    PersonWritten,
    PersonInPlace,
}

impl Step {
    pub const ALL: [Step; 7] = [
        Step::OursWritten,
        Step::OursInPlace,
        Step::BackupWritten,
        Step::BackupInPlace,
        Step::Copied,
        Step::PersonWritten,
        Step::PersonInPlace,
    ];
}

/// Which file rclone runs on after [`move_signins`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Use {
    /// Arborclone's own file: the copy is done (or there was nothing to copy).
    Ours,
    /// The person's file, as before: the copy could not be made this time.
    Person(PathBuf),
}

/// What became of the move, for the log.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outcome {
    pub copied: Vec<String>,
    pub not_copied: Vec<String>,
    pub removed: Vec<String>,
    pub backup: Option<PathBuf>,
}

/// A drive's sign-in that was not copied.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotCopied {
    pub remote: String,
    /// The rclone type the person is asked to sign in to again: the
    /// one-copy service in the sign-in's chain (an alias over Box: `box`),
    /// or the drive's type when the file could not be read.
    pub kind: String,
    /// `one_copy` (one copy cancels the other) or `encrypted`.
    pub reason: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct State {
    /// `copied` or `done`.
    state: String,
    person: Option<PathBuf>,
    backup: Option<PathBuf>,
    remove: Vec<String>,
}

fn load(db: &Db) -> State {
    db.setting(STATE)
        .ok()
        .flatten()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save(db: &Db, s: &State) -> Result<()> {
    db.set_setting(STATE, &serde_json::to_string(s)?)?;
    Ok(())
}

fn done(db: &Db) -> Result<()> {
    save(
        db,
        &State {
            state: "done".into(),
            ..Default::default()
        },
    )
}

/// Without the person's file the move ends only when it has nothing left to
/// do: every drive's sign-in is in Arborclone's file already (or there are
/// no drives). Otherwise it stays open, and a start that finds the file
/// finishes it.
fn done_if_nothing_left(db: &Db, ours: &Path, why: &str) -> Result<()> {
    let have = fs::read(ours).ok().and_then(|b| RcloneFile::parse(&b).ok());
    let missing: Vec<String> = db
        .drives()?
        .into_iter()
        .map(|d| d.remote_name)
        .filter(|r| !have.as_ref().is_some_and(|h| h.section(r).is_some()))
        .collect();
    if missing.is_empty() {
        return done(db);
    }
    tracing::warn!(
        "the sign-ins move waits: {why}, and these drives' sign-ins are not in {} yet: {}; tried again at the next start",
        ours.display(),
        missing.join(", ")
    );
    Ok(())
}

/// Whether the move is over (rclone runs on Arborclone's file).
/// The sign-ins in Arborclone's file that are copies of the person's.
pub fn copied_remotes(db: &Db) -> Vec<String> {
    db.setting(COPIED)
        .ok()
        .flatten()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

/// Record `names` as copies of the person's sign-ins.
pub fn note_copied(db: &Db, names: &[String]) -> Result<()> {
    let mut v = copied_remotes(db);
    for n in names {
        if !v.contains(n) {
            v.push(n.clone());
        }
    }
    db.set_setting(COPIED, &serde_json::to_string(&v)?)?;
    Ok(())
}

/// `names` are no longer in Arborclone's file.
pub fn forget_copied(db: &Db, names: &[String]) -> Result<()> {
    let v: Vec<String> = copied_remotes(db).into_iter().filter(|n| !names.contains(n)).collect();
    db.set_setting(COPIED, &serde_json::to_string(&v)?)?;
    Ok(())
}

/// Whether two paths name the same file.
pub fn same_path(a: &Path, b: &Path) -> bool {
    same_file(a, b)
}

pub fn is_done(db: &Db) -> bool {
    load(db).state == "done"
}

/// Drives' sign-ins the move did not copy, until each is signed in again.
pub fn not_copied(db: &Db) -> Vec<NotCopied> {
    db.setting(NOT_COPIED)
        .ok()
        .flatten()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

/// The sign-in `remote` was made again in Arborclone: no longer waiting.
pub fn signed_in_again(db: &Db, remote: &str) -> Result<()> {
    let v: Vec<NotCopied> = not_copied(db).into_iter().filter(|n| n.remote != remote).collect();
    db.set_setting(NOT_COPIED, &serde_json::to_string(&v)?)?;
    Ok(())
}

/// Move the sign-ins once (see the module notes). `person` is the person's
/// own rclone file (`None`: there is none to read, as in tests); `ours` is
/// Arborclone's. `crash` is called at each [`Step`]; it does nothing
/// outside the crash tests.
pub fn move_signins(db: &Db, person: Option<&Path>, ours: &Path, crash: &dyn Fn(Step)) -> Result<(Use, Outcome)> {
    let st = load(db);
    if st.state == "done" {
        return Ok((Use::Ours, Outcome::default()));
    }
    if st.state == "copied" {
        let removed = match finish(db, &st, crash) {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!("taking Arborclone's sign-ins out of the person's rclone file: {e:#}; tried again at the next start");
                Vec::new()
            }
        };
        return Ok((
            Use::Ours,
            Outcome {
                removed,
                backup: st.backup.clone(),
                ..Default::default()
            },
        ));
    }
    remove_if_there(&new_of(ours));
    let Some(person) = person else {
        ensure_exists(ours)?;
        done_if_nothing_left(db, ours, "no person's rclone file is known")?;
        return Ok((Use::Ours, Outcome::default()));
    };
    if same_file(person, ours) {
        done(db)?;
        return Ok((Use::Ours, Outcome::default()));
    }
    match copy(db, person, ours, crash) {
        Ok(out) => Ok((Use::Ours, out)),
        Err(e) => {
            tracing::warn!(
                "could not move the sign-ins to {}: {e:#}; rclone uses {} as before, and the move is tried again at the next start",
                ours.display(),
                person.display()
            );
            Ok((Use::Person(person.to_path_buf()), Outcome::default()))
        }
    }
}

fn copy(db: &Db, person: &Path, ours: &Path, crash: &dyn Fn(Step)) -> Result<Outcome> {
    // Our own half-written backups from an earlier try.
    if let (Some(dir), Some(name)) = (person.parent(), person.file_name()) {
        let prefix = format!("{}{BACKUP}", name.to_string_lossy());
        if let Ok(rd) = fs::read_dir(dir) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if n.starts_with(&prefix) && n.ends_with(NEW) {
                    remove_if_there(&e.path());
                }
            }
        }
    }
    let bytes = match fs::read(person) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            ensure_exists(ours)?;
            done_if_nothing_left(db, ours, &format!("{} is not there", person.display()))?;
            return Ok(Outcome::default());
        }
        Err(e) => return Err(e).with_context(|| format!("reading {}", person.display())),
    };
    let drives = db.drives()?;
    if is_encrypted(&bytes) {
        // rclone cannot read it without its password, and neither can this.
        let mut nc: Vec<NotCopied> = Vec::new();
        for d in &drives {
            if !nc.iter().any(|n| n.remote == d.remote_name) {
                nc.push(NotCopied {
                    remote: d.remote_name.clone(),
                    kind: d.provider_type.clone(),
                    reason: "encrypted".into(),
                });
            }
        }
        ensure_exists(ours)?;
        db.set_setting(NOT_COPIED, &serde_json::to_string(&nc)?)?;
        done(db)?;
        return Ok(Outcome {
            not_copied: nc.into_iter().map(|n| n.remote).collect(),
            ..Default::default()
        });
    }
    let p = RcloneFile::parse(&bytes)?;
    let created: Vec<String> = db
        .setting(CREATED)?
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let mut wanted: Vec<String> = Vec::new();
    for r in drives
        .iter()
        .map(|d| d.remote_name.clone())
        .chain(created.iter().cloned())
    {
        if p.section(&r).is_some() && !wanted.contains(&r) {
            wanted.push(r);
        }
    }
    let one_copy = |r: &str| {
        !created.iter().any(|c| c == r) && p.types_in_chain(r).iter().any(|t| ONE_COPY_ONLY.contains(&t.as_str()))
    };
    let mut nc: Vec<NotCopied> = Vec::new();
    let mut roots: Vec<String> = Vec::new();
    for r in wanted {
        if one_copy(&r) {
            nc.push(NotCopied {
                kind: p
                    .types_in_chain(&r)
                    .into_iter()
                    .find(|t| ONE_COPY_ONLY.contains(&t.as_str()))
                    .unwrap_or_default(),
                remote: r,
                reason: "one_copy".into(),
            });
        } else {
            roots.push(r);
        }
    }
    let copied = p.closure(&roots);
    // What may be taken out: made by Arborclone, copied, used by no drive
    // the person brought in, and named by none of the sections that stay.
    let imported: Vec<&str> = drives
        .iter()
        .filter(|d| d.imported)
        .map(|d| d.remote_name.as_str())
        .collect();
    let mut remove: Vec<String> = copied
        .iter()
        .filter(|r| created.contains(r) && !imported.contains(&r.as_str()))
        .cloned()
        .collect();
    loop {
        let staying: Vec<String> = p.names().into_iter().filter(|n| !remove.contains(n)).collect();
        let before = remove.len();
        remove.retain(|r| !staying.iter().any(|s| p.refs(s).contains(r)));
        if remove.len() == before {
            break;
        }
    }
    // Arborclone's file: what is there already (a developer's), plus the copies.
    let have = match fs::read(ours) {
        Ok(b) => RcloneFile::parse(&b).with_context(|| format!("reading {}", ours.display()))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => RcloneFile::default(),
        Err(e) => return Err(e).with_context(|| format!("reading {}", ours.display())),
    };
    let sections: Vec<_> = copied.iter().filter_map(|n| p.section(n).cloned()).collect();
    let new_ours = have.with_added(&sections);
    write_in_place(ours, new_ours.render().as_bytes(), crash, Step::OursWritten)?;
    crash(Step::OursInPlace);
    let back = RcloneFile::parse(&fs::read(ours)?)?;
    for n in &copied {
        if back.section(n).is_some() && have.section(n).is_none() && back.pairs(n) != p.pairs(n) {
            bail!("{n} did not read back as copied");
        }
    }
    let mut backup = None;
    if !remove.is_empty() {
        let b = backup_path(person, &bytes)?;
        if fs::read(&b).ok().as_deref() != Some(&bytes[..]) {
            write_in_place(&b, &bytes, crash, Step::BackupWritten)?;
        }
        crash(Step::BackupInPlace);
        backup = Some(b);
    }
    db.set_setting(NOT_COPIED, &serde_json::to_string(&nc)?)?;
    let theirs: Vec<String> = copied
        .iter()
        .filter(|n| !created.contains(n) && have.section(n).is_none())
        .cloned()
        .collect();
    note_copied(db, &theirs)?;
    let st = State {
        state: "copied".into(),
        person: Some(person.to_path_buf()),
        backup: backup.clone(),
        remove,
    };
    save(db, &st)?;
    crash(Step::Copied);
    tracing::info!(
        "sign-ins copied to {}: {}; not copied (one copy cancels the other): {}",
        ours.display(),
        copied.join(", "),
        nc.iter().map(|n| n.remote.as_str()).collect::<Vec<_>>().join(", ")
    );
    let removed = match finish(db, &st, crash) {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!(
                "taking Arborclone's sign-ins out of the person's rclone file: {e:#}; tried again at the next start"
            );
            Vec::new()
        }
    };
    Ok(Outcome {
        copied,
        not_copied: nc.into_iter().map(|n| n.remote).collect(),
        removed,
        backup,
    })
}

/// Step 4: take Arborclone's sign-ins out of the person's file.
fn finish(db: &Db, st: &State, crash: &dyn Fn(Step)) -> Result<Vec<String>> {
    let Some(person) = st.person.as_deref() else {
        done(db)?;
        return Ok(Vec::new());
    };
    let new = new_of(person);
    remove_if_there(&new);
    if st.remove.is_empty() {
        done(db)?;
        return Ok(Vec::new());
    }
    // What was copied, as it was: a section is taken out only if it is
    // still exactly that.
    let Some(backup) = st.backup.as_deref().and_then(|b| fs::read(b).ok()) else {
        tracing::warn!("the backup of the person's rclone file is gone: nothing is taken out of it");
        done(db)?;
        return Ok(Vec::new());
    };
    let was = RcloneFile::parse(&backup)?;
    let now_bytes = match fs::read(person) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            done(db)?;
            return Ok(Vec::new());
        }
        Err(e) => return Err(e.into()),
    };
    let now = match RcloneFile::parse(&now_bytes) {
        Ok(f) => f,
        Err(e) => {
            tracing::warn!(
                "the person's rclone file changed into one Arborclone cannot read ({e:#}): nothing is taken out of it"
            );
            done(db)?;
            return Ok(Vec::new());
        }
    };
    let take: Vec<String> = st
        .remove
        .iter()
        .filter(|r| match (now.section(r), was.section(r)) {
            (Some(a), Some(b)) => a.text == b.text,
            _ => false,
        })
        .cloned()
        .collect();
    if take.is_empty() {
        done(db)?;
        return Ok(Vec::new());
    }
    let out = now.without(&take).render();
    write_new(&new, out.as_bytes())?;
    crash(Step::PersonWritten);
    // Changed meanwhile: never overwritten; tried again at the next start.
    if fs::read(person).ok().as_deref() != Some(&now_bytes[..]) {
        remove_if_there(&new);
        tracing::info!("the person's rclone file changed while Arborclone's sign-ins were being taken out; tried again at the next start");
        return Ok(Vec::new());
    }
    rename_durable(&new, person)?;
    crash(Step::PersonInPlace);
    done(db)?;
    tracing::info!("taken out of {}: {}", person.display(), take.join(", "));
    Ok(take)
}

fn new_of(p: &Path) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(NEW);
    PathBuf::from(s)
}

fn remove_if_there(p: &Path) {
    if p.exists() {
        if let Err(e) = fs::remove_file(p) {
            tracing::warn!("could not remove {}: {e}", p.display());
        }
    }
}

fn ensure_exists(ours: &Path) -> Result<()> {
    if !ours.exists() {
        write_in_place(ours, b"", &|_| {}, Step::OursWritten)?;
    }
    Ok(())
}

/// The backup's name: the file's own name, then the day.
fn backup_path(person: &Path, bytes: &[u8]) -> Result<PathBuf> {
    let name = person
        .file_name()
        .context("the person's rclone file has no name")?
        .to_string_lossy()
        .into_owned();
    let dir = person.parent().context("the person's rclone file has no folder")?;
    let day = chrono::Local::now().format("%Y%m%d");
    for n in 1.. {
        let p = if n == 1 {
            dir.join(format!("{name}{BACKUP}{day}"))
        } else {
            dir.join(format!("{name}{BACKUP}{day}-{n}"))
        };
        match fs::read(&p) {
            Err(_) => return Ok(p),
            Ok(b) if b == bytes => return Ok(p),
            Ok(_) => continue,
        }
    }
    unreachable!()
}

fn write_new(p: &Path, bytes: &[u8]) -> Result<()> {
    let mut f = fs::File::create(p).with_context(|| format!("writing {}", p.display()))?;
    f.write_all(bytes)?;
    f.sync_all()?;
    Ok(())
}

/// Write `p` beside it and rename it into place.
fn write_in_place(p: &Path, bytes: &[u8], crash: &dyn Fn(Step), written: Step) -> Result<()> {
    let new = new_of(p);
    write_new(&new, bytes)?;
    crash(written);
    rename_durable(&new, p)
}

#[cfg(windows)]
pub(crate) fn rename_durable(from: &Path, to: &Path) -> Result<()> {
    use windows::core::HSTRING;
    use windows::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH};
    let (from, target) = (HSTRING::from(from.as_os_str()), HSTRING::from(to.as_os_str()));
    let flags = MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH;
    crate::folder::patiently(|| {
        unsafe { MoveFileExW(&from, &target, flags) }.map_err(|_| std::io::Error::last_os_error())
    })
    .with_context(|| format!("putting {} in place", to.display()))
}

#[cfg(not(windows))]
pub(crate) fn rename_durable(from: &Path, to: &Path) -> Result<()> {
    fs::rename(from, to).with_context(|| format!("putting {} in place", to.display()))?;
    if let Some(dir) = to.parent() {
        if let Ok(d) = fs::File::open(dir) {
            let _ = d.sync_all();
        }
    }
    Ok(())
}

/// Whether two paths name one file (the second may not exist yet).
fn same_file(a: &Path, b: &Path) -> bool {
    let canon = |p: &Path| -> Option<PathBuf> {
        if let Ok(c) = fs::canonicalize(p) {
            return Some(c);
        }
        Some(fs::canonicalize(p.parent()?).ok()?.join(p.file_name()?))
    };
    match (canon(a), canon(b)) {
        (Some(x), Some(y)) => {
            if cfg!(windows) {
                x.to_string_lossy().to_lowercase() == y.to_string_lossy().to_lowercase()
            } else {
                x == y
            }
        }
        _ => false,
    }
}

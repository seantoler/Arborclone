//! One update, from "the installer is checked" on (docs/plans/updater.md).
//! The installer closes the service and the app, so a copy of this program,
//! the helper, starts it, waits for it, and writes down what is there
//! afterward. If the helper is stopped as well, the next start of the
//! service finds the job without an answer and looks the same way.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use arborclone_core::APP_NAME;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::Version;

/// What the installer lays beside each program file while it swaps them:
/// the new one before, the old one after (windows\program-files.nsh).
pub const NEW: &str = ".update-new";
pub const OLD: &str = ".update-old";

/// How this copy is installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    pub dir: PathBuf,
    /// "Anyone who uses this computer": Windows asks for permission.
    pub everyone: bool,
}

/// What the installer did, as far as its process says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ran {
    Exited(i32),
    /// The person said no to Windows' question: it never ran.
    Refused,
}

/// What the updater needs from the computer; tests have a stand-in.
pub trait Machine: Send + Sync + std::fmt::Debug {
    /// None: this copy did not come from the installer and is not updated.
    fn installed(&self) -> Option<Installed>;
    /// Signature, publisher, product and version of the installer, and then
    /// `run` with the file still held, so that what was checked is what
    /// runs. An error of the check comes back before `run` is called.
    fn checked(&self, setup: &Path, version: &str, run: &mut dyn FnMut() -> Result<Ran>) -> Result<Ran>;
    /// Start the helper on the job in `folder`; it outlives this process.
    /// The answer says, each time it is asked, whether it is still at work.
    fn start_helper(&self, folder: &Path) -> Result<StillAtWork>;
    /// Run the installer and wait for its end.
    fn run_installer(&self, setup: &Path, everyone: bool) -> Result<Ran>;
    /// The version a program file says it is.
    fn version_of(&self, exe: &Path) -> Option<String>;
    /// Start the installed copy, with the panel open.
    fn open_again(&self, dir: &Path) -> Result<()>;
    /// Free space where `p` is, if it can be told.
    fn free_bytes(&self, p: &Path) -> Option<u64>;
}

pub type StillAtWork = Box<dyn FnMut() -> bool + Send>;

/// `<data>/update`: everything of an update, removed when it is over.
pub fn folder(state: &Path) -> PathBuf {
    state.join("update")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Job {
    pub from: String,
    pub version: String,
    /// The release's page, for "What's new".
    pub url: String,
    pub dir: PathBuf,
    pub everyone: bool,
    pub setup: PathBuf,
    /// The program files before, by path in `dir`, with their checksums.
    pub before: BTreeMap<String, String>,
}

/// How an update ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ended {
    pub version: String,
    pub url: String,
    pub how: How,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum How {
    Done,
    /// Every program file is as it was.
    FailedUnchanged,
    /// Not every one is, or it could not be looked at.
    Failed,
    /// Windows' question was answered with no.
    Refused,
}

fn job_file(folder: &Path) -> PathBuf {
    folder.join("job.json")
}
fn ended_file(folder: &Path) -> PathBuf {
    folder.join("ended.json")
}

impl Job {
    pub fn write(&self, folder: &Path) -> Result<()> {
        arborclone_core::folder::write_safely(&job_file(folder), &serde_json::to_vec_pretty(self)?)
    }
    pub fn read(folder: &Path) -> Result<Option<Job>> {
        read_json(&job_file(folder))
    }
}

impl Ended {
    pub fn read(folder: &Path) -> Result<Option<Ended>> {
        read_json(&ended_file(folder))
    }
    fn write(&self, folder: &Path) -> Result<()> {
        arborclone_core::folder::write_safely(&ended_file(folder), &serde_json::to_vec_pretty(self)?)
    }
}

fn read_json<T: serde::de::DeserializeOwned>(p: &Path) -> Result<Option<T>> {
    match std::fs::read(p) {
        Ok(b) => Ok(Some(
            serde_json::from_slice(&b).with_context(|| format!("reading {}", p.display()))?,
        )),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("reading {}", p.display())),
    }
}

pub fn sha256_of(p: &Path) -> Result<String> {
    let mut f = std::fs::File::open(p).with_context(|| format!("opening {}", p.display()))?;
    let mut h = Sha256::new();
    let mut b = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut b)?;
        if n == 0 {
            break;
        }
        h.update(&b[..n]);
    }
    Ok(hex(&h.finalize()))
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

/// Every file of the installed copy with its checksum.
pub fn program_files(dir: &Path) -> Result<BTreeMap<String, String>> {
    fn walk(top: &Path, at: &Path, out: &mut BTreeMap<String, String>) -> Result<()> {
        for e in std::fs::read_dir(at).with_context(|| format!("looking into {}", at.display()))? {
            let e = e?;
            let p = e.path();
            let kind = e.file_type()?;
            if kind.is_dir() {
                walk(top, &p, out)?;
            } else if kind.is_file() {
                let name = p.strip_prefix(top).unwrap_or(&p).to_string_lossy().replace('\\', "/");
                out.insert(name, sha256_of(&p)?);
            }
        }
        Ok(())
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out)?;
    Ok(out)
}

/// The lock the helper holds while it works.
fn lock_file(folder: &Path) -> PathBuf {
    folder.join("helper.lock")
}

/// Held until it is dropped. `None`: another process has it.
fn try_lock(folder: &Path) -> Result<Option<std::fs::File>> {
    let p = lock_file(folder);
    let mut o = std::fs::OpenOptions::new();
    o.create(true).truncate(false).write(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Others may read it, and none may write: a second helper writes.
        const FILE_SHARE_READ: u32 = 1;
        o.share_mode(FILE_SHARE_READ);
    }
    let f = match o.open(&p) {
        Ok(f) => f,
        #[cfg(windows)]
        Err(e) if matches!(e.raw_os_error(), Some(32 | 33)) => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("opening {}", p.display())),
    };
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;
        // SAFETY: the file is open for as long as the call lasts.
        if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            return Ok(None);
        }
    }
    Ok(Some(f))
}

/// Look at what is there now. The program itself is swapped last, so its
/// version says whether all of them were. If they were not, what the
/// installer had swapped is taken back, and what it had laid ready goes,
/// where this person may do that.
pub(super) fn look(job: &Job, version_now: Option<&str>) -> How {
    let parsed = |v: &str| Version::parse(v);
    let done = version_now.and_then(parsed).is_some_and(|v| Some(v) == parsed(&job.version));
    for (name, sum) in &job.before {
        let beside = |e: &str| job.dir.join(format!("{name}{e}"));
        let old = beside(OLD);
        let _ = std::fs::remove_file(beside(NEW));
        if !old.exists() {
            continue;
        }
        let place = job.dir.join(name);
        if !done && sha256_of(&place).ok().as_ref() != Some(sum) {
            // Only what was there before the update.
            if sha256_of(&old).ok().as_ref() == Some(sum) {
                if let Err(e) = std::fs::rename(&old, &place) {
                    tracing::warn!("update: {} can't be put back: {e}", place.display());
                }
            }
            continue;
        }
        let _ = std::fs::remove_file(&old);
    }
    if done {
        return How::Done;
    }
    match program_files(&job.dir) {
        Ok(now) if now == job.before => How::FailedUnchanged,
        Ok(_) => How::Failed,
        Err(e) => {
            tracing::warn!("update: the program files can't be looked at: {e:#}");
            How::Failed
        }
    }
}

/// The helper: `--finish-update <folder>`.
pub fn help(folder: &Path, m: &dyn Machine, own_version: &str) -> Result<Ended> {
    let Some(_lock) = try_lock(folder)? else {
        bail!("an update is under way already");
    };
    let job = Job::read(folder)?.context("no update was prepared")?;
    let ran = (|| {
        super::must_be_newer(&job.version, own_version)?;
        m.checked(&job.setup, &job.version, &mut || {
            tracing::info!("update: starting the installer of {}", job.version);
            m.run_installer(&job.setup, job.everyone)
        })
    })();
    let how = match &ran {
        Ok(Ran::Refused) => How::Refused,
        _ => look(
            &job,
            m.version_of(&job.dir.join(program_name())).as_deref(),
        ),
    };
    match &ran {
        Ok(r) => tracing::info!("update to {}: {r:?}, {how:?}", job.version),
        Err(e) => tracing::warn!("update to {}: {e:#}; {how:?}", job.version),
    }
    let ended = Ended {
        version: job.version.clone(),
        url: job.url.clone(),
        how,
    };
    ended.write(folder)?;
    // After a no nothing was closed.
    if how != How::Refused {
        m.open_again(&job.dir)?;
    }
    Ok(ended)
}

pub fn program_name() -> String {
    format!("{APP_NAME}{}", std::env::consts::EXE_SUFFIX)
}

/// How the update in `folder` ended, asked by the service that runs now
/// (`own_version`). `None`: it still goes on, or there is none.
pub fn ended(folder: &Path, own_version: &str) -> Result<Option<Ended>> {
    if let Some(e) = Ended::read(folder)? {
        return Ok(Some(e));
    }
    let Some(job) = Job::read(folder)? else {
        return Ok(None);
    };
    // The helper is at work.
    let Some(_lock) = try_lock(folder)? else {
        return Ok(None);
    };
    // It may have written its answer just before it let go.
    if let Some(e) = Ended::read(folder)? {
        return Ok(Some(e));
    }
    let how = look(&job, Some(own_version));
    tracing::info!("update to {}: its helper was stopped; {how:?}", job.version);
    Ok(Some(Ended {
        version: job.version,
        url: job.url,
        how,
    }))
}

/// Everything of an update goes; `false` when something of it is still in
/// use (the helper ends a moment after it has started the app).
pub fn clear(folder: &Path) -> bool {
    match std::fs::remove_dir_all(folder) {
        Ok(()) => true,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => true,
        Err(e) => {
            tracing::debug!("{} stays for now: {e}", folder.display());
            false
        }
    }
}

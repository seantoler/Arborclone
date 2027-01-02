//! A `Provider` backed by plain folders. A placeholder for `name` is an
//! empty file `name.sclstub`; a downloaded file is the real file. Used for
//! engine tests on Linux and CI (PLAN.md §2.3). Not shipped to users in v1.
//!
//! Layout: `<root>/<drive display name>/<path>`. Files removed "to the OS
//! trash" go to `<recycle>/<n>-<name>` so tests can check nothing is lost.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use anyhow::{anyhow, bail, Context, Result};
use arborclone_core::provider::{DeletedCopy, LocalEntry, LocalScan, NameRules, Provider, ProviderEvent};
use arborclone_core::*;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

pub mod moving;

pub const STUB_EXT: &str = ".sclstub";

/// Run once when Arborclone next asks whether a file is open (tests).
type OpenCheckHook = Box<dyn FnOnce() + Send>;

pub struct StubProvider {
    root: PathBuf,
    /// What identifies the root folder on its disk (D-092).
    root_id: Option<String>,
    /// Paths that cannot be read (tests), with everything inside them.
    unreadable: Mutex<Vec<(DriveId, RelPath)>>,
    recycle: PathBuf,
    rules: NameRules,
    open: Mutex<HashSet<(DriveId, String)>>,
    /// Run once, the next time Arborclone asks whether this file is open
    /// (tests: the program writing it finishes just then).
    on_open_check: Mutex<HashMap<(DriveId, String), OpenCheckHook>>,
    /// What happens on disk right before a path is looked at, once.
    on_look: Mutex<HashMap<(DriveId, String), OpenCheckHook>>,
    /// What happens right after a drive's folder was registered, once.
    on_registered: Mutex<Option<OpenCheckHook>>,
    on_released: Mutex<Option<OpenCheckHook>>,
    /// Every step on disk takes this long (tests: a busy disk), and which
    /// steps were taken meanwhile, in order.
    slow_disk: Mutex<Option<(std::time::Duration, Vec<String>)>>,
    /// Free bytes on the disk (tests); `None`: it doesn't say.
    free: Mutex<Option<u64>>,
    tx: UnboundedSender<ProviderEvent>,
    rx: Mutex<Option<UnboundedReceiver<ProviderEvent>>>,
    seq: AtomicU64,
    /// What went to the recycle folder, and from where (original, copy).
    recycled: Mutex<Vec<(PathBuf, PathBuf)>>,
    /// Folders a test says are open, as Explorer windows would be.
    open_folders: Mutex<Vec<(DriveId, RelPath)>>,
    /// Paths a listing still shows although they are gone.
    lingering: Mutex<Vec<(DriveId, RelPath)>>,
    /// The engine's records, for the cloud name of a name shown with a
    /// look-alike (D-071).
    db: std::sync::OnceLock<std::sync::Arc<arborclone_core::db::Db>>,
    /// Folders Arborclone makes stay empty until somebody opens them, as on
    /// Windows; which ones nobody has opened yet.
    on_demand: std::sync::atomic::AtomicBool,
    unlisted: Mutex<HashSet<(DriveId, RelPath)>>,
}

pub fn fingerprint(meta: &std::fs::Metadata) -> LocalFingerprint {
    let mtime_ns = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos() as i64)
        .unwrap_or(0);
    LocalFingerprint {
        size: meta.len() as i64,
        mtime_ns,
    }
}

impl StubProvider {
    pub fn new(root: impl Into<PathBuf>, recycle: impl Into<PathBuf>) -> Self {
        let (tx, rx) = unbounded_channel();
        let root = root.into();
        let recycle = recycle.into();
        let _ = std::fs::create_dir_all(&root);
        let _ = std::fs::create_dir_all(&recycle);
        Self {
            root_id: arborclone_core::folder::folder_id(&root).ok().flatten(),
            unreadable: Mutex::new(Vec::new()),
            root,
            recycle,
            rules: NameRules::POSIX,
            open: Mutex::new(HashSet::new()),
            on_open_check: Mutex::new(HashMap::new()),
            on_look: Mutex::new(HashMap::new()),
            on_registered: Mutex::new(None),
            on_released: Mutex::new(None),
            slow_disk: Mutex::new(None),
            free: Mutex::new(None),
            tx,
            rx: Mutex::new(Some(rx)),
            seq: AtomicU64::new(0),
            recycled: Mutex::new(Vec::new()),
            open_folders: Mutex::new(Vec::new()),
            lingering: Mutex::new(Vec::new()),
            db: std::sync::OnceLock::new(),
            on_demand: Default::default(),
            unlisted: Default::default(),
        }
    }

    /// From now on a folder Arborclone makes is filled when it is opened
    /// ([`Self::open_folder`]), as on Windows.
    pub fn fill_on_demand(&self) {
        self.on_demand.store(true, Ordering::Relaxed);
    }

    /// Folders of `d` on disk that nobody has opened yet.
    pub fn unlisted(&self, d: &Drive) -> Vec<RelPath> {
        let g = self.unlisted.lock().unwrap();
        let mut v: Vec<RelPath> = g
            .iter()
            .filter(|(id, p)| *id == d.id && self.path_of(d, p).is_dir())
            .map(|(_, p)| p.clone())
            .collect();
        v.sort();
        v
    }

    /// The user opens a folder nobody has opened yet. What it shows is what
    /// the records said when the listing began, `kids`; anything can have
    /// happened since. Nothing looks again afterwards, unlike on Windows:
    /// what came back or was new in between is missed.
    pub fn open_folder(&self, d: &Drive, p: &RelPath, mut kids: Vec<arborclone_core::db::Item>) -> Result<()> {
        let db = self.db.get().ok_or_else(|| anyhow!("no engine yet"))?;
        kids.retain(|c| c.local_state != LocalState::Trashed && c.unsyncable.is_none());
        // A cloud item that went meanwhile is not shown.
        kids.retain(|c| matches!(db.item(d.id, &c.path), Ok(Some(_))));
        let metas: Vec<ItemMeta> = kids.iter().map(|c| c.meta()).collect();
        self.upsert_placeholders(d, p, &metas)?;
        self.unlisted.lock().unwrap().remove(&(d.id, p.clone()));
        db.note_seen_here(d.id, kids.iter().map(|c| &c.path), true)?;
        Ok(())
    }

    /// The user deletes a folder with all that is in it. What is only in
    /// the cloud goes for good, the rest to the recycle folder.
    pub fn delete_folder(&self, d: &Drive, p: &RelPath) -> Result<()> {
        self.unlisted
            .lock()
            .unwrap()
            .retain(|(id, x)| *id != d.id || !x.starts_with(p));
        self.to_recycle(&self.path_of(d, p))
    }

    /// Makes `p` and the folders above it, as far as they are missing.
    fn make_folder(&self, d: &Drive, p: &RelPath) -> Result<()> {
        if !self.on_demand.load(Ordering::Relaxed) || p.is_root() {
            return Ok(std::fs::create_dir_all(self.path_of(d, p))?);
        }
        let real = self.path_of(d, p);
        if !real.is_dir() {
            self.make_folder(d, &p.parent().unwrap_or_default())?;
            std::fs::create_dir_all(&real)?;
            self.unlisted.lock().unwrap().insert((d.id, p.clone()));
        }
        Ok(())
    }

    /// The disk has this much room from now on (tests).
    pub fn set_free(&self, bytes: Option<u64>) {
        *self.free.lock().unwrap() = bytes;
    }

    /// Every look at the disk, and every other step on it, takes `each`
    /// from now on: a disk so busy that Windows is slow to answer.
    pub fn slow_disk(&self, each: std::time::Duration) {
        *self.slow_disk.lock().unwrap() = Some((each, Vec::new()));
    }

    /// The disk answers at once again. The steps it was slow for.
    pub fn disk_is_quick_again(&self) -> Vec<String> {
        self.slow_disk.lock().unwrap().take().map(|x| x.1).unwrap_or_default()
    }

    fn on_disk(&self, step: &str, path: &str) {
        let each = {
            let mut g = self.slow_disk.lock().unwrap();
            let Some((each, steps)) = g.as_mut() else { return };
            steps.push(format!("{step} {path}"));
            *each
        };
        std::thread::sleep(each);
    }

    pub fn with_rules(mut self, rules: NameRules) -> Self {
        self.rules = rules;
        self
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn recycle_dir(&self) -> &Path {
        &self.recycle
    }

    pub fn drive_dir(&self, d: &Drive) -> PathBuf {
        self.root.join(&d.display_name)
    }

    /// Where the cloud path `p` is on disk, each name as it is shown here
    /// (D-071).
    pub fn path_of(&self, d: &Drive, p: &RelPath) -> PathBuf {
        let mut x = self.drive_dir(d);
        for seg in p.as_str().split('/').filter(|s| !s.is_empty()) {
            x.push(&*arborclone_core::names::to_local(seg, self.rules));
        }
        x
    }

    /// The cloud path of `name`, a name on disk inside the cloud folder
    /// `parent` (D-071).
    fn cloud_child(&self, d: &Drive, parent: &RelPath, name: &str) -> RelPath {
        let siblings: Vec<String> = if arborclone_core::names::may_be_mapped(name) {
            self.db
                .get()
                .and_then(|db| db.children(d.id, parent).ok())
                .unwrap_or_default()
                .into_iter()
                .map(|c| c.path.name().to_string())
                .collect()
        } else {
            Vec::new()
        };
        parent.join(&arborclone_core::names::cloud_name(name, self.rules, &siblings))
    }

    fn stub_of(&self, d: &Drive, p: &RelPath) -> PathBuf {
        let real = self.path_of(d, p);
        let mut s = real.into_os_string();
        s.push(STUB_EXT);
        PathBuf::from(s)
    }

    /// Files and folders that cannot be read from now on, as with no
    /// permission or a failing disk (tests). Empty: all can be again.
    pub fn set_unreadable(&self, paths: Vec<(DriveId, RelPath)>) {
        *self.unreadable.lock().unwrap() = paths;
    }

    fn check_readable(&self, d: DriveId, p: &RelPath) -> Result<()> {
        let g = self.unreadable.lock().unwrap();
        if g.iter().any(|(id, u)| *id == d && p.starts_with(u)) {
            bail!("{p} cannot be read: access is denied");
        }
        Ok(())
    }

    fn root_there(&self) -> bool {
        arborclone_core::folder::is_same_folder(&self.root, self.root_id.as_deref())
    }

    fn require_root(&self) -> Result<()> {
        if self.root_there() {
            Ok(())
        } else {
            Err(arborclone_core::folder::FolderMissing(self.root.clone()).into())
        }
    }

    /// Mark a file as open by some program (tests).
    pub fn set_open(&self, d: DriveId, p: &RelPath, open: bool) {
        let mut g = self.open.lock().unwrap();
        if open {
            g.insert((d, p.as_str().to_string()));
        } else {
            g.remove(&(d, p.as_str().to_string()));
        }
    }

    /// Run `f` once, the next time Arborclone asks whether the file at `p`
    /// is open (tests).
    pub fn when_asked_if_open(&self, d: DriveId, p: &RelPath, f: impl FnOnce() + Send + 'static) {
        self.on_open_check
            .lock()
            .unwrap()
            .insert((d, p.as_str().to_string()), Box::new(f));
    }

    /// Run `f` when a drive's folder was registered: what Windows still had
    /// to say, or a look at the folder that was due, at that moment.
    pub fn when_registered(&self, f: impl FnOnce() + Send + 'static) {
        *self.on_registered.lock().unwrap() = Some(Box::new(f));
    }

    /// Run `f` when the cloud-only files of a drive were taken out of its
    /// folder, before the engine goes on: a step that runs at that moment.
    pub fn when_released(&self, f: impl FnOnce() + Send + 'static) {
        *self.on_released.lock().unwrap() = Some(Box::new(f));
    }

    /// Run `f` the next time the engine looks at `p`, right before it does:
    /// a folder or a disk that goes away, or comes back, at that instant.
    pub fn when_looked_at(&self, d: DriveId, p: &RelPath, f: impl FnOnce() + Send + 'static) {
        self.on_look
            .lock()
            .unwrap()
            .insert((d, p.as_str().to_string()), Box::new(f));
    }

    /// Send an OS event, as Explorer / Finder would.
    pub fn emit(&self, ev: ProviderEvent) {
        let _ = self.tx.send(ev);
    }

    /// The user deletes `p` to the recycle folder (Explorer's Delete key),
    /// and the OS reports it.
    pub fn user_recycle(&self, d: &Drive, p: &RelPath) -> Result<()> {
        self.to_recycle(&self.path_of(d, p))?;
        self.emit(ProviderEvent::LocalDeleted {
            drive: d.id,
            path: p.clone(),
        });
        Ok(())
    }

    /// Say which folders are "open in Explorer" (tests of hot polling).
    /// For tests: a folder listing goes on showing `p` as a folder
    /// although nothing is there, as Windows lists a folder that was
    /// removed until the last program lets go of it.
    pub fn list_although_gone(&self, d: DriveId, p: &RelPath) {
        self.lingering.lock().unwrap().push((d, p.clone()));
    }

    /// The listings are true again.
    pub fn list_what_is_there(&self) {
        self.lingering.lock().unwrap().clear();
    }

    pub fn set_open_folders(&self, folders: Vec<(DriveId, RelPath)>) {
        *self.open_folders.lock().unwrap() = folders;
    }

    fn to_recycle(&self, path: &Path) -> Result<()> {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let dest = self
            .recycle
            .join(format!("{}-{}", self.seq.fetch_add(1, Ordering::Relaxed), name));
        if std::fs::rename(path, &dest).is_err() {
            // Different file system: copy then remove.
            if path.is_dir() {
                copy_dir(path, &dest)?;
                std::fs::remove_dir_all(path)?;
            } else {
                std::fs::copy(path, &dest)?;
                std::fs::remove_file(path)?;
            }
        }
        self.recycled.lock().unwrap().push((path.to_path_buf(), dest));
        Ok(())
    }

    fn walk(&self, d: &Drive, dir: &Path, rel: &RelPath, s: &mut LocalScan) -> Result<()> {
        use arborclone_core::folder::clearly_absent;
        if self.check_readable(d.id, rel).is_err() {
            s.unread.push(rel.clone());
            return Ok(());
        }
        let rd = match std::fs::read_dir(dir) {
            Ok(r) => r,
            Err(e) if clearly_absent(&e) => return self.require_root(),
            Err(_) => {
                s.unread.push(rel.clone());
                return Ok(());
            }
        };
        for e in rd {
            let Ok(e) = e else {
                s.unread.push(rel.clone());
                return Ok(());
            };
            let name = e.file_name().to_string_lossy().to_string();
            let child = self.cloud_child(d, rel, name.strip_suffix(STUB_EXT).unwrap_or(&name));
            if self.check_readable(d.id, &child).is_err() {
                s.unread.push(child);
                continue;
            }
            let meta = match std::fs::symlink_metadata(e.path()) {
                Ok(m) => m,
                Err(e) if clearly_absent(&e) => continue,
                Err(_) => {
                    s.unread.push(child);
                    continue;
                }
            };
            let out = &mut s.entries;
            if meta.is_dir() {
                let p = self.cloud_child(d, rel, &name);
                out.push(LocalEntry {
                    path: p.clone(),
                    status: LocalStatus::Dir,
                });
                self.walk(d, &e.path(), &p, s)?;
            } else if let Some(base) = name.strip_suffix(STUB_EXT) {
                let p = self.cloud_child(d, rel, base);
                // A real file next to a stub wins.
                if !self.path_of(d, &p).exists() {
                    out.push(LocalEntry {
                        path: p,
                        status: LocalStatus::Placeholder,
                    });
                }
            } else if meta.is_file() {
                out.push(LocalEntry {
                    path: self.cloud_child(d, rel, &name),
                    status: LocalStatus::File(fingerprint(&meta)),
                });
            }
        }
        Ok(())
    }
}

fn copy_dir(from: &Path, to: &Path) -> Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let t = to.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_dir(&e.path(), &t)?;
        } else {
            std::fs::copy(e.path(), t)?;
        }
    }
    Ok(())
}

impl Provider for StubProvider {
    fn folder_there(&self) -> bool {
        self.on_disk("folder_there", "");
        self.root_there()
    }

    fn folder_path(&self) -> PathBuf {
        self.root.clone()
    }

    fn free_bytes(&self, _at: &Path) -> Option<u64> {
        *self.free.lock().unwrap()
    }

    fn register_drive(&self, drive: &Drive) -> Result<()> {
        self.require_root()?;
        std::fs::create_dir_all(self.drive_dir(drive))?;
        let hook = self.on_registered.lock().unwrap().take();
        if let Some(f) = hook {
            f();
        }
        Ok(())
    }

    fn unregister_drive(&self, drive: &Drive) -> Result<()> {
        let dir = self.drive_dir(drive);
        if dir.exists() {
            if !dir.starts_with(&self.root) {
                bail!("refusing to remove {} outside the sync root", dir.display());
            }
            std::fs::remove_dir_all(&dir)?;
        }
        Ok(())
    }

    fn release_drive(&self, drive: &Drive) -> Result<()> {
        // Placeholders here are `.sclstub` files: they go, the rest stays.
        fn walk(dir: &std::path::Path) -> Result<()> {
            for e in std::fs::read_dir(dir)?.flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p)?;
                } else if p
                    .extension()
                    .map(|x| x == STUB_EXT.trim_start_matches('.'))
                    .unwrap_or(false)
                {
                    std::fs::remove_file(&p)?;
                }
            }
            Ok(())
        }
        let dir = self.drive_dir(drive);
        if dir.is_dir() {
            if !dir.starts_with(&self.root) {
                bail!("refusing to change {} outside the sync root", dir.display());
            }
            walk(&dir)?;
        }
        let f = self.on_released.lock().unwrap().take();
        if let Some(f) = f {
            f();
        }
        Ok(())
    }

    fn upsert_placeholders(&self, drive: &Drive, parent: &RelPath, items: &[ItemMeta]) -> Result<()> {
        self.require_root()?;
        self.make_folder(drive, parent)?;
        for it in items {
            if it.is_dir {
                self.make_folder(drive, &it.path)?;
            } else if !self.path_of(drive, &it.path).exists() {
                let stub = self.stub_of(drive, &it.path);
                if !stub.exists() {
                    std::fs::write(&stub, b"")?;
                }
            }
        }
        Ok(())
    }

    fn remove_local(&self, drive: &Drive, path: &RelPath) -> Result<()> {
        self.on_disk("remove_local", path.as_str());
        let real = self.path_of(drive, path);
        if real.exists() {
            self.to_recycle(&real)?;
        }
        let stub = self.stub_of(drive, path);
        if stub.exists() {
            std::fs::remove_file(stub)?;
        }
        Ok(())
    }

    fn set_state(&self, drive: &Drive, path: &RelPath, state: LocalState) -> Result<()> {
        self.on_disk("set_state", path.as_str());
        if state == LocalState::Placeholder {
            let real = self.path_of(drive, path);
            if real.is_file() {
                std::fs::remove_file(&real)?;
                std::fs::write(self.stub_of(drive, path), b"")?;
            }
        }
        Ok(())
    }

    fn is_open(&self, drive: &Drive, path: &RelPath) -> Result<bool> {
        self.on_disk("is_open", path.as_str());
        let hook = self
            .on_open_check
            .lock()
            .unwrap()
            .remove(&(drive.id, path.as_str().to_string()));
        if let Some(f) = hook {
            f();
        }
        Ok(self
            .open
            .lock()
            .unwrap()
            .contains(&(drive.id, path.as_str().to_string())))
    }

    fn local_status(&self, drive: &Drive, path: &RelPath) -> Result<LocalStatus> {
        self.on_disk("local_status", path.as_str());
        let hook = self
            .on_look
            .lock()
            .unwrap()
            .remove(&(drive.id, path.as_str().to_string()));
        if let Some(f) = hook {
            f();
        }
        self.check_readable(drive.id, path)?;
        let real = self.path_of(drive, path);
        match std::fs::symlink_metadata(&real) {
            Ok(m) if m.is_dir() => return Ok(LocalStatus::Dir),
            Ok(m) if m.is_file() => return Ok(LocalStatus::File(fingerprint(&m))),
            Ok(_) => {}
            Err(e) if arborclone_core::folder::clearly_absent(&e) => {}
            Err(e) => return Err(e).with_context(|| format!("looking at {path}")),
        }
        if !path.is_root() && self.stub_of(drive, path).is_file() {
            return Ok(LocalStatus::Placeholder);
        }
        // Gone only if the folder it was in is still the one.
        self.require_root()?;
        if std::fs::symlink_metadata(&real).is_ok() {
            // The folder came back just now: look again.
            bail!("{path} was looked at while the folder came back");
        }
        Ok(LocalStatus::Absent)
    }

    fn content_path(&self, drive: &Drive, path: &RelPath) -> PathBuf {
        self.path_of(drive, path)
    }

    fn commit_download(
        &self,
        drive: &Drive,
        path: &RelPath,
        staged: &Path,
        _meta: &ItemMeta,
        expected: LocalStatus,
    ) -> Result<LocalFingerprint> {
        let now = self.local_status(drive, path)?;
        let ok = match (expected, now) {
            (LocalStatus::File(a), LocalStatus::File(b)) => a == b,
            // A placeholder that vanished meanwhile was deleted by the user:
            // the download must not bring it back.
            (LocalStatus::Placeholder, LocalStatus::Placeholder) => true,
            (LocalStatus::Absent, LocalStatus::Placeholder | LocalStatus::Absent) => true,
            _ => false,
        };
        if !ok {
            return Err(anyhow!("{path} changed locally ({now:?}, expected {expected:?})"));
        }
        self.require_root()?;
        let real = self.path_of(drive, path);
        self.make_folder(drive, &path.parent().unwrap_or_default())?;
        if std::fs::rename(staged, &real).is_err() {
            std::fs::copy(staged, &real).with_context(|| format!("placing {}", real.display()))?;
        }
        let stub = self.stub_of(drive, path);
        if stub.exists() {
            std::fs::remove_file(stub)?;
        }
        Ok(fingerprint(&std::fs::metadata(&real)?))
    }

    fn rename_local(&self, drive: &Drive, from: &RelPath, to: &RelPath) -> Result<()> {
        let (src, dst) = if self.path_of(drive, from).exists() {
            (self.path_of(drive, from), self.path_of(drive, to))
        } else if self.stub_of(drive, from).exists() {
            (self.stub_of(drive, from), self.stub_of(drive, to))
        } else {
            bail!("{from} does not exist locally");
        };
        if dst.exists() || self.path_of(drive, to).exists() || self.stub_of(drive, to).exists() {
            bail!("{to} already exists locally; not overwriting it");
        }
        self.make_folder(drive, &to.parent().unwrap_or_default())?;
        std::fs::rename(src, dst)?;
        // A folder takes along which of its folders nobody has opened.
        let mut g = self.unlisted.lock().unwrap();
        let moved: Vec<_> = g
            .iter()
            .filter(|(id, p)| *id == drive.id && p.starts_with(from))
            .cloned()
            .collect();
        for x in moved {
            g.remove(&x);
            if let Some(p) = x.1.rebase(from, to) {
                g.insert((x.0, p));
            }
        }
        Ok(())
    }

    fn copy_local(&self, drive: &Drive, from: &RelPath, to: &RelPath) -> Result<()> {
        self.on_disk("copy_local", from.as_str());
        let dst = self.path_of(drive, to);
        if let Some(p) = dst.parent() {
            std::fs::create_dir_all(p)?;
        }
        std::fs::copy(self.path_of(drive, from), dst)?;
        Ok(())
    }

    fn create_dir(&self, drive: &Drive, path: &RelPath) -> Result<()> {
        self.require_root()?;
        std::fs::create_dir_all(self.path_of(drive, path))?;
        Ok(())
    }

    fn scan_known(&self, drive: &Drive) -> Result<LocalScan> {
        self.on_disk("scan_known", "all");
        self.require_root()?;
        let mut out = LocalScan::default();
        self.walk(drive, &self.drive_dir(drive), &RelPath::root(), &mut out)?;
        for (d, p) in self.lingering.lock().unwrap().iter() {
            if *d == drive.id && !out.entries.iter().any(|e| &e.path == p) {
                out.entries.push(LocalEntry {
                    path: p.clone(),
                    status: LocalStatus::Dir,
                });
            }
        }
        Ok(out)
    }

    fn is_populated(&self, drive: &Drive, dir: &RelPath) -> bool {
        self.on_disk("is_populated", dir.as_str());
        // As Windows: a folder that is not there has not been listed.
        self.path_of(drive, dir).is_dir() && !self.unlisted.lock().unwrap().contains(&(drive.id, dir.clone()))
    }

    fn refresh_in_sync(&self, _drive: &Drive, path: &RelPath) -> Result<()> {
        self.on_disk("refresh_in_sync", path.as_str());
        Ok(())
    }

    fn mark_dir_synced(&self, _drive: &Drive, path: &RelPath) -> Result<()> {
        self.on_disk("mark_dir_synced", path.as_str());
        Ok(())
    }

    fn name_rules(&self) -> NameRules {
        self.rules
    }

    fn attach_db(&self, db: std::sync::Arc<arborclone_core::db::Db>) {
        let _ = self.db.set(db);
    }

    fn open_folders(&self, drive: &Drive) -> Vec<RelPath> {
        self.open_folders
            .lock()
            .unwrap()
            .iter()
            .filter(|(d, _)| *d == drive.id)
            .map(|(_, p)| p.clone())
            .collect()
    }

    fn find_deleted_copy(&self, d: &Drive, p: &RelPath, fp: &LocalFingerprint) -> Result<Option<DeletedCopy>> {
        let original = self.path_of(d, p);
        let g = self.recycled.lock().unwrap();
        // The most recent matching copy.
        for (from, copy) in g.iter().rev() {
            if from == &original && copy.is_file() {
                if let Ok(m) = std::fs::metadata(copy) {
                    if &fingerprint(&m) == fp {
                        return Ok(Some(DeletedCopy {
                            content: copy.clone(),
                            record: None,
                        }));
                    }
                }
            }
        }
        Ok(None)
    }

    fn take_deleted_copy(&self, copy: &DeletedCopy, to: &Path) -> Result<()> {
        std::fs::rename(&copy.content, to)
            .or_else(|_| std::fs::copy(&copy.content, to).and_then(|_| std::fs::remove_file(&copy.content)))
            .with_context(|| format!("taking {} back", copy.content.display()))?;
        self.recycled.lock().unwrap().retain(|(_, c)| c != &copy.content);
        Ok(())
    }

    fn take_events(&self) -> Option<UnboundedReceiver<ProviderEvent>> {
        self.rx.lock().unwrap().take()
    }
}

//! Moving the whole Arborclone folder (docs/design/MOVE-FOLDER.md, D-101).
//!
//! A small file in the data folder, the [`Record`], says what is being
//! moved and how far it got, and is written before each step it names. What
//! happens after a restart is decided by it alone, so a move that is cut
//! off anywhere is either undone or finished, never half done. On the same
//! disk the folder is renamed. To another disk the files with content are
//! copied and proven; the old ones are deleted only when the new folder is
//! in use and complete. Nothing here can reach a cloud.

pub mod disk;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

pub use disk::{Blocked, Cancelled, Found, Kind, MoveDisk};

use crate::folder::{clearly_absent, is_same_folder, remove_patiently, write_safely};
use crate::types::LocalFingerprint;
use crate::APP_NAME;

/// The version of [`Record`] this program writes and understands.
const VERSION: u32 = 1;

/// How far a move got. Each is written before its own work begins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    /// Transfers under way finish, or files are copied. The old folder is
    /// in use; a start undoes the move.
    Copying,
    /// Nothing is connected: the last changes are copied and the folder
    /// gets its new name.
    Switching,
    /// The new folder has everything and was never connected: if it cannot
    /// be, back to the old one.
    Settling,
    /// The new folder is in use: cloud-only files are put back, then the
    /// old files go. Only forward from here.
    Clearing,
    /// The new folder could not be used: back to the old one.
    Undoing,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub version: u32,
    /// Tells this move's working folder from anything else.
    pub id: String,
    pub from: PathBuf,
    pub to: PathBuf,
    pub same_disk: bool,
    /// What identifies the folder that is moved, on its disk.
    pub from_id: Option<String>,
    /// The same of the new folder, once made (another disk).
    pub to_id: Option<String>,
    pub stage: Stage,
    /// The size of the files with content.
    pub bytes: u64,
    /// Why it is being undone, in plain words.
    #[serde(default)]
    pub why: Option<String>,
    /// The highest folder above the new place that the move made.
    #[serde(default)]
    pub made_above: Option<PathBuf>,
}

pub fn record_file(state: &Path) -> PathBuf {
    state.join("move.json")
}

fn list_file(state: &Path) -> PathBuf {
    state.join("move-files.jsonl")
}

/// The records as they were when the move began.
pub fn database_copy(state: &Path) -> PathBuf {
    state.join("state-before-move.db")
}

impl Record {
    pub fn new(from: &Path, to: &Path, same_disk: bool) -> Result<Self> {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        Ok(Self {
            version: VERSION,
            id: format!("{now}"),
            from: from.to_path_buf(),
            to: to.to_path_buf(),
            same_disk,
            from_id: crate::folder::folder_id(from).with_context(|| format!("looking at {}", from.display()))?,
            to_id: None,
            stage: Stage::Copying,
            bytes: 0,
            why: None,
            made_above: None,
        })
    }

    /// The move under way, if one is. One that this version does not
    /// understand is an error: whoever wrote it has to finish it.
    pub fn load(state: &Path) -> Result<Option<Self>> {
        let p = record_file(state);
        let text = match std::fs::read(&p) {
            Ok(t) => t,
            Err(e) if clearly_absent(&e) => return Ok(None),
            Err(e) => return Err(e).with_context(|| format!("reading {}", p.display())),
        };
        #[derive(Deserialize)]
        struct Version {
            version: u32,
        }
        let v: Version =
            serde_json::from_slice(&text).with_context(|| format!("{} can't be understood", p.display()))?;
        if v.version != VERSION {
            bail!("a newer version of {APP_NAME} is moving its folder. Start that version to let it finish.");
        }
        Ok(Some(
            serde_json::from_slice(&text).with_context(|| format!("{} can't be understood", p.display()))?,
        ))
    }

    /// What identifies the folder in the new place.
    pub fn new_id(&self) -> Option<&str> {
        if self.same_disk {
            self.from_id.as_deref()
        } else {
            self.to_id.as_deref()
        }
    }

    pub fn save(&self, state: &Path) -> Result<()> {
        write_safely(&record_file(state), &serde_json::to_vec_pretty(self)?)
    }

    /// Write down that the move is at `stage` now.
    pub fn at(&mut self, state: &Path, stage: Stage) -> Result<()> {
        let before = std::mem::replace(&mut self.stage, stage);
        self.save(state).inspect_err(|_| self.stage = before)
    }

    /// The move is over. Its record goes first: with a record and no list,
    /// no start could ever finish it. What is left of the rest after that
    /// is of no use to anyone, and goes at a later start.
    pub fn done(state: &Path) -> Result<()> {
        remove_patiently(&record_file(state))?;
        Self::clear_rest(state);
        Ok(())
    }

    /// The other files of a move that is over. Only with no record there.
    pub fn clear_rest(state: &Path) {
        for p in [list_file(state), database_copy(state)] {
            if let Err(e) = remove_patiently(&p) {
                tracing::warn!("{e:#}; tried again at the next start");
            }
        }
    }

    /// Where the copies are put together, beside the new place, so that
    /// giving them their name is one rename.
    pub fn work(&self) -> PathBuf {
        let name = format!("{APP_NAME}-moving-{}", self.id);
        self.to.parent().unwrap_or(Path::new("")).join(name)
    }
}

/// Something of the old folder, on the move's list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub path: PathBuf,
    /// "file" (copied), "cloud" (only in the cloud) or "dir".
    pub kind: String,
    #[serde(default)]
    pub size: i64,
    #[serde(default)]
    pub mtime_ns: i64,
    #[serde(default)]
    pub change: i64,
    /// The SHA-256 of what was copied.
    #[serde(default)]
    pub sum: String,
}

impl Entry {
    pub fn is_file(&self) -> bool {
        self.kind == "file"
    }
    /// Whether a file as `fp` describes it is the one that was copied.
    pub fn is(&self, fp: &LocalFingerprint) -> bool {
        self.stamp() == *fp
    }
    /// Whether the cloud has it as it is here (`Engine::uploaded_files`).
    pub fn is_in(&self, uploaded: &HashMap<String, LocalFingerprint>, places: &Places) -> bool {
        uploaded.get(&places.key(&self.path)).is_some_and(|fp| self.is(fp))
    }
    fn stamp(&self) -> LocalFingerprint {
        LocalFingerprint {
            size: self.size,
            mtime_ns: self.mtime_ns,
        }
    }
}

/// Everything in the old folder, by its path in it.
pub type List = BTreeMap<PathBuf, Entry>;

pub fn save_list(state: &Path, list: &List) -> Result<()> {
    let mut out = Vec::new();
    for e in list.values() {
        serde_json::to_writer(&mut out, e).with_context(|| format!("{} can't be written down", e.path.display()))?;
        out.push(b'\n');
    }
    write_safely(&list_file(state), &out)
}

pub fn load_list(state: &Path) -> Result<List> {
    let p = list_file(state);
    let text = std::fs::read_to_string(&p).with_context(|| format!("reading {}", p.display()))?;
    text.lines()
        .filter(|l| !l.is_empty())
        .map(|l| {
            let e: Entry = serde_json::from_str(l).with_context(|| format!("{} can't be understood", p.display()))?;
            Ok((e.path.clone(), e))
        })
        .collect()
}

/// What was where in the old folder, found by the names the records use.
#[derive(Debug, Default)]
pub struct Places {
    kinds: HashMap<String, String>,
    /// Size and time of the cloud-only files, as the old folder showed them.
    looked: HashMap<String, (i64, i64)>,
    fold_case: bool,
}

impl Places {
    pub fn new(disk: &dyn MoveDisk, list: &List) -> Self {
        let mut p = Self {
            kinds: HashMap::new(),
            looked: HashMap::new(),
            fold_case: disk.names_fold_case(),
        };
        for e in list.values() {
            let k = p.key(&disk.name_shown(&e.path));
            if e.kind == "cloud" && e.mtime_ns != 0 {
                p.looked.insert(k.clone(), (e.size, e.mtime_ns));
            }
            p.kinds.insert(k, e.kind.clone());
        }
        p
    }
    /// The form `path`, seen from the Arborclone folder, is kept in.
    pub fn key(&self, path: &Path) -> String {
        let s = path
            .components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/");
        if self.fold_case {
            s.to_lowercase()
        } else {
            s
        }
    }
    /// "file", "cloud" or "dir"; `None` for what was not there.
    pub fn kind(&self, key: &str) -> Option<&str> {
        self.kinds.get(key).map(String::as_str)
    }
    /// The time the old folder showed for a cloud-only file of `size`. It can
    /// be another one than the cloud's: a service that sets its own time for
    /// an upload (Drime), and the file made here and freed since.
    pub fn time_shown(&self, key: &str, size: i64) -> Option<i64> {
        self.looked.get(key).filter(|(s, _)| *s == size).map(|(_, t)| *t)
    }
    pub fn cloud_only(&self) -> impl Iterator<Item = &str> {
        self.kinds
            .iter()
            .filter(|(_, k)| *k == "cloud")
            .map(|(p, _)| p.as_str())
    }
}

/// The files with content, as [`copy_changes`] would list them, without
/// what is in them.
pub fn list_of(found: &[Found]) -> List {
    let files = found.iter().filter(|f| f.kind == Kind::File);
    files
        .map(|f| {
            let e = Entry {
                path: f.path.clone(),
                kind: "file".into(),
                size: f.stamp.size,
                mtime_ns: f.stamp.mtime_ns,
                change: f.change,
                sum: String::new(),
            };
            (f.path.clone(), e)
        })
        .collect()
}

/// The size of the files with content, all that is copied.
pub fn size_of(found: &[Found]) -> u64 {
    found
        .iter()
        .filter(|f| f.kind == Kind::File)
        .map(|f| f.stamp.size.max(0) as u64)
        .sum()
}

/// The free space a move of `bytes` asks for: the files and some room, the
/// larger of 1 GB and 5 %.
pub fn needed(bytes: u64) -> u64 {
    bytes + (bytes / 20).max(1_000_000_000)
}

/// What stops a move whatever is copied: links, encrypted files, and names
/// that the new folder could not hold as they are.
pub fn stopped_by(disk: &dyn MoveDisk, root: &Path, found: &[Found]) -> Option<Blocked> {
    let other = found.iter().find_map(|f| match f.kind {
        Kind::Link => Some(Blocked::Link(root.join(&f.path))),
        Kind::Encrypted => Some(Blocked::Encrypted(root.join(&f.path))),
        Kind::OddName => Some(Blocked::OddName(root.join(&f.path))),
        _ => None,
    });
    if other.is_some() || !disk.names_fold_case() {
        return other;
    }
    // A folder can be told to hold "A.txt" and "a.txt" at once; a new one
    // is not, and the second copy would take the first one's place.
    let mut names = std::collections::HashSet::with_capacity(found.len());
    found
        .iter()
        .find(|f| !names.insert(as_the_disk_compares(&f.path)))
        .map(|f| Blocked::Twin(root.join(&f.path)))
}

/// `p` in the form in which Windows takes two names for one: letter by
/// letter, and only where the capital is one letter too.
fn as_the_disk_compares(p: &Path) -> String {
    p.to_string_lossy()
        .chars()
        .map(|c| {
            let mut up = c.to_uppercase();
            match (up.next(), up.next()) {
                (Some(u), None) => u,
                _ => c,
            }
        })
        .collect()
}

/// Bring `work` in line with `from`: copy what is new or changed since the
/// list was made, and take out what is gone. The answer is something that
/// was, the last of it: only `None` says that the copies are what is in
/// `from`. A file that changes under its copying is not copied, and is that
/// something. A file that a program is writing stops it ([`Blocked::Open`]);
/// what was copied by then stays on the list. `on` hears of bytes copied, or
/// taken off again when a file is copied anew, and can stop it.
pub fn copy_changes(
    disk: &dyn MoveDisk,
    from: &Path,
    work: &Path,
    list: &mut List,
    on: &dyn Fn(i64) -> Result<()>,
) -> Result<Option<PathBuf>> {
    let found = disk::walk(disk, from, &|| on(0))?;
    if let Some(b) = stopped_by(disk, from, &found) {
        return Err(b.into());
    }
    let mut changed = None;
    let now: HashMap<&PathBuf, &str> = found.iter().map(|f| (&f.path, kind_name(f.kind))).collect();
    // What is gone, from the inside out; also what is of another kind now.
    let gone: Vec<Entry> = list
        .values()
        .rev()
        .filter(|e| now.get(&e.path) != Some(&e.kind.as_str()))
        .cloned()
        .collect();
    for e in gone {
        let at = work.join(&e.path);
        match e.kind.as_str() {
            "file" => {
                disk::remove_ours(&at);
                on(-e.size)?;
            }
            // Not empty yet if a file in it is copied anew below.
            "dir" => drop(std::fs::remove_dir(&at)),
            _ => {}
        }
        list.remove(&e.path);
        changed = Some(e.path);
    }
    let mut open = Vec::new();
    for f in &found {
        on(0)?;
        let (src, dst) = (from.join(&f.path), work.join(&f.path));
        let mut entry = Entry {
            path: f.path.clone(),
            kind: kind_name(f.kind).into(),
            size: f.stamp.size,
            mtime_ns: f.stamp.mtime_ns,
            change: f.change,
            sum: String::new(),
        };
        match f.kind {
            Kind::Dir => {
                if !list.contains_key(&f.path) {
                    std::fs::create_dir_all(&dst).with_context(|| format!("making {}", dst.display()))?;
                    entry.size = 0;
                    entry.mtime_ns = 0;
                    list.insert(f.path.clone(), entry);
                    changed = Some(f.path.clone());
                }
            }
            Kind::CloudOnly => {
                if list.insert(f.path.clone(), entry).is_none() {
                    changed = Some(f.path.clone());
                }
            }
            Kind::File => {
                if disk.is_open_for_writing(&src)? {
                    // The others are copied meanwhile.
                    open.push(src);
                    continue;
                }
                if let Some(e) = list.get_mut(&f.path) {
                    if e.stamp() == f.stamp && (e.change == f.change || disk::sum(&src, false, &|_| on(0))? == e.sum) {
                        e.change = f.change;
                        continue;
                    }
                    on(-e.size)?;
                    list.remove(&f.path);
                }
                disk::remove_ours(&dst);
                changed = Some(f.path.clone());
                let copied = std::cell::Cell::new(0i64);
                let r = disk::copy(&src, &dst, &|n| {
                    copied.set(copied.get() + n as i64);
                    on(n as i64)
                });
                match r {
                    Ok(sum) => {
                        entry.sum = sum;
                        list.insert(f.path.clone(), entry);
                    }
                    Err(e) => {
                        let _ = on(-copied.get());
                        // Deleted or changed under way: the next pass sees it.
                        let still = std::fs::symlink_metadata(&src);
                        match still {
                            Err(x) if clearly_absent(&x) => {}
                            Ok(m) if disk::stamp(&m) != f.stamp => {}
                            _ => return Err(e),
                        }
                    }
                }
            }
            Kind::Link | Kind::Encrypted | Kind::OddName => unreachable!("stopped above"),
        }
    }
    if open.is_empty() {
        Ok(changed)
    } else {
        Err(Blocked::Open(open).into())
    }
}

fn kind_name(k: Kind) -> &'static str {
    match k {
        Kind::File => "file",
        Kind::CloudOnly => "cloud",
        Kind::Dir => "dir",
        Kind::Link | Kind::Encrypted | Kind::OddName => "other",
    }
}

/// Look the new folder through: every file on the list is there, as copied.
/// One that is missing is copied again from the old folder, which is still
/// whole. A file that is there and is another one was
/// changed by the person since, and is left.
pub fn complete(from: &Path, to: &Path, list: &List, on: &dyn Fn(i64) -> Result<()>) -> Result<()> {
    for e in list.values().filter(|e| e.kind != "cloud") {
        on(0)?;
        let at = to.join(&e.path);
        match std::fs::symlink_metadata(&at) {
            Ok(_) => continue,
            Err(x) if clearly_absent(&x) => {}
            Err(x) => return Err(x).with_context(|| format!("looking at {}", at.display())),
        }
        tracing::warn!("{} is missing in the new folder; copied again", at.display());
        if e.kind == "dir" {
            std::fs::create_dir_all(&at).with_context(|| format!("making {}", at.display()))?;
            continue;
        }
        let sum = disk::copy(&from.join(&e.path), &at, &|n| on(n as i64))?;
        if sum != e.sum {
            disk::remove_ours(&at);
            bail!(
                "{} is not the file that was copied before",
                from.join(&e.path).display()
            );
        }
    }
    Ok(())
}

/// Why a file stayed in the old folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Why {
    /// It is not the file that was copied any more.
    Changed,
    /// It was not there when the files were copied.
    New,
    /// It is not uploaded yet, and the Recycle Bin could not take it.
    Recycle,
    /// It could not be deleted: open in a program, for one.
    Delete,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Left {
    pub path: PathBuf,
    pub why: Why,
}

/// The new folder is complete and in use: delete the old files, each only
/// if it is still exactly the one that was copied. One that `in_cloud` does
/// not vouch for goes to the Recycle Bin instead. Anything else stays, and
/// is in the answer. An error when the folder's disk is away. Can be done
/// again after it was cut off.
pub fn clear_old(disk: &dyn MoveDisk, from: &Path, list: &List, in_cloud: &dyn Fn(&Path) -> bool) -> Result<Vec<Left>> {
    if cleared(from)? {
        return Ok(Vec::new());
    }
    // Before the system's mark comes off: that touches every file.
    let mut left = Vec::new();
    let mut ours = Vec::new();
    for f in disk::walk(disk, from, &|| Ok(()))? {
        match f.kind {
            Kind::File => {}
            Kind::Dir | Kind::CloudOnly => continue,
            // They stop a move, so they came later.
            Kind::Link | Kind::Encrypted | Kind::OddName => {
                left.push(Left {
                    path: f.path,
                    why: Why::New,
                });
                continue;
            }
        }
        let why = match list.get(&f.path).filter(|e| e.is_file()) {
            None => Some(Why::New),
            Some(e) if e.stamp() != f.stamp => Some(Why::Changed),
            Some(e) if e.change != f.change => match disk::sum(&from.join(&f.path), false, &|_| Ok(())) {
                Ok(s) if s == e.sum => None,
                _ => Some(Why::Changed),
            },
            Some(_) => None,
        };
        match why {
            Some(why) => left.push(Left { path: f.path, why }),
            None => ours.push(f),
        }
    }
    disk.release_old(from)?;
    for f in ours {
        let at = from.join(&f.path);
        let now = match std::fs::symlink_metadata(&at) {
            Ok(m) => disk::stamp(&m),
            Err(e) if clearly_absent(&e) => continue,
            Err(_) => {
                left.push(Left {
                    path: f.path,
                    why: Why::Delete,
                });
                continue;
            }
        };
        let why = if now != f.stamp || disk.is_open_for_writing(&at).unwrap_or(true) {
            Some(if now != f.stamp { Why::Changed } else { Why::Delete })
        } else if in_cloud(&f.path) {
            disk::clear_read_only(&at);
            std::fs::remove_file(&at).err().map(|_| Why::Delete)
        } else {
            disk.recycle(&at).err().map(|e| {
                tracing::warn!("the Recycle Bin did not take a file of the old folder: {e:#}");
                Why::Recycle
            })
        };
        if let Some(why) = why {
            left.push(Left { path: f.path, why });
        }
    }
    remove_empty(from);
    // The disk may have gone away under it: then nothing is known.
    cleared(from)?;
    left.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(left)
}

/// Whether the old folder is gone, and not merely its disk with it.
fn cleared(from: &Path) -> Result<bool> {
    match std::fs::symlink_metadata(from) {
        Ok(_) => Ok(false),
        Err(e) if clearly_absent(&e) && from.parent().is_some_and(Path::is_dir) => Ok(true),
        Err(e) => Err(e).with_context(|| format!("looking at {}", from.display())),
    }
}

/// Remove `dir` and the folders in it, as far as nothing is in them.
fn remove_empty(dir: &Path) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            remove_empty(&e.path());
        }
    }
    let _ = std::fs::remove_dir(dir);
}

/// Going back to the old folder, which is whole: take the copies out of the
/// new one again. Only what is still exactly as copied goes; anything new or
/// changed in there stays (change K). Whether nothing was left.
pub fn discard(dir: &Path, list: &List) -> bool {
    for e in list.values().filter(|e| e.is_file()) {
        let at = dir.join(&e.path);
        let same = std::fs::symlink_metadata(&at).is_ok_and(|m| disk::stamp(&m) == e.stamp())
            && disk::sum(&at, false, &|_| Ok(())).is_ok_and(|s| s == e.sum);
        if same {
            disk::remove_ours(&at);
        }
    }
    remove_empty(dir);
    matches!(std::fs::symlink_metadata(dir), Err(e) if clearly_absent(&e))
}

/// Remove the move's own working folder, which nobody else uses: its name
/// is this move's, and only the person can open it.
pub fn remove_work(r: &Record) -> Result<()> {
    let work = r.work();
    fn clear(dir: &Path) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            match e.file_type() {
                Ok(t) if t.is_dir() => clear(&e.path()),
                _ => disk::remove_ours(&e.path()),
            }
        }
        let _ = std::fs::remove_dir(dir);
    }
    clear(&work);
    match std::fs::symlink_metadata(&work) {
        Err(e) if clearly_absent(&e) => Ok(()),
        _ => bail!("{} could not be removed", work.display()),
    }
}

/// The highest folder above `to` that is not there yet, if any.
pub fn missing_above(to: &Path) -> Option<PathBuf> {
    to.ancestors()
        .skip(1)
        .take_while(|p| std::fs::symlink_metadata(p).is_err_and(|e| clearly_absent(&e)))
        .last()
        .map(Path::to_path_buf)
}

/// The folders made above the new place go again, if nothing is in them.
pub fn remove_made_above(r: &Record) {
    let Some(top) = &r.made_above else { return };
    for p in r.to.ancestors().skip(1) {
        if !p.starts_with(top) || std::fs::remove_dir(p).is_err() {
            break;
        }
    }
}

/// Where the folder of a same-disk move is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Old,
    New,
    /// At neither, or it cannot be told: wait.
    Unknown,
}

pub fn place(r: &Record) -> Place {
    match (
        is_same_folder(&r.from, r.from_id.as_deref()),
        is_same_folder(&r.to, r.from_id.as_deref()),
    ) {
        (true, false) => Place::Old,
        (false, true) => Place::New,
        _ => Place::Unknown,
    }
}

/// An empty folder the person picked goes, so that the folder can take its
/// name. Anything in it: [`Blocked::Taken`].
pub fn make_way(to: &Path) -> Result<()> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).with_context(|| format!("making {}", parent.display()))?;
    }
    match std::fs::remove_dir(to) {
        Ok(()) => Ok(()),
        Err(e) if clearly_absent(&e) => Ok(()),
        Err(_) => Err(Blocked::Taken(to.to_path_buf()).into()),
    }
}

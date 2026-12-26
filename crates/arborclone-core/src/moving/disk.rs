//! The disk side of moving the Arborclone folder: walking it without
//! downloading anything, and copying a file so that the copy is proven.

use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use sha2::{Digest, Sha256};

use crate::folder::clearly_absent;
use crate::types::LocalFingerprint;

/// What something in the Arborclone folder is, for the move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A file with content here.
    File,
    /// Content (or part of it) only in the cloud: never opened, never
    /// copied, made again from the records.
    CloudOnly,
    Dir,
    /// A link or junction: it leads somewhere else.
    Link,
    /// Encrypted by Windows for this person (EFS): a copy would not be.
    Encrypted,
    /// Its name is another one in an ordinary path (one that ends in a dot
    /// or a space, or "NUL"): programs would find nothing, or something else.
    OddName,
}

/// What differs between Windows' cloud folders and plain ones.
pub trait MoveDisk: Send + Sync {
    /// What `p` is. Must not download anything.
    fn kind(&self, p: &Path, m: &std::fs::Metadata) -> Kind;
    /// The path a record gives what is at `p` on disk (the stand-in marks
    /// cloud-only files by an ending of their name).
    fn name_shown(&self, p: &Path) -> PathBuf {
        p.to_path_buf()
    }
    /// Names that differ only in case are one here.
    fn names_fold_case(&self) -> bool {
        cfg!(windows)
    }
    /// Whether two folders that are there are on one volume, so that one
    /// can be renamed into the other.
    fn same_disk(&self, a: &Path, b: &Path) -> Result<bool>;
    /// Free bytes for this person at `p`, where that can be told.
    fn free_bytes(&self, _p: &Path) -> Result<Option<u64>> {
        Ok(None)
    }
    /// Another program is writing `p`, or may be.
    fn is_open_for_writing(&self, _p: &Path) -> Result<bool> {
        Ok(false)
    }
    /// The files in the folder that are open and keep Windows from renaming
    /// the folder, those that can be named.
    fn keeps_from_renaming(&self, _root: &Path) -> Result<Vec<PathBuf>> {
        Ok(Vec::new())
    }
    /// Move an ordinary file to the Recycle Bin. An error, with the file
    /// still there, when the bin cannot take it: never delete it instead.
    fn recycle(&self, p: &Path) -> Result<()>;
    /// The old folder is done with: take the system's mark off it. Files
    /// with content stay as ordinary files, cloud-only ones go.
    fn release_old(&self, _old: &Path) -> Result<()> {
        Ok(())
    }
    /// Only this person (and the system's own accounts) may open the folder
    /// and what is in it. Never touches a folder above it.
    fn make_private(&self, _p: &Path) -> Result<()> {
        Ok(())
    }
}

/// Something in the folder that keeps it from being moved now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Blocked {
    /// Open in another program: all that were found, at least one.
    Open(Vec<PathBuf>),
    /// It cannot be read.
    Unreadable(PathBuf, String),
    /// A link or junction.
    Link(PathBuf),
    /// Encrypted by Windows.
    Encrypted(PathBuf),
    /// Its name or path is already taken in the new place.
    Taken(PathBuf),
    /// Programs can't open it by its name.
    OddName(PathBuf),
    /// Another name beside it differs only in case.
    Twin(PathBuf),
    /// Never the same two looks in a row: a program saves it all the time.
    Changing(PathBuf),
}

impl std::fmt::Display for Blocked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Blocked::Open(p) => write!(
                f,
                "{} is open in another program. Close it, then try again.",
                p.first().map(|p| p.display().to_string()).unwrap_or_default()
            ),
            Blocked::Unreadable(p, _) => write!(f, "{} can't be read.", p.display()),
            Blocked::Link(p) => write!(
                f,
                "{} is a link to another place. Take it out of the folder first.",
                p.display()
            ),
            Blocked::Encrypted(p) => write!(
                f,
                "{} is encrypted by Windows, and its copy would not be. Take it out of the folder first.",
                p.display()
            ),
            Blocked::Taken(p) => write!(f, "There is already something at {}.", p.display()),
            Blocked::OddName(p) => write!(
                f,
                "{} has a name that most programs can't open. Take it out of the folder first.",
                p.display()
            ),
            Blocked::Twin(p) => write!(
                f,
                "{} has the same name as something beside it, except for capital letters. Rename one of them first.",
                p.display()
            ),
            Blocked::Changing(p) => write!(f, "Another program keeps saving to {}.", p.display()),
        }
    }
}

impl std::error::Error for Blocked {}

/// Stopped because the person asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cancelled;

impl std::fmt::Display for Cancelled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "cancelled")
    }
}

impl std::error::Error for Cancelled {}

/// One thing found in the folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Its path inside the Arborclone folder, as on disk.
    pub path: PathBuf,
    pub kind: Kind,
    pub stamp: LocalFingerprint,
    /// The disk's own time of the last change (see [`change_time`]); 0 for
    /// anything but a file with content.
    pub change: i64,
}

/// When the disk last changed anything about the file at `p`. Unlike the
/// modified time, programs do not set it: some that rewrite a file in place
/// (a mounted encrypted container, for one) put the modified time back.
/// Setting a mark changes it too, so another value says "look again", not
/// "changed".
pub fn change_time(p: &Path) -> io::Result<i64> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use std::os::windows::io::AsRawHandle;
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::Storage::FileSystem::{
            FileBasicInfo, GetFileInformationByHandleEx, FILE_BASIC_INFO, FILE_FLAG_BACKUP_SEMANTICS,
            FILE_FLAG_OPEN_NO_RECALL, FILE_FLAG_OPEN_REPARSE_POINT,
        };
        // No access is asked for: nothing is read and nothing recalled.
        let f = std::fs::OpenOptions::new()
            .access_mode(0)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0 | FILE_FLAG_OPEN_NO_RECALL.0)
            .open(p)?;
        let mut i = FILE_BASIC_INFO::default();
        unsafe {
            GetFileInformationByHandleEx(
                HANDLE(f.as_raw_handle()),
                FileBasicInfo,
                (&mut i as *mut FILE_BASIC_INFO).cast(),
                std::mem::size_of::<FILE_BASIC_INFO>() as u32,
            )
        }
        .map_err(|e| io::Error::from_raw_os_error(e.code().0 & 0xFFFF))?;
        Ok(i.ChangeTime)
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let m = std::fs::symlink_metadata(p)?;
        Ok(m.ctime() * 1_000_000_000 + m.ctime_nsec())
    }
}

/// Size and modified time, as the engine's records have them.
pub fn stamp(m: &std::fs::Metadata) -> LocalFingerprint {
    let mtime_ns = m
        .modified()
        .ok()
        .map(|t| match t.duration_since(std::time::UNIX_EPOCH) {
            Ok(d) => d.as_nanos() as i64,
            Err(e) => -(e.duration().as_nanos() as i64),
        })
        .unwrap_or(0);
    LocalFingerprint {
        size: m.len() as i64,
        mtime_ns,
    }
}

fn unreadable(p: &Path, e: &io::Error) -> anyhow::Error {
    Blocked::Unreadable(p.to_path_buf(), e.to_string()).into()
}

/// Everything in `root` now, folders before what is in them. The records
/// are not asked: what is on disk counts (change G). Anything that cannot
/// be looked at is an error; what went away meanwhile is left out.
pub fn walk(disk: &dyn MoveDisk, root: &Path, go_on: &dyn Fn() -> Result<()>) -> Result<Vec<Found>> {
    let mut out = Vec::new();
    let mut stack = vec![PathBuf::new()];
    while let Some(dir) = stack.pop() {
        go_on()?;
        let full = root.join(&dir);
        let rd = match std::fs::read_dir(&full) {
            Ok(rd) => rd,
            Err(e) if clearly_absent(&e) && !dir.as_os_str().is_empty() => continue,
            Err(e) => return Err(unreadable(&full, &e)),
        };
        for e in rd {
            let e = e.map_err(|e| unreadable(&full, &e))?;
            let path = dir.join(e.file_name());
            let at = root.join(&path);
            if !name_is_kept(&at) {
                // Its path leads elsewhere: what the folder says of it.
                let m = e.metadata().map_err(|e| unreadable(&at, &e))?;
                out.push(Found {
                    path,
                    kind: Kind::OddName,
                    stamp: stamp(&m),
                    change: 0,
                });
                continue;
            }
            let m = match std::fs::symlink_metadata(&at) {
                Ok(m) => m,
                Err(e) if clearly_absent(&e) => continue,
                Err(e) => return Err(unreadable(&at, &e)),
            };
            let kind = disk.kind(&at, &m);
            if kind == Kind::Dir {
                stack.push(path.clone());
            }
            let change = match kind {
                Kind::File => match change_time(&at) {
                    Ok(t) => t,
                    Err(e) if clearly_absent(&e) => continue,
                    Err(e) => return Err(unreadable(&at, &e)),
                },
                _ => 0,
            };
            out.push(Found {
                path,
                kind,
                stamp: stamp(&m),
                change,
            });
        }
    }
    Ok(out)
}

/// Whether an ordinary path leads to `p` under its own name: Windows drops
/// a dot or space at the end, and takes some names for devices.
fn name_is_kept(p: &Path) -> bool {
    !cfg!(windows) || std::path::absolute(p).is_ok_and(|a| a.file_name() == p.file_name())
}

const PIECE: usize = 1 << 20;

/// Opens a file for reading that must not be downloaded by it.
fn open_here(p: &Path) -> io::Result<File> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows::Win32::Storage::FileSystem::{FILE_FLAG_OPEN_NO_RECALL, FILE_FLAG_SEQUENTIAL_SCAN};
        std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(FILE_FLAG_OPEN_NO_RECALL.0 | FILE_FLAG_SEQUENTIAL_SCAN.0)
            .open(p)
    }
    #[cfg(not(windows))]
    {
        File::open(p)
    }
}

/// Names of a file's other streams (Windows: where a download came from,
/// for one), such as `:Zone.Identifier`.
#[cfg(windows)]
fn other_streams(p: &Path) -> io::Result<Vec<String>> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{ERROR_HANDLE_EOF, ERROR_INVALID_PARAMETER};
    use windows::Win32::Storage::FileSystem::{
        FindClose, FindFirstStreamW, FindNextStreamW, FindStreamInfoStandard, WIN32_FIND_STREAM_DATA,
    };
    let w: Vec<u16> = long_path(p).as_os_str().encode_wide().chain(Some(0)).collect();
    let mut data = WIN32_FIND_STREAM_DATA::default();
    let mut out = Vec::new();
    unsafe {
        let h = match FindFirstStreamW(
            PCWSTR(w.as_ptr()),
            FindStreamInfoStandard,
            (&mut data as *mut WIN32_FIND_STREAM_DATA).cast(),
            None,
        ) {
            Ok(h) => h,
            // None at all, or a disk without them.
            Err(e) if e.code() == ERROR_HANDLE_EOF.to_hresult() || e.code() == ERROR_INVALID_PARAMETER.to_hresult() => {
                return Ok(out)
            }
            Err(e) => return Err(io::Error::from_raw_os_error(e.code().0 & 0xFFFF)),
        };
        loop {
            let n = data
                .cStreamName
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(data.cStreamName.len());
            let name = String::from_utf16_lossy(&data.cStreamName[..n]);
            if let Some(name) = name.strip_suffix(":$DATA") {
                if name != ":" {
                    out.push(name.to_string());
                }
            }
            if FindNextStreamW(h, (&mut data as *mut WIN32_FIND_STREAM_DATA).cast()).is_err() {
                break;
            }
        }
        let _ = FindClose(h);
    }
    out.sort();
    Ok(out)
}

#[cfg(not(windows))]
fn other_streams(_: &Path) -> io::Result<Vec<String>> {
    Ok(Vec::new())
}

/// The path in the form that has no limit of 260 characters.
#[cfg(windows)]
fn long_path(p: &Path) -> PathBuf {
    let s = p.as_os_str().to_string_lossy();
    if s.starts_with(r"\\") || !p.is_absolute() {
        return p.to_path_buf();
    }
    let mut out = std::ffi::OsString::from(r"\\?\");
    out.push(p.as_os_str());
    PathBuf::from(out)
}

fn with_stream(p: &Path, stream: &str) -> PathBuf {
    let mut s = p.as_os_str().to_os_string();
    s.push(stream);
    PathBuf::from(s)
}

fn hex(h: Sha256) -> String {
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// SHA-256 of a file's content here, its other streams included. Never
/// downloads. `uncached`: from the disk itself, not from memory.
pub fn sum(p: &Path, uncached: bool, on: &dyn Fn(u64) -> Result<()>) -> Result<String> {
    let mut h = Sha256::new();
    read_all(p, uncached, &mut h, on)?;
    for s in other_streams(p).map_err(|e| unreadable(p, &e))? {
        h.update(s.as_bytes());
        read_all(&with_stream(p, &s), false, &mut h, on)?;
    }
    Ok(hex(h))
}

fn read_all(p: &Path, uncached: bool, h: &mut Sha256, on: &dyn Fn(u64) -> Result<()>) -> Result<()> {
    #[cfg(windows)]
    if uncached {
        use std::os::windows::fs::OpenOptionsExt;
        use windows::Win32::Storage::FileSystem::FILE_FLAG_NO_BUFFERING;
        // Such reads need a buffer that begins at a disk's block.
        const BLOCK: usize = 4096;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(FILE_FLAG_NO_BUFFERING.0)
            .open(p)
        {
            let mut room = vec![0u8; PIECE + BLOCK];
            let skip = room.as_ptr().align_offset(BLOCK);
            let buf = &mut room[skip..skip + PIECE];
            loop {
                let n = f.read(buf).map_err(|e| unreadable(p, &e))?;
                h.update(&buf[..n]);
                // Not a whole block: the end of the file.
                if n == 0 || n % BLOCK != 0 {
                    return Ok(());
                }
                on(0)?;
            }
        }
    }
    let _ = uncached;
    let mut f = open_here(p).map_err(|e| unreadable(p, &e))?;
    let mut buf = vec![0u8; PIECE];
    loop {
        let n = f.read(&mut buf).map_err(|e| unreadable(p, &e))?;
        if n == 0 {
            return Ok(());
        }
        h.update(&buf[..n]);
        on(0)?;
    }
}

/// Copy the file `from`, which has all its content here, to the new file
/// `to`, and prove the copy: flushed to the disk, read back from it, and
/// the same as what was read (change H). Its modified time, attributes and
/// other streams come along. `on` hears of the bytes written and can stop
/// it. The SHA-256, or an error with nothing left at `to`.
pub fn copy(from: &Path, to: &Path, on: &dyn Fn(u64) -> Result<()>) -> Result<String> {
    let r = copy_inner(from, to, on);
    if r.is_err() {
        remove_ours(to);
    }
    r
}

/// Remove a copy the move made itself.
pub fn remove_ours(p: &Path) {
    clear_read_only(p);
    let _ = std::fs::remove_file(p);
}

fn copy_inner(from: &Path, to: &Path, on: &dyn Fn(u64) -> Result<()>) -> Result<String> {
    let before = std::fs::symlink_metadata(from).map_err(|e| unreadable(from, &e))?;
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    let mut h = Sha256::new();
    let mut w = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(to)
        .with_context(|| format!("creating {}", to.display()))?;
    pump(from, &mut w, to, &mut h, on)?;
    for s in other_streams(from).map_err(|e| unreadable(from, &e))? {
        h.update(s.as_bytes());
        let at = with_stream(to, &s);
        let mut sw = File::create(&at).with_context(|| format!("creating {}", at.display()))?;
        pump(&with_stream(from, &s), &mut sw, &at, &mut h, on)?;
        sw.sync_all()?;
    }
    // After everything that would change it.
    w.set_modified(before.modified()?)?;
    w.sync_all().with_context(|| format!("writing {}", to.display()))?;
    drop(w);
    let read = hex(h);
    if sum(to, true, on)? != read {
        bail!("the copy of {} is not the same as the file", from.display());
    }
    copy_attributes(&before, to)?;
    let (now, copy) = (
        std::fs::symlink_metadata(from).map_err(|e| unreadable(from, &e))?,
        std::fs::symlink_metadata(to)?,
    );
    if stamp(&now) != stamp(&before) {
        bail!("{} changed while it was copied", from.display());
    }
    if stamp(&copy) != stamp(&before) {
        bail!("the copy of {} has another size or time", from.display());
    }
    Ok(read)
}

fn pump(from: &Path, w: &mut File, to: &Path, h: &mut Sha256, on: &dyn Fn(u64) -> Result<()>) -> Result<()> {
    let mut r = open_here(from).map_err(|e| unreadable(from, &e))?;
    let mut buf = vec![0u8; PIECE];
    loop {
        let n = r.read(&mut buf).map_err(|e| unreadable(from, &e))?;
        if n == 0 {
            return Ok(());
        }
        h.update(&buf[..n]);
        w.write_all(&buf[..n])
            .with_context(|| format!("writing {}", to.display()))?;
        on(n as u64)?;
    }
}

#[cfg(windows)]
fn copy_attributes(from: &std::fs::Metadata, to: &Path) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::fs::MetadataExt;
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::{SetFileAttributesW, FILE_FLAGS_AND_ATTRIBUTES};
    // Read-only, hidden, system, archive, not indexed. Not the marks of
    // cloud files: those are the records' to give.
    let keep = from.file_attributes() & (0x1 | 0x2 | 0x4 | 0x20 | 0x2000);
    let w: Vec<u16> = long_path(to).as_os_str().encode_wide().chain(Some(0)).collect();
    let keep = if keep == 0 { 0x80 } else { keep };
    unsafe { SetFileAttributesW(PCWSTR(w.as_ptr()), FILE_FLAGS_AND_ATTRIBUTES(keep)) }
        .with_context(|| format!("setting the attributes of {}", to.display()))
}

#[cfg(not(windows))]
fn copy_attributes(from: &std::fs::Metadata, to: &Path) -> Result<()> {
    std::fs::set_permissions(to, from.permissions())
        .with_context(|| format!("setting the permissions of {}", to.display()))
}

/// So that a read-only file can be removed.
#[allow(clippy::permissions_set_readonly_false)]
pub fn clear_read_only(p: &Path) {
    #[cfg(windows)]
    if let Ok(m) = std::fs::symlink_metadata(p) {
        let mut perm = m.permissions();
        if perm.readonly() {
            perm.set_readonly(false);
            let _ = std::fs::set_permissions(p, perm);
        }
    }
    let _ = p;
}

/// Rename a folder so that nothing at `to` is ever replaced.
pub fn rename_no_replace(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows::core::PCWSTR;
        use windows::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_WRITE_THROUGH};
        let w = |p: &Path| -> Vec<u16> { long_path(p).as_os_str().encode_wide().chain(Some(0)).collect() };
        let (f, t) = (w(from), w(to));
        unsafe { MoveFileExW(PCWSTR(f.as_ptr()), PCWSTR(t.as_ptr()), MOVEFILE_WRITE_THROUGH) }
            .map_err(|e| io::Error::from_raw_os_error(e.code().0 & 0xFFFF))
    }
    #[cfg(not(windows))]
    {
        // A rename replaces an empty folder there: look first. Nothing else
        // makes the folder in between (it is named for this move).
        match std::fs::symlink_metadata(to) {
            Ok(_) => return Err(io::Error::from(io::ErrorKind::AlreadyExists)),
            Err(e) if clearly_absent(&e) => {}
            Err(e) => return Err(e),
        }
        std::fs::rename(from, to)?;
        if let Some(d) = to.parent() {
            File::open(d)?.sync_all()?;
        }
        Ok(())
    }
}

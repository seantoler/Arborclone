//! The Arborclone folder itself: is it there, is it the same one, and is a
//! file in it really gone (D-092).
//!
//! Three answers are kept apart everywhere: it is there, it is clearly not
//! there, and it cannot be told. Only the second may ever lead to "deleted
//! here". The whole folder missing (a disk unplugged, a folder moved or
//! renamed) says nothing about the files in it: everything waits for it.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::APP_NAME;

/// The Arborclone folder is not where it should be, or another folder is.
/// Whatever was being done waits; nothing is changed or deleted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderMissing(pub PathBuf);

impl fmt::Display for FolderMissing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{APP_NAME} can't find its folder. It should be at {}. Syncing is paused until it is back.",
            self.0.display()
        )
    }
}

impl std::error::Error for FolderMissing {}

/// Whether `e` says that the whole Arborclone folder is missing.
pub fn is_folder_missing(e: &anyhow::Error) -> bool {
    e.downcast_ref::<FolderMissing>().is_some()
}

/// The drive's own folder is gone, or was for a moment: "not found" for a
/// file in it says nothing about that file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriveFolderMissing(pub String);

impl fmt::Display for DriveFolderMissing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the folder of {} is not there now", self.0)
    }
}

impl std::error::Error for DriveFolderMissing {}

/// Whether `e` says that a drive's own folder is missing.
pub fn is_drive_folder_missing(e: &anyhow::Error) -> bool {
    e.downcast_ref::<DriveFolderMissing>().is_some()
}

/// Whether `e`, from looking at a path, clearly says that nothing is there.
/// Anything else (no permission, a disk error, a network that went away)
/// says nothing about the file.
pub fn clearly_absent(e: &io::Error) -> bool {
    #[cfg(windows)]
    {
        // File not found, path not found; and names no file can have here.
        // `ErrorKind::NotFound` is wider: a network path or a disk that is
        // not there counts as "not found" too.
        const FILE_NOT_FOUND: i32 = 2;
        const PATH_NOT_FOUND: i32 = 3;
        const INVALID_NAME: i32 = 123;
        const NAME_TOO_LONG: i32 = 206;
        matches!(
            e.raw_os_error(),
            Some(FILE_NOT_FOUND | PATH_NOT_FOUND | INVALID_NAME | NAME_TOO_LONG)
        )
    }
    #[cfg(not(windows))]
    {
        // No such file; and a file where a folder would have to be.
        matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory)
    }
}

/// What identifies a folder on its disk, whatever its name or path: a
/// folder made again, copied or restored in its place has another one.
/// `None` when the folder is there and its disk gives no such thing.
pub fn folder_id(path: &Path) -> io::Result<Option<String>> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use std::os::windows::io::AsRawHandle;
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::Storage::FileSystem::{
            FileIdInfo, GetFileInformationByHandleEx, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
            FILE_ID_INFO,
        };
        // No access is asked for: only what identifies it is read.
        let f = std::fs::OpenOptions::new()
            .access_mode(0)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0)
            .open(path)?;
        if !f.metadata()?.is_dir() {
            return Err(io::Error::from_raw_os_error(3));
        }
        let mut info = FILE_ID_INFO::default();
        let r = unsafe {
            GetFileInformationByHandleEx(
                HANDLE(f.as_raw_handle()),
                FileIdInfo,
                (&mut info as *mut FILE_ID_INFO).cast(),
                std::mem::size_of::<FILE_ID_INFO>() as u32,
            )
        };
        if r.is_err() || info.FileId.Identifier == [0u8; 16] {
            return Ok(None);
        }
        Ok(Some(format!(
            "{:016x}-{:032x}",
            info.VolumeSerialNumber,
            u128::from_le_bytes(info.FileId.Identifier)
        )))
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let m = std::fs::metadata(path)?;
        if !m.is_dir() {
            return Err(io::Error::from(io::ErrorKind::NotADirectory));
        }
        // The number alone can be given again to a folder made right after;
        // the time it was made tells them apart. (The disk's own number is
        // left out: it can change when the computer starts again.)
        let made = m
            .created()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        Ok(Some(format!("{}-{made}", m.ino())))
    }
}

/// Whether the folder at `path` is there and is the one `id` was read from
/// (`None`: its disk gave none; then being a folder is all there is to ask).
pub fn is_same_folder(path: &Path, id: Option<&str>) -> bool {
    match (folder_id(path), id) {
        (Ok(now), Some(id)) => now.as_deref() == Some(id),
        (Ok(_), None) => true,
        (Err(_), _) => false,
    }
}

/// Write `p` so that it always holds either what it held or all of
/// `bytes`: beside it first, flushed to the disk, then renamed into place.
pub fn write_safely(p: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let mut name = p.file_name().unwrap_or_default().to_os_string();
    name.push(".new");
    let new = p.with_file_name(name);
    let write = || -> Result<()> {
        let mut f = std::fs::File::create(&new).with_context(|| format!("writing {}", new.display()))?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        crate::signins::rename_durable(&new, p)
    };
    write().inspect_err(|_| {
        let _ = std::fs::remove_file(&new);
    })
}

/// How long a file that another program looks at is waited for.
const PATIENCE: std::time::Duration = std::time::Duration::from_secs(5);

/// Do `f` again for a while as long as Windows refuses because a program
/// has the file open: a virus scanner or the search index looks at a file
/// that was just written, and lets go of it again.
pub(crate) fn patiently<T>(mut f: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    let t = std::time::Instant::now();
    loop {
        match f() {
            Err(e) if cfg!(windows) && matches!(e.raw_os_error(), Some(5 | 32 | 33)) && t.elapsed() < PATIENCE => {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            r => return r,
        }
    }
}

/// Remove `p`, if it is there (see [`patiently`]).
pub fn remove_patiently(p: &Path) -> Result<()> {
    match patiently(|| std::fs::remove_file(p)) {
        Err(e) if !clearly_absent(&e) => Err(e).with_context(|| format!("removing {}", p.display())),
        _ => Ok(()),
    }
}

/// Setting: the Arborclone folder in use, as [`KnownFolder`].
const KNOWN: &str = "arborclone_folder";

/// The Arborclone folder as last used: where it was, and what identifies it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct KnownFolder {
    pub path: PathBuf,
    pub id: Option<String>,
}

pub fn known_folder(db: &crate::db::Db) -> Result<Option<KnownFolder>> {
    Ok(db.setting(KNOWN)?.and_then(|s| serde_json::from_str(&s).ok()))
}

/// Remember the folder at `path`, in use now.
pub fn remember_folder(db: &crate::db::Db, path: &Path) -> Result<()> {
    let k = KnownFolder {
        path: path.to_path_buf(),
        id: folder_id(path).with_context(|| format!("looking at {}", path.display()))?,
    };
    if known_folder(db)?.as_ref() != Some(&k) {
        db.set_setting(KNOWN, &serde_json::to_string(&k)?)?;
    }
    Ok(())
}

/// Remember a folder that cannot be looked at now by what is known of it:
/// it is waited for.
pub fn remember_folder_as(db: &crate::db::Db, path: &Path, id: Option<&str>) -> Result<()> {
    let k = KnownFolder {
        path: path.to_path_buf(),
        id: id.map(str::to_string),
    };
    db.set_setting(KNOWN, &serde_json::to_string(&k)?)?;
    Ok(())
}

/// The next folder used is a new one: an uninstall removed the empty one,
/// or the person chose to start with another.
pub fn forget_folder(db: &crate::db::Db) -> Result<()> {
    db.delete_setting(KNOWN)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_keeps_its_identity_through_a_rename_and_a_new_one_has_another() {
        let t = arborclone_testdir::tempdir().unwrap();
        let (a, b) = (t.path().join("a"), t.path().join("b"));
        std::fs::create_dir(&a).unwrap();
        let id = folder_id(&a).unwrap();
        assert!(id.is_some());
        std::fs::rename(&a, &b).unwrap();
        assert!(is_same_folder(&b, id.as_deref()), "the same folder under another name");
        assert!(!is_same_folder(&a, id.as_deref()), "nothing there");
        std::fs::create_dir(&a).unwrap();
        assert!(!is_same_folder(&a, id.as_deref()), "another folder in its place");
        std::fs::write(t.path().join("f"), b"x").unwrap();
        assert!(folder_id(&t.path().join("f")).is_err(), "a file is not the folder");
    }

    #[test]
    fn only_a_clear_not_found_counts_as_absent() {
        let t = arborclone_testdir::tempdir().unwrap();
        let e = std::fs::symlink_metadata(t.path().join("no")).unwrap_err();
        assert!(clearly_absent(&e));
        let e = std::fs::symlink_metadata(t.path().join("no/deeper")).unwrap_err();
        assert!(clearly_absent(&e));
        assert!(!clearly_absent(&io::Error::from(io::ErrorKind::PermissionDenied)));
        #[cfg(windows)]
        for code in [5, 21, 32, 53, 55, 59, 67, 1117, 1167] {
            // Access denied, not ready, in use, the network's, disk errors.
            assert!(!clearly_absent(&io::Error::from_raw_os_error(code)), "{code}");
        }
    }

    #[test]
    fn a_safe_write_replaces_the_file_and_leaves_nothing_beside_it() {
        let t = arborclone_testdir::tempdir().unwrap();
        let p = t.path().join("folder.txt");
        write_safely(&p, b"one").unwrap();
        write_safely(&p, b"two").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"two");
        assert_eq!(std::fs::read_dir(t.path()).unwrap().count(), 1);
    }

    /// A virus scanner or the search index looks at a file just written.
    #[cfg(windows)]
    #[test]
    fn a_safe_write_waits_for_a_program_that_looks_at_the_file() {
        use std::os::windows::fs::OpenOptionsExt;
        let t = arborclone_testdir::tempdir().unwrap();
        let p = t.path().join("folder.txt");
        write_safely(&p, b"one").unwrap();
        // Read only shared: it can be neither replaced nor deleted.
        let look = std::fs::OpenOptions::new().read(true).share_mode(1).open(&p).unwrap();
        let other = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(600));
            drop(look);
        });
        write_safely(&p, b"two").unwrap();
        other.join().unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"two");
        let look = std::fs::OpenOptions::new().read(true).share_mode(1).open(&p).unwrap();
        let other = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(600));
            drop(look);
        });
        remove_patiently(&p).unwrap();
        other.join().unwrap();
        assert_eq!(std::fs::read_dir(t.path()).unwrap().count(), 0);
        remove_patiently(&p).unwrap();
    }

    #[test]
    fn an_error_from_the_missing_folder_is_known_through_its_context() {
        let e = anyhow::Error::new(FolderMissing("x".into())).context("looking at a file");
        assert!(is_folder_missing(&e));
        assert!(!is_folder_missing(&anyhow::anyhow!("something else")));
    }
}

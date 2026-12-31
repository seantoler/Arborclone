//! "Read me - Arborclone was removed.txt": the uninstaller leaves it in the
//! Arborclone folder when files stay there. Installed again and using that
//! folder, the service takes it away; what it says isn't so any more.

use std::io;
use std::path::{Path, PathBuf};

use crate::APP_NAME;

/// Its place in the Arborclone folder.
pub fn path(root: &Path) -> PathBuf {
    root.join(format!("Read me - {APP_NAME} was removed.txt"))
}

/// What it says, the same since 0.1.0-alpha.1. Another text has to be known
/// to [`remove_if_unchanged`] beside this one, or the notes of earlier
/// versions stay.
pub fn text() -> String {
    format!(
        "{APP_NAME} was uninstalled.\r\n\r\nThe files in this folder had content on this computer (files you \
         downloaded, or saved here), so they were kept as ordinary files. They no longer sync. Files \
         that were only in the cloud were removed from this folder; they are still in the cloud.\r\n\r\n\
         Nothing was deleted from any cloud. Files that were still in {APP_NAME}'s Trash are still \n             in the cloud too.\r\n\r\nIf you install {APP_NAME} again, it carries on \
         with this folder. Otherwise copy anything you need, then you can delete this folder.\r\n"
    )
}

/// The uninstaller leaves it. A file that is there already is somebody's:
/// it stays as it is.
pub fn write(root: &Path) -> io::Result<()> {
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path(root))?;
    io::Write::write_all(&mut f, text().as_bytes())
}

/// Whether the note was there, is byte for byte the uninstaller's, and is
/// gone now. An edited one is the person's and stays, as does whatever else
/// has its name.
pub fn remove_if_unchanged(root: &Path) -> io::Result<bool> {
    use std::io::Read;
    let path = path(root);
    let expected = text();
    match std::fs::symlink_metadata(&path) {
        Ok(m) if m.is_file() && m.len() == expected.len() as u64 => {}
        Ok(_) => return Ok(false),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    }
    let mut open = std::fs::OpenOptions::new();
    open.read(true);
    // Nobody can write to it between the look and the removal; one that is
    // open for writing somewhere stays.
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 1;
        const FILE_SHARE_DELETE: u32 = 4;
        open.share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE);
    }
    let file = open.open(&path)?;
    let mut found = Vec::new();
    (&file).take(expected.len() as u64 + 1).read_to_end(&mut found)?;
    if found != expected.as_bytes() {
        return Ok(false);
    }
    std::fs::remove_file(&path)?;
    Ok(true)
}

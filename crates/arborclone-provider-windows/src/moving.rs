//! Windows' side of moving the Arborclone folder (D-101): what is only in
//! the cloud, what is open, the Recycle Bin that must really have taken a
//! file, and a folder only its person can open.

use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use arborclone_core::folder::{clearly_absent, folder_id};
use arborclone_core::moving::{Kind, MoveDisk};
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{LocalFree, ERROR_SHARING_VIOLATION, HLOCAL};
use windows::Win32::Security::Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
use windows::Win32::Security::{
    SetFileSecurityW, DACL_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR,
};
use windows::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, FILE_FLAG_OPEN_NO_RECALL, FILE_FLAG_OPEN_REPARSE_POINT,
};

use crate::{location, recycle_bin, win};

/// Windows' cloud folders on a real disk.
#[derive(Debug, Clone, Copy, Default)]
pub struct WindowsDisk;

/// Free bytes for this person at `p`, or at the nearest folder above it
/// that exists.
pub(crate) fn free_at(p: &Path) -> Result<u64> {
    let at = there(p);
    let mut free = 0u64;
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(at.as_os_str()), Some(&mut free), None, None) }
        .with_context(|| format!("asking for the free space at {}", at.display()))?;
    Ok(free)
}

/// `p`, or the nearest folder above it that is there.
fn there(p: &Path) -> PathBuf {
    p.ancestors()
        .find(|a| a.is_dir())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| p.to_path_buf())
}

impl MoveDisk for WindowsDisk {
    fn kind(&self, p: &Path, m: &std::fs::Metadata) -> Kind {
        use std::os::windows::fs::MetadataExt;
        const ENCRYPTED: u32 = 0x4000;
        // Links and junctions; a cloud file's own mark is not one.
        if m.file_type().is_symlink() {
            return Kind::Link;
        }
        let a = win::Attr(m.file_attributes());
        if a.dehydrated() || (m.is_dir() && !crate::provider::is_populated_dir(p)) {
            return Kind::CloudOnly;
        }
        if m.is_dir() {
            Kind::Dir
        } else if a.0 & ENCRYPTED != 0 {
            Kind::Encrypted
        } else {
            Kind::File
        }
    }

    fn same_disk(&self, a: &Path, b: &Path) -> Result<bool> {
        // The same volume, whatever letter or link leads to it (change N).
        let volume = |p: &Path| -> Result<Option<String>> {
            let at = there(&location::real_path(p));
            let id = folder_id(&at).with_context(|| format!("looking at {}", at.display()))?;
            Ok(id.and_then(|i| i.split('-').next().map(str::to_string)))
        };
        let (a, b) = (volume(a)?, volume(b)?);
        Ok(a.is_some() && a == b)
    }

    fn free_bytes(&self, p: &Path) -> Result<Option<u64>> {
        free_at(p).map(Some)
    }

    fn is_open_for_writing(&self, p: &Path) -> Result<bool> {
        win::is_open_for_writing(p)
    }

    /// Any open file does (E7), whatever its program allows others.
    fn keeps_from_renaming(&self, root: &Path) -> Result<Vec<PathBuf>> {
        let mut open = Vec::new();
        for f in arborclone_core::moving::disk::walk(self, root, &|| Ok(()))? {
            // Never a cloud-only one: asked for alone, Windows downloads it.
            if f.kind != Kind::File {
                continue;
            }
            let at = root.join(&f.path);
            let r = std::fs::OpenOptions::new()
                .read(true)
                .share_mode(0)
                .custom_flags(FILE_FLAG_OPEN_NO_RECALL.0 | FILE_FLAG_OPEN_REPARSE_POINT.0)
                .open(&at);
            if r.is_err_and(|e| e.raw_os_error() == Some(ERROR_SHARING_VIOLATION.0 as i32)) {
                open.push(at);
            }
        }
        Ok(open)
    }

    /// Windows deletes a file for good, without a word, when the bin is off,
    /// too small or missing. So a second name is given to the file first: it
    /// goes only when the bin is seen to hold the file, and otherwise the
    /// file gets its old name back.
    fn recycle(&self, p: &Path) -> Result<()> {
        let mut keep = p.file_name().unwrap_or_default().to_os_string();
        keep.push(format!(".{}-keep", arborclone_core::APP_ID));
        let keep = p.with_file_name(keep);
        std::fs::hard_link(p, &keep).with_context(|| format!("keeping {}", p.display()))?;
        let size = std::fs::symlink_metadata(p)?.len();
        let before = recycle_bin::find(p).map(|b| b.len()).unwrap_or(0);
        let done = win::recycle(p);
        let held = recycle_bin::find(p).is_ok_and(|b| b.len() > before && b.first().is_some_and(|e| e.size == size));
        match std::fs::symlink_metadata(p) {
            Ok(_) => {
                let _ = std::fs::remove_file(&keep);
                done?;
                bail!("{} is still there", p.display())
            }
            Err(e) if clearly_absent(&e) && held => {
                std::fs::remove_file(&keep).with_context(|| format!("removing {}", keep.display()))
            }
            Err(_) => {
                win::move_no_replace(&keep, p)?;
                bail!("the Recycle Bin did not take {}", p.display())
            }
        }
    }

    /// Only the folder's own mark, by its path (E9): files with content stay
    /// as ordinary ones, cloud-only ones go, and the new folder keeps its
    /// registration.
    fn release_old(&self, old: &Path) -> Result<()> {
        if !crate::is_marked_as_ours(old) {
            return Ok(());
        }
        unsafe { windows::Win32::Storage::CloudFilters::CfUnregisterSyncRoot(&HSTRING::from(old.as_os_str())) }
            .with_context(|| format!("releasing the old folder {}", old.display()))
    }

    fn make_private(&self, p: &Path) -> Result<()> {
        make_private(p)
    }
}

/// Only this person, SYSTEM and Administrators may open `p` and what is
/// made in it from now on; nothing is taken over from the folder above any
/// more, and that folder is not touched. What is in it already keeps the
/// rights it has.
pub fn make_private(p: &Path) -> Result<()> {
    let me = recycle_bin::current_user_sid()?;
    let rights = format!("D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FA;;;{me})");
    let mut sd = PSECURITY_DESCRIPTOR::default();
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            &HSTRING::from(rights.as_str()),
            SDDL_REVISION_1,
            &mut sd,
            None,
        )
        .context("the rights of the folder")?;
        let w = win::wide(p);
        let r = SetFileSecurityW(
            PCWSTR(w.as_ptr()),
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            sd,
        );
        let _ = LocalFree(Some(HLOCAL(sd.0)));
        r.ok().with_context(|| format!("making {} private", p.display()))
    }
}

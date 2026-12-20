//! Room on a drive, for the wizard's Folder step (UI batch 2).

use std::path::Path;

/// Free bytes for the person on the drive that holds `path`, read from
/// the nearest folder of it that exists. None when nothing of it exists
/// or the system does not say.
pub fn free_bytes(path: &Path) -> Option<u64> {
    let mut at = path;
    while !at.as_os_str().is_empty() && !at.exists() {
        at = at.parent()?;
    }
    if at.as_os_str().is_empty() {
        return None;
    }
    free_at(at)
}

#[cfg(windows)]
fn free_at(at: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let wide: Vec<u16> = at.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut free = 0u64;
    // SAFETY: a NUL-terminated path, and a u64 for the one answer asked.
    unsafe { GetDiskFreeSpaceExW(PCWSTR(wide.as_ptr()), Some(&mut free), None, None) }.ok()?;
    Some(free)
}

#[cfg(not(windows))]
fn free_at(_at: &Path) -> Option<u64> {
    None
}

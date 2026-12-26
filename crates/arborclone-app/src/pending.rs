//! What Windows removes at the next restart, and Arborclone's program files
//! among it (D-102).
//!
//! An uninstall of the copy for everyone leaves a file that another program
//! has open to Windows, which removes it at the restart, by its path. A new
//! copy installed to the same place before that restart would lose its
//! `Arborclone.exe`. The installer therefore runs `Arborclone.exe
//! --keep-program-files` once the new files are in place.
//!
//! Windows keeps the list as pairs of paths in one registry value: what to
//! rename, and to what; an empty second path means "delete". Everything
//! that is not a deletion of one of Arborclone's own program files stays
//! exactly as it was.

/// The names of Arborclone's program files and folders in the folder it is
/// installed in, as the installer has them.
fn is_program_file(inside: &str) -> bool {
    let n = inside.to_lowercase();
    n.is_empty()
        || n == format!("{}.exe", arborclone_core::APP_NAME).to_lowercase()
        || ["rclone.exe", "uninstall.exe", "licenses"].contains(&n.as_str())
        || n.strip_prefix(r"licenses\").is_some_and(|f| !f.contains('\\'))
}

/// Whether `source`, as Windows writes it there, is a program file of the
/// copy in `dir`, or `dir` itself.
fn is_ours(source: &str, dir: &str) -> bool {
    // "\??\C:\..."; some have "*1" or the like in front.
    let Some((_, path)) = source.split_once(r"\??\") else {
        return false;
    };
    let dir = dir.strip_prefix(r"\\?\").unwrap_or(dir).trim_end_matches('\\');
    match path.get(..dir.len()) {
        Some(start) if start.eq_ignore_ascii_case(dir) => match &path[dir.len()..] {
            "" => true,
            rest => rest.strip_prefix('\\').is_some_and(is_program_file),
        },
        _ => false,
    }
}

/// The list without the deletions of the program files in `dir`, and how
/// many were taken out. `raw` is the registry value as it is: strings that
/// each end with a zero, and one more zero at the end.
pub fn without_program_files(raw: &[u16], dir: &str) -> (Vec<u16>, usize) {
    let mut out = Vec::with_capacity(raw.len());
    let mut taken = 0;
    let mut rest = raw;
    let next = |rest: &mut &[u16]| -> Option<Vec<u16>> {
        let end = rest.iter().position(|c| *c == 0)?;
        let s = rest[..end].to_vec();
        *rest = &rest[end + 1..];
        Some(s)
    };
    while let Some(source) = next(&mut rest) {
        // The empty string at the end.
        if source.is_empty() {
            break;
        }
        let target = next(&mut rest).unwrap_or_default();
        if target.is_empty() && is_ours(&String::from_utf16_lossy(&source), dir) {
            taken += 1;
            continue;
        }
        for s in [source, target] {
            out.extend(s);
            out.push(0);
        }
    }
    if !out.is_empty() {
        out.push(0);
    }
    (out, taken)
}

/// Take the program files beside this program out of what Windows removes
/// at the next restart. Needs administrator rights when there is something
/// to take out. Returns how many there were.
#[cfg(windows)]
pub fn keep_program_files() -> anyhow::Result<usize> {
    use anyhow::Context;
    use windows::core::w;
    use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY, HKEY_LOCAL_MACHINE,
        KEY_QUERY_VALUE, KEY_SET_VALUE, REG_MULTI_SZ, REG_SAM_FLAGS,
    };
    let exe = std::env::current_exe().context("where this program is")?;
    let dir = exe
        .parent()
        .context("the program's folder")?
        .to_string_lossy()
        .into_owned();
    let name = w!("PendingFileRenameOperations");
    let open = |access: REG_SAM_FLAGS| -> windows::core::Result<HKEY> {
        let mut key = HKEY::default();
        let path = w!(r"SYSTEM\CurrentControlSet\Control\Session Manager");
        unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, path, None, access, &mut key) }.ok()?;
        Ok(key)
    };
    let key = open(KEY_QUERY_VALUE).context("opening Windows' list")?;
    let mut bytes = 0u32;
    let r = unsafe { RegQueryValueExW(key, name, None, None, None, Some(&mut bytes)) };
    if r == ERROR_FILE_NOT_FOUND {
        let _ = unsafe { RegCloseKey(key) };
        return Ok(0);
    }
    let mut raw = vec![0u8; bytes as usize];
    let r = r.ok().and_then(|()| {
        unsafe { RegQueryValueExW(key, name, None, None, Some(raw.as_mut_ptr()), Some(&mut bytes)) }.ok()
    });
    let _ = unsafe { RegCloseKey(key) };
    r.context("reading Windows' list")?;
    raw.truncate(bytes as usize);
    let raw: Vec<u16> = raw.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    let (rest, taken) = without_program_files(&raw, &dir);
    if taken == 0 {
        return Ok(0);
    }
    let key = open(KEY_SET_VALUE).context("opening Windows' list to change it")?;
    let r = if rest.is_empty() {
        unsafe { RegDeleteValueW(key, name) }.ok()
    } else {
        let bytes: Vec<u8> = rest.iter().flat_map(|c| c.to_le_bytes()).collect();
        unsafe { RegSetValueExW(key, name, None, REG_MULTI_SZ, Some(&bytes)) }.ok()
    };
    let _ = unsafe { RegCloseKey(key) };
    r.context("writing Windows' list")?;
    Ok(taken)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(pairs: &[(&str, &str)]) -> Vec<u16> {
        let mut v: Vec<u16> = Vec::new();
        for (a, b) in pairs {
            for s in [a, b] {
                v.extend(s.encode_utf16());
                v.push(0);
            }
        }
        v.push(0);
        v
    }

    #[test]
    fn only_the_program_files_of_this_copy_are_taken_out() {
        let dir = r"D:\Program Files\Arborclone";
        let others = [
            // Another program's, with a rename, between and after ours.
            (r"\??\C:\Windows\Temp\a.dll", ""),
            (r"\??\C:\Windows\new.dll", r"!\??\C:\Windows\old.dll"),
            // Another copy's, and a folder whose name only begins the same.
            (r"\??\E:\Arborclone\Arborclone.exe", ""),
            (r"\??\D:\Program Files\Arborclone 2\Arborclone.exe", ""),
            // A file of the person's in the same folder.
            (r"\??\D:\Program Files\Arborclone\letter.txt", ""),
            (r"\??\D:\Program Files\Arborclone\photos\rclone.exe", ""),
            // Ours, but renamed to something: not a deletion.
            (r"\??\D:\Program Files\Arborclone\rclone.exe", r"\??\D:\kept.exe"),
        ];
        let ours = [
            (r"\??\D:\Program Files\Arborclone\Arborclone.exe", ""),
            (r"\??\d:\program files\arborclone\RCLONE.EXE", ""),
            (r"\??\D:\Program Files\Arborclone\licenses\LICENSE-MIT.txt", ""),
            (r"\??\D:\Program Files\Arborclone\licenses", ""),
            (r"*1\??\D:\Program Files\Arborclone", ""),
        ];
        let mut mixed = Vec::new();
        for (i, other) in others.iter().enumerate() {
            mixed.push(*other);
            mixed.extend(ours.get(i));
        }
        assert_eq!(without_program_files(&raw(&mixed), dir), (raw(&others), 5));
        assert_eq!(
            without_program_files(&raw(&mixed), r"\\?\D:\Program Files\Arborclone\"),
            (raw(&others), 5)
        );
    }

    #[test]
    fn a_list_without_ours_stays_as_it_is() {
        let list = raw(&[(r"\??\C:\a", ""), (r"\??\C:\b", r"!\??\C:\c")]);
        assert_eq!(without_program_files(&list, r"C:\Program Files\Arborclone"), (list, 0));
        assert_eq!(without_program_files(&[], r"C:\x"), (Vec::new(), 0));
        let ours = raw(&[(r"\??\C:\x\Arborclone.exe", "")]);
        assert_eq!(
            without_program_files(&ours, r"C:\x"),
            (Vec::new(), 1),
            "nothing is left to write"
        );
    }
}

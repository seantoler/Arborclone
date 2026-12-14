//! The few registry reads and deletes the uninstaller needs (finding 3 of
//! the 4 Dec retest): where each person's Arborclone folder is registered,
//! and removing a registration as administrator.

use anyhow::{bail, Result};
use windows::core::{HSTRING, PWSTR};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_ITEMS, ERROR_PATH_NOT_FOUND, ERROR_SUCCESS};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteKeyValueW, RegDeleteTreeW, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW,
    RegSetValueExW, HKEY, KEY_READ, KEY_WRITE, REG_BINARY, REG_OPTION_NON_VOLATILE, REG_SZ, REG_VALUE_TYPE,
    RRF_RT_REG_BINARY, RRF_RT_REG_SZ,
};

pub(crate) use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, HKEY_USERS};

/// The names of the subkeys of `path`.
pub(crate) fn subkeys(root: HKEY, path: &str) -> Vec<String> {
    let mut out = Vec::new();
    unsafe {
        let mut k = HKEY::default();
        if RegOpenKeyExW(root, &HSTRING::from(path), None, KEY_READ, &mut k) != ERROR_SUCCESS {
            return out;
        }
        for i in 0.. {
            let mut buf = [0u16; 512];
            let mut len = buf.len() as u32;
            let r = RegEnumKeyExW(k, i, Some(PWSTR(buf.as_mut_ptr())), &mut len, None, None, None, None);
            if r == ERROR_NO_MORE_ITEMS || r != ERROR_SUCCESS {
                break;
            }
            out.push(String::from_utf16_lossy(&buf[..len as usize]));
        }
        let _ = RegCloseKey(k);
    }
    out
}

/// A string value (`REG_SZ`), if there is one.
pub(crate) fn string(root: HKEY, path: &str, value: &str) -> Option<String> {
    unsafe {
        let mut len = 0u32;
        let (p, v) = (HSTRING::from(path), HSTRING::from(value));
        if RegGetValueW(root, &p, &v, RRF_RT_REG_SZ, None, None, Some(&mut len)) != ERROR_SUCCESS {
            return None;
        }
        let mut buf = vec![0u16; (len as usize).div_ceil(2) + 1];
        let mut len = (buf.len() * 2) as u32;
        if RegGetValueW(
            root,
            &p,
            &v,
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut len),
        ) != ERROR_SUCCESS
        {
            return None;
        }
        let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..n]))
    }
}

fn gone_or_ok(r: windows::Win32::Foundation::WIN32_ERROR, what: &str) -> Result<()> {
    if r == ERROR_SUCCESS || r == ERROR_FILE_NOT_FOUND || r == ERROR_PATH_NOT_FOUND {
        Ok(())
    } else {
        bail!(
            "removing {what}: {}",
            windows::core::Error::from(r.to_hresult()).message()
        )
    }
}

/// Delete `path` and everything below it; fine if it is not there.
pub(crate) fn delete_tree(root: HKEY, path: &str) -> Result<()> {
    let r = unsafe { RegDeleteTreeW(root, &HSTRING::from(path)) };
    gone_or_ok(r, path)?;
    // RegDeleteTreeW empties the key; remove the key itself too.
    let r = unsafe { windows::Win32::System::Registry::RegDeleteKeyW(root, &HSTRING::from(path)) };
    gone_or_ok(r, path)
}

/// Delete value `value` of `path`; fine if it is not there.
pub(crate) fn delete_value(root: HKEY, path: &str, value: &str) -> Result<()> {
    let r = unsafe { RegDeleteKeyValueW(root, &HSTRING::from(path), &HSTRING::from(value)) };
    gone_or_ok(r, &format!(r"{path}\{value}"))
}

/// A binary value (`REG_BINARY`), if there is one.
pub(crate) fn binary(root: HKEY, path: &str, value: &str) -> Option<Vec<u8>> {
    unsafe {
        let (p, v) = (HSTRING::from(path), HSTRING::from(value));
        let mut len = 0u32;
        if RegGetValueW(root, &p, &v, RRF_RT_REG_BINARY, None, None, Some(&mut len)) != ERROR_SUCCESS {
            return None;
        }
        let mut buf = vec![0u8; len as usize];
        if RegGetValueW(
            root,
            &p,
            &v,
            RRF_RT_REG_BINARY,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut len),
        ) != ERROR_SUCCESS
        {
            return None;
        }
        buf.truncate(len as usize);
        Some(buf)
    }
}

fn set(root: HKEY, path: &str, value: &str, ty: REG_VALUE_TYPE, data: &[u8]) -> Result<()> {
    unsafe {
        let mut k = HKEY::default();
        let r = RegCreateKeyExW(
            root,
            &HSTRING::from(path),
            None,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut k,
            None,
        );
        if r != ERROR_SUCCESS {
            bail!(
                "opening {path}: {}",
                windows::core::Error::from(r.to_hresult()).message()
            );
        }
        let r = RegSetValueExW(k, &HSTRING::from(value), None, ty, Some(data));
        let _ = RegCloseKey(k);
        if r != ERROR_SUCCESS {
            bail!(
                r"writing {path}\{value}: {}",
                windows::core::Error::from(r.to_hresult()).message()
            );
        }
    }
    Ok(())
}

/// Write a string value (`REG_SZ`), making the key if needed.
pub(crate) fn set_string(root: HKEY, path: &str, value: &str, data: &str) -> Result<()> {
    let wide: Vec<u8> = data.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
    set(root, path, value, REG_SZ, &wide)
}

/// Write a binary value (`REG_BINARY`), making the key if needed.
pub(crate) fn set_binary(root: HKEY, path: &str, value: &str, data: &[u8]) -> Result<()> {
    set(root, path, value, REG_BINARY, data)
}

/// Delete `path` if it has no subkeys left; fine if it is not there.
pub(crate) fn delete_empty_key(root: HKEY, path: &str) -> Result<()> {
    let r = unsafe { windows::Win32::System::Registry::RegDeleteKeyW(root, &HSTRING::from(path)) };
    gone_or_ok(r, path)
}

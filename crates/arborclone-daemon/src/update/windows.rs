//! The updater's checks and starts on Windows (docs/plans/updater.md).

use std::ffi::c_void;
use std::fs::File;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::Path;

use anyhow::{bail, Context, Result};
use arborclone_core::APP_NAME;
use sha2::{Digest, Sha256};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, HANDLE, HWND, INVALID_HANDLE_VALUE};
use windows::Win32::Security::Cryptography::{CertGetEnhancedKeyUsage, CTL_USAGE};
use windows::Win32::Security::WinTrust::*;
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::System::Registry::{RegGetValueW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use super::job::{hex, program_name, Installed, Machine, Ran, StillAtWork};

/// Whose signature is accepted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Publisher {
    /// The number that Microsoft Artifact Signing gives one verified
    /// publisher, among the certificate's uses.
    pub identity: String,
    /// The root that the chain must end at (SHA-256 of the certificate).
    pub root: String,
}

impl Publisher {
    pub fn ours() -> Self {
        Publisher {
            identity: super::expected::IDENTITY.into(),
            root: super::expected::ROOT.into(),
        }
    }
}

/// Who signed a file, when Windows accepts the signature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signer {
    /// What its certificate may be used for, Microsoft's number for the
    /// publisher among them.
    pub uses: Vec<String>,
    pub root: String,
}

/// Open a file so that nobody can write to it, rename or delete it until it
/// is closed again. It can still be read and started.
pub fn hold(p: &Path) -> Result<File> {
    const FILE_SHARE_READ: u32 = 1;
    std::fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(p)
        .with_context(|| format!("opening {}", p.display()))
}

/// Windows' own check of the signature inside a file, revoked certificates
/// included, and who signed it.
pub fn signer(f: &File, p: &Path) -> Result<Signer> {
    let name = HSTRING::from(p.as_os_str());
    let mut file = WINTRUST_FILE_INFO {
        cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: PCWSTR(name.as_ptr()),
        hFile: HANDLE(f.as_raw_handle()),
        ..Default::default()
    };
    let mut data = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_WHOLECHAIN,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut file },
        dwStateAction: WTD_STATEACTION_VERIFY,
        dwProvFlags: WTD_REVOCATION_CHECK_CHAIN_EXCLUDE_ROOT | WTD_DISABLE_MD2_MD4,
        ..Default::default()
    };
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    let nobody = HWND(INVALID_HANDLE_VALUE.0);
    // SAFETY: `data`, `file`, `name` and `f` outlive both calls; the state
    // that the first call makes is only read before the second closes it.
    unsafe {
        let r = WinVerifyTrust(nobody, &mut action, &mut data as *mut _ as *mut c_void);
        let found = if r == 0 {
            read_signer(data.hWVTStateData)
        } else {
            Err(anyhow::anyhow!(
                "Windows does not accept the signature of {}: {}",
                p.display(),
                windows::core::Error::from_hresult(windows::core::HRESULT(r))
            ))
        };
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(nobody, &mut action, &mut data as *mut _ as *mut c_void);
        found
    }
}

/// SAFETY: `state` is that of a `WinVerifyTrust` that said yes and is not
/// closed yet.
unsafe fn read_signer(state: HANDLE) -> Result<Signer> {
    let prov = WTHelperProvDataFromStateData(state);
    if prov.is_null() {
        bail!("the signature's details can't be read");
    }
    let s = WTHelperGetProvSignerFromChain(prov, 0, false, 0);
    if s.is_null() || (*s).csCertChain == 0 || (*s).pasCertChain.is_null() {
        bail!("the signature names no certificate");
    }
    let chain = std::slice::from_raw_parts((*s).pasCertChain, (*s).csCertChain as usize);
    let (leaf, root) = (chain[0].pCert, chain[chain.len() - 1].pCert);
    if leaf.is_null() || root.is_null() {
        bail!("the signature names no certificate");
    }
    let mut size = 0u32;
    CertGetEnhancedKeyUsage(leaf, 0, None, &mut size).context("reading what the certificate is for")?;
    // u64s: the structure at its start needs their alignment.
    let mut buf = vec![0u64; (size as usize).div_ceil(8).max(1)];
    let usage = buf.as_mut_ptr() as *mut CTL_USAGE;
    CertGetEnhancedKeyUsage(leaf, 0, Some(usage), &mut size).context("reading what the certificate is for")?;
    let mut uses = Vec::new();
    for i in 0..(*usage).cUsageIdentifier as usize {
        let id = *(*usage).rgpszUsageIdentifier.add(i);
        uses.push(
            std::ffi::CStr::from_ptr(id.0 as *const _)
                .to_string_lossy()
                .into_owned(),
        );
    }
    let raw = std::slice::from_raw_parts((*root).pbCertEncoded, (*root).cbCertEncoded as usize);
    Ok(Signer {
        uses,
        root: hex(&Sha256::digest(raw)),
    })
}

/// The publisher is the wanted one: Windows' yes alone is not enough.
pub fn check_publisher(f: &File, p: &Path, want: &Publisher) -> Result<()> {
    let s = signer(f, p)?;
    if !s.uses.contains(&want.identity) {
        bail!("{} is signed by another publisher ({})", p.display(), s.uses.join(", "));
    }
    if s.root != want.root {
        bail!("the signature of {} ends at another root ({})", p.display(), s.root);
    }
    Ok(())
}

/// A text of a file's version details ("ProductName", "ProductVersion").
pub fn detail(p: &Path, name: &str) -> Option<String> {
    let file = HSTRING::from(p.as_os_str());
    // SAFETY: the pointers VerQueryValueW gives point into `buf`, and their
    // lengths are checked before they are read.
    unsafe {
        let size = GetFileVersionInfoSizeW(&file, None);
        if size == 0 {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        GetFileVersionInfoW(&file, None, size, buf.as_mut_ptr() as *mut c_void).ok()?;
        let mut at = std::ptr::null_mut();
        let mut len = 0u32;
        // The language and code page of its texts come first.
        if !VerQueryValueW(
            buf.as_ptr() as *const c_void,
            w!("\\VarFileInfo\\Translation"),
            &mut at,
            &mut len,
        )
        .as_bool()
            || len < 4
        {
            return None;
        }
        let (lang, page) = (
            std::ptr::read_unaligned(at as *const u16),
            std::ptr::read_unaligned((at as *const u16).add(1)),
        );
        let q = HSTRING::from(format!("\\StringFileInfo\\{lang:04x}{page:04x}\\{name}"));
        if !VerQueryValueW(buf.as_ptr() as *const c_void, &q, &mut at, &mut len).as_bool() || len == 0 {
            return None;
        }
        let text: Vec<u16> = (0..len as usize)
            .map(|i| std::ptr::read_unaligned((at as *const u16).add(i)))
            .take_while(|c| *c != 0)
            .collect();
        Some(String::from_utf16_lossy(&text).trim().to_string())
    }
}

/// It is this product, in exactly that version, by its own details, which
/// the signature covers.
pub fn check_product(p: &Path, version: &str) -> Result<()> {
    let product = detail(p, "ProductName").unwrap_or_default();
    if product != APP_NAME {
        bail!("{} is not {APP_NAME} but \"{product}\"", p.display());
    }
    let says = detail(p, "ProductVersion").unwrap_or_default();
    if says != version {
        bail!("{} is version \"{says}\", not {version}", p.display());
    }
    Ok(())
}

fn reg_text(root: HKEY, key: &str, value: &str) -> Option<String> {
    let (key, value) = (HSTRING::from(key), HSTRING::from(value));
    let mut buf = vec![0u16; 1024];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: `size` is the buffer's size in bytes.
    let r = unsafe {
        RegGetValueW(
            root,
            &key,
            &value,
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut c_void),
            Some(&mut size),
        )
    };
    if r.is_err() {
        return None;
    }
    buf.truncate(size as usize / 2);
    Some(String::from_utf16_lossy(&buf).trim_end_matches('\0').to_string())
}

/// The uninstall entry that belongs to the program in `dir`.
fn installed_in(dir: &Path, read: impl Fn(HKEY) -> Option<String>) -> Option<Installed> {
    let own = dir.join("uninstall.exe").to_string_lossy().to_lowercase();
    let is_ours = |root| read(root).is_some_and(|s| s.trim().trim_matches('"').to_lowercase() == own);
    let everyone = if is_ours(HKEY_CURRENT_USER) {
        false
    } else if is_ours(HKEY_LOCAL_MACHINE) {
        true
    } else {
        return None;
    };
    Some(Installed {
        dir: dir.to_path_buf(),
        everyone,
    })
}

/// This computer. Only a distribution build uses it.
#[derive(Debug)]
pub struct Windows {
    pub publisher: Publisher,
}

impl Machine for Windows {
    fn installed(&self) -> Option<Installed> {
        let exe = std::env::current_exe().ok()?;
        installed_in(exe.parent()?, |root| {
            reg_text(
                root,
                &format!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{APP_NAME}"),
                "UninstallString",
            )
        })
    }

    fn checked(&self, setup: &Path, version: &str, run: &mut dyn FnMut() -> Result<Ran>) -> Result<Ran> {
        let f = hold(setup)?;
        check_publisher(&f, setup, &self.publisher)?;
        check_product(setup, version)?;
        run()
    }

    fn start_helper(&self, folder: &Path) -> Result<StillAtWork> {
        // A copy: the installer replaces the program itself, and closes
        // whatever runs from it.
        let helper = folder.join(format!("{APP_NAME}-update.exe"));
        std::fs::copy(std::env::current_exe()?, &helper).context("copying the update's helper")?;
        let mut child = std::process::Command::new(&helper)
            .arg(super::HELPER_ARG)
            .arg(folder)
            // Not in a folder that is to be removed or replaced.
            .current_dir(std::env::temp_dir())
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .context("starting the update's helper")?;
        Ok(Box::new(move || matches!(child.try_wait(), Ok(None))))
    }

    fn run_installer(&self, setup: &Path, everyone: bool) -> Result<Ran> {
        // Only the small progress window, and nothing of a new install's.
        const ARGS: [&str; 2] = ["/P", "/UPDATE"];
        if !everyone {
            let s = std::process::Command::new(setup)
                .args(ARGS)
                .current_dir(std::env::temp_dir())
                .status()
                .context("starting the installer")?;
            return Ok(Ran::Exited(s.code().unwrap_or(-1)));
        }
        run_as_admin(setup, &format!("{} /ALLUSERS", ARGS.join(" ")))
    }

    fn version_of(&self, exe: &Path) -> Option<String> {
        detail(exe, "ProductVersion")
    }

    fn open_again(&self, dir: &Path) -> Result<()> {
        std::process::Command::new(dir.join(program_name()))
            .arg("--open=panel")
            .current_dir(dir)
            .spawn()
            .with_context(|| format!("starting {APP_NAME} again"))?;
        Ok(())
    }

    fn free_bytes(&self, p: &Path) -> Option<u64> {
        use arborclone_core::moving::MoveDisk;
        arborclone_provider_windows::moving::WindowsDisk.free_bytes(p).ok()?
    }
}

/// Start a program with administrator rights and wait for its end. Windows
/// asks the person; no is no.
fn run_as_admin(program: &Path, args: &str) -> Result<Ran> {
    let file = HSTRING::from(program.as_os_str());
    let args = HSTRING::from(args);
    let dir = HSTRING::from(std::env::temp_dir().as_os_str());
    let mut i = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        lpDirectory: PCWSTR(dir.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: the texts outlive the call; the handle is closed once.
    unsafe {
        if let Err(e) = ShellExecuteExW(&mut i) {
            if e.code() == ERROR_CANCELLED.to_hresult() {
                return Ok(Ran::Refused);
            }
            return Err(e).context("starting the installer with administrator rights");
        }
        if i.hProcess.is_invalid() {
            bail!("the installer was started, but can't be watched");
        }
        WaitForSingleObject(i.hProcess, INFINITE);
        let mut code = 0u32;
        let r = GetExitCodeProcess(i.hProcess, &mut code);
        let _ = CloseHandle(i.hProcess);
        r.context("reading how the installer ended")?;
        Ok(Ran::Exited(code as i32))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_install_is_found_by_the_entry_of_its_own_folder() {
        let dir = Path::new(r"C:\Users\Ada\AppData\Local\Programs\App");
        let own = r#""c:\users\ada\appdata\local\programs\app\uninstall.exe""#;
        let entry = |user: Option<&'static str>, all: Option<&'static str>| {
            installed_in(dir, move |r| {
                if r == HKEY_CURRENT_USER { user } else { all }.map(str::to_string)
            })
            .map(|i| i.everyone)
        };
        assert_eq!(entry(Some(own), None), Some(false));
        assert_eq!(entry(None, Some(own)), Some(true));
        // Another copy of this person's beside the one for everyone.
        assert_eq!(entry(Some(r#""C:\Other\uninstall.exe""#), Some(own)), Some(true));
        assert_eq!(entry(Some(r#""C:\Other\uninstall.exe""#), None), None);
        assert_eq!(entry(None, None), None, "a copied folder, a developer build");
    }
}

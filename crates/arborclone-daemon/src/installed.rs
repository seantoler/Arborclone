//! Keeping a developer build away from the installed Arborclone (D-097).
//!
//! The owner uses an installed copy, with real clouds, in the account where
//! tests and developer builds run. The two are told apart by three names:
//! the service's pipe, the data folder and the registered folder's account.
//! A build that is not for users never uses the installed copy's: without
//! names of its own it stops with an error, before it opens anything.

use std::path::{Path, PathBuf};

use anyhow::{bail, Result};
use arborclone_core::{APP_NAME, DISTRIBUTION};

use crate::{default_socket, Config, ProviderKind, DEFAULT_SYNC_ROOT_ACCOUNT};

/// The installed copy's data folder.
pub fn installed_state_dir() -> PathBuf {
    dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join(APP_NAME)
}

/// The address the installed copy's service listens on.
pub fn installed_socket() -> String {
    default_socket(&installed_state_dir())
}

fn same(a: &str, b: &str) -> bool {
    let key = |s: &str| s.trim().trim_end_matches(['\\', '/']).replace('/', "\\").to_lowercase();
    key(a) == key(b)
}

fn refusal(what: &str, set: &str) -> String {
    format!(
        "This is a developer build of {APP_NAME}, and it was about to use {what} of the installed {APP_NAME}. \
         It never does. Set {set} to a name of its own."
    )
}

/// Why a build must not talk to the service at `addr`, if it must not.
pub fn socket_refusal(addr: &str, installed: &str, distribution: bool) -> Option<String> {
    (!distribution && same(addr, installed)).then(|| refusal("the background service", "ARBORCLONE_SOCKET"))
}

/// Why a build must not use the data folder `dir`, if it must not: the
/// installed copy's, or a folder in it.
pub fn state_dir_refusal(dir: &Path, installed: &Path, distribution: bool) -> Option<String> {
    let inside = dir
        .ancestors()
        .any(|a| same(&a.to_string_lossy(), &installed.to_string_lossy()));
    (!distribution && inside).then(|| refusal("the data folder", "ARBORCLONE_STATE_DIR"))
}

/// Why a build must not register its folder as `account`, if it must not.
pub fn account_refusal(account: &str, distribution: bool) -> Option<String> {
    (!distribution && same(account, DEFAULT_SYNC_ROOT_ACCOUNT))
        .then(|| refusal("the registered folder", "ARBORCLONE_SYNC_ROOT_ACCOUNT"))
}

/// For whatever connects to a service: an error for the installed one's.
pub fn check_socket(addr: &str) -> Result<()> {
    match socket_refusal(addr, &installed_socket(), DISTRIBUTION) {
        Some(why) => bail!(why),
        None => Ok(()),
    }
}

/// For whatever opens a service's data or talks to it (the windows).
pub fn check(config: &Config) -> Result<()> {
    check_socket(&config.socket)?;
    match state_dir_refusal(&config.state_dir, &installed_state_dir(), DISTRIBUTION) {
        Some(why) => bail!(why),
        None => Ok(()),
    }
}

/// For the service itself, which also registers a folder with Windows.
pub fn check_service(config: &Config) -> Result<()> {
    check(config)?;
    match account_refusal(&config.sync_root_account, DISTRIBUTION) {
        Some(why) if cfg!(windows) && config.provider == ProviderKind::Native => bail!(why),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_developer_build_never_uses_the_installed_copys_names() {
        let pipe = r"\\.\pipe\arborclone-sam";
        assert!(socket_refusal(pipe, pipe, false).is_some());
        assert!(socket_refusal(r"\\.\PIPE\Arborclone-Sam", pipe, false).is_some());
        assert!(socket_refusal(r"\\.\pipe\arborclone-test-12", pipe, false).is_none());
        let data = Path::new(r"C:\Users\sam\AppData\Local\Arborclone");
        assert!(state_dir_refusal(data, data, false).is_some());
        assert!(state_dir_refusal(Path::new(r"c:\users\sam\appdata\local\arborclone\"), data, false).is_some());
        assert!(state_dir_refusal(Path::new(r"C:\Users\sam\AppData\Local\Temp\x"), data, false).is_none());
        assert!(account_refusal("default", false).is_some());
        assert!(account_refusal("test-12-run", false).is_none());
    }

    #[cfg(windows)]
    #[test]
    fn nor_a_folder_inside_its_data() {
        let data = Path::new(r"C:\Users\sam\AppData\Local\Arborclone");
        assert!(state_dir_refusal(&data.join("logs"), data, false).is_some());
        let other = Path::new(r"C:\Users\sam\AppData\Local\Arborclone2");
        assert!(state_dir_refusal(other, data, false).is_none());
    }

    #[test]
    fn the_build_for_users_uses_them() {
        let pipe = r"\\.\pipe\arborclone-sam";
        assert!(socket_refusal(pipe, pipe, true).is_none());
        assert!(state_dir_refusal(Path::new("data"), Path::new("data"), true).is_none());
        assert!(account_refusal("default", true).is_none());
    }

    /// What a developer build uses when nothing is set is refused, and
    /// says which setting is missing.
    #[test]
    fn with_nothing_set_a_developer_build_stops() {
        const { assert!(!DISTRIBUTION, "tests are developer builds") };
        let mut c = Config::from_env();
        c.socket = installed_socket();
        c.state_dir = std::env::temp_dir().join("arborclone-own");
        let e = check(&c).unwrap_err().to_string();
        assert!(e.contains("ARBORCLONE_SOCKET"), "{e}");
        c.socket = "arborclone-own-name".into();
        assert!(check(&c).is_ok());
        c.state_dir = installed_state_dir();
        let e = check(&c).unwrap_err().to_string();
        assert!(e.contains("ARBORCLONE_STATE_DIR"), "{e}");
        c.state_dir = std::env::temp_dir().join("arborclone-own");
        c.sync_root_account = DEFAULT_SYNC_ROOT_ACCOUNT.into();
        c.provider = ProviderKind::Stub;
        assert!(check_service(&c).is_ok(), "the stand-in registers nothing");
        c.provider = ProviderKind::Native;
        if cfg!(windows) {
            let e = check_service(&c).unwrap_err().to_string();
            assert!(e.contains("ARBORCLONE_SYNC_ROOT_ACCOUNT"), "{e}");
        }
    }
}

//! Windows Cloud Files API provider (PLAN.md §3.1).
//!
//! One sync root for the whole app (default `%USERPROFILE%\Arborclone`); each
//! cloud drive is a placeholder folder directly inside it. Folders are
//! populated on demand from the state DB, files are hydrated by streaming
//! from rclone's `--rc-serve` with Explorer's native progress, and the
//! built-in "Always keep on this device" / "Free up space" entries map to
//! save to device / remove from device. See DECISIONS.md D-021 to D-023.
//!
//! Built on the `cloud-filter` crate (D-021 records the spike).

#[cfg(windows)]
mod explorer;
#[cfg(windows)]
mod filter;
#[cfg(windows)]
mod hands;
#[cfg(windows)]
pub mod location;
#[cfg(windows)]
pub mod moving;
#[cfg(windows)]
mod paths;
#[cfg(windows)]
pub mod previous_install;
#[cfg(windows)]
mod provider;
#[cfg(windows)]
pub mod recycle_bin;
#[cfg(windows)]
mod reg;
#[cfg(windows)]
pub mod requester;
#[cfg(windows)]
pub mod testing;
#[cfg(windows)]
pub mod uninstall;
#[cfg(windows)]
mod verify;
#[cfg(windows)]
mod win;

#[cfg(windows)]
pub use explorer::open_folders as open_explorer_folders;
#[cfg(windows)]
pub use explorer::{open_folder, selected_files as explorer_selected_files, show_in_folder};
#[cfg(windows)]
pub use provider::{in_sync, Hydration, ListingHook, ListingStep, WindowsProvider, WindowsProviderConfig};
#[cfg(windows)]
pub use win::{attributes, is_dehydrated, is_pinned, Attr};

/// Whether the folder itself carries this app's sync root mark. Unlike
/// Windows' list of sync folders, which goes by the path, the mark is on
/// the folder: another folder made at its path has none (E1b, D-092).
#[cfg(windows)]
pub fn is_marked_as_ours(path: &std::path::Path) -> bool {
    use cloud_filter::ext::FileExt;
    use std::os::windows::fs::OpenOptionsExt;
    const BACKUP_SEMANTICS: u32 = 0x0200_0000;
    std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(BACKUP_SEMANTICS)
        .open(path)
        .ok()
        .and_then(|f| f.sync_root_info().ok().flatten())
        .is_some_and(|i| i.provider_name().to_string_lossy() == arborclone_core::SYNC_ROOT_PROVIDER)
}

/// Whether this Windows has the Cloud Files API (some server images do not).
#[cfg(windows)]
pub fn cloud_files_supported() -> bool {
    cloud_filter::root::is_supported().unwrap_or(false)
}

//! Layer 3 (D-078): a sync folder registered by the previous name
//! (Synclone 0.1.0-alpha.2: display name "Synclone", its own icon) is taken
//! over by this build in place: the same registration id, now shown as
//! Arborclone with this program's icon, and nothing deleted, downloaded,
//! uploaded or reported as changed.
#![cfg(windows)]

mod common;

use std::path::Path;
use std::time::Duration;

use arborclone_core::{Provider as _, APP_NAME, PREVIOUS_APP_NAME, SYNC_ROOT_PROVIDER};
use arborclone_provider_windows::{attributes, is_dehydrated, WindowsProvider, WindowsProviderConfig};
use common::*;

/// Bytes of the file's content on this PC (0: cloud-only), measured
/// without downloading anything.
fn on_disk(p: &Path) -> i64 {
    use std::os::windows::fs::OpenOptionsExt;
    std::fs::OpenOptions::new()
        .access_mode(0)
        .share_mode(7)
        .custom_flags(0x0200_0000 | 0x0010_0000)
        .open(p)
        .ok()
        .and_then(|f| cloud_filter::placeholder::Placeholder::from(f).info().ok().flatten())
        .map(|i| i.on_disk_data_size())
        .unwrap_or(-1)
}

fn sync_root_key(provider: &str, account: &str) -> String {
    let sid = arborclone_provider_windows::uninstall::current_user_sid().unwrap();
    format!(r"HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\SyncRootManager\{provider}!{sid}!{account}")
}

fn value(key: &str, name: &str) -> String {
    ps(&format!(
        "$k = Get-ItemProperty -LiteralPath '{key}' -ErrorAction SilentlyContinue; if ($k) {{ $k.'{name}' }}"
    ))
    .trim()
    .to_string()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_folder_the_previous_name_registered_keeps_its_id_and_shows_the_new_name() {
    if !cloud_files_supported() {
        return;
    }
    // Registered as Synclone alpha.2 did: its name, another program's icon.
    let old_icon = r"%SystemRoot%\system32\imageres.dll,197";
    let mut h = harness_cfg(
        |c| {
            std::fs::create_dir_all(c.join("docs")).unwrap();
            std::fs::write(c.join("docs/cloud only.txt"), b"in the cloud").unwrap();
            std::fs::write(c.join("docs/opened.txt"), b"opened once").unwrap();
            std::fs::write(c.join("docs/kept.txt"), b"always kept").unwrap();
        },
        |cfg| {
            cfg.display_name = PREVIOUS_APP_NAME.into();
            cfg.icon = old_icon.into();
        },
    )
    .await;
    let key = sync_root_key(SYNC_ROOT_PROVIDER, &h.account);
    assert!(key.contains(r"\Synclone!"), "the id keeps the first name: {key}");
    assert_eq!(value(&key, "DisplayNameResource"), PREVIOUS_APP_NAME);
    // Read back with %SystemRoot% expanded.
    assert!(
        value(&key, "IconResource")
            .to_lowercase()
            .ends_with(r"\system32\imageres.dll,197"),
        "the old icon"
    );

    ps(&format!(
        "Get-ChildItem -LiteralPath {} | Out-Null",
        q(&h.local("docs"))
    ));
    wait_for("placeholders", 30, || h.local("docs/kept.txt").exists()).await;
    assert_eq!(std::fs::read(h.local("docs/opened.txt")).unwrap(), b"opened once");
    ps(&format!("attrib +P {}", q(&h.local("docs/kept.txt"))));
    wait_for("kept downloaded", 30, || !is_dehydrated(&h.local("docs/kept.txt"))).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    let files = ["docs/cloud only.txt", "docs/opened.txt", "docs/kept.txt"];
    let state = |h: &H| -> Vec<_> {
        files
            .iter()
            .map(|f| {
                let p = h.local(f);
                (attributes(&p).map(|a| a.0), on_disk(&p))
            })
            .collect()
    };
    let before = state(&h);
    assert_eq!(before[0].1, 0, "cloud-only before");
    let cloud = h.cloud_snapshot();
    let db = h.eng.db.clone();
    h.stop();

    // This build starts on the same folder with its own settings.
    let mut cfg = WindowsProviderConfig::new(&h.root);
    cfg.account = h.account.clone();
    let p = WindowsProvider::start(cfg, db, h.rclone.endpoint().clone()).unwrap();
    let mut events = p.take_events().unwrap();

    // The same registration, under the same id, now named and drawn as
    // this product; no second registration under the new name.
    assert_eq!(value(&key, "DisplayNameResource"), APP_NAME, "the name in Explorer");
    let icon = value(&key, "IconResource");
    let exe = std::env::current_exe().unwrap().display().to_string();
    assert!(
        icon.eq_ignore_ascii_case(&format!("{exe},0")),
        "this program's icon: {icon}"
    );
    let other = sync_root_key(APP_NAME, &h.account);
    assert_eq!(
        ps(&format!("Test-Path -LiteralPath '{other}'")).trim(),
        "False",
        "no registration under the new name"
    );

    tokio::time::sleep(Duration::from_secs(3)).await;
    let mut seen = Vec::new();
    while let Ok(e) = events.try_recv() {
        seen.push(format!("{e:?}"));
    }
    assert!(seen.is_empty(), "the start told the engine of changes: {seen:?}");
    assert_eq!(state(&h), before, "every file is as it was");
    assert_eq!(h.cloud_snapshot(), cloud, "nothing in the cloud changed");
    assert_eq!(p.progress_reports(), 0, "nothing was downloaded");
    // A cloud-only file is still served.
    assert_eq!(std::fs::read(h.local("docs/cloud only.txt")).unwrap(), b"in the cloud");
    p.disconnect();
}

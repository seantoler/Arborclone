//! Layer 3 (PLAN.md section 7): what the tray panel shows in Explorer
//! (D-087). A real sync root, a real engine and rclone, real Explorer
//! windows: "Open folder" opens a drive's folder (the path `drive.list`
//! gives the panel), and "Show in folder" opens a conflict copy's folder
//! with the copy selected (the path `conflicts.list` gives the panel), and
//! a cloud-only file's without downloading it.
//!
//! Opens Explorer windows, so it runs only with
//! ARBORCLONE_EXPLORER_WINDOW_TEST=1 on a desktop (as dec7_retest does).
#![cfg(windows)]

mod common;

use std::path::Path;
use std::time::Duration;

use arborclone_core::types::LocalState;
use arborclone_provider_windows::{
    explorer_selected_files, is_dehydrated, open_explorer_folders, open_folder, show_in_folder,
};
use common::*;

macro_rules! require_cloud_files {
    () => {
        if !cloud_files_supported() {
            return;
        }
    };
}

fn explorer_windows_wanted() -> bool {
    arborclone_testdir::switched_on(
        "ARBORCLONE_EXPLORER_WINDOW_TEST",
        "to open Explorer windows for this test",
    )
}

fn same(a: &Path, b: &Path) -> bool {
    a.to_string_lossy()
        .trim_end_matches('\\')
        .eq_ignore_ascii_case(b.to_string_lossy().trim_end_matches('\\'))
}

/// Close the Explorer windows this test opened on `dir`.
fn close_window(dir: &Path) {
    ps(&format!(
        "$sh = New-Object -ComObject Shell.Application; \
         @($sh.Windows() | Where-Object {{ $_.Document.Folder.Self.Path -eq '{}' }}) | ForEach-Object {{ $_.Quit() }}",
        dir.display()
    ));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "opens Explorer windows: ARBORCLONE_EXPLORER_WINDOW_TEST=1 and --include-ignored"]
async fn open_folder_shows_the_drives_folder_in_explorer() {
    require_cloud_files!();
    if !explorer_windows_wanted() {
        return;
    }
    let h = harness_with(|c| std::fs::write(c.join("a.txt"), b"hello").unwrap()).await;
    h.poll().await;
    // What `drive.list` gives the panel as the drive's folder.
    let dir = h.eng.provider.content_path(&h.d, &arborclone_core::RelPath::root());
    assert!(same(&dir, &h.local("")));
    close_window(&dir);
    open_folder(&dir).expect("Explorer opens");
    wait_for("an Explorer window on the drive's folder", 20, || {
        open_explorer_folders().iter().any(|f| same(f, &dir))
    })
    .await;
    close_window(&dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "opens Explorer windows: ARBORCLONE_EXPLORER_WINDOW_TEST=1 and --include-ignored"]
async fn show_in_folder_selects_a_conflict_copy() {
    require_cloud_files!();
    if !explorer_windows_wanted() {
        return;
    }
    let h = harness_with(|c| std::fs::write(c.join("budget.txt"), b"cloud v1").unwrap()).await;
    h.poll().await;
    let dir = h.local("");
    ps(&format!(
        "[IO.File]::ReadAllText({}) | Out-Null",
        q(&h.local("budget.txt"))
    ));
    wait_for("downloaded", 15, || {
        h.item("budget.txt").map(|i| i.local_state) == Some(LocalState::Downloaded)
    })
    .await;
    // Changed here and in the cloud: a conflict, and its copy here.
    h.eng.set_paused(h.d.id, true).unwrap();
    h.put_cloud("budget.txt", b"cloud v2, edited in the browser");
    ps(&format!(
        "[IO.File]::WriteAllText({}, 'local edit')",
        q(&h.local("budget.txt"))
    ));
    tokio::time::sleep(Duration::from_secs(1)).await;
    h.eng.set_paused(h.d.id, false).unwrap();
    let mut copy = None;
    for _ in 0..30 {
        h.poll().await;
        if let Some(c) = h.eng.open_conflicts().unwrap().into_iter().next() {
            // What `conflicts.list` gives the panel for Show in folder.
            let p = h.eng.provider.content_path(&h.d, &c.conflict_copy_path);
            if p.exists() {
                copy = Some(p);
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    let copy = copy.expect("a conflict copy on this computer");
    close_window(&dir);
    show_in_folder(&copy).expect("Explorer opens");
    wait_for("the conflict copy selected in an Explorer window", 20, || {
        explorer_selected_files().iter().any(|f| same(f, &copy))
    })
    .await;
    close_window(&dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "opens Explorer windows: ARBORCLONE_EXPLORER_WINDOW_TEST=1 and --include-ignored"]
async fn show_in_folder_selects_a_cloud_only_file_and_leaves_it_in_the_cloud() {
    require_cloud_files!();
    if !explorer_windows_wanted() {
        return;
    }
    let h = harness_with(|c| {
        std::fs::create_dir_all(c.join("Recital 2027")).unwrap();
        std::fs::write(
            c.join("Recital 2027").join("Spring recital, full.mp4"),
            vec![7u8; 300_000],
        )
        .unwrap();
    })
    .await;
    h.poll().await;
    let dir = h.local("Recital 2027");
    ps(&format!("Get-ChildItem -LiteralPath {} | Out-Null", q(&dir)));
    let file = dir.join("Spring recital, full.mp4");
    wait_for("the placeholder", 30, || file.exists()).await;
    assert!(is_dehydrated(&file));
    close_window(&dir);
    show_in_folder(&file).expect("Explorer opens");
    wait_for("the cloud-only file selected in an Explorer window", 20, || {
        explorer_selected_files().iter().any(|f| same(f, &file))
    })
    .await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(is_dehydrated(&file), "showing a file does not download it");
    close_window(&dir);
}

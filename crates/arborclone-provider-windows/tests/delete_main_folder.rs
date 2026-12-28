//! Layer 3 (D-113): a drive's main folder deleted in each of the ways
//! Windows has. Whatever the way, no file in it may end up in Arborclone's
//! Trash, from where emptying it would delete the drive's files in the
//! cloud. A real sync root; the cloud is a folder beside it.
#![cfg(windows)]

mod common;

use std::path::Path;
use std::time::Duration;

use arborclone_core::*;
use common::*;

/// Files here, files only in the cloud, folders with nothing but such.
async fn drive() -> H {
    let h = harness_with(|c| {
        for f in ["A", "B", "C"] {
            std::fs::create_dir_all(c.join(f).join("deep")).unwrap();
            for i in 0..12 {
                std::fs::write(c.join(f).join(format!("{i}.txt")), format!("{f} {i}")).unwrap();
            }
            std::fs::write(c.join(f).join("deep/x.txt"), f).unwrap();
        }
        std::fs::write(c.join("top.txt"), b"top").unwrap();
    })
    .await;
    ps(&format!(
        "Get-ChildItem -LiteralPath {} -Recurse -Force | Out-Null; Get-Content -LiteralPath {},{} | Out-Null",
        q(&h.local("")),
        q(&h.local("B/1.txt")),
        q(&h.local("top.txt"))
    ));
    wait_for("everything listed, nothing left to do", 30, || {
        h.local("C/deep/x.txt").exists()
            && h.item("top.txt").map(|i| i.local_state) == Some(LocalState::Downloaded)
            && h.eng.db.ops(None).unwrap().is_empty()
    })
    .await;
    h
}

/// The Shell's own delete, as Shift+Delete in File Explorer: for good.
fn shell_delete(p: &Path) {
    ps(&format!(
        "Add-Type -Namespace S -Name F -MemberDefinition '[StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] public struct O {{ public IntPtr h; public uint f; public string from; public string to; public ushort flags; public bool any; public IntPtr m; public string t; }} [DllImport(\"shell32.dll\", CharSet=CharSet.Unicode)] public static extern int SHFileOperationW(ref O o);'; \
         $o = New-Object S.F+O; $o.f = 3; $o.from = {} + [char]0 + [char]0; $o.flags = 0x0614; [S.F]::SHFileOperationW([ref]$o)",
        q(p)
    ));
}

/// The Shell's delete into the Recycle Bin, without a question. What File
/// Explorer says about a folder it can't delete isn't shown either.
fn recycle(p: &Path) {
    ps(&format!(
        "Add-Type -Namespace S -Name R -MemberDefinition '[StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] public struct O {{ public IntPtr h; public uint f; public string from; public string to; public ushort flags; public bool any; public IntPtr m; public string t; }} [DllImport(\"shell32.dll\", CharSet=CharSet.Unicode)] public static extern int SHFileOperationW(ref O o);'; \
         $o = New-Object S.R+O; $o.f = 3; $o.from = {} + [char]0 + [char]0; $o.flags = 0x0654; [S.R]::SHFileOperationW([ref]$o)",
        q(p)
    ));
}

fn in_trash(h: &H) -> Vec<String> {
    h.eng.trash_list().unwrap().iter().map(|t| t.path.to_string()).collect()
}

/// The main folder is still there and the drive connected, everything the
/// cloud has is listed in it again, and emptying the Trash deletes nothing.
async fn kept_whole(h: &H, cloud: &[(String, u64, std::time::SystemTime)]) {
    tokio::time::sleep(Duration::from_secs(6)).await;
    wait_for("everything put back", 60, || h.eng.db.ops(None).unwrap().is_empty()).await;
    assert!(h.local("").exists(), "the main folder went");
    assert_eq!(h.eng.drive(h.d.id).unwrap().state, DriveState::Connected);
    assert!(in_trash(h).is_empty(), "in the Trash: {:?}", in_trash(h));
    h.eng.request_empty_trash().unwrap();
    wait_for("the Trash looked at", 30, || h.eng.db.ops(None).unwrap().is_empty()).await;
    assert_eq!(h.cloud_snapshot(), cloud, "the cloud is untouched");
    let seen = ps(&format!(
        "(Get-ChildItem -LiteralPath {} -Recurse -Force -File).Count",
        q(&h.local(""))
    ));
    assert_eq!(seen.trim(), "40", "3 x 13 files and top.txt");
    let text = ps(&format!("Get-Content -LiteralPath {}", q(&h.local("B/1.txt"))));
    assert_eq!(text.trim(), "B 1");
    let told = h.eng.last_kept().expect("told how to take the drive off this computer");
    assert_eq!(
        told.text,
        format!(
            "To take {} off this computer, choose Remove\u{2026} in {APP_NAME}.",
            h.d.display_name
        )
    );
}

/// Shift+Delete in File Explorer: the emptied main folder stays. The files
/// come back, only in the cloud, and emptying the Trash deletes nothing.
/// What was deleted on its own before stays in the Trash.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn deleted_for_good_by_the_shell() {
    if !cloud_files_supported() {
        return;
    }
    let h = drive().await;
    let cloud = h.cloud_snapshot();
    for f in ["C/3.txt", "top.txt"] {
        std::fs::remove_file(h.local(f)).unwrap();
    }
    wait_for("the two in the Trash", 30, || in_trash(&h).len() == 2).await;
    // Longer than the gap that ends one delete.
    tokio::time::sleep(Duration::from_secs(6)).await;

    shell_delete(&h.local(""));
    tokio::time::sleep(Duration::from_secs(6)).await;
    wait_for("everything put back", 60, || {
        h.eng.db.ops(None).unwrap().is_empty() && in_trash(&h).len() == 2
    })
    .await;
    assert!(h.local("").exists(), "Windows deleted the main folder after all");
    assert_eq!(h.eng.drive(h.d.id).unwrap().state, DriveState::Connected);
    let mut left = in_trash(&h);
    left.sort();
    assert_eq!(left, ["C/3.txt", "top.txt"]);
    let seen = ps(&format!(
        "(Get-ChildItem -LiteralPath {} -Recurse -Force -File).Count",
        q(&h.local(""))
    ));
    assert_eq!(seen.trim(), "38", "3 x 13 files and top.txt, without the two");
    let text = ps(&format!("Get-Content -LiteralPath {}", q(&h.local("B/1.txt"))));
    assert_eq!(text.trim(), "B 1");

    // Emptying deletes those two in the cloud and nothing else.
    h.eng.request_empty_trash().unwrap();
    wait_for("the Trash emptied", 60, || {
        h.eng.db.ops(None).unwrap().is_empty() && in_trash(&h).is_empty()
    })
    .await;
    let names = |s: &[(String, u64, std::time::SystemTime)]| -> Vec<String> {
        let mut v: Vec<String> = s.iter().map(|x| x.0.replace('\\', "/")).collect();
        v.sort();
        v
    };
    let mut expected = names(&cloud);
    expected.retain(|n| n != "C/3.txt" && n != "top.txt");
    assert_eq!(names(&h.cloud_snapshot()), expected);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn deleted_by_rd() {
    if !cloud_files_supported() {
        return;
    }
    let h = drive().await;
    let cloud = h.cloud_snapshot();
    let said = ps(&format!(
        "cmd /c rd /s /q ('\"' + {} + '\"') 2>&1 | ForEach-Object {{ \"$_\" }}; exit 0",
        q(&h.local(""))
    ));
    assert!(!said.is_empty(), "rd was not refused");
    kept_whole(&h, &cloud).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn deleted_by_powershell() {
    if !cloud_files_supported() {
        return;
    }
    let h = drive().await;
    let cloud = h.cloud_snapshot();
    let said = ps(&format!(
        "try {{ Remove-Item -LiteralPath {} -Recurse -Force -ErrorAction Stop; 'deleted' }} catch {{ 'refused' }}",
        q(&h.local(""))
    ));
    assert_eq!(said, "refused");
    kept_whole(&h, &cloud).await;
}

/// Delete in File Explorer, which ends in Windows' Recycle Bin.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn deleted_into_the_recycle_bin() {
    if !cloud_files_supported() {
        return;
    }
    let h = drive().await;
    let cloud = h.cloud_snapshot();
    recycle(&h.local(""));
    kept_whole(&h, &cloud).await;
}

/// Moved to another place on the same disk, which is one rename.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn moved_out_of_the_arborclone_folder() {
    if !cloud_files_supported() {
        return;
    }
    let h = drive().await;
    let cloud = h.cloud_snapshot();
    let to = h.base.join("moved out");
    // From another program: Windows doesn't ask about our own steps.
    ps(&format!(
        "try {{ [IO.Directory]::Move({}, {}) }} catch {{ $_.Exception.Message }}",
        q(&h.local("")),
        q(&to)
    ));
    assert!(!to.exists(), "the main folder was moved out");
    kept_whole(&h, &cloud).await;
}

/// A new name is still fine, and so is a disconnected drive's folder: that
/// is an ordinary one, and Windows no longer asks about it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn renaming_and_a_disconnected_drives_folder_stay_free() {
    if !cloud_files_supported() {
        return;
    }
    let h = drive().await;
    let cloud = h.cloud_snapshot();
    let new = h.root.join("Renamed");
    ps(&format!(
        "Rename-Item -LiteralPath {} -NewName 'Renamed'",
        q(&h.local(""))
    ));
    wait_for("the drive renamed", 30, || {
        h.eng.drive(h.d.id).unwrap().display_name == "Renamed"
    })
    .await;
    assert!(h.eng.last_kept().is_none());
    h.eng.disconnect(h.d.id, false).await.unwrap();
    ps(&format!("Remove-Item -LiteralPath {} -Recurse -Force", q(&new)));
    assert!(!new.exists());
    assert!(h.eng.last_kept().is_none());
    assert_eq!(h.cloud_snapshot(), cloud);
}

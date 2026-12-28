//! Layer 3 (D-092): the Arborclone folder missing or replaced while the
//! service is connected to it, and files Windows will not let it read. A
//! real sync root, real permissions; the counts are of the fake cloud.
#![cfg(windows)]

mod common;

use std::path::{Path, PathBuf};
use std::time::Duration;

use arborclone_core::*;
use common::*;

macro_rules! require_cloud_files {
    () => {
        if !cloud_files_supported() {
            return;
        }
    };
}

async fn with_downloads() -> H {
    let h = harness_with(|c| {
        for p in ["docs/a.txt", "docs/b.txt", "shut/c.txt", "shut/deep/d.txt", "gone.txt"] {
            let p = c.join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, b"from the cloud").unwrap();
        }
    })
    .await;
    ps(&format!(
        "Get-ChildItem -LiteralPath {} -Recurse -File -Force | Where-Object Name -ne 'b.txt' | Get-Content | Out-Null",
        q(&h.local(""))
    ));
    wait_for("the files downloaded", 30, || {
        ["docs/a.txt", "shut/c.txt", "shut/deep/d.txt", "gone.txt"]
            .iter()
            .all(|p| h.item(p).map(|i| i.local_state) == Some(LocalState::Downloaded))
    })
    .await;
    wait_for("nothing left to do", 30, || h.eng.db.ops(None).unwrap().is_empty()).await;
    // A folder's own record is finished by whichever look comes next. On a
    // slow computer that was the test's own, after it had noted the records
    // (CI, 22 Dec): each folder is looked at here, and waited for.
    let folders = ["docs", "shut", "shut/deep"];
    for p in folders {
        h.eng
            .handle_event(ProviderEvent::LocalModified {
                drive: h.d.id,
                path: rp(p),
            })
            .unwrap();
    }
    wait_for("the folders' records finished", 30, || {
        folders.iter().all(|p| h.item(p).is_some_and(|i| i.synced.is_some())) && h.eng.db.ops(None).unwrap().is_empty()
    })
    .await;
    h
}

fn items(h: &H) -> Vec<String> {
    let mut v: Vec<String> = h
        .eng
        .db
        .subtree(h.d.id, &RelPath::root())
        .unwrap()
        .iter()
        .map(|i| format!("{i:?}"))
        .collect();
    v.sort();
    v
}

async fn look_again_and_again(h: &H) {
    for _ in 0..4 {
        let _ = h.eng.scan_drive(h.d.id);
        let _ = h.eng.poll_drive(h.d.id).await;
        tokio::time::sleep(Duration::from_millis(1_200)).await;
    }
}

/// Takes the denied rights off again, whatever happens, so the folder can
/// be cleaned up.
struct Denied(PathBuf);
impl Denied {
    fn new(p: &Path, inherit: bool) -> Self {
        ps(&format!(
            "icacls {} /deny \"$([Security.Principal.WindowsIdentity]::GetCurrent().User.Value | ForEach-Object {{ '*' + $_ }}):{}(RX)\" /C /Q | Out-Null",
            q(p),
            if inherit { "(OI)(CI)" } else { "" }
        ));
        Denied(p.to_path_buf())
    }
}
impl Drop for Denied {
    fn drop(&mut self) {
        let _ = std::process::Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                &format!(
                    "icacls {} /remove:d \"$('*' + [Security.Principal.WindowsIdentity]::GetCurrent().User.Value)\" /C /Q",
                    q(&self.0)
                ),
            ])
            .output();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_folder_and_a_file_that_cannot_be_read_never_go_to_the_trash() {
    require_cloud_files!();
    let h = with_downloads().await;
    let (before, cloud) = (items(&h), h.cloud_snapshot());
    {
        let _folder = Denied::new(&h.local("shut"), true);
        let _file = Denied::new(&h.local("docs/a.txt"), false);
        assert!(
            std::fs::read_dir(h.local("shut")).is_err() && std::fs::read(h.local("docs/a.txt")).is_err(),
            "neither can be read"
        );
        for p in ["shut", "shut/c.txt", "shut/deep/d.txt", "docs/a.txt"] {
            h.eng
                .handle_event(ProviderEvent::LocalModified {
                    drive: h.d.id,
                    path: rp(p),
                })
                .unwrap();
        }
        look_again_and_again(&h).await;
        assert!(
            h.eng.trash_list().unwrap().is_empty(),
            "taken for deletes: {:?}",
            h.eng
                .trash_list()
                .unwrap()
                .iter()
                .map(|t| t.path.clone())
                .collect::<Vec<_>>()
        );
        assert_eq!(items(&h), before, "no record changes");
        assert_eq!(h.cloud_snapshot(), cloud);
    }
    // Readable again: a real delete goes to Arborclone's Trash as ever.
    ps(&format!("Remove-Item -LiteralPath {}", q(&h.local("gone.txt"))));
    wait_for("the real delete is in the Trash", 30, || {
        h.eng.trash_list().unwrap().len() == 1
    })
    .await;
    assert_eq!(h.eng.trash_list().unwrap()[0].path, rp("gone.txt"));
    assert_eq!(h.cloud_snapshot(), cloud, "and still in the cloud");
}

async fn missing_while_connected(replace: bool) {
    let h = with_downloads().await;
    let (before, cloud) = (items(&h), h.cloud_snapshot());
    let away = h.base.join("elsewhere");
    // Windows refuses this to other programs while the service runs (E1);
    // a disk that is unplugged asks nobody.
    std::fs::rename(&h.root, &away).unwrap();
    if replace {
        std::fs::create_dir(&h.root).unwrap();
    }
    for p in ["docs", "docs/a.txt", "docs/b.txt", "gone.txt"] {
        h.eng
            .handle_event(ProviderEvent::LocalDeleted {
                drive: h.d.id,
                path: rp(p),
            })
            .unwrap();
    }
    h.eng
        .handle_event(ProviderEvent::DriveRootRemoved { drive: h.d.id })
        .unwrap();
    look_again_and_again(&h).await;
    assert_eq!(h.eng.drive(h.d.id).unwrap().state, DriveState::Connected);
    assert!(h.eng.trash_list().unwrap().is_empty(), "nothing is a delete");
    assert_eq!(items(&h), before, "no record changes");
    assert_eq!(h.cloud_snapshot(), cloud, "nothing changed in the cloud");
    if replace {
        assert_eq!(std::fs::read_dir(&h.root).unwrap().count(), 0, "nothing put into it");
        std::fs::remove_dir(&h.root).unwrap();
    } else {
        assert!(!h.root.exists(), "no folder made in its place");
    }
    std::fs::rename(&away, &h.root).unwrap();
    look_again_and_again(&h).await;
    assert!(h.eng.trash_list().unwrap().is_empty());
    assert_eq!(items(&h), before);
    // A drive's own folder that went without Windows asking us, as while
    // Arborclone is closed, is a disconnect, as before. (Asked, Arborclone
    // says no: D-117, `delete_main_folder.rs`.)
    std::fs::remove_dir_all(h.local("")).unwrap();
    wait_for("the drive disconnected", 30, || {
        let _ = h.eng.scan_drive(h.d.id);
        h.eng.drive(h.d.id).unwrap().state == DriveState::Disconnected
    })
    .await;
    assert_eq!(h.cloud_snapshot(), cloud, "nothing changed in the cloud");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_folder_gone_while_connected_changes_nothing() {
    require_cloud_files!();
    missing_while_connected(false).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_empty_folder_in_its_place_changes_nothing() {
    require_cloud_files!();
    missing_while_connected(true).await;
}

//! Layer 3 (E4 of docs/design/MOVE-FOLDER.md): "Always keep on this
//! device" on one file, and "Free up space" on a file inside a folder that
//! is kept, hold through Disconnect and Connect. Real sync root, real
//! rclone, real engine; Explorer's own commands, as `attrib` sets them.
#![cfg(windows)]

mod common;

use arborclone_core::*;
use arborclone_provider_windows::{attributes, is_dehydrated, is_pinned};
use common::*;

macro_rules! require_cloud_files {
    () => {
        if !cloud_files_supported() {
            return;
        }
    };
}

fn unpinned(h: &H, p: &str) -> bool {
    attributes(&h.local(p)).is_some_and(|a| a.unpinned())
}

async fn with_files() -> H {
    let h = harness_with(|c| {
        std::fs::create_dir_all(c.join("docs")).unwrap();
        for n in ["kept.txt", "opened.txt", "then-kept.txt", "plain.txt"] {
            std::fs::write(c.join("docs").join(n), n.as_bytes()).unwrap();
        }
    })
    .await;
    ps(&format!(
        "Get-ChildItem -LiteralPath {} -Force -Recurse | Out-Null",
        q(&h.local(""))
    ));
    wait_for("the files are shown", 30, || h.local("docs/plain.txt").exists()).await;
    h
}

fn downloaded(h: &H, p: &str) -> bool {
    h.item(p).map(|i| i.local_state) == Some(LocalState::Downloaded)
}

async fn disconnect_and_connect(h: &H) {
    h.eng.disconnect(h.d.id, false).await.unwrap();
    h.eng.reconnect(h.d.id).await.unwrap();
    h.poll().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn always_keep_on_one_file_holds_through_disconnect_and_connect() {
    require_cloud_files!();
    let h = with_files().await;
    // Kept while only in the cloud, and kept when already downloaded.
    ps(&format!("attrib +P {}", q(&h.local("docs/kept.txt"))));
    ps(&format!(
        "Get-Content -LiteralPath {}, {} | Out-Null",
        q(&h.local("docs/then-kept.txt")),
        q(&h.local("docs/opened.txt"))
    ));
    wait_for("the files downloaded", 30, || {
        ["docs/kept.txt", "docs/then-kept.txt", "docs/opened.txt"]
            .iter()
            .all(|p| downloaded(&h, p))
    })
    .await;
    ps(&format!("attrib +P {}", q(&h.local("docs/then-kept.txt"))));
    for p in ["docs/kept.txt", "docs/then-kept.txt"] {
        wait_for("recorded as kept", 15, || h.item(p).unwrap().pinned).await;
        assert!(is_pinned(&h.local(p)), "{p}");
    }

    disconnect_and_connect(&h).await;

    for p in ["docs/kept.txt", "docs/then-kept.txt"] {
        wait_for("shown as kept again", 30, || is_pinned(&h.local(p))).await;
        assert!(h.item(p).unwrap().pinned, "{p} is still recorded as kept");
        assert!(downloaded(&h, p), "{p}");
    }
    assert!(
        !is_pinned(&h.local("docs/opened.txt")),
        "an ordinary download stays one"
    );
    assert!(!is_pinned(&h.local("docs/plain.txt")));
    assert!(is_dehydrated(&h.local("docs/plain.txt")));
}

/// The other way around: "Always keep" taken off again must not come back.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn always_keep_taken_off_stays_off() {
    require_cloud_files!();
    let h = with_files().await;
    ps(&format!(
        "attrib +P {}; attrib +P {}",
        q(&h.local("docs/kept.txt")),
        q(&h.local("docs"))
    ));
    wait_for("downloaded and kept", 30, || {
        downloaded(&h, "docs/kept.txt") && h.item("docs/kept.txt").unwrap().pinned && h.item("docs").unwrap().pinned
    })
    .await;
    // Explorer takes the mark off without freeing anything.
    ps(&format!(
        "attrib -P {}; attrib -P {} /S; attrib -P {}",
        q(&h.local("docs")),
        q(&h.local("docs/*")),
        q(&h.local("docs/kept.txt"))
    ));
    wait_for("no longer recorded as kept", 15, || {
        !h.item("docs/kept.txt").unwrap().pinned && !h.item("docs").unwrap().pinned
    })
    .await;
    h.eng.scan_drive(h.d.id).unwrap();
    disconnect_and_connect(&h).await;
    h.eng.scan_drive(h.d.id).unwrap();
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    assert!(!is_pinned(&h.local("docs/kept.txt")));
    assert!(!is_pinned(&h.local("docs")));
    assert!(downloaded(&h, "docs/kept.txt"), "the download itself stays");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_file_freed_inside_a_kept_folder_stays_free_through_disconnect_and_connect() {
    require_cloud_files!();
    let h = with_files().await;
    ps(&format!("attrib +P {}", q(&h.local("docs"))));
    wait_for("the kept folder's files downloaded", 30, || {
        ["docs/kept.txt", "docs/plain.txt"].iter().all(|p| downloaded(&h, p))
    })
    .await;
    ps(&format!("attrib -P +U {}", q(&h.local("docs/plain.txt"))));
    wait_for("freed", 30, || is_dehydrated(&h.local("docs/plain.txt"))).await;
    wait_for("recorded as cloud-only", 15, || !downloaded(&h, "docs/plain.txt")).await;

    disconnect_and_connect(&h).await;

    wait_for("the folder is kept again", 30, || is_pinned(&h.local("docs"))).await;
    let shown = std::time::Instant::now();
    while !h.local("docs/plain.txt").exists() {
        assert!(
            shown.elapsed() < std::time::Duration::from_secs(30),
            "timed out waiting for: the freed file is shown again; on record: {:?}; in the Trash: {:?}; steps: {:?}; populated: {}",
            h.item("docs/plain.txt"),
            h.eng.trash_list().unwrap(),
            h.eng.db.ops_for(h.d.id).unwrap(),
            h.prov.is_populated(&h.d, &rp("docs"))
        );
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    // Long enough for a download to have come, by Windows or by Arborclone.
    h.eng.scan_drive(h.d.id).unwrap();
    h.poll().await;
    tokio::time::sleep(std::time::Duration::from_secs(4)).await;
    assert!(is_dehydrated(&h.local("docs/plain.txt")), "still only in the cloud");
    assert!(unpinned(&h, "docs/plain.txt"), "and still marked as freed");
    assert!(downloaded(&h, "docs/kept.txt"));
}

/// A folder deleted here whose files are looked at before the folder is
/// (machine round 20261222-021824, D-092): the kept file was downloaded
/// again, and the deleted folder came back with it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_kept_file_in_a_folder_deleted_here_is_not_downloaded_again() {
    require_cloud_files!();
    let h = with_files().await;
    ps(&format!("attrib +P {}", q(&h.local("docs/kept.txt"))));
    wait_for("the kept file downloaded", 30, || downloaded(&h, "docs/kept.txt")).await;
    wait_for("recorded as kept", 15, || h.item("docs/kept.txt").unwrap().pinned).await;
    // The drive's own steps wait, so that the file is looked at first.
    let d = h.eng.drive(h.d.id).unwrap();
    h.eng.set_paused(h.d.id, true).unwrap();
    ps(&format!(
        "Remove-Item -LiteralPath {} -Recurse -Force",
        q(&h.local("docs"))
    ));
    assert!(!h.local("docs").exists());
    let outcome = h
        .eng
        .reconcile(&d, &rp("docs/kept.txt"), arborclone_core::engine::sync::Want::Sync)
        .await
        .unwrap();
    assert!(!h.local("docs").exists(), "the deleted folder came back");
    // Its folder's turn, and nothing left to wait for: a wait for each file
    // kept Arborclone syncing for seconds after every deleted folder
    // (machine round 20261222-034146).
    assert!(
        matches!(outcome, arborclone_core::engine::sync::Outcome::Done),
        "{outcome:?}"
    );
    h.eng.set_paused(h.d.id, false).unwrap();
    wait_for("the folder in the Trash", 30, || {
        h.eng.trash_list().unwrap().iter().any(|t| t.path == rp("docs"))
    })
    .await;
    h.poll().await;
    tokio::time::sleep(std::time::Duration::from_secs(4)).await;
    assert!(!h.local("docs").exists(), "the deleted folder came back");
    assert_eq!(h.cloud_file("docs/kept.txt").as_deref(), Some(&b"kept.txt"[..]));
}

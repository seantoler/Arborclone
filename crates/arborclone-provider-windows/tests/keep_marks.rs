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
    wait_for("the freed file is shown again", 30, || {
        h.local("docs/plain.txt").exists()
    })
    .await;
    // Long enough for a download to have come, by Windows or by Arborclone.
    h.eng.scan_drive(h.d.id).unwrap();
    h.poll().await;
    tokio::time::sleep(std::time::Duration::from_secs(4)).await;
    assert!(is_dehydrated(&h.local("docs/plain.txt")), "still only in the cloud");
    assert!(unpinned(&h, "docs/plain.txt"), "and still marked as freed");
    assert!(downloaded(&h, "docs/kept.txt"));
}

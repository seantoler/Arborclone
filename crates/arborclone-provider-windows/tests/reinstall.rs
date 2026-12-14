//! Layer 3: "Always keep on this device" on a folder holds after the folder
//! is released and connected again, as an uninstall that keeps Arborclone's
//! settings and a new install do (the reinstall check of the alpha.3
//! upgrade round, 13 Dec: the folder came back without the mark, attributes
//! 0x80410 before and 0x430 after). Disconnect and Connect release and
//! resume the folder the same way. Real sync root, real rclone, real engine.
#![cfg(windows)]

mod common;

use common::*;
use arborclone_core::*;
use arborclone_provider_windows::{is_dehydrated, is_pinned};

macro_rules! require_cloud_files {
    () => {
        if !cloud_files_supported() {
            return;
        }
    };
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn always_keep_on_a_folder_holds_after_it_is_released_and_connected_again() {
    require_cloud_files!();
    let h = harness_with(|c| {
        std::fs::create_dir_all(c.join("keep")).unwrap();
        std::fs::write(c.join("keep/k1.txt"), b"one").unwrap();
        std::fs::write(c.join("keep/k2.txt"), b"two").unwrap();
        std::fs::write(c.join("other.txt"), b"other").unwrap();
    })
    .await;
    ps(&format!(
        "(Get-ChildItem -LiteralPath {} -Force).Count | Out-Null",
        q(&h.local(""))
    ));
    ps(&format!("attrib +P {}", q(&h.local("keep"))));
    wait_for("the kept folder's files downloaded", 30, || {
        ["keep/k1.txt", "keep/k2.txt"]
            .iter()
            .all(|p| h.item(p).map(|i| i.local_state) == Some(LocalState::Downloaded))
    })
    .await;
    assert!(h.item("keep").unwrap().pinned, "recorded as kept");
    assert!(is_pinned(&h.local("keep")), "Explorer shows it as kept");

    h.eng.disconnect(h.d.id, false).await.unwrap();
    assert!(h.local("keep/k1.txt").is_file(), "downloaded files stay");
    h.eng.reconnect(h.d.id).await.unwrap();
    h.poll().await;

    wait_for("the folder shown as kept again", 30, || is_pinned(&h.local("keep"))).await;
    assert!(h.item("keep").unwrap().pinned, "still recorded as kept");
    // What "Always keep" means: something new in the cloud comes down by itself.
    h.put_cloud("keep/k3.txt", b"three, new in the cloud");
    h.poll().await;
    wait_for("the new file downloaded", 30, || {
        h.local("keep/k3.txt").is_file() && !is_dehydrated(&h.local("keep/k3.txt"))
    })
    .await;
    assert!(
        is_dehydrated(&h.local("other.txt")) || !h.local("other.txt").exists(),
        "outside the kept folder nothing downloads"
    );
}

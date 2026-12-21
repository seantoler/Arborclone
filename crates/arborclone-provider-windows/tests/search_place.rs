//! SERVICE-BATCH 3.1, layer 3: Show in folder on a search result in a
//! folder Windows has never listed. The placeholders along its path are
//! made, so Explorer can select it, and nothing is downloaded; each folder
//! on the way still shows all it holds when another program lists it.
#![cfg(windows)]

mod common;

use std::path::Path;
use std::time::Duration;

use arborclone_provider_windows::is_dehydrated;
use common::*;

/// The names in `dir`, listed by another process as Explorer would (this
/// process is the provider: Windows never fills a folder for it, D-021).
fn names(dir: &Path) -> String {
    ps(&format!(
        "((Get-ChildItem -LiteralPath {} -Force).Name | Sort-Object) -join ','",
        q(dir)
    ))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn show_in_folder_in_a_folder_never_opened_downloads_nothing() {
    if !cloud_files_supported() {
        return;
    }
    let h = harness_with(|c| {
        std::fs::create_dir_all(c.join("Concerts/2027/Spring")).unwrap();
        std::fs::write(c.join("Concerts/2027/Spring/recital, full.mp4"), vec![9u8; 300_000]).unwrap();
        std::fs::write(c.join("Concerts/2027/Spring/other.txt"), b"other").unwrap();
        std::fs::write(c.join("Concerts/top.txt"), b"top").unwrap();
        std::fs::write(c.join("Concerts/2027/mid.txt"), b"mid").unwrap();
    })
    .await;
    h.poll().await;
    // Found by name with nothing of it on this computer yet.
    let hits = h.eng.search("recital", 10).unwrap();
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert!(!hits[0].on_computer);
    assert!(
        !h.local("Concerts/2027").exists(),
        "Windows has not listed Concerts yet"
    );

    let p = h.eng.place(h.d.id, &hits[0].path).unwrap();
    assert_eq!(p, h.local("Concerts/2027/Spring/recital, full.mp4"));
    assert!(p.exists(), "the placeholder is there for Explorer to select");
    assert!(is_dehydrated(&p), "not downloaded");

    // Every folder on the way shows all it holds when Explorer opens it.
    for (dir, want) in [
        ("", "Concerts"),
        ("Concerts", "2027,top.txt"),
        ("Concerts/2027", "mid.txt,Spring"),
        ("Concerts/2027/Spring", "other.txt,recital, full.mp4"),
    ] {
        assert_eq!(names(&h.local(dir)), want, "{dir:?}");
    }
    // Nothing was downloaded, by the placing or the listing.
    tokio::time::sleep(Duration::from_secs(1)).await;
    for f in [
        "Concerts/top.txt",
        "Concerts/2027/mid.txt",
        "Concerts/2027/Spring/other.txt",
        "Concerts/2027/Spring/recital, full.mp4",
    ] {
        assert!(is_dehydrated(&h.local(f)), "{f} downloaded");
    }
    assert_eq!(
        h.item("Concerts/2027/Spring/recital, full.mp4").unwrap().local_state,
        arborclone_core::LocalState::Placeholder
    );
}

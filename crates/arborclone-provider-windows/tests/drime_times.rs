//! Layer 3: on Drime, a file uploaded from here keeps its own time through
//! Drime's stamps (D-073).
//!
//! Drime stamps an entry with its own time at an upload, a rename and a
//! move (measured on 12 Dec; rclone lists that time). Kit check 6a failed
//! on Drime in one-folder rounds: its file's Modified time became the
//! moment of the rename in Drime. The cause was the kit (check 11 removed
//! the drive and added it back while 6a waited, so 6a read a new
//! placeholder made from Drime's listing), not Arborclone: this test of the
//! same sequence, with the stamp on the cloud copy as soon as it shows,
//! passed before any change. It stays as a guard. Here the cloud is a
//! folder, so the test stamps it as Drime does.
#![cfg(windows)]

mod common;

use std::time::{Duration, SystemTime};

use arborclone_provider_windows::is_dehydrated;
use common::*;

macro_rules! require_cloud_files {
    () => {
        if !cloud_files_supported() {
            return;
        }
    };
}

/// A drive compared as Drime is (no hash, no kept times).
async fn drime_like() -> H {
    let h = harness().await;
    let mut d = h.eng.drive(h.d.id).unwrap();
    d.hash_type = None;
    d.keeps_mod_times = false;
    d.provider_type = "drime".into();
    h.eng.db.update_drive(&d).unwrap();
    ps(&format!("Get-ChildItem -LiteralPath {} | Out-Null", q(&h.local(""))));
    h
}

fn modified(p: &std::path::Path) -> SystemTime {
    std::fs::metadata(p).unwrap().modified().unwrap()
}

/// Drime's time of a change: now, in whole seconds, on the cloud's copy.
fn drime_stamps(h: &H, p: &str) {
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    std::fs::OpenOptions::new()
        .write(true)
        .open(h.cloud_path(p))
        .unwrap()
        .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(now + 2))
        .unwrap();
}

/// Drime stamps an entry at the change itself: the stamp is on the cloud
/// copy as soon as it shows under its new name, before Arborclone reads it
/// back.
fn stamp_when_it_appears(h: &H, p: &str) -> std::thread::JoinHandle<()> {
    let path = h.cloud_path(p);
    std::thread::spawn(move || {
        let until = std::time::Instant::now() + Duration::from_secs(60);
        while !path.exists() && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        for _ in 0..200 {
            let ok = std::fs::OpenOptions::new()
                .write(true)
                .open(&path)
                .and_then(|f| f.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(now + 2)));
            if ok.is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    })
}

fn downloads(h: &H) -> Vec<String> {
    h.eng
        .db
        .activity(500)
        .unwrap()
        .into_iter()
        .map(|a| a.message)
        .filter(|m| m.starts_with("Downloaded") || m.starts_with("Fetched"))
        .collect()
}

async fn idle(h: &H) {
    wait_for("nothing left to do", 30, || {
        h.eng.db.ops_for(h.d.id).unwrap().is_empty()
    })
    .await;
}

/// A cloud listing after a change: twice, as the next checks would.
async fn listings(h: &H) {
    for _ in 0..2 {
        h.poll().await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        idle(h).await;
    }
}

/// Kit check 6a's sequence, then a move into a folder: the file keeps the
/// time it was written with.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_renamed_or_moved_file_keeps_its_own_time_on_drime() {
    require_cloud_files!();
    let h = drime_like().await;
    let src = h.base.join("picture.bin");
    let data: Vec<u8> = (0..(5 * 1024 * 1024 + 91usize)).map(|i| (i % 253) as u8).collect();
    std::fs::write(&src, &data).unwrap();
    ps(&format!(
        "(Get-Item -LiteralPath {0}).LastWriteTimeUtc = [datetime]'2021-02-03T02:24:40Z'; New-Item -ItemType Directory -Path {1} | Out-Null; Copy-Item -LiteralPath {0} -Destination {2}",
        q(&src),
        q(&h.local("c6")),
        q(&h.local("c6/picture.bin"))
    ));
    let own = modified(&src);
    wait_for("uploaded", 30, || {
        h.cloud_file("c6/picture.bin").map(|b| b.len()) == Some(data.len())
    })
    .await;
    idle(&h).await;
    // Drime stamps the upload.
    drime_stamps(&h, "c6/picture.bin");
    listings(&h).await;
    assert_eq!(
        modified(&h.local("c6/picture.bin")),
        own,
        "after Drime stamped the upload"
    );

    // 6a: renamed here; Drime stamps the rename.
    let stamper = stamp_when_it_appears(&h, "c6/picture renamed.bin");
    ps(&format!(
        "Rename-Item -LiteralPath {} -NewName 'picture renamed.bin'",
        q(&h.local("c6/picture.bin"))
    ));
    wait_for("renamed in the cloud", 30, || {
        h.cloud_file("c6/picture renamed.bin").is_some()
    })
    .await;
    stamper.join().unwrap();
    idle(&h).await;
    listings(&h).await;
    assert_eq!(
        modified(&h.local("c6/picture renamed.bin")),
        own,
        "6a: after a rename here that Drime stamped"
    );

    // Moved here into another folder; Drime stamps the move.
    let stamper = stamp_when_it_appears(&h, "c6/sub/picture renamed.bin");
    ps(&format!(
        "New-Item -ItemType Directory -Path {} | Out-Null; Move-Item -LiteralPath {} -Destination {}",
        q(&h.local("c6/sub")),
        q(&h.local("c6/picture renamed.bin")),
        q(&h.local("c6/sub/picture renamed.bin"))
    ));
    wait_for("moved in the cloud", 30, || {
        h.cloud_file("c6/sub/picture renamed.bin").is_some()
    })
    .await;
    stamper.join().unwrap();
    idle(&h).await;
    listings(&h).await;
    assert_eq!(
        modified(&h.local("c6/sub/picture renamed.bin")),
        own,
        "after a move here that Drime stamped"
    );

    assert!(downloads(&h).is_empty(), "nothing was downloaded: {:?}", downloads(&h));
    assert_eq!(h.cloud_file("c6/sub/picture renamed.bin").unwrap(), data);
}

/// A real change still brings Drime's time with it: new content from the
/// website is a new version, and the file shows when it arrived there.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn new_content_from_drime_still_takes_drimes_time() {
    require_cloud_files!();
    let h = drime_like().await;
    ps(&format!(
        "Set-Content -LiteralPath {} -Value 'v1' -NoNewline; (Get-Item -LiteralPath {0}).LastWriteTimeUtc = [datetime]'2021-02-03T02:24:40Z'",
        q(&h.local("notes.txt"))
    ));
    let own = modified(&h.local("notes.txt"));
    wait_for("uploaded", 30, || h.cloud_file("notes.txt").is_some()).await;
    idle(&h).await;
    h.put_cloud("notes.txt", b"version two from the website");
    drime_stamps(&h, "notes.txt");
    let cloud_time = std::fs::metadata(h.cloud_path("notes.txt"))
        .unwrap()
        .modified()
        .unwrap();
    listings(&h).await;
    wait_for("the new version", 30, || {
        std::fs::read(h.local("notes.txt")).ok().as_deref() == Some(b"version two from the website".as_slice())
            || is_dehydrated(&h.local("notes.txt"))
    })
    .await;
    let now = modified(&h.local("notes.txt"));
    assert_ne!(now, own, "a new version is not shown with the old time");
    assert_eq!(now, cloud_time, "it shows Drime's time for it");
}

//! The activity rows the panel showed with a wrong label (D-105), as the
//! engine writes them. The labels themselves are checked in the app's
//! `panel_model.rs`, with the same words: change both together.

mod common;

use arborclone_core::db::nothing_happened;
use arborclone_core::provider::ProviderEvent;
use arborclone_core::*;
use common::*;

fn rows(h: &H, kind: &str, p: &str) -> Vec<String> {
    h.eng
        .db
        .activity(500)
        .unwrap()
        .into_iter()
        .filter(|a| a.kind == kind && a.path.as_deref() == Some(p))
        .map(|a| a.message)
        .collect()
}

/// A freed file that is a file again, with bytes that are not the cloud's:
/// its row said "Fetched … again" before anything was fetched, and a second
/// one followed. Now one row, once the file is replaced.
#[tokio::test]
async fn a_copy_that_did_not_match_has_one_row_and_only_when_it_is_replaced() {
    let h = harness().await;
    h.write_local("a.txt", b"a line of text 123");
    h.sync().await;
    let freed_as = match h.status("a.txt") {
        LocalStatus::File(fp) => fp,
        other => panic!("{other:?}"),
    };
    h.eng.free(h.d.id, &rp("a.txt"), false).unwrap();
    let path = h.local("a.txt");
    std::fs::write(&path, [0u8; 18]).unwrap();
    std::fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_nanos(freed_as.mtime_ns as u64))
        .unwrap();
    let _ = std::fs::remove_file(path.with_file_name("a.txt.sclstub"));
    assert_eq!(h.status("a.txt"), LocalStatus::File(freed_as));

    // The download fails the first time.
    let copies = h.mock.count("operations/copyfile");
    h.mock
        .fail_next("operations/copyfile", arborclone_rclone::ErrorKind::Network, 1);
    h.eng
        .handle_event(ProviderEvent::LocalModified {
            drive: h.d.id,
            path: rp("a.txt"),
        })
        .unwrap();
    h.eng.run_until_idle(true, 1).await.unwrap();
    assert!(h.mock.count("operations/copyfile") > copies, "the download was tried");
    assert_eq!(
        rows(&h, "download", "a.txt"),
        Vec::<String>::new(),
        "nothing is fetched yet"
    );
    h.sync().await;
    h.sync().await;
    assert_eq!(h.read_local("a.txt").unwrap(), b"a line of text 123");
    assert_eq!(
        rows(&h, "download", "a.txt"),
        ["Fetched a.txt again and replaced it with the cloud's copy"]
    );
}

/// A cloud-only file moved to another drive's folder is copied from cloud
/// to cloud. The row stands under the drive it was copied to.
#[tokio::test]
async fn a_copy_from_another_drive_names_both_drives() {
    let h = harness().await;
    h.mock.add_remote("s");
    let b = h.eng.connect_remote("s", Some("Other")).await.unwrap();
    h.put("a.txt", b"only in the cloud");
    h.sync().await;
    assert!(h.is_placeholder("a.txt"));
    let of = |d: &Drive| h.stub.path_of(d, &rp("a.txt")).with_file_name("a.txt.sclstub");
    std::fs::rename(of(&h.d), of(&b)).unwrap();
    for e in [
        ProviderEvent::LocalMovedOut {
            drive: h.d.id,
            path: rp("a.txt"),
        },
        ProviderEvent::LocalMovedIn {
            drive: b.id,
            path: rp("a.txt"),
            from_drive: h.d.id,
            from: rp("a.txt"),
        },
    ] {
        h.eng.handle_event(e).unwrap();
    }
    h.eng.run_until_idle(true, 50).await.unwrap();
    assert_eq!(h.mock.get("s:", "a.txt").unwrap(), b"only in the cloud");
    let from = &h.d.display_name;
    let said = rows(&h, "move", "a.txt");
    assert!(
        said.contains(&format!("Copied 1 file of a.txt from {from} to Other")),
        "{said:?}"
    );
    assert!(
        said.contains(&format!(
            "a.txt was moved out of {from}; it stays in the cloud and shows here as a placeholder"
        )),
        "{said:?}"
    );
}

/// The rule that leaves rows out is written twice, here and in the
/// database's question: both leave out the same rows.
#[tokio::test]
async fn rows_about_nothing_are_left_out_by_the_service_as_by_the_panel() {
    let h = harness().await;
    let all = [
        (
            "refused",
            "Not downloaded: File Explorer wanted a preview of a.txt",
            true,
        ),
        (
            "download",
            "Not downloaded: File Explorer wanted a preview of a.txt",
            true,
        ),
        ("download", "Fetched a.txt again from the cloud", true),
        (
            "download",
            "Fetched a.txt again and replaced it with the cloud's copy",
            false,
        ),
        ("download", "Downloaded Fetched a.txt again from the cloud", false),
        ("download", "Downloaded a.txt", false),
        (
            "rename",
            "a.txt was saved by replacing it; not renamed in the cloud",
            true,
        ),
        ("rename", "Renamed b.txt to a.txt", false),
        ("upload", "Uploaded x; not renamed in the cloud", false),
    ];
    for (kind, message, left_out) in all {
        assert_eq!(nothing_happened(kind, message), left_out, "{kind}: {message}");
        h.eng
            .db
            .log_activity(Some(h.d.id), Some(&rp("mine.txt")), kind, message, false);
    }
    let mut shown: Vec<String> = h
        .eng
        .db
        .activity_query(&arborclone_core::db::ActivityQuery {
            without_refusals: true,
            limit: 200,
            ..Default::default()
        })
        .unwrap()
        .into_iter()
        .filter(|a| a.path.as_deref() == Some("mine.txt"))
        .map(|a| a.message)
        .collect();
    shown.reverse();
    let want: Vec<&str> = all.iter().filter(|r| !r.2).map(|r| r.1).collect();
    assert_eq!(shown, want);
}

//! Each drive's status words (SERVICE-BATCH 2.1), worked out by the
//! service: the cases the panel's own rules were tested with (D-087),
//! moved here. Whether a drive needs attention comes from the service's
//! list of items (the daemon's tests); here it is given.

mod common;
use common::*;

use arborclone_core::engine::progress::Direction;
use arborclone_core::engine::status::{status_words, StatusFacts};
use arborclone_core::RelPath;

fn words(h: &H, needs: bool) -> (String, String) {
    let d = h.eng.drive(h.d.id).unwrap();
    let s = h.eng.drive_status(&d, needs, "drime");
    (s.key.to_string(), s.text)
}

fn rel(p: &str) -> RelPath {
    RelPath::new(p).unwrap()
}

#[tokio::test]
async fn each_drive_says_what_it_is_doing() {
    let h = harness().await;
    h.sync().await;
    assert_eq!(words(&h, false), ("up_to_date".into(), "Up to date".into()));
    // Files moving.
    let a = h
        .eng
        .transfers
        .start(h.d.id, "D", &rel("a.m4b"), Direction::Upload, 10, None);
    assert_eq!(words(&h, false), ("uploading".into(), "Uploading 1 file".into()));
    drop(a);
    let b = h
        .eng
        .transfers
        .start(h.d.id, "D", &rel("b.pdf"), Direction::Download, 10, None);
    let c = h
        .eng
        .transfers
        .start(h.d.id, "D", &rel("c.pdf"), Direction::Download, 10, None);
    assert_eq!(words(&h, false), ("downloading".into(), "Downloading 2 files".into()));
    drop(c);
    let e = h
        .eng
        .transfers
        .start(h.d.id, "D", &rel("e.pdf"), Direction::Upload, 10, None);
    assert_eq!(words(&h, false), ("syncing".into(), "Syncing 2 files".into()));
    // Needs attention wins over moving files, and over paused.
    assert_eq!(words(&h, true), ("attention".into(), "Needs attention".into()));
    drop((b, e));
    h.eng.set_paused(h.d.id, true).unwrap();
    assert_eq!(words(&h, false), ("paused".into(), "Paused".into()));
    assert_eq!(words(&h, true), ("attention".into(), "Needs attention".into()));
    h.eng.set_paused(h.d.id, false).unwrap();
}

#[tokio::test]
async fn a_drive_with_steps_waiting_says_syncing_and_a_failed_step_is_not_syncing() {
    let h = harness().await;
    h.sync().await;
    h.write_local("a.txt", b"a");
    h.write_local("b.txt", b"b");
    h.eng.scan_drive(h.d.id).unwrap();
    assert_eq!(words(&h, false), ("syncing".into(), "Syncing 2 items".into()));
    for op in h.eng.db.ops(Some("pending")).unwrap() {
        h.eng.db.fail_op(op.id, "no").unwrap();
    }
    assert_eq!(
        words(&h, false),
        ("up_to_date".into(), "Up to date".into()),
        "failed is not syncing"
    );
}

#[tokio::test]
async fn a_disconnected_drive_says_so() {
    let h = harness().await;
    h.sync().await;
    h.eng.disconnect(h.d.id, false).await.unwrap();
    assert_eq!(words(&h, false), ("disconnected".into(), "Disconnected".into()));
    assert_eq!(words(&h, true), ("disconnected".into(), "Disconnected".into()));
}

#[test]
fn a_service_that_refuses_for_now_waits_by_its_name_or_the_drives() {
    let f = |kind: &str, name: &str| StatusFacts {
        connected: true,
        needs_attention: false,
        paused: false,
        waiting: true,
        service_type: kind.into(),
        drive_name: name.into(),
        uploads: 1,
        downloads: 0,
        steps: 3,
    };
    let s = status_words(&f("onedrive", "OneDrive \u{b7} Studio"));
    assert_eq!((s.key, s.text.as_str()), ("waiting", "Waiting for OneDrive"));
    // An unbranded service (WebDAV) by the drive's own name.
    let s = status_words(&f("webdav", "Home NAS"));
    assert_eq!((s.key, s.text.as_str()), ("waiting", "Waiting for Home NAS"));
}

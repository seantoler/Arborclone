//! SERVICE-BATCH 2.3: a failed step is told as an upload ("Could not
//! upload", "It is still on this computer") only when the file here is the
//! side that changed.

mod common;
use common::*;

use arborclone_core::{Clock, RelPath};
use serde_json::json;

#[tokio::test]
async fn a_failed_step_is_an_upload_only_when_this_computer_has_the_change() {
    let h = harness().await;
    h.mock.put(FS, "there.txt", b"from the cloud");
    h.sync().await;
    h.write_local("new here.txt", b"made on this computer");
    let later = h.clock.now_ms() + 3_600_000;
    let rel = |p: &str| RelPath::new(p).unwrap();
    let up = h
        .eng
        .db
        .enqueue_op("reconcile", h.d.id, &rel("new here.txt"), &json!({}), later)
        .unwrap();
    h.eng.db.fail_op(up, "no").unwrap();
    let same = h
        .eng
        .db
        .enqueue_op("reconcile", h.d.id, &rel("there.txt"), &json!({}), later)
        .unwrap();
    h.eng.db.fail_op(same, "no").unwrap();
    let down = h
        .eng
        .db
        .enqueue_op("hydrate", h.d.id, &rel("there.txt"), &json!({}), later)
        .unwrap();
    h.eng.db.fail_op(down, "no").unwrap();
    let failed = h.eng.failed_steps().unwrap();
    let is_up = |id: i64| h.eng.failed_is_upload(failed.iter().find(|o| o.id == id).unwrap());
    assert!(is_up(up), "new on this computer");
    assert!(!is_up(same), "in step with the cloud");
    assert!(!is_up(down), "a download");
    // Edited here after it synced: an upload.
    h.write_local("there.txt", b"edited on this computer");
    assert!(is_up(same));
}

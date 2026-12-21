//! Each drive's check interval (SERVICE-BATCH.md 1.5): "Same as General"
//! or its own; General changes only the drives that follow it.

mod common;
use common::*;

use std::sync::Arc;

use arborclone_core::db::Db;
use arborclone_core::*;
use arborclone_provider_stub::StubProvider;
use arborclone_rclone::RcloneApi;

fn secs(h: &H, id: DriveId) -> i64 {
    h.eng.drive(id).unwrap().poll_interval_secs
}

#[tokio::test]
async fn general_changes_only_the_drives_that_follow_it() {
    let h = harness().await;
    h.mock.add_remote("s");
    let other = h.eng.connect_remote("s", Some("Other")).await.unwrap();
    assert_eq!(h.eng.drive_interval(h.d.id).unwrap(), None, "Same as General at first");
    h.eng.set_drive_interval(other.id, Some(2)).unwrap();
    assert_eq!(secs(&h, other.id), 120);
    assert_eq!(h.eng.drive_interval(other.id).unwrap(), Some(2));
    h.eng.set_general_interval(15).unwrap();
    assert_eq!(secs(&h, h.d.id), 900, "follows General");
    assert_eq!(secs(&h, other.id), 120, "its own stays");
    // Back to Same as General: General's value at once.
    h.eng.set_drive_interval(other.id, None).unwrap();
    assert_eq!(secs(&h, other.id), 900);
    // A drive added after General changed follows the new value.
    h.mock.add_remote("t");
    let third = h.eng.connect_remote("t", Some("Third")).await.unwrap();
    assert_eq!(secs(&h, third.id), 900);
}

#[tokio::test]
async fn a_drives_own_interval_survives_a_restart() {
    let h = harness().await;
    h.eng.set_drive_interval(h.d.id, Some(60)).unwrap();
    h.eng.set_general_interval(5).unwrap();
    let db_path = h.tmp.path().join("state.db");
    let again = Engine::new(
        Arc::new(Db::open(&db_path).unwrap()),
        Arc::new(h.mock.clone()) as Arc<dyn RcloneApi>,
        Arc::new(StubProvider::new(
            h.tmp.path().join("Arborclone"),
            h.tmp.path().join("recycle"),
        )),
        h.clock.clone(),
        default_settings(),
        h.tmp.path().join("state"),
    );
    assert_eq!(again.drive_interval(h.d.id).unwrap(), Some(60));
    assert_eq!(again.drive(h.d.id).unwrap().poll_interval_secs, 3600);
    assert_eq!(again.general_poll_secs().unwrap(), 300);
}

//! The service behind a drive on an alias or another wrapper is remembered
//! and asked for in the background (D-095): nothing that shows it waits.

mod common;
use common::*;

use arborclone_core::*;
use arborclone_rclone::{ErrorKind, MockRclone};
use serde_json::{json, Map, Value};

fn settings(v: Value) -> Map<String, Value> {
    v.as_object().unwrap().clone()
}

async fn wrapped() -> (H, Drive) {
    let mock = MockRclone::new();
    mock.add_remote_typed("g", settings(json!({"type": "drive"})));
    mock.add_remote_typed("o", settings(json!({"type": "onedrive"})));
    mock.add_remote_with("w", settings(json!({"type": "alias", "remote": "g:Work"})));
    let h = harness_with(mock, None).await;
    let d = h.eng.connect_remote("w", Some("Wrapped")).await.unwrap();
    (h, d)
}

#[tokio::test]
async fn a_drive_just_connected_has_its_name() {
    let (h, d) = wrapped().await;
    assert_eq!(h.eng.service_type(&d), "drive");
    assert_eq!(h.eng.service_shown(&d), "Google Drive");
    // Known: not asked again, however often it is shown or looked after.
    let before = h.mock.count("config/get");
    for _ in 0..3 {
        h.eng.look_behind_due().await;
        h.eng.service_shown(&d);
    }
    assert_eq!(h.mock.count("config/get"), before);
}

#[tokio::test]
async fn after_a_start_it_is_the_cloud_until_rclone_answers() {
    let (h, d) = wrapped().await;
    // Another start on the same records; rclone does not answer yet.
    let eng = Engine::new(
        h.eng.db.clone(),
        h.eng.api.clone(),
        h.stub.clone(),
        h.clock.clone(),
        default_settings(),
        h.tmp.path().join("state"),
    );
    assert_eq!(eng.service_shown(&d), "the cloud");
    h.mock.fail_next("config/get", ErrorKind::Other, 2);
    eng.look_behind_due().await;
    assert_eq!(eng.service_shown(&d), "the cloud");
    // Not asked again at once, and then answered.
    let asked = h.mock.count("config/get");
    eng.look_behind_due().await;
    assert_eq!(h.mock.count("config/get"), asked);
    h.clock.advance(16_000);
    eng.look_behind_due().await;
    assert_eq!(eng.service_shown(&d), "Google Drive");
}

/// A sign-in changed: asked again, and the name known until then stays
/// while rclone does not answer.
#[tokio::test]
async fn it_is_asked_again_after_a_sign_in_changed() {
    let (h, d) = wrapped().await;
    h.mock
        .add_remote_with("w", settings(json!({"type": "alias", "remote": "o:Work"})));
    h.eng.look_behind_due().await;
    assert_eq!(h.eng.service_shown(&d), "Google Drive", "nothing said it changed");
    // Any sign-in made, changed or removed through Arborclone.
    h.mock.add_remote("gone");
    let other = h.eng.connect_remote("gone", Some("Gone")).await.unwrap();
    h.eng.forget_drive(other.id, true).await.unwrap();
    h.mock.fail_next("config/get", ErrorKind::Other, 2);
    h.eng.look_behind_due().await;
    assert_eq!(h.eng.service_shown(&d), "Google Drive");
    h.clock.advance(16_000);
    h.eng.look_behind_due().await;
    assert_eq!(h.eng.service_shown(&d), "OneDrive");
}

/// Asking was given up half way (the report waits 2 s at most): asked
/// again the next time.
#[tokio::test]
async fn it_is_asked_again_after_asking_was_given_up() {
    let (h, d) = wrapped().await;
    let eng = Engine::new(
        h.eng.db.clone(),
        h.eng.api.clone(),
        h.stub.clone(),
        h.clock.clone(),
        default_settings(),
        h.tmp.path().join("state"),
    );
    h.mock.slow_config_get(std::time::Duration::from_secs(5));
    let short = std::time::Duration::from_millis(50);
    assert!(tokio::time::timeout(short, eng.look_behind_due()).await.is_err());
    assert_eq!(eng.service_shown(&d), "the cloud");
    h.mock.slow_config_get(std::time::Duration::ZERO);
    eng.look_behind_due().await;
    assert_eq!(eng.service_shown(&d), "Google Drive");
}

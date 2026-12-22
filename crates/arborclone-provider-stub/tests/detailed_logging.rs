//! Detailed logging (SERVICE-BATCH.md 1.6): switched without a restart,
//! kept across restarts, and off by itself after 24 hours (the owner's
//! decision).

mod common;
use common::*;

use std::sync::{Arc, Mutex};

use arborclone_core::db::Db;
use arborclone_core::*;
use arborclone_provider_stub::StubProvider;
use arborclone_rclone::RcloneApi;

const HOUR: i64 = 60 * 60_000;

fn watch(h: &H) -> Arc<Mutex<Vec<bool>>> {
    let seen: Arc<Mutex<Vec<bool>>> = Default::default();
    let s = seen.clone();
    h.eng.set_log_hook(move |on| s.lock().unwrap().push(on));
    seen
}

#[tokio::test]
async fn on_now_and_off_by_itself_after_24_hours() {
    let h = harness().await;
    let seen = watch(&h);
    assert_eq!(h.eng.detailed_logging_until().unwrap(), None);
    h.eng.set_detailed_logging(true).await.unwrap();
    assert_eq!(h.mock.log_level(), "DEBUG", "rclone changed without a restart");
    assert_eq!(*seen.lock().unwrap(), vec![true], "the service's own log too");
    let until = h.eng.detailed_logging_until().unwrap().expect("on");
    assert_eq!(until, h.clock.now_ms() + 24 * HOUR);
    h.clock.advance(23 * HOUR);
    assert!(!h.eng.detailed_logging_due().await.unwrap());
    assert_eq!(h.mock.log_level(), "DEBUG");
    h.clock.advance(HOUR);
    assert!(h.eng.detailed_logging_due().await.unwrap(), "24 hours on");
    assert_eq!(h.mock.log_level(), "INFO");
    assert_eq!(*seen.lock().unwrap(), vec![true, false]);
    assert_eq!(h.eng.detailed_logging_until().unwrap(), None);
    assert!(!h.eng.detailed_logging_due().await.unwrap(), "once");
}

#[tokio::test]
async fn turned_off_by_hand() {
    let h = harness().await;
    let seen = watch(&h);
    h.eng.set_detailed_logging(true).await.unwrap();
    h.eng.set_detailed_logging(false).await.unwrap();
    assert_eq!(h.mock.log_level(), "INFO");
    assert_eq!(*seen.lock().unwrap(), vec![true, false]);
    assert_eq!(h.eng.detailed_logging_until().unwrap(), None);
}

#[tokio::test]
async fn kept_across_a_restart_until_its_24_hours_are_up() {
    let h = harness().await;
    h.eng.set_detailed_logging(true).await.unwrap();
    let again = || {
        Engine::new(
            Arc::new(Db::open(&h.tmp.path().join("state.db")).unwrap()),
            Arc::new(h.mock.clone()) as Arc<dyn RcloneApi>,
            Arc::new(StubProvider::new(
                h.tmp.path().join("Arborclone"),
                h.tmp.path().join("recycle"),
            )),
            h.clock.clone(),
            default_settings(),
            h.tmp.path().join("state"),
        )
    };
    // rclone after a restart starts at INFO; the service sets it again.
    h.mock.set_log_level("INFO").await.unwrap();
    h.clock.advance(HOUR);
    let e = again();
    assert!(e.start_detailed_logging().await.unwrap(), "still on");
    assert_eq!(h.mock.log_level(), "DEBUG");
    // A restart after the 24 hours: off, and cleared.
    h.clock.advance(24 * HOUR);
    let e = again();
    assert!(!e.start_detailed_logging().await.unwrap());
    assert_eq!(h.mock.log_level(), "INFO");
    assert_eq!(e.detailed_logging_until().unwrap(), None);
}

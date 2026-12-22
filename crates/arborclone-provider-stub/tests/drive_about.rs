//! Storage used and "checked … ago" (SERVICE-BATCH.md 1.4): the numbers,
//! asked at most once every 10 minutes per drive, and the time of the last
//! full look.

mod common;
use common::*;

use arborclone_core::Clock;
use arborclone_rclone::MockRclone;

#[tokio::test]
async fn storage_is_asked_at_most_once_every_ten_minutes() {
    let h = harness().await;
    h.put("a.bin", &[7u8; 1000]);
    let a = h.eng.drive_about(h.d.id).await.unwrap();
    assert_eq!((a.total, a.used), (Some(1 << 40), Some(1000)));
    assert_eq!(a.free, Some((1 << 40) - 1000));
    assert_eq!(h.mock.count("operations/about"), 1);
    // Asked again within 10 minutes: the same answer, no call.
    h.put("b.bin", &[7u8; 500]);
    h.clock.advance(9 * 60_000 + 59_000);
    let again = h.eng.drive_about(h.d.id).await.unwrap();
    assert_eq!(again.used, Some(1000));
    assert_eq!(h.mock.count("operations/about"), 1);
    // After 10 minutes: asked, and the new figure.
    h.clock.advance(1_000);
    let later = h.eng.drive_about(h.d.id).await.unwrap();
    assert_eq!(later.used, Some(1500));
    assert_eq!(h.mock.count("operations/about"), 2);
}

#[tokio::test]
async fn a_service_with_no_total_gives_none() {
    let h = harness_with(MockRclone::new().with_no_total(), None).await;
    let a = h.eng.drive_about(h.d.id).await.unwrap();
    assert_eq!((a.total, a.free), (None, None));
}

#[tokio::test]
async fn the_time_of_the_last_full_look_moves_with_a_poll() {
    let h = harness().await;
    h.eng.poll_drive(h.d.id).await.unwrap();
    let first = h.eng.last_checked(h.d.id).unwrap();
    assert_eq!(first, Some(h.clock.now_ms()));
    h.clock.advance(60_000);
    h.eng.poll_drive(h.d.id).await.unwrap();
    assert_eq!(h.eng.last_checked(h.d.id).unwrap(), Some(first.unwrap() + 60_000));
    // A full look asked for (due now) is not a look made at time zero.
    h.eng.request_full_poll(h.d.id).unwrap();
    assert_eq!(h.eng.last_checked(h.d.id).unwrap(), Some(first.unwrap() + 60_000));
}

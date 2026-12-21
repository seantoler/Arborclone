//! Keep this computer awake (SERVICE-BATCH 1.3): when the service wants
//! Windows to stay awake. Layer 3 (the daemon's `keep_awake.rs`) checks
//! Windows' own record of the request.

mod common;
use common::*;

use arborclone_core::engine::awake::{AwakeTimer, Busy, LET_GO_MS};
use arborclone_core::engine::progress::Direction;
use arborclone_core::RelPath;

#[tokio::test]
async fn work_is_a_transfer_or_a_step_waiting_on_a_drive_that_is_not_paused() {
    let h = harness().await;
    h.sync().await;
    assert!(!h.eng.keep_awake_on().unwrap(), "off by default");
    assert_eq!(h.eng.busy().unwrap(), Busy::Idle);
    // A step waiting.
    h.write_local("a.txt", b"x");
    h.eng.scan_drive(h.d.id).unwrap();
    assert_eq!(h.eng.busy().unwrap(), Busy::Working);
    h.eng.set_paused(h.d.id, true).unwrap();
    assert_eq!(h.eng.busy().unwrap(), Busy::Paused, "waiting, but on a paused drive");
    h.eng.set_paused(h.d.id, false).unwrap();
    h.clock.advance(3_100);
    h.eng.run_due().await.unwrap();
    assert_eq!(h.eng.busy().unwrap(), Busy::Idle, "done");
    // A transfer running (a download Windows asked for has no step).
    let t = h.eng.transfers.start(
        h.d.id,
        "D",
        &RelPath::new("b.bin").unwrap(),
        Direction::Download,
        10,
        None,
    );
    assert_eq!(h.eng.busy().unwrap(), Busy::Working);
    h.eng.set_paused(h.d.id, true).unwrap();
    assert_eq!(h.eng.busy().unwrap(), Busy::Paused);
    h.eng.set_paused(h.d.id, false).unwrap();
    t.finished();
    assert_eq!(h.eng.busy().unwrap(), Busy::Idle, "a finished one is not work");
    // The switch is kept.
    h.eng.set_keep_awake(true).unwrap();
    assert!(h.eng.keep_awake_on().unwrap());
}

#[test]
fn held_while_working_let_go_within_a_minute_of_idle_and_at_once_on_pause_or_off() {
    let mut t = AwakeTimer::default();
    let mut now = 1_000_000;
    assert!(!t.want(false, Busy::Working, now), "the switch off: never");
    assert!(t.want(true, Busy::Working, now));
    // Idle between two files: still held for a while.
    now += 5_000;
    assert!(t.want(true, Busy::Idle, now));
    now += 10_000;
    assert!(t.want(true, Busy::Working, now), "work again");
    now += 1_000;
    assert!(t.want(true, Busy::Idle, now));
    now += LET_GO_MS;
    assert!(!t.want(true, Busy::Idle, now), "let go");
    const { assert!(LET_GO_MS < 60_000, "within a minute") };
    assert!(!t.want(true, Busy::Idle, now + 1_000), "and not taken again while idle");
    // Paused or switched off: at once.
    assert!(t.want(true, Busy::Working, now));
    assert!(!t.want(true, Busy::Paused, now + 1));
    assert!(t.want(true, Busy::Working, now + 2));
    assert!(!t.want(false, Busy::Working, now + 3));
}

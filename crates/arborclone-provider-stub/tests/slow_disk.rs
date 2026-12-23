//! The service goes on answering while the disk is slow (22 Dec, D-095).
//!
//! `large_file_answers` failed on GitHub's Windows machines: right after a
//! 1 GB file is written, Windows can take 0.1 s to answer one question
//! about its size and time, and an upload asks several in a row. Asked on
//! the service's async worker, nothing else ran on it meanwhile. Here the
//! disk is slow on purpose, every time, and the runtime has one worker, as
//! a busy moment leaves it; a heartbeat on that worker, which also reads
//! the database, shows how long the service would not have answered.

mod common;
use common::*;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::Arc;
use std::time::{Duration, Instant};

use arborclone_core::*;
use arborclone_rclone::MockRclone;

/// The same limit as in `large_file_answers`.
const SLOWEST: Duration = Duration::from_millis(250);

/// Run `work` on the runtime's only worker with a disk that takes `each`
/// for every step. The longest the worker was silent, and the steps.
fn silence<F, W>(mock: MockRclone, each: Duration, prepare: fn(&H), work: W) -> (Duration, Vec<String>, H)
where
    F: std::future::Future<Output = ()> + Send + 'static,
    W: FnOnce(Arc<Engine>, DriveId) -> F,
{
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let h = rt.block_on(harness_with(mock, None));
    rt.block_on(h.sync());
    prepare(&h);
    let worst = Arc::new(AtomicU64::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    let beat = {
        let (worst, stop, eng) = (worst.clone(), stop.clone(), h.eng.clone());
        rt.spawn(async move {
            let mut last = Instant::now();
            while !stop.load(SeqCst) {
                tokio::time::sleep(Duration::from_millis(5)).await;
                // What any answer needs: a lock held while the disk is
                // asked would show here too.
                eng.db.drives().unwrap();
                worst.fetch_max(last.elapsed().as_millis() as u64, SeqCst);
                last = Instant::now();
            }
        })
    };
    h.stub.slow_disk(each);
    rt.block_on(rt.spawn(work(h.eng.clone(), h.d.id))).unwrap();
    let steps = h.stub.disk_is_quick_again();
    stop.store(true, SeqCst);
    rt.block_on(beat).unwrap();
    (Duration::from_millis(worst.load(SeqCst)), steps, h)
}

async fn upload_what_is_there(e: Arc<Engine>, _d: DriveId) {
    e.run_until_idle(true, 50).await.unwrap();
}

fn created(h: &H, p: &str) {
    h.eng
        .handle_event(ProviderEvent::LocalCreated {
            drive: h.d.id,
            path: rp(p),
        })
        .unwrap();
}

fn modified(h: &H, p: &str) {
    h.eng
        .handle_event(ProviderEvent::LocalModified {
            drive: h.d.id,
            path: rp(p),
        })
        .unwrap();
}

#[track_caller]
fn answered(worst: Duration, steps: &[String], expected: &[&str]) {
    for want in expected {
        assert!(steps.iter().any(|s| s == want), "{want} is not among {steps:?}");
    }
    assert!(
        worst < SLOWEST,
        "the service's worker did nothing else for {worst:?} while the disk was slow ({} steps: {steps:?})",
        steps.len()
    );
}

/// Drime's kind, as in `large_file_answers`: the content decides, so the
/// file is also read for its digest. Every step on disk takes 1 s.
#[test]
fn a_new_file_is_uploaded_from_a_slow_disk() {
    let (worst, steps, h) = silence(
        MockRclone::new().like_drime(),
        Duration::from_secs(1),
        |h| {
            h.write_local("new.bin", b"what was just written");
            created(h, "new.bin");
        },
        upload_what_is_there,
    );
    assert_eq!(h.remote("new.bin").as_deref(), Some(&b"what was just written"[..]));
    assert!(h.item("new.bin").unwrap().synced_sum.is_some());
    answered(
        worst,
        &steps,
        &[
            "folder_there ",
            "local_status ",
            "local_status new.bin",
            "is_open new.bin",
            "set_state new.bin",
        ],
    );
}

#[test]
fn an_edited_file_is_uploaded_from_a_slow_disk() {
    let (worst, steps, h) = silence(
        MockRclone::new(),
        Duration::from_millis(400),
        |h| {
            h.write_local("a.txt", b"first");
            created(h, "a.txt");
            // (Quick: only the edit is uploaded from the slow disk.)
            std::thread::scope(|s| {
                s.spawn(|| {
                    tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .unwrap()
                        .block_on(h.sync())
                });
            });
            h.write_local("a.txt", b"second, longer");
            modified(h, "a.txt");
        },
        upload_what_is_there,
    );
    assert_eq!(h.remote("a.txt").as_deref(), Some(&b"second, longer"[..]));
    answered(worst, &steps, &["is_open a.txt", "set_state a.txt"]);
}

/// Both versions are kept: the copy is made and uploaded.
#[test]
fn a_conflict_copy_is_made_and_uploaded_from_a_slow_disk() {
    let (worst, steps, h) = silence(
        MockRclone::new(),
        Duration::from_millis(400),
        |h| {
            h.write_local("both.txt", b"from this computer");
            h.put("both.txt", b"from the cloud, another text");
            created(h, "both.txt");
        },
        upload_what_is_there,
    );
    assert_eq!(h.remote_conflict_copies().len(), 1);
    assert_eq!(
        h.read_local("both.txt").as_deref(),
        Some(&b"from the cloud, another text"[..])
    );
    answered(worst, &steps, &["is_open both.txt", "copy_local both.txt"]);
}

#[test]
fn a_new_folder_is_uploaded_from_a_slow_disk() {
    let (worst, steps, h) = silence(
        MockRclone::new(),
        Duration::from_millis(400),
        |h| {
            h.write_local("Work/a.txt", b"inside");
            created(h, "Work");
        },
        upload_what_is_there,
    );
    assert_eq!(h.remote("Work/a.txt").as_deref(), Some(&b"inside"[..]));
    answered(worst, &steps, &["mark_dir_synced Work", "is_open Work/a.txt"]);
}

/// The look at the whole folder that runs every few seconds beside an
/// upload, and the question behind "Could not upload" in the panel.
#[test]
fn the_folder_is_looked_through_on_a_slow_disk() {
    let (worst, steps, _h) = silence(
        MockRclone::new(),
        Duration::from_millis(400),
        |h| h.write_local("new.txt", b"not reported"),
        |e, d| async move {
            assert_eq!(e.scan_drive(d).unwrap(), 1);
            let op = e.db.ops(None).unwrap().pop().unwrap();
            assert!(e.failed_is_upload(&op));
        },
    );
    answered(worst, &steps, &["scan_known all", "local_status new.txt"]);
}

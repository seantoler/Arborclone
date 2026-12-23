//! Steps on disk that must not hold up the service (D-095).
//!
//! Most of the engine runs on the service's async workers, the threads
//! that also answer the panel. A question to the system about one file
//! usually takes microseconds, but right after a large file is written
//! Windows can take 0.1 s and more to answer it, and an upload asks
//! several in a row.

use tokio::runtime::{Handle, RuntimeFlavor};

/// Run `f`, a step on disk, letting the worker's other work go on
/// meanwhile: tokio hands that work to another thread, and `f` runs here,
/// now. The caller goes on when it is done, as if it had been called
/// directly, so nothing changes in what is done or in which order.
///
/// On a runtime with a single thread (many tests) or outside one there is
/// nobody to hand the work to (`block_in_place` panics there): `f` is
/// simply called.
///
/// Not with a lock held: whoever needs the lock would wait for the disk
/// after all. For the database this is checked in every test and
/// developer build.
pub(crate) fn disk_step<T>(f: impl FnOnce() -> T) -> T {
    debug_assert!(
        !crate::db::locked_by_this_thread(),
        "the database is locked while the disk is asked"
    );
    match Handle::try_current().map(|h| h.runtime_flavor()) {
        Ok(RuntimeFlavor::MultiThread) => tokio::task::block_in_place(f),
        _ => f(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn it_runs_wherever_the_engine_runs() {
        // No runtime: a plain thread.
        assert_eq!(disk_step(|| 1), 1);
        // One thread: nobody to hand over to.
        let one = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        assert_eq!(one.block_on(async { disk_step(|| 2) }), 2);
        assert_eq!(
            one.block_on(async { tokio::spawn(async { disk_step(|| 3) }).await.unwrap() }),
            3
        );
        // Several: on the main thread, on a worker, on a blocking thread,
        // and one inside another.
        let many = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        assert_eq!(many.block_on(async { disk_step(|| 4) }), 4);
        many.block_on(async {
            assert_eq!(tokio::spawn(async { disk_step(|| disk_step(|| 5)) }).await.unwrap(), 5);
            assert_eq!(tokio::task::spawn_blocking(|| disk_step(|| 6)).await.unwrap(), 6);
        });
    }

    #[test]
    fn the_only_worker_goes_on_meanwhile() {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let (tx, rx) = tokio::sync::oneshot::channel();
            let slow = tokio::spawn(async move {
                disk_step(|| {
                    let _ = tx.send(());
                    std::thread::sleep(Duration::from_secs(1));
                });
            });
            rx.await.unwrap();
            let t = Instant::now();
            tokio::spawn(async {}).await.unwrap();
            assert!(t.elapsed() < Duration::from_millis(250), "{:?}", t.elapsed());
            slow.await.unwrap();
        });
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "the database is locked while the disk is asked")]
    fn a_locked_database_is_noticed() {
        let tmp = arborclone_testdir::tempdir().unwrap();
        let db = crate::db::Db::open(&tmp.path().join("state.db")).unwrap();
        let _held = db.lock();
        disk_step(|| ());
    }
}

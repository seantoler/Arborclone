//! Temporary folders for the tests, removed when the test ends, passed or
//! failed.
//!
//! `tempfile::TempDir` alone does not manage that on Windows. It deletes
//! once, when it is dropped, and says nothing if it cannot. An engine's
//! background tasks still hold the database open then, or make a folder
//! again just after: they end only with the test's runtime, which is
//! dropped after everything the test itself made. So about 370 folders
//! stayed behind per run of the workspace's tests.
//!
//! Here a folder is removed when dropped, as before, and once more when the
//! test's thread ends. The runtime is gone by then, and Rust's test harness
//! ends that thread after a failed test too. A program the test started may
//! need a moment to close its files, so that second time keeps trying.
//!
//! A run that is killed removes nothing: scripts/desktop-run.ps1 does then.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How long the end of a test waits for its folders to be let go.
const PATIENCE: Duration = Duration::from_secs(10);

struct AtTheEnd(Vec<PathBuf>);

impl Drop for AtTheEnd {
    fn drop(&mut self) {
        let t = Instant::now();
        for p in &self.0 {
            while std::fs::remove_dir_all(p).is_err() && std::fs::symlink_metadata(p).is_ok() {
                if t.elapsed() > PATIENCE {
                    eprintln!("a test folder is still in use and stays: {}", p.display());
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
}

thread_local! {
    static AT_THE_END: RefCell<AtTheEnd> = const { RefCell::new(AtTheEnd(Vec::new())) };
}

/// `path`, a folder of the test's own, is removed with all that is in it
/// when the calling thread ends. For folders at a place the test chose
/// (under `CARGO_TARGET_TMPDIR`); it need not exist yet.
pub fn removed_at_the_end(path: impl Into<PathBuf>) -> PathBuf {
    let path = path.into();
    AT_THE_END.with(|a| a.borrow_mut().0.push(path.clone()));
    path
}

/// A new temporary folder of this test's own.
#[derive(Debug)]
pub struct TempDir(tempfile::TempDir);

impl TempDir {
    pub fn path(&self) -> &Path {
        self.0.path()
    }
}

/// As `tempfile::tempdir`.
pub fn tempdir() -> std::io::Result<TempDir> {
    let d = tempfile::tempdir()?;
    removed_at_the_end(d.path());
    Ok(TempDir(d))
}

/// Says that the test that is running cannot run here, and why; the test
/// returns right after. Rust's harness calls a test that returns "ok", so
/// the line goes past its capture to the real output, and
/// scripts/test-totals.py counts it as skipped instead of passed. A test
/// that needs a switch is `#[ignore]`d as well, so that `cargo test` itself
/// says so.
pub fn skipped(why: &str) {
    use std::io::Write;
    let t = std::thread::current();
    let _ = writeln!(std::io::stderr(), "\nSKIPPED {}: {why}", t.name().unwrap_or("main"));
}

/// A test that runs only when it is asked for: whether the switch `var` is
/// set to 1. Says "skipped" when it is not.
pub fn switched_on(var: &str, why: &str) -> bool {
    let on = std::env::var(var).as_deref() == Ok("1");
    if !on {
        skipped(&format!("set {var}=1 {why}"));
    }
    on
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The case that left folders behind: something still holds a file, or
    /// makes the folder again, after the test dropped it.
    #[test]
    fn a_folder_still_in_use_when_dropped_is_removed_when_the_thread_ends() {
        let path = std::thread::spawn(|| {
            let d = tempdir().unwrap();
            let path = d.path().to_path_buf();
            drop(d);
            std::fs::create_dir_all(path.join("made/again")).unwrap();
            path
        })
        .join()
        .unwrap();
        assert!(!path.exists());
    }

    #[test]
    fn a_failed_test_leaves_nothing_either() {
        let (tx, rx) = std::sync::mpsc::channel();
        let failed = std::thread::spawn(move || {
            let d = tempdir().unwrap();
            let named = removed_at_the_end(d.path().with_extension("named"));
            std::fs::create_dir_all(named.join("a")).unwrap();
            std::fs::write(d.path().join("held.txt"), b"x").unwrap();
            tx.send((d.path().to_path_buf(), named)).unwrap();
            panic!("on purpose");
        })
        .join();
        assert!(failed.is_err());
        let (a, b) = rx.recv().unwrap();
        assert!(!a.exists() && !b.exists());
    }

    #[test]
    fn a_file_held_for_a_moment_longer_is_waited_for() {
        let (tx, rx) = std::sync::mpsc::channel();
        let holder = std::sync::Arc::new(std::sync::Mutex::new(None));
        let h = holder.clone();
        let t = std::thread::spawn(move || {
            let d = tempdir().unwrap();
            *h.lock().unwrap() = Some(std::fs::File::create(d.path().join("held.txt")).unwrap());
            tx.send(d.path().to_path_buf()).unwrap();
        });
        let path = rx.recv().unwrap();
        std::thread::sleep(Duration::from_millis(300));
        drop(holder.lock().unwrap().take());
        t.join().unwrap();
        assert!(!path.exists());
    }
}

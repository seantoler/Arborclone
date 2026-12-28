//! Letting go of what is in a folder while it is renamed (D-129).
//!
//! Windows refuses to rename a folder ("Access is denied") while any
//! program has something in it open, and the service's own look at a drive
//! opens each file and folder in it for a moment. Windows asks before a
//! rename, so the look waits from then until the rename is done. Every wait
//! has an end: past it, all goes on as if nothing had been asked.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

/// How long a rename waits for steps under way (each is over in much less).
const FOR_STEPS: Duration = Duration::from_secs(2);

/// How long the look waits for a rename. Windows says when one is done,
/// but not when it failed or left the Arborclone folder.
const FOR_RENAME: Duration = Duration::from_secs(1);

#[derive(Default)]
pub(crate) struct Hands {
    state: Mutex<State>,
    cv: Condvar,
}

#[derive(Default)]
struct State {
    /// Steps that have something open now.
    steps: usize,
    /// Folders being renamed, and until when that is waited for.
    renames: HashMap<PathBuf, Instant>,
}

/// One short step that opens files or folders; let go when dropped. Not to
/// be taken twice by one thread: the second would wait for a rename that
/// waits for the first.
pub(crate) struct Step<'a>(&'a Hands);

impl Drop for Step<'_> {
    fn drop(&mut self) {
        self.0.state.lock().unwrap().steps -= 1;
        self.0.cv.notify_all();
    }
}

impl Hands {
    /// Before opening something: waits while a folder is renamed.
    pub fn step(&self) -> Step<'_> {
        let mut s = self.state.lock().unwrap();
        loop {
            let now = Instant::now();
            s.renames.retain(|_, until| *until > now);
            let Some(until) = s.renames.values().max().copied() else {
                break;
            };
            s = self.cv.wait_timeout(s, until - now).unwrap().0;
        }
        s.steps += 1;
        Step(self)
    }

    /// Windows asks whether the folder may be renamed: from here on no step
    /// begins, and those under way are waited for.
    pub fn renaming(&self, folder: &Path) {
        let give_up = Instant::now() + FOR_STEPS;
        let mut s = self.state.lock().unwrap();
        s.renames.insert(folder.to_path_buf(), give_up);
        while s.steps > 0 {
            let now = Instant::now();
            if now >= give_up {
                break;
            }
            s = self.cv.wait_timeout(s, give_up - now).unwrap().0;
        }
        s.renames.insert(folder.to_path_buf(), Instant::now() + FOR_RENAME);
    }

    /// The rename is done.
    pub fn renamed(&self, folder: &Path) {
        if self.state.lock().unwrap().renames.remove(folder).is_some() {
            self.cv.notify_all();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    #[test]
    fn a_rename_waits_for_the_step_and_the_next_step_for_the_rename() {
        let h = Arc::new(Hands::default());
        let step = h.step();
        let asked = Arc::new(AtomicBool::new(false));
        let t = {
            let (h, asked) = (h.clone(), asked.clone());
            std::thread::spawn(move || {
                h.renaming(Path::new("a"));
                asked.store(true, Ordering::SeqCst);
            })
        };
        std::thread::sleep(Duration::from_millis(200));
        assert!(!asked.load(Ordering::SeqCst), "it went on while a step was under way");
        drop(step);
        t.join().unwrap();
        let next = {
            let h = h.clone();
            std::thread::spawn(move || {
                let t = Instant::now();
                drop(h.step());
                t.elapsed()
            })
        };
        std::thread::sleep(Duration::from_millis(200));
        h.renamed(Path::new("a"));
        let waited = next.join().unwrap();
        assert!(waited >= Duration::from_millis(100), "{waited:?}");
        assert!(waited < FOR_RENAME, "told that it was done: {waited:?}");
    }

    #[test]
    fn neither_waits_for_ever() {
        let h = Hands::default();
        let step = h.step();
        let t = Instant::now();
        h.renaming(Path::new("a"));
        assert!(t.elapsed() < FOR_STEPS + Duration::from_secs(5));
        drop(step);
        // Never told that it was done.
        drop(h.step());
        assert!(t.elapsed() < FOR_STEPS + FOR_RENAME + Duration::from_secs(5));
    }
}

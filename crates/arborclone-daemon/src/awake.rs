//! Keep this computer awake while syncing (SERVICE-BATCH 1.3). Windows
//! keeps a stay-awake request per thread (`SetThreadExecutionState`), so
//! one thread of the service holds it and does nothing else. Never the
//! screen: `ES_DISPLAY_REQUIRED` is not asked, and the screen may turn off.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Mutex};

pub struct KeepAwake {
    tx: Mutex<Option<mpsc::Sender<bool>>>,
    /// Windows' own record of the thread's request, read back after each
    /// change (0 before the first).
    record: Arc<AtomicU32>,
    /// Changes the thread has made, so a caller can wait for one.
    done: Arc<AtomicU32>,
    thread: Mutex<Option<std::thread::JoinHandle<()>>>,
}

#[cfg(windows)]
fn request(on: bool) -> u32 {
    use windows::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED};
    let flags = if on {
        ES_CONTINUOUS | ES_SYSTEM_REQUIRED
    } else {
        ES_CONTINUOUS
    };
    unsafe {
        SetThreadExecutionState(flags);
        // Asked again, Windows answers with what it now holds for us.
        SetThreadExecutionState(flags).0
    }
}

#[cfg(not(windows))]
fn request(_on: bool) -> u32 {
    0
}

impl Default for KeepAwake {
    fn default() -> Self {
        Self::new()
    }
}

impl KeepAwake {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel::<bool>();
        let record = Arc::new(AtomicU32::new(0));
        let done = Arc::new(AtomicU32::new(0));
        let (r, n) = (record.clone(), done.clone());
        let thread = std::thread::Builder::new()
            .name("keep-awake".into())
            .spawn(move || {
                let mut held = false;
                for on in rx {
                    if on != held {
                        held = on;
                        r.store(request(on), Ordering::SeqCst);
                        tracing::info!("keep this computer awake: {}", if on { "asked" } else { "let go" });
                    }
                    n.fetch_add(1, Ordering::SeqCst);
                }
                if held {
                    r.store(request(false), Ordering::SeqCst);
                }
            })
            .ok();
        KeepAwake {
            tx: Mutex::new(Some(tx)),
            record,
            done,
            thread: Mutex::new(thread),
        }
    }

    /// Hold or let go of the request.
    pub fn set(&self, on: bool) {
        if let Some(tx) = self.tx.lock().unwrap().as_ref() {
            let _ = tx.send(on);
        }
    }

    /// Windows' record of the request (`ES_CONTINUOUS`, with
    /// `ES_SYSTEM_REQUIRED` while held).
    pub fn record(&self) -> u32 {
        self.record.load(Ordering::SeqCst)
    }

    /// Changes handled so far.
    pub fn handled(&self) -> u32 {
        self.done.load(Ordering::SeqCst)
    }

    /// Let go and end the thread (the service stopping).
    pub fn stop(&self) {
        self.tx.lock().unwrap().take();
        if let Some(t) = self.thread.lock().unwrap().take() {
            let _ = t.join();
        }
    }
}

impl Drop for KeepAwake {
    fn drop(&mut self) {
        self.stop();
    }
}

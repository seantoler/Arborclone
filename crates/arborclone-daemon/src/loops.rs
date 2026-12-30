//! The daemon's background loops: full polls of each drive, the frequent
//! checks of open and recently used folders (D-031), and the waiting steps
//! (D-131). Kept apart
//! from the daemon so tests can run them against the mock.
//!
//! The two run in separate loops, and each drive's full poll in a task of
//! its own. They used to share one loop, one drive after another, so one
//! long full poll (a whole cloud with many folders) held up the open
//! folders of every drive until it finished (bug 7 of the alpha.1 trial,
//! D-037). A drive's open folders are skipped only while that same drive
//! is being fully polled, since both write its index.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use arborclone_core::engine::lanes::Lane;
use arborclone_core::*;
use tokio::sync::Notify;
use tokio::task::JoinSet;

/// Drives whose full poll is running.
pub type Polling = Arc<Mutex<HashSet<DriveId>>>;

/// Start a full poll of every drive that is due and not polling already.
pub async fn poll_loop(engine: Arc<Engine>, wake: Arc<Notify>, polling: Polling) {
    loop {
        // An account question that failed is asked again when its wait is
        // over, on a task of its own: nothing here waits on it (D-074).
        let e = engine.clone();
        tokio::spawn(async move { e.refresh_accounts_due().await });
        // So is what is behind an alias or another wrapper (D-095).
        let e = engine.clone();
        tokio::spawn(async move { e.look_behind_due().await });
        if let Ok(drives) = engine.drives() {
            for d in drives {
                if d.state != DriveState::Connected || d.paused {
                    continue;
                }
                let last = engine.db.last_poll(d.id).ok().flatten().unwrap_or(0);
                if engine.now() - last < d.poll_interval_secs * 1000 {
                    continue;
                }
                if !polling.lock().unwrap().insert(d.id) {
                    continue;
                }
                let (engine, wake, polling) = (engine.clone(), wake.clone(), polling.clone());
                tokio::spawn(async move {
                    match engine.poll_drive(d.id).await {
                        Ok(r) if r.changes() > 0 => wake.notify_one(),
                        Ok(_) => {}
                        Err(e) => {
                            if arborclone_core::engine::index::is_rate_limited(&e) {
                                engine.note_rate_limited(d.id);
                            }
                            tracing::warn!("checking {} for changes: {e:#}", d.display_name);
                            let _ = engine.db.set_last_poll(d.id, engine.now());
                        }
                    }
                    polling.lock().unwrap().remove(&d.id);
                });
            }
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

/// Open and recently used folders, every 20–30 s (D-031). `poll_hot`
/// returns at once when a drive is not due, so this ticks often. Each drive
/// is looked at on its own: a cloud that says nothing keeps no other drive's
/// open folders waiting (D-131).
pub async fn hot_loop(engine: Arc<Engine>, wake: Arc<Notify>, polling: Polling) {
    let looking = Polling::default();
    let mut looks = JoinSet::new();
    loop {
        if let Ok(drives) = engine.drives() {
            for d in drives {
                if d.state != DriveState::Connected || d.paused || polling.lock().unwrap().contains(&d.id) {
                    continue;
                }
                if !looking.lock().unwrap().insert(d.id) {
                    continue;
                }
                let (engine, wake, looking) = (engine.clone(), wake.clone(), looking.clone());
                looks.spawn(async move {
                    match engine.poll_hot(d.id).await {
                        Ok(r) if r.polled.changes() > 0 || r.full_poll_requested => wake.notify_one(),
                        Ok(_) => {}
                        Err(e) => tracing::warn!("checking open folders of {}: {e:#}", d.display_name),
                    }
                    looking.lock().unwrap().remove(&d.id);
                });
            }
        }
        while looks.try_join_next().is_some() {}
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

/// How long a lane waits whose due steps all had to wait for others. It
/// goes on sooner when something happens.
const REST: Duration = Duration::from_millis(250);

/// Run the waiting steps as they come due, each cloud's on their own
/// (D-131, see `arborclone_core::engine::lanes`).
pub async fn steps_loop(engine: Arc<Engine>, wake: Arc<Notify>) {
    let mut runs = JoinSet::new();
    let mut busy: HashMap<tokio::task::Id, Lane> = HashMap::new();
    let mut rests: HashMap<Lane, Instant> = HashMap::new();
    loop {
        let mut wait = Duration::from_secs(5);
        if engine.folder_there() {
            let now = Instant::now();
            rests.retain(|_, until| *until > now);
            for (lane, at) in engine.lanes().unwrap_or_else(|e| {
                tracing::warn!("reading the waiting operations: {e:#}");
                HashMap::new()
            }) {
                if busy.values().any(|l| *l == lane) {
                    continue;
                }
                let due_in = (at - engine.now()).max(0) as u64;
                if due_in > 0 {
                    wait = wait.min(Duration::from_millis(due_in.max(50)));
                } else if let Some(until) = rests.get(&lane) {
                    wait = wait.min(*until - now);
                } else {
                    let (engine, l) = (engine.clone(), lane.clone());
                    busy.insert(runs.spawn(async move { engine.run_lane(&l).await }).id(), lane);
                }
            }
        } else {
            // Steps wait for the missing folder; no need to ask often.
            wait = Duration::from_secs(2);
        }
        tokio::select! {
            _ = tokio::time::sleep(wait) => {}
            _ = wake.notified() => rests.clear(),
            Some(done) = runs.join_next_with_id() => {
                let (id, ran) = match done {
                    Ok((id, r)) => (id, r),
                    Err(e) => (e.id(), Err(anyhow::anyhow!("{e}"))),
                };
                let lane = busy.remove(&id);
                match ran {
                    Ok(r) if r.executed > 0 => {
                        // Another lane's step may have waited for one of these.
                        rests.clear();
                        continue;
                    }
                    Ok(_) => {}
                    Err(e) => tracing::warn!("running operations: {e:#}"),
                }
                rests.extend(lane.map(|l| (l, Instant::now() + REST)));
            }
        }
    }
}

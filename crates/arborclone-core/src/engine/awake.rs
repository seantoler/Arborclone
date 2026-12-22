//! Keep this computer awake (SERVICE-BATCH 1.3): whether there is work
//! that sleep would interrupt, and when to let Windows sleep again. The
//! request itself is the service's (`SetThreadExecutionState`).

use anyhow::Result;

use super::progress::TransferState;
use super::Engine;
use crate::types::DriveState;

/// Settings key for the switch in Network; off unless "1".
const KEY: &str = "keep_awake";

/// After the last work, the request is let go this long after (a pause
/// between two files keeps it).
pub const LET_GO_MS: i64 = 30_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Busy {
    /// A transfer running, or a step waiting, on a drive not paused.
    Working,
    /// Work there is, but only on paused drives.
    Paused,
    /// Nothing to do.
    Idle,
}

impl Engine {
    /// The "Keep this computer awake while syncing" switch.
    pub fn keep_awake_on(&self) -> Result<bool> {
        Ok(self.db.setting(KEY)?.as_deref() == Some("1"))
    }

    pub fn set_keep_awake(&self, on: bool) -> Result<()> {
        self.db.set_setting(KEY, if on { "1" } else { "0" })?;
        Ok(())
    }

    /// Whether there is work that sleep would interrupt.
    pub fn busy(&self) -> Result<Busy> {
        let drives = self.db.drives()?;
        let paused = |id| drives.iter().any(|d| d.id == id && d.paused);
        let live = |id| drives.iter().any(|d| d.id == id && d.state == DriveState::Connected);
        let mut on_paused = false;
        for t in self.transfers.list() {
            if t.state != TransferState::Running {
                continue;
            }
            if paused(t.drive_id) {
                on_paused = true;
            } else {
                return Ok(Busy::Working);
            }
        }
        for op in self
            .db
            .ops(Some("pending"))?
            .into_iter()
            .chain(self.db.ops(Some("running"))?)
        {
            if !live(op.drive_id) {
                continue;
            }
            if paused(op.drive_id) {
                on_paused = true;
            } else {
                return Ok(Busy::Working);
            }
        }
        Ok(if on_paused { Busy::Paused } else { Busy::Idle })
    }
}

/// When to hold the request: while working; for [`LET_GO_MS`] after; not
/// at all once paused or switched off.
#[derive(Debug, Default)]
pub struct AwakeTimer {
    last_work: Option<i64>,
}

impl AwakeTimer {
    pub fn want(&mut self, on: bool, busy: Busy, now_ms: i64) -> bool {
        match (on, busy) {
            (true, Busy::Working) => {
                self.last_work = Some(now_ms);
                true
            }
            (true, Busy::Idle) => self.last_work.is_some_and(|t| now_ms - t < LET_GO_MS),
            _ => {
                self.last_work = None;
                false
            }
        }
    }
}

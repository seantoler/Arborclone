//! Empty the Trash by itself (SERVICE-BATCH 3.2): Never (the default), or
//! entries deleted here more than 7, 30 or 90 days ago, once an hour, by
//! the same steps and rules as Empty Trash: an entry that changed in the
//! cloud since is put back, not deleted. A drive that is paused, waiting
//! for its service or not connected is skipped. Nothing else deletes.

use anyhow::{bail, Result};

use super::Engine;
use crate::types::DriveState;

const KEY: &str = "trash_auto_empty_days";

/// The choices offered (the owner's; no 1-day choice).
pub const CHOICES: [u32; 3] = [7, 30, 90];

const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// What one pass did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AutoEmptyReport {
    pub emptied: usize,
    pub put_back: usize,
}

impl Engine {
    /// The setting: `None` is Never.
    pub fn auto_empty_days(&self) -> Result<Option<u32>> {
        Ok(self
            .db
            .setting(KEY)?
            .and_then(|v| v.parse::<u32>().ok())
            .filter(|d| CHOICES.contains(d)))
    }

    pub fn set_auto_empty_days(&self, days: Option<u32>) -> Result<()> {
        match days {
            None => self.db.delete_setting(KEY)?,
            Some(d) if CHOICES.contains(&d) => self.db.set_setting(KEY, &d.to_string())?,
            Some(d) => bail!("the Trash can empty itself after 7, 30 or 90 days, not {d}"),
        }
        Ok(())
    }

    /// One pass: with Never, nothing at all (no cloud call). Otherwise the
    /// entries old enough, on drives that can sync now, are emptied as
    /// Empty Trash does, and one activity row says how many went and how
    /// many were put back. `None` when nothing was due.
    pub async fn auto_empty_pass(&self) -> Result<Option<AutoEmptyReport>> {
        let Some(days) = self.auto_empty_days()? else {
            return Ok(None);
        };
        let Some(_work) = self.begin_work() else {
            return Ok(None);
        };
        if !self.folder_there() {
            return Ok(None);
        }
        let before = self.now() - days as i64 * DAY_MS;
        let drives = self.db.drives()?;
        let ready = |id| {
            drives
                .iter()
                .any(|d| d.id == id && d.state == DriveState::Connected && !d.paused)
                && self.waiting_for_service(id).is_none()
        };
        let due: Vec<i64> = self
            .trash_list()?
            .into_iter()
            .filter(|t| t.deleted_at <= before && ready(t.drive_id))
            .map(|t| t.id)
            .collect();
        if due.is_empty() {
            return Ok(None);
        }
        self.request_empty_trash_of(Some(&due))?;
        self.run_until_idle(false, 10_000).await?;
        let mut r = AutoEmptyReport::default();
        for id in &due {
            match self.db.trash_entry(*id)?.map(|t| t.status).as_deref() {
                Some("emptied") => r.emptied += 1,
                Some("cancelled") | Some("restored") => r.put_back += 1,
                _ => {}
            }
        }
        let mut msg = format!(
            "Emptied {} item{} from {} by itself: deleted on this computer more than {days} days ago.",
            r.emptied,
            if r.emptied == 1 { "" } else { "s" },
            crate::trash_name()
        );
        if r.put_back > 0 {
            msg.push_str(&format!(
                " {} {} put back because {} changed in the cloud.",
                r.put_back,
                if r.put_back == 1 { "was" } else { "were" },
                if r.put_back == 1 { "it" } else { "they" }
            ));
        }
        tracing::info!("{msg}");
        self.db.log_activity(None, None, "trash", &msg, false);
        Ok(Some(r))
    }
}

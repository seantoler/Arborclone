//! Empty the Trash by itself (SERVICE-BATCH 3.2): Never (the default), or
//! entries deleted here more than 7, 30 or 90 days ago, once an hour, by
//! the same steps and rules as Empty Trash: an entry that changed in the
//! cloud since is put back, not deleted. A drive that is paused, waiting
//! for its service or not connected is skipped, and so are the files of a
//! mass delete nobody has answered yet (D-118). Nothing else deletes.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{bail, Result};

use super::Engine;
use crate::types::DriveState;

const KEY: &str = "trash_auto_empty_days";

/// The choices offered (the owner's; no 1-day choice).
pub const CHOICES: [u32; 3] = [7, 30, 90];

/// How long a pass waits for its deletions. They go on after that; the
/// row then says how many (D-104).
const PASS_LIMIT: Duration = Duration::from_secs(10 * 60);

const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// What one pass did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AutoEmptyReport {
    pub emptied: usize,
    pub put_back: usize,
    /// Still being deleted when the pass stopped waiting.
    pub going_on: usize,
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
    pub async fn auto_empty_pass(self: &Arc<Self>) -> Result<Option<AutoEmptyReport>> {
        self.auto_empty_pass_within(PASS_LIMIT).await
    }

    /// The same with another time limit (for tests).
    #[doc(hidden)]
    pub async fn auto_empty_pass_within(self: &Arc<Self>, limit: Duration) -> Result<Option<AutoEmptyReport>> {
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
        // Many files deleted at once wait for the person's answer; their
        // time starts with it (D-118).
        let mut asked = std::collections::HashSet::new();
        for m in self.db.open_mass_deletes()? {
            asked.extend(self.db.mass_delete_entries(m.id)?);
        }
        let answered = self.db.mass_answers()?;
        let since = |t: &crate::db::TrashEntry| t.deleted_at.max(answered.get(&t.id).copied().unwrap_or(0));
        let due: Vec<i64> = self
            .trash_list()?
            .into_iter()
            .filter(|t| since(t) <= before && !asked.contains(&t.id) && ready(t.drive_id))
            .map(|t| t.id)
            .collect();
        if due.is_empty() {
            return Ok(None);
        }
        self.request_empty_trash_of(Some(&due))?;
        // Also those the service's own worker holds already: counted at
        // once, they were missing from the row (D-104).
        let mut r = AutoEmptyReport::default();
        if !self.finish_emptying(&due, limit).await? {
            r.going_on = self.being_emptied(&due)?;
        }
        for id in &due {
            match self.db.trash_entry(*id)?.map(|t| t.status).as_deref() {
                Some("emptied") => r.emptied += 1,
                Some("cancelled") | Some("restored") => r.put_back += 1,
                _ => {}
            }
        }
        // (One may have ended between the two looks.)
        r.going_on = r.going_on.min(due.len() - r.emptied - r.put_back);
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
        if r.going_on > 0 {
            msg.push_str(&format!(
                " {} more {} still being deleted.",
                r.going_on,
                if r.going_on == 1 { "is" } else { "are" }
            ));
        }
        tracing::info!("{msg}");
        self.db.log_activity(None, None, "trash", &msg, false);
        Ok(Some(r))
    }
}

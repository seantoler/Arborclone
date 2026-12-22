//! How often each drive is looked at in full (SERVICE-BATCH.md 1.5):
//! "Same as General", or an interval of its own.

use anyhow::Result;

use super::Engine;
use crate::types::DriveId;

/// General's setting, in the service's store.
const GENERAL: &str = "poll_interval_secs";

/// The limits General and a drive's own value are kept within.
fn clamp_minutes(m: i64) -> i64 {
    m.clamp(1, 24 * 60)
}

impl Engine {
    /// General's check interval in seconds.
    pub fn general_poll_secs(&self) -> Result<i64> {
        Ok(self
            .db
            .setting(GENERAL)?
            .and_then(|s| s.parse().ok())
            .unwrap_or(self.settings.default_poll_secs))
    }

    /// A drive's own interval in minutes, or `None` for "Same as General".
    pub fn drive_interval(&self, id: DriveId) -> Result<Option<i64>> {
        Ok(self.db.own_poll_secs(id)?.map(|s| s / 60))
    }

    /// Give a drive its own interval, or (`None`) make it follow General.
    pub fn set_drive_interval(&self, id: DriveId, minutes: Option<i64>) -> Result<()> {
        let own = minutes.map(|m| clamp_minutes(m) * 60);
        let mut d = self.drive(id)?;
        self.db.set_own_poll_secs(id, own)?;
        d.poll_interval_secs = match own {
            Some(s) => s,
            None => self.general_poll_secs()?,
        };
        self.db.update_drive(&d)?;
        Ok(())
    }

    /// General's interval: the drives that follow it change with it, the
    /// others keep their own.
    pub fn set_general_interval(&self, minutes: i64) -> Result<()> {
        let secs = clamp_minutes(minutes) * 60;
        self.db.set_setting(GENERAL, &secs.to_string())?;
        for mut d in self.drives()? {
            if self.db.own_poll_secs(d.id)?.is_none() {
                d.poll_interval_secs = secs;
                self.db.update_drive(&d)?;
            }
        }
        Ok(())
    }
}

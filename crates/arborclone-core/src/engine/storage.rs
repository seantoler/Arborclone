//! Storage used, and when the drive was last looked at in full
//! (SERVICE-BATCH.md 1.4).

use anyhow::Result;
use arborclone_rclone::About;

use super::Engine;
use crate::types::DriveId;

/// How long a drive's storage figures are kept before asking again.
pub const ABOUT_KEPT_MS: i64 = 10 * 60_000;

fn checked_key(id: DriveId) -> String {
    format!("checked_at:{id}")
}

impl Engine {
    /// Total, used and free for the drive's account, as the service reports
    /// them (`None` for what it does not report): asked at most once every
    /// 10 minutes per drive, and kept in memory.
    pub async fn drive_about(&self, id: DriveId) -> Result<About> {
        let now = self.now();
        if let Some((at, a)) = self.about.lock().unwrap().get(&id) {
            if now - at < ABOUT_KEPT_MS {
                return Ok(a.clone());
            }
        }
        let d = self.drive(id)?;
        let a = self.api.about(&d.location()).await?;
        self.about.lock().unwrap().insert(id, (now, a.clone()));
        Ok(a)
    }

    /// When the drive was last looked at in full, or `None` if never.
    pub fn last_checked(&self, id: DriveId) -> Result<Option<i64>> {
        Ok(self.db.setting(&checked_key(id))?.and_then(|s| s.parse().ok()))
    }

    pub(crate) fn note_checked(&self, id: DriveId) -> Result<()> {
        self.db.set_setting(&checked_key(id), &self.now().to_string())?;
        Ok(())
    }

    /// A removed drive's figures go with it (drive numbers are used again).
    pub(crate) fn forget_storage(&self, id: DriveId) -> Result<()> {
        self.about.lock().unwrap().remove(&id);
        self.db.set_setting(&checked_key(id), "")?;
        Ok(())
    }
}

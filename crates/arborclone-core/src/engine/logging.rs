//! Detailed logging (SERVICE-BATCH.md 1.6): rclone at DEBUG and the
//! service's own log in more detail, switched without a restart, kept
//! across restarts, and off by itself after 24 hours (the owner's
//! decision, 20 Dec).

use std::sync::Arc;

use anyhow::Result;

use super::Engine;

/// Turns the service's own detailed log on (`true`) or off.
pub type LogHook = Arc<dyn Fn(bool) + Send + Sync>;

/// When detailed logging turns itself off (ms), in the service's store.
const UNTIL: &str = "detailed_logging_until";
/// How long it stays on.
pub const DETAILED_FOR_MS: i64 = 24 * 60 * 60_000;

impl Engine {
    /// Called with the level at each change (the daemon's log filter).
    pub fn set_log_hook(&self, f: impl Fn(bool) + Send + Sync + 'static) {
        *self.log_hook.lock().unwrap() = Some(Arc::new(f));
    }

    /// When detailed logging turns itself off, while it is on.
    pub fn detailed_logging_until(&self) -> Result<Option<i64>> {
        Ok(self
            .db
            .setting(UNTIL)?
            .and_then(|s| s.parse::<i64>().ok())
            .filter(|&t| t > self.now()))
    }

    /// The switch in Settings › Advanced. On: for the next 24 hours.
    pub async fn set_detailed_logging(&self, on: bool) -> Result<()> {
        if on {
            self.db
                .set_setting(UNTIL, &(self.now() + DETAILED_FOR_MS).to_string())?;
        } else {
            self.db.delete_setting(UNTIL)?;
        }
        self.apply_log_level(on).await
    }

    /// Turn it off once its 24 hours are up; whether it did now.
    pub async fn detailed_logging_due(&self) -> Result<bool> {
        let Some(until) = self.db.setting(UNTIL)?.and_then(|s| s.parse::<i64>().ok()) else {
            return Ok(false);
        };
        if until > self.now() {
            return Ok(false);
        }
        tracing::info!("detailed logging has been on for 24 hours: turning it off");
        self.set_detailed_logging(false).await?;
        Ok(true)
    }

    /// At the start of the service (and after rclone starts again): the
    /// level in force. Returns whether detailed logging is on.
    pub async fn start_detailed_logging(&self) -> Result<bool> {
        if self.detailed_logging_due().await? {
            return Ok(false);
        }
        let on = self.detailed_logging_until()?.is_some();
        self.apply_log_level(on).await?;
        Ok(on)
    }

    async fn apply_log_level(&self, on: bool) -> Result<()> {
        let hook = self.log_hook.lock().unwrap().clone();
        if let Some(f) = hook {
            f(on);
        }
        self.api.set_log_level(if on { "DEBUG" } else { "INFO" }).await?;
        Ok(())
    }
}

//! Which account each drive is signed in to (D-061): asked of the service
//! once when a drive is connected and at each start, kept per sign-in, and
//! shown as plain text in the tray and the drive's details. A failed
//! question keeps the last answer and changes nothing else.

use anyhow::Result;
use serde::{Deserialize, Serialize};

use super::Engine;
use crate::types::*;

/// What is shown for a sign-in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountShown {
    /// An email address, or the name the service gives the account.
    pub name: String,
    /// "email" or "name".
    pub kind: String,
}

fn key(remote: &str) -> String {
    format!("account:{remote}")
}

/// A sign-in whose account question failed (D-074).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Retry {
    failures: u32,
    next_at_ms: i64,
}

/// The wait before asking again after `failures` failures in a row: 15 s,
/// 30 s, 1 min, 2 min ... at most 30 min.
pub(crate) fn retry_gap_ms(failures: u32) -> i64 {
    const FIRST: i64 = 15_000;
    const MOST: i64 = 30 * 60_000;
    FIRST
        .saturating_mul(1i64 << failures.saturating_sub(1).min(16))
        .min(MOST)
}

impl Engine {
    /// The account last named for the drive's sign-in, if any.
    pub fn account_of(&self, d: &Drive) -> Option<AccountShown> {
        self.db
            .setting(&key(&d.remote_name))
            .ok()
            .flatten()
            .and_then(|s| serde_json::from_str(&s).ok())
    }

    /// Ask the service which account the drive's sign-in is for. Read-only.
    /// A question that fails is asked again by
    /// [`Engine::refresh_accounts_due`], with growing gaps.
    pub async fn refresh_account(&self, d: &Drive) -> Result<Option<AccountShown>> {
        match self.api.account(&d.remote_name).await {
            Ok(answer) => {
                self.account_retry.lock().unwrap().remove(&d.remote_name);
                self.keep_account(d, answer)
            }
            Err(e) => {
                let failures = {
                    let mut g = self.account_retry.lock().unwrap();
                    let r = g.entry(d.remote_name.clone()).or_insert(Retry {
                        failures: 0,
                        next_at_ms: 0,
                    });
                    r.failures += 1;
                    r.next_at_ms = self.now() + retry_gap_ms(r.failures);
                    r.failures
                };
                tracing::info!(
                    "{}: could not ask which account it is signed in to (asked again in {} s): {e}",
                    d.display_name,
                    retry_gap_ms(failures) / 1000
                );
                // Only what this same sign-in answered before; never a guess.
                Ok(self.account_of(d))
            }
        }
    }

    fn keep_account(&self, d: &Drive, answer: Option<arborclone_rclone::AccountName>) -> Result<Option<AccountShown>> {
        match answer {
            Some(a) => {
                let shown = AccountShown {
                    name: a.name,
                    kind: a.kind.to_string(),
                };
                if self.account_of(d).as_ref() != Some(&shown) {
                    tracing::info!("{} is signed in to {}", d.display_name, shown.name);
                }
                self.db
                    .set_setting(&key(&d.remote_name), &serde_json::to_string(&shown)?)?;
                Ok(Some(shown))
            }
            None => Ok(self.account_of(d)),
        }
    }

    /// The background check (every few seconds): asks again for each
    /// sign-in whose last question failed, once its wait is over. Nothing
    /// waits on it, and one check runs at a time.
    pub async fn refresh_accounts_due(&self) {
        use std::sync::atomic::Ordering;
        if self.accounts_busy.swap(true, Ordering::AcqRel) {
            return;
        }
        let now = self.now();
        let due: Vec<String> = self
            .account_retry
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, r)| r.next_at_ms <= now)
            .map(|(k, _)| k.clone())
            .collect();
        for remote in due {
            let d = self
                .drives()
                .unwrap_or_default()
                .into_iter()
                .find(|d| d.remote_name == remote && d.state == DriveState::Connected);
            match d {
                Some(d) => {
                    let _ = self.refresh_account(&d).await;
                }
                // No drive uses the sign-in any more: nothing to ask.
                None => {
                    self.account_retry.lock().unwrap().remove(&remote);
                }
            }
        }
        self.accounts_busy.store(false, Ordering::Release);
    }

    /// Every connected drive's account, once per sign-in (at start).
    pub async fn refresh_accounts(&self) {
        let mut asked: Vec<String> = Vec::new();
        for d in self.drives().unwrap_or_default() {
            if d.state != DriveState::Connected || asked.contains(&d.remote_name) {
                continue;
            }
            asked.push(d.remote_name.clone());
            let _ = self.refresh_account(&d).await;
        }
    }

    pub(crate) fn forget_account_of(&self, d: &Drive) -> Result<()> {
        if self.db.drives_on_remote(&d.remote_name)?.is_empty() {
            self.db.set_setting(&key(&d.remote_name), "null")?;
        }
        Ok(())
    }

    /// A drive that held files in the cloud and whose last full look found
    /// nothing there at all: the number of files it held. A sign-in that
    /// works may be for another account than the one meant (D-061). Said
    /// in What needs attention until anything shows in the cloud again or
    /// the user says they emptied it ([`Engine::emptied_on_purpose`]). A
    /// service refusing the account is never read as empty.
    pub fn shows_nothing(&self, d: &Drive) -> Result<Option<u64>> {
        if d.state != DriveState::Connected || d.attention.is_some() || self.waiting_for_service(d.id).is_some() {
            return Ok(None);
        }
        Ok(self
            .db
            .setting(&emptied_key(d.id))?
            .and_then(|v| v.parse::<u64>().ok())
            .filter(|n| *n > 0))
    }

    /// After a full look at the cloud (`poll_drive`): `held` files of the
    /// records were not listed any more. If nothing at all is left in the
    /// cloud, the drive is marked as showing nothing; anything there
    /// clears the mark.
    pub(crate) fn note_cloud_contents(&self, d: &Drive, held: u64) -> Result<()> {
        let left = self.db.any_in_cloud(d.id)?;
        let key = emptied_key(d.id);
        if left {
            if self.db.setting(&key)?.is_some_and(|v| !v.is_empty()) {
                self.db.set_setting(&key, "")?;
            }
        } else if held > 0 {
            tracing::warn!(
                "{}: the cloud shows nothing at all, where it held {held} file(s)",
                d.display_name
            );
            self.db.set_setting(&key, &held.to_string())?;
        }
        Ok(())
    }

    /// The user emptied the drive in the cloud themselves: nothing to say.
    pub fn emptied_on_purpose(&self, id: DriveId) -> Result<()> {
        self.db.set_setting(&emptied_key(id), "")?;
        Ok(())
    }
}

pub(crate) fn emptied_key(id: DriveId) -> String {
    format!("emptied:{id}")
}

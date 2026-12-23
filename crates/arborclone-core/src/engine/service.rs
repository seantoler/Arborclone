//! Which service a drive's files are really in (SERVICE-BATCH 2.5), kept
//! in memory (D-095).
//!
//! A drive on an alias, crypt or other wrapping sign-in says only that;
//! the service underneath is found by asking rclone, once for each step of
//! the chain. The panel asks for the name every few seconds and must never
//! wait for rclone, so it gets what is known, and rclone is asked beside
//! it: at the start, when a drive is connected, after a sign-in changed,
//! and again, with growing gaps, while there was no answer.

use serde_json::Value;

use super::account::retry_gap_ms;
use super::drives::{service_name, WRAPPERS};
use super::Engine;
use crate::types::Drive;

/// What is known of one wrapping sign-in.
#[derive(Debug, Clone, Default)]
pub(crate) struct Behind {
    /// The rclone type at the end of its chain, once rclone has said it.
    kind: Option<String>,
    /// Questions without an answer in a row.
    failures: u32,
    /// When to ask again; `None`: no need.
    next_at: Option<i64>,
    /// Counts the changes of sign-ins, so that an answer from before the
    /// last one does not settle anything.
    changes: u64,
}

/// What a service is called while only "a wrapper" is known of it: the
/// words the app has for it. rclone's own word is never shown.
pub const NOT_KNOWN: &str = "the cloud";

/// A service's name as it is shown: never a wrapper's type.
pub fn shown_name(kind: &str) -> &str {
    if WRAPPERS.contains(&kind) {
        NOT_KNOWN
    } else {
        service_name(kind)
    }
}

impl Engine {
    /// The rclone type of the service a drive's files are really in: its
    /// own type, or for a drive on an alias, crypt or other wrapper, the
    /// type at the end of the chain (`local` for a folder on this
    /// computer). The drive's own type while that is not known, and where
    /// it cannot be found out (sign-ins naming each other). From memory:
    /// this never waits for rclone.
    pub fn service_type(&self, d: &Drive) -> String {
        if !WRAPPERS.contains(&d.provider_type.as_str()) {
            return d.provider_type.clone();
        }
        self.behind
            .lock()
            .unwrap()
            .get(&d.remote_name)
            .and_then(|b| b.kind.clone())
            .unwrap_or_else(|| d.provider_type.clone())
    }

    /// The name of that service, for the person to read.
    pub fn service_shown(&self, d: &Drive) -> String {
        shown_name(&self.service_type(d)).to_string()
    }

    /// Ask rclone what is behind `remote`, and remember it.
    pub(crate) async fn look_behind(&self, remote: &str) {
        let before = self
            .behind
            .lock()
            .unwrap()
            .entry(remote.to_string())
            .or_default()
            .changes;
        let found = self.find_behind(remote).await;
        let now = self.now();
        let mut g = self.behind.lock().unwrap();
        let b = g.entry(remote.to_string()).or_default();
        if b.changes != before {
            // A sign-in changed while rclone answered: asked again at once.
            return;
        }
        match found {
            Some(kind) => {
                *b = Behind {
                    kind: Some(kind),
                    changes: b.changes,
                    ..Default::default()
                }
            }
            // The name known until now stays.
            None => {
                b.failures += 1;
                b.next_at = Some(now + retry_gap_ms(b.failures));
            }
        }
    }

    async fn find_behind(&self, remote: &str) -> Option<String> {
        let u = self.underlying(remote, "").await;
        if u.storage == "local:" {
            return Some("local".into());
        }
        let cfg = self.api.config_get(u.storage.trim_end_matches(':')).await.ok()?;
        cfg.get("type")
            .and_then(Value::as_str)
            .filter(|k| !k.is_empty() && !WRAPPERS.contains(k))
            .map(str::to_string)
    }

    /// The background check (at the start and every few seconds): asks for
    /// each wrapping sign-in not asked about yet, changed since, or due to
    /// be asked again. Nothing waits on it, and one runs at a time.
    pub async fn look_behind_due(&self) {
        // (`try_lock` on an async lock: let go of when the task is ended.)
        let Ok(_one) = self.behind_busy.try_lock() else { return };
        let now = self.now();
        let mut remotes: Vec<String> = self
            .drives()
            .unwrap_or_default()
            .into_iter()
            .filter(|d| WRAPPERS.contains(&d.provider_type.as_str()))
            .map(|d| d.remote_name)
            .collect();
        remotes.sort();
        remotes.dedup();
        self.behind.lock().unwrap().retain(|r, _| remotes.contains(r));
        for r in remotes {
            let due = match self.behind.lock().unwrap().get(&r) {
                None => true,
                // (Neither known nor to be asked again: the asking was
                // given up before the answer.)
                Some(b) => b.next_at.map_or(b.kind.is_none(), |t| t <= now),
            };
            if due {
                self.look_behind(&r).await;
            }
        }
    }

    /// A sign-in was made, changed or removed: what is behind the wrapping
    /// ones is asked again. Until the answer, the names known stay.
    pub(crate) fn sign_ins_changed(&self) {
        let now = self.now();
        for b in self.behind.lock().unwrap().values_mut() {
            b.changes += 1;
            b.failures = 0;
            b.next_at = Some(now);
        }
    }
}

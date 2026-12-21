//! Dismissing items of "What needs attention" (D-072). Dismissing hides an
//! item from the list and changes nothing else: no file, conflict copy,
//! Trash entry or step is touched.
//!
//! - Something that happened once (a new conflict) stays hidden; a new one
//!   (a conflict found later) shows again.
//! - Something still going on (a sign-in to make again, a drive held, a
//!   cloud that shows nothing, a step that keeps failing, a name that cannot
//!   sync) may be dismissed, but while it lasts it comes back once: at the
//!   next start of the service, or a day after it was dismissed. Dismissed
//!   again, it stays hidden while it lasts. The tray keeps saying that
//!   something needs attention as long as it lasts, dismissed or not.
//! - When a problem ends, what was noted about it is dropped, so the same
//!   problem coming back later is new and shows.
//!
//! What was dismissed is kept in the settings table, so it holds across
//! restarts. An uninstall that keeps Arborclone's settings marks every
//! dismissal as kept over the reinstall: the first start of the new install
//! does not count as a next start, so nothing dismissed shows again because
//! of the reinstall (reinstall check of the alpha.3 upgrade round, 13 Dec).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// The settings key the dismissals are kept under.
pub const SETTING: &str = "attention_dismissed";

/// A day, in milliseconds.
pub const COMES_BACK_AFTER_MS: i64 = 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    /// Dismissed once; comes back at the next start or after a day.
    Hidden,
    /// Came back once and is shown.
    CameBack,
    /// Dismissed again after it came back: hidden while it lasts.
    HiddenForGood,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dismissal {
    /// When it was dismissed (ms since 1970).
    pub at: i64,
    pub stage: Stage,
    /// For something that happens (conflicts): the newest occurrence when it
    /// was dismissed. A newer one shows again.
    #[serde(default)]
    pub upto: i64,
    /// Kept over an uninstall and a new install ([`keep_over_reinstall`]):
    /// the next start is the new install's first, which does not bring it
    /// back.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reinstalled: bool,
    /// The start of the run it counts as dismissed in, when later than
    /// `at` (the first run after a reinstall).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub run: i64,
}

fn is_zero(v: &i64) -> bool {
    *v == 0
}

/// An uninstall that keeps Arborclone's settings: what was dismissed stays
/// dismissed in the new install.
pub fn keep_over_reinstall(d: &mut Dismissals) {
    for rec in d.values_mut() {
        rec.reinstalled = true;
    }
}

/// [`keep_over_reinstall`] on the dismissals kept in `db`.
pub fn keep_over_reinstall_in(db: &arborclone_core::db::Db) -> anyhow::Result<()> {
    let mut d = parse(db.setting(SETTING)?.as_deref());
    if d.is_empty() {
        return Ok(());
    }
    keep_over_reinstall(&mut d);
    db.set_setting(SETTING, &serde_json::to_string(&d)?)?;
    Ok(())
}

/// What was dismissed, by item key.
pub type Dismissals = BTreeMap<String, Dismissal>;

/// What the list needs to know of an item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub key: String,
    /// Still going on (comes back once), as opposed to something that
    /// happened (stays hidden until a newer one).
    pub ongoing: bool,
    /// The newest occurrence (conflicts: the newest open conflict's ID).
    pub upto: i64,
}

pub fn parse(s: Option<&str>) -> Dismissals {
    s.and_then(|s| serde_json::from_str(s).ok()).unwrap_or_default()
}

/// Bring the dismissals up to date with the items there are now: drop
/// those of problems that ended or were followed by a newer occurrence, and
/// let an ongoing problem come back once. `started` is when this run of the
/// service started. Returns whether anything changed.
pub fn update(d: &mut Dismissals, items: &[Shown], now: i64, started: i64) -> bool {
    let before = d.clone();
    d.retain(|key, rec| match items.iter().find(|i| &i.key == key) {
        None => false,
        Some(i) if !i.ongoing => i.upto <= rec.upto,
        Some(_) => true,
    });
    for (key, rec) in d.iter_mut() {
        // The first start after a reinstall: counted as dismissed in it.
        if rec.reinstalled {
            rec.reinstalled = false;
            rec.run = started;
        }
        let ongoing = items.iter().any(|i| &i.key == key && i.ongoing);
        let before_this_start = rec.at.max(rec.run) < started;
        if ongoing && rec.stage == Stage::Hidden && (before_this_start || now - rec.at >= COMES_BACK_AFTER_MS) {
            rec.stage = Stage::CameBack;
        }
    }
    *d != before
}

/// Whether the item is hidden from the list.
pub fn hidden(d: &Dismissals, item: &Shown) -> bool {
    matches!(
        d.get(&item.key).map(|r| r.stage),
        Some(Stage::Hidden) | Some(Stage::HiddenForGood)
    )
}

/// Dismiss one item.
pub fn dismiss(d: &mut Dismissals, item: &Shown, now: i64) {
    let stage = match d.get(&item.key).map(|r| r.stage) {
        Some(Stage::CameBack) | Some(Stage::HiddenForGood) => Stage::HiddenForGood,
        _ => Stage::Hidden,
    };
    d.insert(
        item.key.clone(),
        Dismissal {
            at: now,
            stage,
            upto: item.upto,
            reinstalled: false,
            run: 0,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ongoing(key: &str) -> Shown {
        Shown {
            key: key.into(),
            ongoing: true,
            upto: 0,
        }
    }
    fn happened(key: &str, upto: i64) -> Shown {
        Shown {
            key: key.into(),
            ongoing: false,
            upto,
        }
    }
    const HOUR: i64 = 60 * 60 * 1000;

    #[test]
    fn an_ongoing_problem_comes_back_once_after_a_day() {
        let mut d = Dismissals::new();
        let it = ongoing("sign_in:od");
        dismiss(&mut d, &it, 1000);
        update(&mut d, std::slice::from_ref(&it), 1000 + 23 * HOUR, 0);
        assert!(hidden(&d, &it), "not yet a day");
        update(&mut d, std::slice::from_ref(&it), 1000 + 24 * HOUR, 0);
        assert!(!hidden(&d, &it), "a day later it comes back");
        dismiss(&mut d, &it, 2000 + 24 * HOUR);
        update(&mut d, std::slice::from_ref(&it), 1000 + 24 * 10 * HOUR, 0);
        assert!(hidden(&d, &it), "only once");
    }

    #[test]
    fn an_ongoing_problem_comes_back_once_at_the_next_start() {
        let mut d = Dismissals::new();
        let it = ongoing("failed:7");
        dismiss(&mut d, &it, 5000);
        update(&mut d, std::slice::from_ref(&it), 6000, 0);
        assert!(hidden(&d, &it), "the same run");
        update(&mut d, std::slice::from_ref(&it), 9000, 8000);
        assert!(!hidden(&d, &it), "the next start");
        dismiss(&mut d, &it, 9500);
        update(&mut d, std::slice::from_ref(&it), 20_000, 19_000);
        assert!(hidden(&d, &it), "dismissed again: stays hidden while it lasts");
    }

    #[test]
    fn a_problem_that_ended_and_came_again_is_new() {
        let mut d = Dismissals::new();
        let it = ongoing("held:3");
        dismiss(&mut d, &it, 1);
        dismiss(&mut d, &it, 2);
        assert!(update(&mut d, &[], 3, 0), "ended: dropped");
        assert!(d.is_empty());
        update(&mut d, std::slice::from_ref(&it), 4, 0);
        assert!(!hidden(&d, &it));
    }

    #[test]
    fn a_newer_conflict_shows_again_and_an_old_one_never_comes_back() {
        let mut d = Dismissals::new();
        let c = happened("conflicts", 41);
        dismiss(&mut d, &c, 1);
        update(&mut d, std::slice::from_ref(&c), 2 + 48 * HOUR, 1 + HOUR);
        assert!(hidden(&d, &c), "nothing new: stays hidden, at a restart and after days");
        let newer = happened("conflicts", 42);
        update(&mut d, std::slice::from_ref(&newer), 3 + 48 * HOUR, 1 + HOUR);
        assert!(!hidden(&d, &newer), "a new conflict always shows");
    }
}

/// Whether a shown item makes a drive say "Needs attention"
/// (SERVICE-BATCH 2.1): an item of the drive, or a sign-in to make again
/// on the sign-in the drive uses (one item, every drive on it).
pub fn marks_drive(item: &serde_json::Value, drive_id: i64, remote: &str) -> bool {
    item["drive_id"].as_i64() == Some(drive_id)
        || (item["kind"] == "sign_in" && item["remote"].as_str() == Some(remote))
}

#[cfg(test)]
mod marks_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_sign_in_to_make_again_marks_every_drive_on_that_sign_in() {
        let item = json!({"kind": "sign_in", "drive_id": 1, "remote": "onedrive"});
        assert!(marks_drive(&item, 1, "onedrive"));
        assert!(marks_drive(&item, 2, "onedrive"), "another drive on the same sign-in");
        assert!(!marks_drive(&item, 3, "drime"));
        let held = json!({"kind": "drive", "drive_id": 1});
        assert!(marks_drive(&held, 1, "r1"));
        assert!(!marks_drive(&held, 2, "r1"), "only its own drive");
    }
}

/// The settings key for when each item was first seen (SERVICE-BATCH 2.3).
pub const FIRST_SEEN: &str = "attention_first_seen";

/// When each item was first seen, by key.
pub type FirstSeen = BTreeMap<String, i64>;

/// Bring the first-seen times up to date with the items there are now
/// (`keys`): a new item is seen `now`, an item that went is forgotten (if
/// it comes back, it is new). Returns whether anything changed.
pub fn note_first_seen(seen: &mut FirstSeen, keys: &[String], now: i64) -> bool {
    let before = seen.len();
    seen.retain(|k, _| keys.contains(k));
    let mut changed = seen.len() != before;
    for k in keys {
        if !seen.contains_key(k) {
            seen.insert(k.clone(), now);
            changed = true;
        }
    }
    changed
}

#[cfg(test)]
mod first_seen_tests {
    use super::*;

    #[test]
    fn first_seen_is_kept_while_it_lasts_and_new_when_it_comes_back() {
        let mut s = FirstSeen::new();
        let k = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert!(note_first_seen(&mut s, &k(&["a", "b"]), 100));
        assert!(!note_first_seen(&mut s, &k(&["a", "b"]), 200));
        assert_eq!((s["a"], s["b"]), (100, 100));
        assert!(note_first_seen(&mut s, &k(&["a"]), 300));
        assert!(note_first_seen(&mut s, &k(&["a", "b"]), 400));
        assert_eq!((s["a"], s["b"]), (100, 400));
    }
}

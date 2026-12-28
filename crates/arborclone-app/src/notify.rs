//! What the app's own settings say about a notification (Settings >
//! Notifications, UI batch 2). The app shows them; this decides.

use std::collections::HashSet;

use serde_json::Value;

/// The sound for a notification: Windows' own ("Default"), or none. An
/// app installed without a package cannot play a file of its own
/// (docs/design/INVENTORY.md section 7); a choice this version does not
/// know gets Windows' sound.
pub fn sound_for(ui: &Value) -> Option<&'static str> {
    match ui["sound"].as_str() {
        Some("none") => None,
        _ => Some("Default"),
    }
}

/// "Something needs attention" (on by default): which items of the
/// service's `attention` answer are new since the last look. Nothing is
/// new on the first look, an item is told once, and an item that goes and
/// comes back is new again. While the switch is off nothing is told, and
/// what came meanwhile is not told later.
#[derive(Debug, Default)]
pub struct AttentionWatch {
    seen: Option<HashSet<String>>,
}

impl AttentionWatch {
    pub fn new_items(&mut self, attention: &Value, ui: &Value) -> Vec<String> {
        let now: Vec<(String, String)> = attention["items"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|i| {
                (
                    i["key"].as_str().unwrap_or("").to_string(),
                    i["title"].as_str().unwrap_or("").to_string(),
                )
            })
            .filter(|(k, _)| !k.is_empty())
            .collect();
        let on = ui["notify_attention"].as_bool().unwrap_or(true);
        let told = match &self.seen {
            Some(seen) if on => now
                .iter()
                .filter(|(k, _)| !seen.contains(k))
                .map(|(_, t)| t.clone())
                .collect(),
            _ => Vec::new(),
        };
        self.seen = Some(now.into_iter().map(|(k, _)| k).collect());
        told
    }
}

/// "Moved to Arborclone's Trash": told once for one delete. Many files reach
/// the Trash one by one, and every look finds some more. Windows shows
/// notifications one after the other, so one for each look kept "251 files
/// were deleted", which matters more, waiting behind them for half a minute
/// (the test machine's run of 27 December).
#[derive(Debug, Default)]
pub struct TrashWatch {
    /// The newest entry seen, and when a new one was found last.
    seen: Option<i64>,
    last_new: Option<i64>,
}

/// Entries that come with less than this between them are one delete.
const ONE_DELETE_MS: i64 = 10_000;

impl TrashWatch {
    /// `latest`: the Trash's newest entry at a look at `now` (ms). Whether to
    /// tell. What was there at the first look isn't told.
    pub fn new_delete(&mut self, latest: i64, now: i64) -> bool {
        let Some(before) = self.seen.replace(latest.max(self.seen.unwrap_or(0))) else {
            return false;
        };
        if latest <= before {
            return false;
        }
        let going_on = self.last_new.replace(now).is_some_and(|t| now - t < ONE_DELETE_MS);
        !going_on
    }
}

/// A drive's main folder that somebody tried to delete or move away was
/// kept (D-117): the service's `kept`, told once each. One from before the
/// first look isn't told: the app has only just started.
pub fn kept_notice(kept: &Value, seen: &mut Option<i64>) -> Option<String> {
    let at = kept["at"].as_i64().unwrap_or(0);
    let before = seen.replace(at.max(seen.unwrap_or(0)))?;
    (at > before)
        .then(|| kept["text"].as_str().map(str::to_string))
        .flatten()
}

/// "A large upload or download finishes" (on, bigger than 1 GB by
/// default) and "Every upload or download finishes" (off): what to tell of
/// the service's `transfers.finished` items (SERVICE-BATCH 1.2). Only
/// transfers that completed; more than three at once are one notice.
pub fn transfer_notices(items: &Value, ui: &Value) -> Vec<String> {
    let every = ui["notify_every"].as_bool().unwrap_or(false);
    let large = ui["notify_large"].as_bool().unwrap_or(true);
    let limit = ui["large_bytes"].as_u64().unwrap_or(1 << 30);
    let told: Vec<&Value> = items
        .as_array()
        .into_iter()
        .flatten()
        .filter(|i| i["ok"].as_bool().unwrap_or(false))
        .filter(|i| every || (large && i["size"].as_u64().unwrap_or(0) > limit))
        .collect();
    if told.len() > 3 {
        let what = if every { "" } else { "large " };
        return vec![format!("{} {what}uploads and downloads finished.", told.len())];
    }
    told.iter()
        .map(|i| {
            let name = i["name"].as_str().unwrap_or("");
            let size = arborclone_core::engine::progress::size_text(i["size"].as_u64().unwrap_or(0));
            let drive = i["drive"].as_str().unwrap_or("");
            if i["direction"] == "download" {
                format!("Downloaded \u{201c}{name}\u{201d} ({size}) from {drive}.")
            } else {
                format!("Uploaded \u{201c}{name}\u{201d} ({size}) to {drive}.")
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn one_delete_is_told_once_however_long_it_takes() {
        let mut w = TrashWatch::default();
        assert!(!w.new_delete(7, 0), "there before the app started");
        assert!(!w.new_delete(7, 3_000));
        // 251 files, a look every 3 seconds: 16 seconds, and a slow cloud's
        // two minutes.
        let told: Vec<bool> = (0..40).map(|i| w.new_delete(8 + i, 6_000 + 3_000 * i)).collect();
        assert_eq!(told.iter().filter(|t| **t).count(), 1);
        assert!(told[0]);
        // Another file, a moment later.
        let end = 6_000 + 3_000 * 39;
        assert!(!w.new_delete(47, end + 3_000));
        assert!(w.new_delete(48, end + 13_000));
        // Restored or emptied: the newest entry is an older one.
        assert!(!w.new_delete(3, end + 60_000));
        assert!(!w.new_delete(48, end + 63_000));
        assert!(w.new_delete(49, end + 66_000));
    }

    fn item(name: &str, dir: &str, size: u64, ok: bool) -> Value {
        json!({"name": name, "drive": "Drime", "direction": dir, "size": size, "ok": ok})
    }

    #[test]
    fn large_ones_are_told_by_default_small_ones_only_with_every() {
        let big = item("Audiobook.m4b", "upload", 4_187_593_113, true);
        let small = item("notes.txt", "download", 1_200, true);
        let list = json!([big, small]);
        assert_eq!(
            transfer_notices(&list, &json!({})),
            ["Uploaded \u{201c}Audiobook.m4b\u{201d} (3.9 GB) to Drime."]
        );
        assert!(transfer_notices(&list, &json!({"notify_large": false})).is_empty());
        let every = transfer_notices(&list, &json!({"notify_large": false, "notify_every": true}));
        assert_eq!(
            every,
            [
                "Uploaded \u{201c}Audiobook.m4b\u{201d} (3.9 GB) to Drime.",
                "Downloaded \u{201c}notes.txt\u{201d} (1.2 KB) from Drime."
            ]
        );
    }

    #[test]
    fn the_size_is_the_setting_and_exactly_it_is_not_bigger() {
        let gb = 1u64 << 30;
        let list = json!([
            item("a.mkv", "download", gb, true),
            item("b.mkv", "download", gb + 1, true)
        ]);
        assert_eq!(
            transfer_notices(&list, &json!({})).len(),
            1,
            "1 GB by default; bigger than"
        );
        let mb100 = json!({"large_bytes": 100u64 << 20});
        assert_eq!(transfer_notices(&list, &mb100).len(), 2);
    }

    #[test]
    fn failed_ones_are_not_told_and_many_at_once_are_one_notice() {
        let gb2 = 2u64 << 30;
        assert!(transfer_notices(&json!([item("a.mkv", "upload", gb2, false)]), &json!({})).is_empty());
        let many: Vec<Value> = (0..5).map(|i| item(&format!("{i}.mkv"), "upload", gb2, true)).collect();
        assert_eq!(
            transfer_notices(&json!(many), &json!({})),
            ["5 large uploads and downloads finished."]
        );
        let many: Vec<Value> = (0..4).map(|i| item(&format!("{i}.txt"), "upload", 10, true)).collect();
        assert_eq!(
            transfer_notices(&json!(many), &json!({"notify_every": true})),
            ["4 uploads and downloads finished."]
        );
    }
}

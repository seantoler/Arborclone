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

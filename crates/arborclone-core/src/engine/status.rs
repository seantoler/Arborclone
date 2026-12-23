//! Each drive's status words (SERVICE-BATCH 2.1; the rules of D-087, which
//! the panel used to work out itself): Disconnected, Needs attention,
//! Paused, Waiting for …, Uploading/Downloading/Syncing N files, Syncing N
//! items, Up to date.

use serde::Serialize;

use super::progress::{Direction, TransferState};
use super::Engine;
use crate::types::{Drive, DriveState};

/// Services with their own logo in the app: a drive waiting on one says
/// the service's name; on any other, the drive's own name ("Waiting for
/// Home NAS").
pub const BRANDED: &[&str] = &[
    "drime",
    "onedrive",
    "drive",
    "dropbox",
    "box",
    "pcloud",
    "mega",
    "protondrive",
    "koofr",
    "b2",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DriveStatus {
    /// `disconnected`, `attention`, `paused`, `waiting`, `uploading`,
    /// `downloading`, `syncing` or `up_to_date`.
    pub key: &'static str,
    pub text: String,
}

/// What the words are worked out from.
#[derive(Debug, Clone, Default)]
pub struct StatusFacts {
    pub connected: bool,
    /// An item of What needs attention is shown for the drive.
    pub needs_attention: bool,
    pub paused: bool,
    /// The service refuses the account for now (D-055).
    pub waiting: bool,
    /// The service the files are really in (SERVICE-BATCH 2.5).
    pub service_type: String,
    pub drive_name: String,
    pub uploads: usize,
    pub downloads: usize,
    /// Steps pending or running.
    pub steps: usize,
}

fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

pub fn status_words(f: &StatusFacts) -> DriveStatus {
    let (key, text) = if !f.connected {
        ("disconnected", "Disconnected".to_string())
    } else if f.needs_attention {
        ("attention", "Needs attention".to_string())
    } else if f.paused {
        ("paused", "Paused".to_string())
    } else if f.waiting {
        let who = if BRANDED.contains(&f.service_type.as_str()) {
            super::drives::service_name(&f.service_type).to_string()
        } else {
            f.drive_name.clone()
        };
        ("waiting", format!("Waiting for {who}"))
    } else if f.uploads > 0 && f.downloads == 0 {
        ("uploading", format!("Uploading {}", count(f.uploads, "file")))
    } else if f.downloads > 0 && f.uploads == 0 {
        ("downloading", format!("Downloading {}", count(f.downloads, "file")))
    } else if f.uploads + f.downloads > 0 {
        ("syncing", format!("Syncing {}", count(f.uploads + f.downloads, "file")))
    } else if f.steps > 0 {
        ("syncing", format!("Syncing {}", count(f.steps, "item")))
    } else {
        ("up_to_date", "Up to date".to_string())
    };
    DriveStatus { key, text }
}

impl Engine {
    /// A drive's status words. `needs_attention`: an item of What needs
    /// attention is shown for it (the service's list, with dismissals).
    pub fn drive_status(&self, d: &Drive, needs_attention: bool, service_type: &str) -> DriveStatus {
        let moving: Vec<_> = self
            .transfers
            .list()
            .into_iter()
            .filter(|t| t.drive_id == d.id && t.state == TransferState::Running)
            .collect();
        let uploads = moving.iter().filter(|t| t.direction == Direction::Upload).count();
        let steps = self.db.ops_for(d.id).map(|v| v.len()).unwrap_or(0);
        status_words(&StatusFacts {
            connected: d.state == DriveState::Connected,
            needs_attention,
            // Everything waits while the Arborclone folder is missing (for
            // showing: the remembered answer, D-095).
            paused: d.paused || !self.folder_there_shown(),
            waiting: self.waiting_for_service(d.id).is_some(),
            service_type: service_type.to_string(),
            drive_name: d.display_name.clone(),
            uploads,
            downloads: moving.len() - uploads,
            steps,
        })
    }
}

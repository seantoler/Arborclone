//! The whole Arborclone folder missing (D-092): at a start or while
//! running, everything waits. No step runs, no cloud is asked, no record
//! changes; when the folder is back, syncing goes on where it was.

use std::path::PathBuf;

use anyhow::Result;

use super::Engine;
use crate::folder::FolderMissing;
use crate::types::*;

/// How long a step that met the missing folder waits before the next look.
pub(crate) const FOLDER_WAIT_MS: i64 = 2_000;

impl Engine {
    /// Whether the Arborclone folder, the same one as at the start, is there.
    pub fn folder_there(&self) -> bool {
        let there = self.provider.folder_there();
        if !there {
            self.folder_was_missing.store(true, std::sync::atomic::Ordering::SeqCst);
        }
        there
    }

    /// Whether the folder was found missing since the last time this was
    /// asked, however shortly.
    pub fn take_folder_was_missing(&self) -> bool {
        self.folder_was_missing.swap(false, std::sync::atomic::Ordering::SeqCst)
    }

    /// Where it should be, for words about it.
    pub fn folder_path(&self) -> PathBuf {
        self.provider.folder_path()
    }

    /// For anything that acts on files or on the cloud: refuse, before
    /// anything is changed, while the folder is missing.
    pub(crate) fn require_folder(&self) -> Result<()> {
        if self.folder_there() {
            Ok(())
        } else {
            Err(FolderMissing(self.folder_path()).into())
        }
    }

    /// Files of a drive that may hold changes not in the cloud yet, by the
    /// records alone: the folder is missing, so the files cannot be looked
    /// at. A file with a change waiting to be looked at is named too,
    /// though it may turn out to be the same as in the cloud.
    pub fn unsynced_by_record(&self, id: DriveId) -> Result<Vec<RelPath>> {
        let mut out: Vec<RelPath> = self
            .db
            .dirty_items(id)?
            .into_iter()
            .filter(|i| !i.is_dir && i.local_state != LocalState::Trashed)
            .map(|i| i.path)
            .collect();
        for op in self.db.ops_for(id)? {
            if op.path.is_root() || !matches!(op.kind.as_str(), "reconcile" | "move" | "copyin") {
                continue;
            }
            // For a rename not done yet, the record is still at the old name.
            let from = op
                .payload
                .get("from")
                .and_then(|f| f.as_str())
                .and_then(RelPath::new)
                .filter(|_| op.kind == "move");
            let record = match self.db.item(id, &op.path)? {
                None => match from {
                    Some(f) => self.db.item(id, &f)?,
                    None => None,
                },
                r => r,
            };
            let may_differ = match record {
                None => true,
                Some(i) if i.is_dir => false,
                Some(i) => i.local_state == LocalState::Downloaded && (op.kind != "move" || i.synced.is_none()),
            };
            if may_differ && !self.is_ignored_path(&op.path) && !out.contains(&op.path) {
                out.push(op.path);
            }
        }
        out.sort();
        Ok(out)
    }

    /// The person gave the missing folder up: every connected drive is
    /// disconnected, as when its folder was removed, and can be connected
    /// again in a new folder. Its records say nothing about a new folder,
    /// so they go. Nothing is deleted from a cloud and no call is made to
    /// one; what is in the old folder, wherever it is, is not touched.
    pub fn give_up_folder(&self) -> Result<Vec<Drive>> {
        let mut out = Vec::new();
        for mut d in self.db.drives()? {
            if d.state != DriveState::Connected {
                continue;
            }
            self.db.clear_drive_state(d.id)?;
            d.state = DriveState::Disconnected;
            self.db.update_drive(&d)?;
            self.db.log_activity(
                Some(d.id),
                None,
                "drive",
                &format!(
                    "Disconnected {}: starting with a new {} folder. Nothing was deleted from the cloud.",
                    d.display_name,
                    crate::APP_NAME
                ),
                false,
            );
            out.push(d);
        }
        crate::folder::forget_folder(&self.db)?;
        Ok(out)
    }
}

//! A delete of a drive's main folder that didn't happen (D-113).
//!
//! Windows deletes what is in a folder first, file by file, and the folder
//! last. Deleting a drive's main folder disconnects the drive; when it
//! doesn't get that far (Shift+Delete in File Explorer leaves the emptied
//! folder behind, a file in it is in use, somebody presses Cancel), the
//! folder is still there and the files in it look deleted one by one. Nobody
//! meant to delete them, and in the Trash they would be one click away from
//! being deleted in the cloud. So they come back as cloud-only files.
//!
//! Each file is a journaled step of its own, so a restart in between loses
//! none. They wait until the delete has been quiet for a moment: before
//! that, the folder may still go, and the drive is disconnected instead.

use anyhow::Result;

use super::apart::disk_step;
use super::sync::Outcome;
use super::Engine;
use crate::types::*;
use crate::APP_NAME;

/// How long a delete has to be quiet before anything is put back.
pub const PUT_BACK_DELAY_MS: i64 = 4_000;

const NOTE: &str = "its cloud drive's folder was not deleted after all";

/// Windows can ask about the same folder several times for one delete
/// (File Explorer's own second try, one program after another): told once.
const TELL_AGAIN_MS: i64 = 10_000;

/// A drive's main folder that somebody tried to take away.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Kept {
    /// When; also tells one from the next.
    pub at: i64,
    #[serde(skip)]
    drive: DriveId,
    pub text: String,
}

/// What is known of a drive's main folder being deleted.
#[derive(Debug, Default)]
pub(crate) struct MainDelete {
    /// When the last file went.
    last: i64,
    /// Files put back so far.
    files: usize,
}

impl Engine {
    /// The main folder of `drive` was not allowed to go (D-117): say how it
    /// can be taken off this computer.
    pub(crate) fn main_folder_kept(&self, drive: DriveId) -> Result<()> {
        let d = self.drive(drive)?;
        let now = self.now();
        let mut k = self.kept.lock().unwrap();
        if k.as_ref()
            .is_some_and(|k| k.drive == drive && now - k.at < TELL_AGAIN_MS)
        {
            return Ok(());
        }
        let text = format!(
            "To take {} off this computer, choose Remove\u{2026} in {APP_NAME}.",
            d.display_name
        );
        self.db.log_activity(Some(drive), None, "drive", &text, true);
        *k = Some(Kept { at: now, drive, text });
        Ok(())
    }

    /// The last main folder that was kept since the service started.
    pub fn last_kept(&self) -> Option<Kept> {
        self.kept.lock().unwrap().clone()
    }

    /// `path` was deleted as part of a delete of its drive's main folder.
    pub(crate) fn deleted_with_drive(&self, drive: DriveId, path: &RelPath) -> Result<()> {
        let now = self.now();
        self.main_deletes.lock().unwrap().entry(drive).or_default().last = now;
        // Its own step would put it in the Trash meanwhile.
        self.db.cancel_ops(drive, "reconcile", path)?;
        self.db
            .enqueue_op("putback", drive, path, &serde_json::json!({}), now + PUT_BACK_DELAY_MS)?;
        Ok(())
    }

    /// The step for one file or folder. No call to the cloud.
    pub(crate) fn put_back_deleted(&self, d: &Drive, p: &RelPath, op: i64) -> Result<Outcome> {
        let quiet_at = {
            let m = self.main_deletes.lock().unwrap();
            m.get(&d.id).map(|m| m.last + PUT_BACK_DELAY_MS).unwrap_or(0)
        };
        let wait = quiet_at - self.now();
        if wait > 0 {
            return Ok(Outcome::Defer {
                ms: wait,
                why: "the drive's folder may still be going".into(),
            });
        }
        if disk_step(|| self.provider.local_status(d, &RelPath::root()))? == LocalStatus::Absent {
            // It did go: the check disconnects the drive and drops this.
            self.drive_folder_missing(d.id)?;
            return Ok(Outcome::Defer {
                ms: super::drives::ROOT_CHECK_DELAY_MS + 500,
                why: "the drive's folder is missing".into(),
            });
        }
        let was_gone = self.status_here(d, p)? == LocalStatus::Absent;
        if let Some(t) = self.db.pending_trash_covering(d.id, p)? {
            self.restore_trash(t.id, Some(NOTE))?;
            self.db.was_no_delete(t.id, super::mass_delete::MANY_FILES)?;
        } else if was_gone {
            // The folders it was in first: they were deleted after it, so
            // their own steps come later, and a folder that is back without
            // its files would look as if those had been deleted from it.
            let mut chain = vec![p.clone()];
            let mut above = p.parent();
            while let Some(a) = above.filter(|a| !a.is_root()) {
                above = a.parent();
                chain.push(a);
            }
            for x in chain.iter().rev() {
                if self.status_here(d, x)? == LocalStatus::Absent {
                    self.back_as_placeholder(d, x)?;
                }
            }
        }
        let in_cloud = self.db.item(d.id, p)?.is_some_and(|i| i.remote.is_some());
        if !was_gone || !in_cloud {
            // What stands there now, for example a new file saved under the
            // same name meanwhile, and what the cloud never had, is looked
            // at as usual.
            self.enqueue_reconcile(d.id, p, 0)?;
        }
        let more = self.db.other_op_of_kind(d.id, "putback", op)?;
        let mut m = self.main_deletes.lock().unwrap();
        let seen = m.entry(d.id).or_default();
        if was_gone && self.db.item(d.id, p)?.is_some_and(|i| !i.is_dir && i.remote.is_some()) {
            seen.files += 1;
        }
        if !more {
            let files = seen.files;
            m.remove(&d.id);
            drop(m);
            if files > 0 {
                self.db.log_activity(
                    Some(d.id),
                    None,
                    "drive",
                    &format!(
                        "The folder of {} was not deleted, so the files that were in it are back.",
                        d.display_name
                    ),
                    true,
                );
            }
        }
        Ok(Outcome::Done)
    }

    /// `p`, which the cloud has, as a cloud-only file or folder.
    fn back_as_placeholder(&self, d: &Drive, p: &RelPath) -> Result<()> {
        let Some(mut it) = self.db.item(d.id, p)?.filter(|i| i.remote.is_some()) else {
            return Ok(());
        };
        it.local_state = LocalState::Placeholder;
        it.local_base = None;
        it.dirty = false;
        self.db.upsert_item(&it)?;
        self.not_seen_yet(d, p)?;
        let parent = p.parent().unwrap_or_default();
        if disk_step(|| self.provider.is_populated(d, &parent)) {
            self.show_here(d, &parent, &[it.meta()])?;
        }
        if !it.is_dir && (it.pinned || self.pinned(d.id, p)?) {
            self.db
                .enqueue_op("hydrate", d.id, p, &serde_json::json!({}), self.now())?;
        }
        Ok(())
    }
}

//! Many files of one drive deleted at once (D-118): more than
//! [`MANY_FILES`] within [`WITHIN_MS`]. They are in the Trash like any other
//! delete, and one item in Needs attention asks what is to happen with
//! them: put them back, or leave them there. Until that is answered, "Empty
//! the Trash by itself" leaves them alone; Empty Trash, which the person
//! asks for, takes them like everything else.
//!
//! What counts is when a file went here, not when its step reached the
//! Trash: with a slow cloud that takes longer than a minute for a hundred
//! files. Files found gone together at a start count as deleted together.

use anyhow::{anyhow, Result};

use super::Engine;
use crate::types::*;

/// More files than this…
pub const MANY_FILES: i64 = 100;
/// …within this time are one mass delete.
pub const WITHIN_MS: i64 = 60_000;

/// How long nothing may have been added before it is told, so that the
/// number is the whole delete's and not what it was halfway.
const QUIET_MS: i64 = 3_000;
/// Told after this long even with steps still on their way: they may be
/// waiting for something that doesn't come soon.
const TELL_ANYWAY_MS: i64 = 60_000;

/// One mass delete that has not been answered yet.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct MassDelete {
    pub id: i64,
    pub drive_id: DriveId,
    /// Its files still in the Trash.
    pub files: i64,
    /// When the first of them went.
    pub at: i64,
}

impl Engine {
    /// The mass deletes to ask about: those with files in the Trash of a
    /// connected drive, once the delete is over.
    pub fn mass_deletes(&self) -> Result<Vec<MassDelete>> {
        let open = self.db.open_mass_deletes()?;
        if open.is_empty() {
            return Ok(Vec::new());
        }
        let now = self.now();
        let drives = self.db.drives()?;
        let mut out = Vec::new();
        for m in open {
            if !drives
                .iter()
                .any(|d| d.id == m.drive_id && d.state == DriveState::Connected)
            {
                continue;
            }
            let quiet = now - m.added_at;
            if quiet < QUIET_MS || (quiet < TELL_ANYWAY_MS && self.db.deletes_under_way(m.drive_id)?) {
                continue;
            }
            out.push(MassDelete {
                id: m.id,
                drive_id: m.drive_id,
                files: m.files,
                at: m.first_at,
            });
        }
        Ok(out)
    }

    /// "Put them back": everything of this mass delete that is still in the
    /// Trash is restored, and nothing else. Returns how many files.
    pub fn put_back_mass_delete(&self, id: i64) -> Result<i64> {
        let m = self.open_mass_delete(id)?;
        for t in self.db.mass_delete_entries(id)? {
            self.restore_trash(t, None)?;
        }
        // Only now: stopped halfway, what is left is still asked about.
        self.db.answer_mass_delete(id, self.now())?;
        let d = self.drive(m.drive_id)?;
        self.db.log_activity(
            Some(d.id),
            None,
            "trash",
            &format!(
                "Restored {} file{} of {} from {}",
                m.files,
                if m.files == 1 { "" } else { "s" },
                d.display_name,
                crate::trash_name()
            ),
            false,
        );
        Ok(m.files)
    }

    /// "Leave in Trash": answered. From now on they are entries like any
    /// other, and their time for "Empty the Trash by itself" starts now.
    pub fn leave_mass_delete(&self, id: i64) -> Result<()> {
        self.open_mass_delete(id)?;
        self.db.answer_mass_delete(id, self.now())?;
        Ok(())
    }

    fn open_mass_delete(&self, id: i64) -> Result<crate::db::MassRow> {
        self.db
            .open_mass_deletes()?
            .into_iter()
            .find(|m| m.id == id)
            .ok_or_else(|| anyhow!("These files are no longer in {}.", crate::trash_name()))
    }
}

//! Many files of one drive deleted at once (D-118): more than
//! [`MANY_FILES`] within [`WITHIN_MS`]. They are in the Trash like any other
//! delete, and one item in Needs attention asks what is to happen with
//! them: put them back, or leave them there. Until that is answered, "Empty
//! the Trash by itself" leaves them alone, and Empty Trash names them and
//! asks, whatever the person's setting is ([`Engine::unanswered_in`]).
//!
//! What counts is when a file went here, not when its step reached the
//! Trash: with a slow cloud that takes longer than a minute for a hundred
//! files. Files found gone together at a start count as deleted together.

use std::collections::HashSet;

use anyhow::{anyhow, Result};

use super::Engine;
use crate::db::MassEntry;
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

    /// The mass deletes nobody has answered yet of which emptying the
    /// Trash's entries `ids` would delete files, with how many: such files
    /// are asked about each time. A folder takes along what is in it.
    /// Told or not, drive connected or not: here it is better to ask once
    /// too often.
    pub fn unanswered_in(&self, ids: &[i64]) -> Result<Vec<MassDelete>> {
        let open = self.db.unanswered_entries()?;
        if open.is_empty() {
            return Ok(Vec::new());
        }
        let ids: HashSet<i64> = ids.iter().copied().collect();
        let folders: HashSet<(DriveId, RelPath)> = self
            .trash_list()?
            .into_iter()
            .filter(|t| t.is_dir && ids.contains(&t.id))
            .map(|t| (t.drive_id, t.path))
            .collect();
        let goes = |e: &MassEntry| {
            let mut p = Some(e.path.clone());
            while let Some(x) = p {
                p = x.parent();
                if folders.contains(&(e.drive_id, x)) {
                    return true;
                }
            }
            ids.contains(&e.id)
        };
        let mut out = Vec::new();
        for m in self.db.open_mass_deletes()? {
            let files = open.iter().filter(|e| e.mass == m.id && goes(e)).map(|e| e.files).sum();
            if files > 0 {
                out.push(MassDelete {
                    id: m.id,
                    drive_id: m.drive_id,
                    files,
                    at: m.first_at,
                });
            }
        }
        Ok(out)
    }

    /// Where the Trash's entries stand that are asked about each time: the
    /// unanswered ones and the folders above them.
    pub fn always_asked(&self) -> Result<HashSet<(DriveId, RelPath)>> {
        let mut out = HashSet::new();
        for e in self.db.unanswered_entries()? {
            let mut p = Some(e.path);
            while let Some(x) = p.filter(|x| !x.is_root()) {
                p = x.parent();
                out.insert((e.drive_id, x));
            }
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

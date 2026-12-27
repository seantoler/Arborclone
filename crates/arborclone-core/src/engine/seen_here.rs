//! Whether an item was seen in its folder on this computer since it is on
//! record there, or came back there (D-120).
//!
//! What is on record and not on disk was deleted here, says the look at the
//! folder, and goes to Arborclone's Trash. That is only true of something that
//! was there. A file that came back while Windows was listing its folder for
//! the first time was in neither the listing nor the folder; the next look
//! took it for deleted, and emptying the Trash deleted it from the cloud
//! (the test machine's run of 27 December). So the record says whether the
//! file was seen there since. While it was not, it is put there instead. The
//! record is in the database, so a restart in between changes nothing.
//!
//! It is seen when the engine puts it there, when Windows takes it in a
//! listing, when a look at the folder finds it, and when Windows asks whether
//! it may be deleted or renamed (the provider), so a file the user deletes
//! right after it came back goes to the Trash as any other.

use anyhow::Result;

use super::apart::disk_step;
use super::Engine;
use crate::types::*;

impl Engine {
    /// Put cloud-only `items` in their folder `parent`, and note that they
    /// are there. All placeholders the engine makes go through here.
    pub(crate) fn show_here(&self, d: &Drive, parent: &RelPath, items: &[ItemMeta]) -> Result<()> {
        let made = disk_step(|| self.provider.upsert_placeholders(d, parent, items));
        // After an error some of them can be there all the same.
        let there = items
            .iter()
            .map(|i| &i.path)
            .filter(|p| made.is_ok() || self.is_here(d, p));
        self.db.note_seen_here(d.id, there.collect::<Vec<_>>(), true)?;
        made
    }

    /// `p` is about to come (back) into its folder.
    pub(crate) fn not_seen_yet(&self, d: &Drive, p: &RelPath) -> Result<()> {
        self.db.note_seen_here(d.id, [p], false)?;
        Ok(())
    }

    /// A look at the drive found `p`. Asked again: it can have been deleted,
    /// and even restored, since that look began.
    pub(crate) fn seen_here_now(&self, d: &Drive, p: &RelPath) -> Result<()> {
        if self.is_here(d, p) {
            self.db.note_seen_here(d.id, [p], true)?;
        }
        Ok(())
    }

    fn is_here(&self, d: &Drive, p: &RelPath) -> bool {
        disk_step(|| self.provider.local_status(d, p)).is_ok_and(|s| s != LocalStatus::Absent)
    }
}

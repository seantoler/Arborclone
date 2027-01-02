//! Moving out is copying (the owner's rule of 29 Nov, item 13 of the
//! alpha.1 trial list; D-037). A file or folder moved out of a cloud
//! drive, to an ordinary folder or to another cloud drive, keeps its cloud
//! original: it shows again as a placeholder where it was, and nothing
//! goes into Arborclone's trash. A move inside one drive stays a move.
//! Deleting still goes to the trash.

use anyhow::{anyhow, Result};

use super::apart::disk_step;
use super::sync::Outcome;
use super::Engine;
use crate::db::Item;
use crate::types::*;

impl Engine {
    /// Whether a "moved out" op is waiting for `p` (or a folder above it):
    /// then its absence here is not a delete.
    pub(crate) fn pending_move_out_covering(&self, d: DriveId, p: &RelPath) -> Result<bool> {
        Ok(self
            .db
            .ops_for(d)?
            .iter()
            .any(|o| o.kind == "movedout" && o.state != "failed" && p.starts_with(&o.path)))
    }

    /// Whether `p` (or a folder above it) came into `d` from another
    /// drive and has not been renamed, moved or deleted since.
    pub(crate) fn came_from_another_drive(&self, d: DriveId, p: &RelPath) -> bool {
        let g = self.came_in.lock().unwrap();
        g.iter()
            .any(|(id, at)| *id == d && RelPath::new(at).map(|at| p.starts_with(&at)).unwrap_or(false))
    }

    pub(crate) fn note_came_in(&self, d: DriveId, p: &RelPath) {
        self.came_in.lock().unwrap().insert((d, p.as_str().to_string()));
    }

    /// The name is no longer the one that came in.
    pub(crate) fn forget_came_in(&self, d: DriveId, p: &RelPath) {
        self.came_in.lock().unwrap().remove(&(d, p.as_str().to_string()));
    }

    /// `p` left drive `d`. Its cloud original stays; show it as a
    /// placeholder again. Makes no remote calls.
    pub(crate) fn moved_out(&self, d: &Drive, p: &RelPath) -> Result<Outcome> {
        if self.status_here(d, p)? != LocalStatus::Absent {
            // Still here: the move did not happen (or was undone), or
            // something new has the name since. What is new there is no edit
            // of what left, whose cloud original stays (D-141). Only a file
            // with content here can have been moved away by a program that
            // saves it that way, and is compared as an edit.
            let edit = self
                .db
                .item(d.id, p)?
                .is_some_and(|i| !i.is_dir && i.local_state != LocalState::Placeholder);
            if !edit {
                self.show_what_was_hidden(d, p)?;
            }
            self.enqueue_reconcile(d.id, p, 0)?;
            return Ok(Outcome::Done);
        }
        // The scan may have got here first, found it gone and taken that
        // for a delete: then it is in Arborclone's Trash. The notice says
        // it was moved, not deleted: it comes out of the Trash, so Empty
        // Trash never deletes from this cloud what was only moved (8a on
        // Drime in the round of 14 Dec, D-081).
        for t in self.db.trash(Some("pending"))? {
            if t.drive_id == d.id && t.path.starts_with(p) {
                self.db.set_trash_status(
                    t.id,
                    "cancelled",
                    Some("moved out of the drive, not deleted: it stays in the cloud"),
                )?;
                for mut r in self
                    .db
                    .subtree(d.id, &t.path)?
                    .into_iter()
                    .chain(self.db.item(d.id, &t.path)?)
                {
                    if r.local_state == LocalState::Trashed {
                        r.local_state = LocalState::Placeholder;
                        self.db.upsert_item(&r)?;
                    }
                }
                self.db.log_activity(
                    Some(d.id),
                    Some(&t.path),
                    "trash",
                    &format!(
                        "{} was moved out of {}, not deleted: taken out of {}",
                        t.path,
                        d.display_name,
                        crate::trash_name()
                    ),
                    false,
                );
            }
        }
        let mut rows = self.db.subtree(d.id, p)?;
        if let Some(it) = self.db.item(d.id, p)? {
            if !rows.iter().any(|r| r.path == it.path) {
                rows.push(it);
            }
        }
        rows.sort_by_key(|r| r.path.depth());
        let mut kept = 0;
        for mut r in rows {
            if r.local_state == LocalState::Trashed {
                continue;
            }
            if r.remote.is_none() {
                // Never in the cloud: it simply lives elsewhere now.
                self.db.delete_item(d.id, &r.path)?;
                continue;
            }
            if !r.is_dir {
                r.local_state = LocalState::Placeholder;
                r.local_base = None;
                r.dirty = false;
                kept += 1;
            }
            // The copy that left took "Always keep on this device" with it.
            r.pinned = false;
            self.db.upsert_item(&r)?;
            if self.status_here(d, &r.path)? == LocalStatus::Absent {
                self.not_seen_yet(d, &r.path)?;
                let parent = r.path.parent().unwrap_or_default();
                if disk_step(|| self.provider.is_populated(d, &parent)) {
                    self.show_here(d, &parent, &[r.meta()])?;
                }
            }
        }
        if kept > 0 || self.db.item(d.id, p)?.is_some() {
            self.db.log_activity(
                Some(d.id),
                Some(p),
                "move",
                &format!(
                    "{p} was moved out of {}; it stays in the cloud and shows here as a placeholder",
                    d.display_name
                ),
                false,
            );
        }
        Ok(Outcome::Done)
    }

    /// `to` in drive `d` arrived from `from` in drive `from_drive`. Files
    /// with content here are uploaded as new files by the usual reconcile;
    /// what was only in the other cloud (placeholders, and folders Windows
    /// never filled) is copied cloud to cloud. Nothing in `d`'s cloud is
    /// ever overwritten: a name that exists there is left to the conflict
    /// rules (keep both).
    pub(crate) async fn copy_in(
        &self,
        d: &Drive,
        to: &RelPath,
        from_drive: DriveId,
        from: &RelPath,
    ) -> Result<Outcome> {
        let src = self.drive(from_drive)?;
        if src.state != DriveState::Connected {
            return self.reconcile_tree(d, to);
        }
        let here = self.status_here(d, to)?;
        if here == LocalStatus::Absent {
            return Ok(Outcome::Done);
        }
        let src_item = self.db.item(src.id, from)?;
        let is_dir = here == LocalStatus::Dir || src_item.as_ref().map(|i| i.is_dir).unwrap_or(false);
        let rows: Vec<Item> = if is_dir {
            // Folders not browsed are not indexed yet: list them all.
            let mut queue = vec![from.clone()];
            while let Some(dir) = queue.pop() {
                self.index_dir(&src, &dir).await?;
                for c in self.db.children(src.id, &dir)? {
                    if c.is_dir {
                        queue.push(c.path.clone());
                    }
                }
            }
            self.db.subtree(src.id, from)?
        } else {
            src_item.into_iter().collect()
        };
        let mut copied = 0;
        for r in rows {
            if r.is_dir || r.unsyncable.is_some() {
                continue;
            }
            if r.remote.is_none() {
                continue;
            }
            let Some(dest) = r.path.rebase(from, to) else { continue };
            let local = self.status_here(d, &dest)?;
            let parent = dest.parent().unwrap_or_default();
            let parent_populated = disk_step(|| self.provider.is_populated(d, &parent));
            // A placeholder, or nothing on disk yet (inside a folder Windows
            // had not filled when it moved).
            let only_in_cloud = matches!(local, LocalStatus::Placeholder | LocalStatus::Absent);
            if !only_in_cloud {
                continue;
            }
            if self.stat_remote(d, &dest).await?.is_some() {
                // Never overwrite: the conflict rules decide (keep both).
                self.enqueue_reconcile(d.id, &dest, 0)?;
                continue;
            }
            self.cloud(&src)
                .copy_to(&r.path, &self.cloud(d), &dest)
                .await
                .map_err(|e| {
                    anyhow!(
                        "copying {} from {} to {}: {e}",
                        r.path,
                        src.display_name,
                        d.display_name
                    )
                })?;
            let m = self
                .stat_remote(d, &dest)
                .await?
                .ok_or_else(|| anyhow!("{dest} is not in {} after copying it", d.display_name))?;
            let it = Item::new_remote(d.id, dest.clone(), m);
            self.db.upsert_item(&it)?;
            if local == LocalStatus::Placeholder || parent_populated {
                self.show_here(d, &parent, &[it.meta()])?;
                disk_step(|| self.provider.refresh_in_sync(d, &dest))?;
            }
            copied += 1;
        }
        if copied > 0 && is_dir {
            // The copied folders are this drive's now: index them, so the
            // folder shows them when Windows asks.
            let mut queue = vec![to.clone()];
            while let Some(dir) = queue.pop() {
                self.index_dir(d, &dir).await?;
                for c in self.db.children(d.id, &dir)? {
                    if c.is_dir {
                        queue.push(c.path.clone());
                    }
                }
            }
        }
        if copied > 0 {
            self.db.log_activity(
                Some(d.id),
                Some(to),
                "move",
                &format!(
                    "Copied {copied} file{} of {from} from {} to {}",
                    if copied == 1 { "" } else { "s" },
                    src.display_name,
                    d.display_name
                ),
                false,
            );
        }
        self.reconcile_tree(d, to)
    }

    /// Queue a reconcile for `p` and everything on disk beneath it.
    fn reconcile_tree(&self, d: &Drive, p: &RelPath) -> Result<Outcome> {
        self.enqueue_reconcile(d.id, p, 0)?;
        for e in disk_step(|| self.provider.scan(d))? {
            if e.path.starts_with(p) && &e.path != p {
                self.enqueue_reconcile(d.id, &e.path, 0)?;
            }
        }
        Ok(Outcome::Done)
    }
}

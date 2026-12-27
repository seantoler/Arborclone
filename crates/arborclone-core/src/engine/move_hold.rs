//! What the engine does while the Arborclone folder is being moved (D-101):
//! nothing new begins, neither on disk nor in a cloud, what is under way
//! finishes, and in the new place everything is put back as the records and
//! the move's list have it, without asking a cloud anything.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};

use anyhow::Result;

use super::apart::disk_step;
use super::progress::TransferState;
use super::Engine;
use crate::moving::Places;
use crate::types::*;

#[derive(Default)]
pub(crate) struct MoveHold {
    on: AtomicBool,
    working: AtomicUsize,
}

/// Something that touches files or a cloud is under way.
pub struct Work<'a>(&'a MoveHold);

impl Drop for Work<'_> {
    fn drop(&mut self) {
        self.0.working.fetch_sub(1, SeqCst);
    }
}

impl Engine {
    /// The folder is about to be moved: from now on nothing new begins.
    /// What is under way finishes; wait for [`Engine::at_rest`].
    pub fn hold_for_move(&self) {
        self.move_hold.on.store(true, SeqCst);
    }

    /// The move is over; what waited goes on.
    pub fn end_move_hold(&self) {
        self.move_hold.on.store(false, SeqCst);
    }

    /// Whether everything waits for a move of the folder.
    pub fn moving(&self) -> bool {
        self.move_hold.on.load(SeqCst)
    }

    /// For anything that acts on files or on a cloud: keep the answer until
    /// it is done. `None` while the folder is being moved: do nothing.
    /// (Counted first and looked at second, so that a move that begins now
    /// either waits for this or is seen by it.)
    pub fn begin_work(&self) -> Option<Work<'_>> {
        self.move_hold.working.fetch_add(1, SeqCst);
        let w = Work(&self.move_hold);
        (!self.moving()).then_some(w)
    }

    /// Nothing is under way: no step, no look at a cloud or at the folder,
    /// and no download that the system asked for.
    pub fn at_rest(&self) -> bool {
        self.move_hold.working.load(SeqCst) == 0
            && !self.transfers.list().iter().any(|t| t.state == TransferState::Running)
    }

    /// A cloud-only file or folder of the list that could not be made again
    /// in another place, because the records do not say where it is in the
    /// cloud: renamed here a moment ago, for one.
    pub fn not_yet_known_in_cloud(&self, places: &Places) -> Result<Option<String>> {
        let mut known = std::collections::HashSet::new();
        for d in self.connected()? {
            for r in self.db.subtree(d.id, &RelPath::root())? {
                if r.path.is_root() || (r.remote.is_some() && !r.dirty && r.local_state != LocalState::Trashed) {
                    known.insert(self.place_key(places, &d, &r.path));
                }
            }
        }
        Ok(places.cloud_only().find(|k| !known.contains(*k)).map(str::to_string))
    }

    fn connected(&self) -> Result<Vec<Drive>> {
        let mut d = self.db.drives()?;
        d.retain(|d| d.state == DriveState::Connected);
        Ok(d)
    }

    fn place_key(&self, places: &Places, d: &Drive, p: &RelPath) -> String {
        let root = self.provider.folder_path();
        let at = self.provider.content_path(d, p);
        places.key(at.strip_prefix(&root).unwrap_or(&at))
    }

    /// The folder is in its new place and connected, with everything still
    /// held. Make the drives' folders as they were: after a move to another
    /// disk (`places`: what was in the old folder), cloud-only files and
    /// folders are put back from the records and the files that were copied
    /// get their marks. Every record, waiting step, Trash entry and mark
    /// stays as it is. Can be done again. What could not be put back is in
    /// the answer; nothing was taken for deleted.
    pub fn settle_after_move(&self, places: Option<&Places>) -> Result<Vec<(DriveId, RelPath)>> {
        let mut missing = Vec::new();
        for d in self.connected()? {
            let there = disk_step(|| self.provider.local_status(&d, &RelPath::root()))? != LocalStatus::Absent;
            let was = places.is_some_and(|p| p.kind(&self.place_key(p, &d, &RelPath::root())).is_some());
            if !there && !was {
                // Its folder was deleted before the switch: disconnected, as always.
                self.drive_root_removed(d.id)?;
                continue;
            }
            disk_step(|| self.provider.register_drive(&d))?;
            if let Some(places) = places {
                self.put_back(&d, places, &mut missing)?;
            }
        }
        Ok(missing)
    }

    fn put_back(&self, d: &Drive, places: &Places, missing: &mut Vec<(DriveId, RelPath)>) -> Result<()> {
        let mut again: BTreeMap<RelPath, Vec<ItemMeta>> = BTreeMap::new();
        for r in self.db.subtree(d.id, &RelPath::root())? {
            if r.path.is_root() || r.local_state == LocalState::Trashed {
                continue;
            }
            // Not in the old folder: deleted here, and its step waits.
            let key = self.place_key(places, d, &r.path);
            let Some(kind) = places.kind(&key) else {
                continue;
            };
            let st = disk_step(|| self.provider.local_status(d, &r.path))?;
            match (kind, st) {
                ("cloud", LocalStatus::Absent) => {
                    let parent = r.path.parent().unwrap_or_default();
                    let mut m = r.meta();
                    if !m.is_dir {
                        m.mtime_ns = places.time_shown(&key, m.size).or(m.mtime_ns);
                    }
                    again.entry(parent).or_default().push(m);
                }
                ("file", LocalStatus::File(fp))
                    if r.local_state == LocalState::Downloaded && r.synced.is_some() && r.local_base == Some(fp) =>
                {
                    self.mark(
                        &r.path,
                        disk_step(|| self.provider.set_state(d, &r.path, LocalState::Downloaded)),
                    );
                }
                ("dir", LocalStatus::Dir) if r.is_dir && r.synced.is_some() => {
                    self.mark(&r.path, disk_step(|| self.provider.mark_dir_synced(d, &r.path)));
                }
                _ => {}
            }
        }
        for (parent, items) in again {
            self.db.note_seen_here(d.id, items.iter().map(|i| &i.path), false)?;
            if let Err(e) = self.show_here(d, &parent, &items) {
                tracing::warn!("{} cloud-only item(s) of {parent} are not back yet: {e:#}", items.len());
            }
            for i in items {
                if disk_step(|| self.provider.local_status(d, &i.path))? == LocalStatus::Absent {
                    missing.push((d.id, i.path));
                }
            }
        }
        Ok(())
    }

    /// Only the look in Explorer: the scan after the move does it again.
    fn mark(&self, p: &RelPath, r: Result<()>) {
        if let Err(e) = r {
            tracing::debug!("the mark of {p}: {e:#}");
        }
    }

    /// Cloud-only items that cannot be put back in the new place: their
    /// records go, so that the scan does not take them for deleted here,
    /// and the next look at the cloud finds them as new ones.
    pub fn forget_until_next_look(&self, items: &[(DriveId, RelPath)]) -> Result<()> {
        for (d, p) in items {
            tracing::warn!("{p} could not be put back as a cloud-only item; the next look at the cloud brings it");
            for r in self.db.subtree(*d, p)? {
                self.db.delete_item(*d, &r.path)?;
            }
        }
        Ok(())
    }

    /// Whether the cloud has the file at `path` of the old folder exactly as
    /// it was here, so that its old copy may be deleted: anything else goes
    /// to the Recycle Bin (the owner's decision 1). When in doubt: no.
    pub fn uploaded_files(&self, places: &Places) -> Result<std::collections::HashMap<String, LocalFingerprint>> {
        let mut out = std::collections::HashMap::new();
        for d in self.connected()? {
            for r in self.db.subtree(d.id, &RelPath::root())? {
                if r.is_dir || r.dirty || r.synced.is_none() || r.local_state != LocalState::Downloaded {
                    continue;
                }
                if let Some(fp) = r.local_base {
                    out.insert(self.place_key(places, &d, &r.path), fp);
                }
            }
        }
        Ok(out)
    }
}

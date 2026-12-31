//! Where the item of an activity row is now (the feel batch, D-136): still
//! there, waiting in the Trash, or gone, with when it was deleted if that is
//! known. The panel asks with every reading of its lists, so this reads the
//! records only, never the disk or a cloud.

use std::collections::{HashMap, HashSet};

use anyhow::Result;
use serde::Serialize;

use super::Engine;
use crate::db::Activity;
use crate::types::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum NowAt {
    /// In the drive, on this computer or cloud only.
    Here,
    /// In the Trash, itself or with a folder above it: the entry's id.
    Trash { trash_id: i64, deleted_at: i64 },
    /// Neither. `deleted_at`: when it was deleted, if a row says so; a
    /// renamed file is gone under its old name without having been deleted.
    Gone { deleted_at: Option<i64> },
}

impl Engine {
    /// One answer for each row. None where nothing can be said: the drive is
    /// not connected, the row is about no item, or something is still to be
    /// done with it (a new file that was not uploaded is in no record yet).
    pub fn now_at(&self, rows: &[Activity]) -> Result<Vec<Option<NowAt>>> {
        let connected: HashSet<DriveId> = self
            .db
            .drives()?
            .into_iter()
            .filter(|d| d.state == DriveState::Connected)
            .map(|d| d.id)
            .collect();
        let trash = self.trash_list()?;
        let mut busy: HashMap<DriveId, HashSet<RelPath>> = HashMap::new();
        let mut deleted: HashMap<DriveId, HashMap<String, i64>> = HashMap::new();
        let mut known: HashMap<(DriveId, RelPath), Option<LocalState>> = HashMap::new();
        let mut out = Vec::with_capacity(rows.len());
        for a in rows {
            let path = a.path.as_deref().and_then(RelPath::new).filter(|p| !p.is_root());
            let (Some(drive), Some(path)) = (a.drive_id.filter(|d| connected.contains(d)), path) else {
                out.push(None);
                continue;
            };
            let state = match known.get(&(drive, path.clone())) {
                Some(s) => *s,
                None => {
                    let s = self.db.item(drive, &path)?.map(|i| i.local_state);
                    known.insert((drive, path.clone()), s);
                    s
                }
            };
            if state.is_some_and(|s| s != LocalState::Trashed) {
                out.push(Some(NowAt::Here));
                continue;
            }
            let entry = trash
                .iter()
                .filter(|t| t.drive_id == drive && path.starts_with(&t.path))
                .max_by_key(|t| t.deleted_at);
            if let Some(t) = entry {
                out.push(Some(NowAt::Trash {
                    trash_id: t.id,
                    deleted_at: t.deleted_at,
                }));
                continue;
            }
            if let std::collections::hash_map::Entry::Vacant(v) = busy.entry(drive) {
                let waiting = self.db.ops_for(drive)?.into_iter().map(|o| o.path);
                let failed = self
                    .failed_steps()?
                    .into_iter()
                    .filter(|o| o.drive_id == drive)
                    .map(|o| o.path);
                v.insert(waiting.chain(failed).collect());
            }
            if state.is_some() || busy[&drive].contains(&path) {
                out.push(None);
                continue;
            }
            if let std::collections::hash_map::Entry::Vacant(v) = deleted.entry(drive) {
                v.insert(self.db.deletions(drive)?);
            }
            // Its own deletion, or that of a folder above it, after this row.
            let mut at = Some(path);
            let mut when = None;
            while let Some(p) = at.filter(|p| !p.is_root()) {
                when = when.max(deleted[&drive].get(p.as_str()).copied().filter(|t| *t >= a.at));
                at = p.parent();
            }
            out.push(Some(NowAt::Gone { deleted_at: when }));
        }
        Ok(out)
    }
}

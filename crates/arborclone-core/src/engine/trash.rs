//! The delete queue (PLAN.md §4.6). A local delete never reaches the
//! cloud until the user empties the trash; entries can be restored.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
use arborclone_rclone::ListOpts;
use serde::{Deserialize, Serialize};

use super::sync::{Outcome, Want};
use super::Engine;
use crate::compare::{remote_meta, Verdict};
use crate::db::{TrashEntry, TrashSnapshot};
use crate::types::*;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrashSummary {
    pub count: usize,
    pub total_size: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmptyReport {
    /// Paths deleted from the cloud.
    pub deleted: Vec<String>,
    /// Paths that changed in the cloud after the local delete: kept and restored.
    pub restored: Vec<String>,
}

/// How often a request to empty the Trash looks whether it is done.
const EMPTYING_LOOK: Duration = Duration::from_millis(50);

/// How long before a folder was seen to be gone it can have been gone
/// already, for what came into it in the cloud in between (D-133).
const LATE_MS: i64 = 10 * 60 * 1000;

impl Engine {
    /// Rule: local delete of a synced item → trash row; nothing is sent.
    pub(crate) fn trash_local_delete(&self, d: &Drive, it: &crate::db::Item) -> Result<()> {
        if self.db.pending_trash_covering(d.id, &it.path)?.is_some() {
            return Ok(());
        }
        // Asked again right before it is recorded: the cloud was asked since
        // the file was looked at, and that can take seconds. Fails while
        // the drive's folder or the whole folder is missing (D-092).
        if self.status_here(d, &it.path)? != LocalStatus::Absent {
            self.enqueue_reconcile(d.id, &it.path, self.settings.debounce_ms)?;
            return Ok(());
        }
        if self.renamed_not_deleted(d, it)? {
            return Ok(());
        }
        let mut items = Vec::new();
        let mut downloaded = Vec::new();
        let mut size = 0;
        // Those that go with this delete: what is in the Trash already went
        // with its own.
        let mut files = 0;
        let subtree = if it.is_dir {
            self.db.subtree(d.id, &it.path)?
        } else {
            vec![it.clone()]
        };
        let mut rows = subtree;
        if it.is_dir && !rows.iter().any(|r| r.path == it.path) {
            rows.push(it.clone());
        }
        let now = self.now();
        let gone_at = self.db.gone_at(d.id, &it.path)?.unwrap_or(now);
        // What came into it in the cloud when it was gone here already was
        // deleted by nobody (D-133): it stays out, and is looked at below.
        let late = if it.is_dir {
            self.db.came_late(d.id, &it.path, gone_at - LATE_MS)?
        } else {
            Default::default()
        };
        for mut r in rows {
            if late.contains(&r.path) && r.local_state != LocalState::Trashed {
                continue;
            }
            if let Some(m) = r.remote.clone().or_else(|| r.synced.clone()) {
                if !m.is_dir {
                    size += m.size.max(0);
                    files += i64::from(r.local_state != LocalState::Trashed);
                }
                items.push((r.path.clone(), m));
            }
            if !r.is_dir && r.local_state == LocalState::Downloaded && r.synced.is_some() {
                if let Some(fp) = r.local_base {
                    downloaded.push((r.path.clone(), fp));
                }
            }
            r.local_state = LocalState::Trashed;
            self.db.upsert_item(&r)?;
        }
        // Any queued work for the deleted paths is moot.
        let entry = TrashEntry {
            id: 0,
            drive_id: d.id,
            path: it.path.clone(),
            is_dir: it.is_dir,
            size,
            deleted_at: now,
            snapshot: TrashSnapshot { items, downloaded },
            status: "pending".into(),
            note: None,
        };
        self.db.insert_deleted(
            &entry,
            gone_at,
            files,
            now,
            (super::mass_delete::MANY_FILES, super::mass_delete::WITHIN_MS),
        )?;
        self.db.log_activity(
            Some(d.id),
            Some(&it.path),
            "trash",
            &format!(
                "{} moved to {trash} (still in the cloud until you empty {trash})",
                it.path,
                trash = crate::trash_name()
            ),
            false,
        );
        if it.is_dir {
            // Those, and what was put on record only just now, are new files
            // in the cloud: the folder comes back with them.
            for r in self.db.subtree(d.id, &it.path)? {
                if r.local_state != LocalState::Trashed {
                    self.db.note_came_late(d.id, &r.path, None)?;
                    self.enqueue_reconcile(d.id, &r.path, 0)?;
                }
            }
        }
        Ok(())
    }

    /// Whether `it` is missing because of a rename made here: of itself, of
    /// a folder above it, or, for a folder, of something in it. Then it is
    /// no delete (D-127). While the rename waits or runs, the look at it is
    /// put off. One that failed for good left the item in the cloud under
    /// the old name: it is shown there again, once; deleted after that, it
    /// is deleted.
    fn renamed_not_deleted(&self, d: &Drive, it: &crate::db::Item) -> Result<bool> {
        let from = |o: &crate::db::Op| {
            let f = o.payload.get("from").and_then(|f| f.as_str()).and_then(RelPath::new)?;
            (it.path.starts_with(&f) || (it.is_dir && f.starts_with(&it.path))).then_some(f)
        };
        if self
            .db
            .ops_for(d.id)?
            .iter()
            .any(|o| o.kind == "move" && from(o).is_some())
        {
            self.requeue_delete(d, &it.path)?;
            return Ok(true);
        }
        let mut shown = false;
        for o in self.db.ops(Some("failed"))? {
            if o.kind != "move" || o.drive_id != d.id || o.payload.get("shown_again").is_some() {
                continue;
            }
            let Some(f) = from(&o) else { continue };
            tracing::info!(
                "{f} could not be renamed to {} in the cloud; showing it as cloud-only",
                o.path
            );
            self.show_what_was_hidden(d, &f)?;
            let mut payload = o.payload.clone();
            payload["shown_again"] = true.into();
            self.db.redirect_op(o.id, &o.path, &payload)?;
            shown = true;
        }
        if shown {
            // The folder is here again with that in it. What else was in it
            // is looked at on its own.
            for r in self.db.subtree(d.id, &it.path)? {
                if r.local_state != LocalState::Trashed && self.status_here(d, &r.path)? == LocalStatus::Absent {
                    self.requeue_delete(d, &r.path)?;
                }
            }
        }
        Ok(shown)
    }

    fn requeue_delete(&self, d: &Drive, p: &RelPath) -> Result<()> {
        let gone_at = self.db.gone_at(d.id, p)?;
        self.enqueue_reconcile(d.id, p, self.settings.debounce_ms)?;
        if let Some(at) = gone_at {
            self.db.note_gone(d.id, p, at, false)?;
        }
        Ok(())
    }

    /// Reconcile a path covered by a pending trash entry: rule 8.
    pub(crate) async fn reconcile_trashed(&self, d: &Drive, p: &RelPath, t: &TrashEntry) -> Result<Outcome> {
        let snap: HashMap<&RelPath, &RemoteMeta> = t.snapshot.items.iter().map(|(p, m)| (p, m)).collect();
        let Some(before) = snap.get(p) else {
            // A new remote item inside a trashed folder: the folder changed.
            if self.stat_remote(d, p).await?.is_some() {
                self.restore_trash(t.id, Some("new files appeared in the cloud after you deleted it"))?;
            }
            return Ok(Outcome::Done);
        };
        let now = self.stat_remote(d, p).await?;
        match now {
            None => {
                // Gone in the cloud too: nothing left to delete for this item.
                if &t.path == p {
                    self.db
                        .set_trash_status(t.id, "gone", Some("deleted in the cloud as well"))?;
                    self.db.delete_subtree(d.id, p)?;
                }
                Ok(Outcome::Done)
            }
            Some(r) if !self.deleted_version_still_there(d, p, before, &r).await? => {
                self.restore_trash(t.id, Some("it changed in the cloud after you deleted it"))?;
                self.db.log_activity(
                    Some(d.id),
                    Some(p),
                    "trash",
                    &format!("{} was restored: it changed in the cloud after you deleted it", t.path),
                    true,
                );
                Ok(Outcome::Done)
            }
            Some(_) => Ok(Outcome::Done),
        }
    }

    /// Whether the cloud's copy `now` of a file deleted here is still the
    /// version that was deleted (`before`). A new time on the same ID and
    /// size (Drime) is settled by the content: an edit made in the
    /// website's editor after the delete must never be deleted (rule 8),
    /// and a file the service only restamped is deleted as asked.
    async fn deleted_version_still_there(
        &self,
        d: &Drive,
        p: &RelPath,
        before: &RemoteMeta,
        now: &RemoteMeta,
    ) -> Result<bool> {
        Ok(match self.rules(d).compare(before, now) {
            Verdict::Same => true,
            Verdict::Changed => false,
            Verdict::Restamped => match self.db.item(d.id, p)? {
                Some(it) => self.synced_content_still_there(d, p, &it, None, now).await?.is_some(),
                None => false,
            },
        })
    }

    /// Pending entries of connected drives. Those of a disconnected drive
    /// wait for it to come back (item 12): it cannot be emptied meanwhile.
    pub fn trash_list(&self) -> Result<Vec<TrashEntry>> {
        let connected: std::collections::HashSet<DriveId> = self
            .db
            .drives()?
            .into_iter()
            .filter(|d| d.state == DriveState::Connected)
            .map(|d| d.id)
            .collect();
        Ok(self
            .db
            .trash(Some("pending"))?
            .into_iter()
            .filter(|t| connected.contains(&t.drive_id))
            .collect())
    }

    pub fn trash_summary(&self) -> Result<TrashSummary> {
        let t = self.trash_list()?;
        Ok(TrashSummary {
            count: t.len(),
            total_size: t.iter().map(|e| e.size).sum(),
        })
    }

    /// Put a trashed item back. No remote calls here: everything comes back
    /// as placeholders at once. When the user restores (`note` is None),
    /// files that were downloaded are queued to come back downloaded,
    /// from the OS's deleted copy when it still matches, else from the
    /// cloud (`recover` ops, D-032). Restores the engine makes itself (rule 8)
    /// leave them as placeholders.
    pub fn restore_trash(&self, id: i64, note: Option<&str>) -> Result<()> {
        let t = self.db.trash_entry(id)?.ok_or_else(|| anyhow!("no trash entry {id}"))?;
        if t.status != "pending" {
            return Ok(());
        }
        self.require_folder()?;
        let d = self.drive(t.drive_id)?;
        if note.is_none() {
            self.trash_folder_just_deleted_above(&d, &t.path)?;
        }
        self.open_folders_above(&d, &t.path)?;
        let rows = self.db.subtree(d.id, &t.path)?;
        let mut rows: Vec<_> = rows;
        if let Some(it) = self.db.item(d.id, &t.path)? {
            if !rows.iter().any(|r| r.path == it.path) {
                rows.push(it);
            }
        }
        // What was deleted on its own before the folder was has a row of its
        // own in the Trash, and stays there.
        let own = if t.is_dir {
            self.db.pending_trash_beneath(d.id, &t.path)?
        } else {
            Vec::new()
        };
        rows.retain(|r| !own.iter().any(|o| r.path.starts_with(o)));
        rows.sort_by_key(|r| r.path.depth());
        // A folder above it was deleted a moment ago and can't go to the
        // Trash yet, because a rename of something in it waits. What the user
        // takes out now is deleted by nobody: it doesn't go along then, and
        // the folder comes back with it (D-141).
        let waits = note.is_none() && self.deleted_folder_above(&d, &t.path)?.is_some();
        for mut r in rows {
            r.local_state = LocalState::Placeholder;
            r.local_base = None;
            self.db.upsert_item(&r)?;
            if waits {
                self.db.note_came_late(d.id, &r.path, Some(self.now()))?;
            }
            let parent = r.path.parent().unwrap_or_default();
            if self.provider.is_populated(&d, &parent) {
                self.show_here(&d, &parent, &[r.meta()])?;
            }
            if !r.is_dir && (r.pinned || self.pinned(d.id, &r.path)?) {
                self.db
                    .enqueue_op("hydrate", d.id, &r.path, &serde_json::json!({}), self.now())?;
            } else if note.is_none() {
                if let Some((_, fp)) = t.snapshot.downloaded.iter().find(|(p, _)| p == &r.path) {
                    self.db.enqueue_op(
                        "recover",
                        d.id,
                        &r.path,
                        &serde_json::json!({ "size": fp.size, "mtime_ns": fp.mtime_ns }),
                        self.now(),
                    )?;
                }
            }
        }
        self.db
            .set_trash_status(id, if note.is_some() { "cancelled" } else { "restored" }, note)?;
        Ok(())
    }

    /// The user takes `path` out of the Trash right after deleting a folder
    /// it is in, whose own step has not run yet. The folder goes to the Trash
    /// first, so that `path` comes back out of it; its step would otherwise
    /// take `path` along to the Trash again (found by the property test,
    /// D-121).
    fn trash_folder_just_deleted_above(&self, d: &Drive, path: &RelPath) -> Result<()> {
        let Some(f) = self.deleted_folder_above(d, path)? else {
            return Ok(());
        };
        // Not deleted, but on its way to another name or place.
        if self.pending_move_involving(d.id, &f)? || self.pending_move_out_covering(d.id, &f)? {
            return Ok(());
        }
        match self.db.item(d.id, &f)? {
            Some(it) if it.is_dir && it.remote.is_some() => self.trash_local_delete(d, &it),
            _ => Ok(()),
        }
    }

    /// `path` comes back out of folders that were deleted after it and are
    /// in the Trash themselves. Emptying such a folder would delete `path`
    /// from the cloud after all, so the folder comes back too, and what
    /// else went with it stays in the Trash as entries of its own.
    pub(crate) fn open_folders_above(&self, d: &Drive, path: &RelPath) -> Result<()> {
        for f in self.db.pending_trash_above(d.id, path)? {
            let own = self.db.pending_trash_beneath(d.id, &f.path)?;
            // The folders from this one down to `path`, or to the next one
            // with an entry of its own.
            let mut open = Vec::new();
            let mut above = path.parent();
            while let Some(a) = above.filter(|a| a.starts_with(&f.path)) {
                above = a.parent();
                open.push(a);
            }
            open.reverse();
            if let Some(n) = open.iter().position(|a| own.contains(a)) {
                open.truncate(n);
            }
            let mut parts = Vec::new();
            // By what the entry lists, not by the records: a folder between
            // can have none yet, and what is in it would be nowhere (found
            // by the property test, D-121).
            let within = |p: &RelPath| own.iter().any(|o| p.starts_with(o));
            let mut tops: Vec<_> = f.snapshot.items.iter().collect();
            tops.sort_by_key(|(p, _)| p.depth());
            let mut dirs: Vec<&RelPath> = Vec::new();
            for one in tops {
                let (top, is_dir) = (&one.0, one.1.is_dir);
                let covered = dirs.iter().any(|t| top.starts_with(t));
                if covered || within(top) || open.contains(top) || top.starts_with(path) {
                    continue;
                }
                if self.db.item(d.id, top)?.is_none() {
                    continue;
                }
                let items: Vec<_> = if is_dir {
                    dirs.push(top);
                    let all = f.snapshot.items.iter();
                    all.filter(|(p, _)| p.starts_with(top)).cloned().collect()
                } else {
                    vec![one.clone()]
                };
                let files = items.iter().filter(|(p, m)| !m.is_dir && !within(p)).count() as i64;
                parts.push((
                    TrashEntry {
                        id: 0,
                        drive_id: d.id,
                        path: top.clone(),
                        is_dir,
                        size: items
                            .iter()
                            .filter(|(_, m)| !m.is_dir)
                            .map(|(_, m)| m.size.max(0))
                            .sum(),
                        deleted_at: f.deleted_at,
                        snapshot: TrashSnapshot {
                            items,
                            downloaded: f
                                .snapshot
                                .downloaded
                                .iter()
                                .filter(|(p, _)| p.starts_with(top))
                                .cloned()
                                .collect(),
                        },
                        status: "pending".into(),
                        note: None,
                    },
                    files,
                ));
            }
            for folder in &open {
                let Some(mut it) = self.db.item(d.id, folder)? else {
                    continue;
                };
                it.local_state = LocalState::Placeholder;
                self.db.upsert_item(&it)?;
                let parent = folder.parent().unwrap_or_default();
                if self.provider.is_populated(d, &parent) {
                    self.show_here(d, &parent, &[it.meta()])?;
                }
            }
            self.db.split_trash(f.id, &parts)?;
        }
        Ok(())
    }

    pub fn restore_all(&self) -> Result<usize> {
        // Folders before what is in them, so none has to be split.
        let mut all = self.trash_list()?;
        all.sort_by_key(|t| t.path.depth());
        for t in &all {
            self.restore_trash(t.id, None)?;
        }
        Ok(all.len())
    }

    /// Queue every pending entry for deletion from the cloud. The ops are
    /// journaled so a crash mid-way resumes.
    pub fn request_empty_trash(&self) -> Result<TrashSummary> {
        self.request_empty_trash_of(None)
    }

    /// The entries `ids` names, all of which must be waiting in the Trash
    /// of a connected drive: "delete selected" never reaches an entry by
    /// an ID that was restored or deleted meanwhile, and an empty
    /// selection is not "everything" (T2 of the 7 Dec retest).
    pub fn trash_selection(&self, ids: &[i64]) -> Result<Vec<TrashEntry>> {
        if ids.is_empty() {
            anyhow::bail!("nothing is selected");
        }
        let all = self.trash_list()?;
        let chosen: Vec<TrashEntry> = all.into_iter().filter(|t| ids.contains(&t.id)).collect();
        let unique: std::collections::HashSet<i64> = ids.iter().copied().collect();
        if chosen.len() != unique.len() {
            anyhow::bail!(
                "{} of the selected item(s) are no longer in {}; nothing was deleted",
                unique.len() - chosen.len(),
                crate::trash_name()
            );
        }
        Ok(chosen)
    }

    /// Queue the entries `ids` names (see [`Self::trash_selection`]), or
    /// every pending entry, for deletion from the cloud.
    pub fn request_empty_trash_of(&self, ids: Option<&[i64]>) -> Result<TrashSummary> {
        // Never while the folder is missing: what is in the Trash cannot
        // be checked against it (D-092).
        self.require_folder()?;
        let entries = match ids {
            Some(ids) => self.trash_selection(ids)?,
            None => self.trash_list()?,
        };
        let s = TrashSummary {
            count: entries.len(),
            total_size: entries.iter().map(|e| e.size).sum(),
        };
        for t in entries {
            self.db.enqueue_op(
                "empty_trash",
                t.drive_id,
                &t.path,
                &serde_json::json!({ "trash_id": t.id }),
                self.now(),
            )?;
        }
        Ok(s)
    }

    /// Run the deletions queued for the entries `ids`, and wait until each
    /// has finished or failed, also those the service's own worker holds
    /// already; at most for `limit`. `false`: some still go on. The
    /// deletions run beside this call, and none is cut off when it ends.
    pub async fn finish_emptying(self: &Arc<Self>, ids: &[i64], limit: Duration) -> Result<bool> {
        let until = Instant::now() + limit;
        let (engine, of) = (self.clone(), ids.to_vec());
        tokio::spawn(async move {
            loop {
                if let Err(e) = engine.run_until_idle(false, 10_000).await {
                    tracing::warn!("emptying the trash: {e:#}");
                }
                if Instant::now() >= until || engine.being_emptied(&of).unwrap_or(0) == 0 {
                    break;
                }
                tokio::time::sleep(EMPTYING_LOOK).await;
            }
        });
        loop {
            if self.being_emptied(ids)? == 0 {
                return Ok(true);
            }
            if Instant::now() >= until {
                return Ok(false);
            }
            tokio::time::sleep(EMPTYING_LOOK).await;
        }
    }

    /// For how many of these the deletion runs, or can run now. One that
    /// failed, that waits for its next try, or whose drive is paused is not
    /// waited for.
    pub(crate) fn being_emptied(&self, ids: &[i64]) -> Result<usize> {
        let mut busy = std::collections::HashSet::new();
        let mut can_run = Vec::new();
        for o in self.db.ops(None)? {
            if o.kind != "empty_trash" {
                continue;
            }
            let Some(id) = o.payload.get("trash_id").and_then(|v| v.as_i64()) else {
                continue;
            };
            if !ids.contains(&id) {
                continue;
            }
            match o.state.as_str() {
                "running" => {
                    busy.insert(id);
                }
                "pending" if o.not_before <= self.now() => can_run.push((id, o.drive_id)),
                _ => {}
            }
        }
        if can_run.is_empty() || self.moving() || !self.folder_there() {
            return Ok(busy.len());
        }
        let drives: Vec<DriveId> = self
            .db
            .drives()?
            .into_iter()
            .filter(|d| !d.paused && d.state == DriveState::Connected && d.attention.is_none())
            .map(|d| d.id)
            .collect();
        // (A second step for an entry that is gone already has nothing to do.)
        let waiting: Vec<i64> = self.trash_list()?.iter().map(|t| t.id).collect();
        busy.extend(
            can_run
                .iter()
                .filter(|(id, d)| drives.contains(d) && waiting.contains(id))
                .map(|(id, _)| *id),
        );
        Ok(busy.len())
    }

    /// Emptying the Trash is the one thing that deletes from the cloud, so
    /// every item it deletes is in the log and in Recent activity (F7 of the
    /// 5 Dec retest: a file was deleted from OneDrive with no line for it).
    fn log_emptied(&self, d: &Drive, p: &RelPath, is_dir: bool) {
        tracing::info!(
            "emptied from the trash: deleted {} {p} from the cloud ({})",
            if is_dir { "the folder" } else { "the file" },
            d.display_name
        );
        self.db.log_activity_with(
            Some(d.id),
            Some(p),
            "trash",
            &format!(
                "Deleted {p}{} from the cloud (emptied from {})",
                if is_dir { " and everything in it" } else { "" },
                crate::trash_name()
            ),
            Some("Most cloud services keep deleted files in their own trash for a while; look there if this was a mistake."),
            false,
        );
    }

    /// Delete one trash entry from the cloud. Uses the provider's trash
    /// (no hard-delete flags). Anything that changed since the local delete
    /// is kept and restored instead.
    pub async fn empty_trash_entry(&self, id: i64) -> Result<EmptyReport> {
        let mut report = EmptyReport::default();
        let Some(t) = self.db.trash_entry(id)? else {
            return Ok(report);
        };
        if t.status != "pending" {
            return Ok(report);
        }
        self.require_folder()?;
        let d = self.drive(t.drive_id)?;
        let snap: HashMap<RelPath, RemoteMeta> = t.snapshot.items.iter().cloned().collect();
        if !t.is_dir {
            let Some(before) = snap.get(&t.path) else {
                self.db.set_trash_status(id, "gone", None)?;
                return Ok(report);
            };
            match self.stat_remote(&d, &t.path).await? {
                None => {
                    self.db
                        .set_trash_status(id, "gone", Some("already gone from the cloud"))?;
                }
                Some(r) if self.deleted_version_still_there(&d, &t.path, before, &r).await? => {
                    match self.cloud(&d).deletefile(&t.path).await {
                        Ok(()) => {}
                        Err(e) if e.is_not_found() => {}
                        Err(e) => return Err(e.into()),
                    }
                    report.deleted.push(t.path.to_string());
                    self.db.set_trash_status(id, "emptied", None)?;
                    self.log_emptied(&d, &t.path, false);
                }
                Some(_) => {
                    self.restore_trash(id, Some("it changed in the cloud after you deleted it"))?;
                    report.restored.push(t.path.to_string());
                }
            }
            self.finish_trash_rows(&d, &t)?;
            return Ok(report);
        }
        // A folder: compare everything under it with the snapshot.
        let listing = match self
            .cloud(&d)
            .list(
                &t.path,
                &ListOpts {
                    recurse: true,
                    hash_types: d.hash_type.iter().cloned().collect(),
                    ..Default::default()
                },
            )
            .await
        {
            Ok(l) => l,
            Err(e) if e.is_not_found() => {
                self.db
                    .set_trash_status(id, "gone", Some("already gone from the cloud"))?;
                self.finish_trash_rows(&d, &t)?;
                return Ok(report);
            }
            Err(e) => return Err(e.into()),
        };
        let mut unchanged = Vec::new();
        let mut changed = Vec::new();
        for e in &listing {
            if e.is_dir {
                continue;
            }
            let root = d.root_path.trim_matches('/');
            let rel = if root.is_empty() {
                e.path.as_str()
            } else {
                e.path.strip_prefix(root).unwrap_or(&e.path).trim_start_matches('/')
            };
            let Some(rel) = RelPath::new(rel) else { continue };
            let now = remote_meta(e, d.hash_type.as_deref());
            match snap.get(&rel) {
                Some(b) if self.deleted_version_still_there(&d, &rel, b, &now).await? => unchanged.push(rel),
                _ => changed.push(rel),
            }
        }
        if changed.is_empty() {
            self.cloud(&d).purge(&t.path).await?;
            report.deleted.push(t.path.to_string());
            self.db.set_trash_status(id, "emptied", None)?;
            self.log_emptied(&d, &t.path, true);
            self.finish_trash_rows(&d, &t)?;
            return Ok(report);
        }
        // Delete only what is exactly as it was; keep the rest.
        for p in &unchanged {
            match self.cloud(&d).deletefile(p).await {
                Ok(()) => {}
                Err(e) if e.is_not_found() => {}
                Err(e) => return Err(e.into()),
            }
            self.db.delete_item(d.id, p)?;
            report.deleted.push(p.to_string());
        }
        for p in &changed {
            report.restored.push(p.to_string());
        }
        self.restore_trash(
            id,
            Some("some files changed in the cloud after you deleted the folder; those were kept"),
        )?;
        // Restored rows for deleted files must not come back.
        for p in &unchanged {
            if self.status_here(&d, p)? != LocalStatus::Absent {
                self.provider.remove_local(&d, p)?;
            }
            self.db.delete_item(d.id, p)?;
        }
        self.db.log_activity(
            Some(d.id),
            Some(&t.path),
            "trash",
            &format!(
                "Emptied part of {}; {} item(s) changed in the cloud and were kept",
                t.path,
                changed.len()
            ),
            true,
        );
        Ok(report)
    }

    /// A restored file that was downloaded when it was deleted (D-032):
    /// bring it back downloaded. If the cloud copy is unchanged since the
    /// last sync and the OS still holds the deleted copy (same size and
    /// time, and the same hash where the service has one), move that copy
    /// back; otherwise download it.
    pub(crate) async fn recover_restored(&self, d: &Drive, p: &RelPath, fp: LocalFingerprint) -> Result<Outcome> {
        let Some(it) = self.db.item(d.id, p)? else {
            return Ok(Outcome::Done);
        };
        if it.is_dir
            || it.local_state != LocalState::Placeholder
            || self.status_here(d, p)? != LocalStatus::Placeholder
            || self.db.pending_trash_covering(d.id, p)?.is_some()
        {
            // Changed again since the restore: normal sync takes over.
            return Ok(Outcome::Done);
        }
        let Some(now) = self.stat_remote(d, p).await? else {
            return Ok(Outcome::Done);
        };
        let unchanged = it.synced.as_ref().map(|s| self.rules(d).same(s, &now)).unwrap_or(false);
        if unchanged {
            if let Some(copy) = self.provider.find_deleted_copy(d, p, &fp)? {
                if self.deleted_copy_matches(d, &copy.content, &now).await {
                    let (dir, name) = self.stage_path(d)?;
                    let staged = dir.join(name);
                    self.provider.take_deleted_copy(&copy, &staged)?;
                    let mut meta_item = it.clone();
                    meta_item.remote = Some(now.clone());
                    match self
                        .provider
                        .commit_download(d, p, &staged, &meta_item.meta(), LocalStatus::Placeholder)
                    {
                        Ok(new_fp) => {
                            let mut it = it;
                            it.remote = Some(now.clone());
                            it.synced = Some(now);
                            it.local_base = Some(new_fp);
                            it.local_state = LocalState::Downloaded;
                            it.dirty = false;
                            self.db.upsert_item(&it)?;
                            self.db.log_activity(
                                Some(d.id),
                                Some(p),
                                "trash",
                                &format!("Restored {p} from {}", crate::system_bin_name()),
                                false,
                            );
                            return Ok(Outcome::Done);
                        }
                        Err(e) => {
                            // Never lose the copy just taken back: keep it with
                            // the recovered files, then download as usual.
                            let keep = self.recovered_dir.join(&d.display_name).join(p.as_str());
                            if let Some(parent) = keep.parent() {
                                std::fs::create_dir_all(parent)?;
                            }
                            std::fs::rename(&staged, &keep).or_else(|_| std::fs::copy(&staged, &keep).map(|_| ()))?;
                            let _ = std::fs::remove_file(&staged);
                            self.db.log_activity(
                                Some(d.id),
                                Some(p),
                                "trash",
                                &format!(
                                    "Could not put {p} back from {bin} ({e}); kept it in {} and downloading it",
                                    keep.display(),
                                    bin = crate::system_bin_name()
                                ),
                                true,
                            );
                        }
                    }
                }
            }
        }
        self.reconcile(d, p, Want::Download).await
    }

    /// Whether a deleted copy is the cloud version `now`: same size, and
    /// the same hash when the drive compares hashes. Any doubt: no.
    async fn deleted_copy_matches(&self, d: &Drive, content: &std::path::Path, now: &RemoteMeta) -> bool {
        let Ok(m) = std::fs::metadata(content) else {
            return false;
        };
        if now.size >= 0 && m.len() as i64 != now.size {
            return false;
        }
        let (Some(ht), Some(want)) = (&d.hash_type, &now.hash) else {
            return true;
        };
        let (Some(dir), Some(name)) = (content.parent(), content.file_name()) else {
            return false;
        };
        match self
            .api
            .hashsum_file(
                &crate::names::rclone_local_path(&dir.display().to_string()),
                &crate::names::rclone_local_path(&name.to_string_lossy()),
                ht,
            )
            .await
        {
            Ok(Some(h)) => h.eq_ignore_ascii_case(want),
            _ => false,
        }
    }

    fn finish_trash_rows(&self, d: &Drive, t: &TrashEntry) -> Result<()> {
        // Rows stay only if the entry was restored.
        let st = self.db.trash_entry(t.id)?.map(|e| e.status).unwrap_or_default();
        if st == "emptied" || st == "gone" {
            self.db.delete_subtree(d.id, &t.path)?;
        }
        Ok(())
    }
}

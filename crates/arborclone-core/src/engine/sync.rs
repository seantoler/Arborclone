//! Reconciliation: for one path, compare the last-synced baseline, the
//! local file and the remote object, and act per the conflict table in
//! PLAN.md §5. Every decision is re-derived from current state, so a
//! reconcile is idempotent and safe to repeat after a crash.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{anyhow, Context, Result};
use arborclone_rclone::{ContentTag, ListOpts, RcloneError};

use super::apart::disk_step;
use super::index::RemoteChange;
use super::Engine;
use crate::compare::{remote_meta, Verdict, VersionRules};
use crate::conflict::conflict_path;
use crate::db::Item;
use crate::types::*;

/// What a step decided besides success.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Done,
    /// Try again later without counting it as a failure (file open, ...).
    Defer {
        ms: i64,
        why: String,
    },
}

static STAGING_SEQ: AtomicU64 = AtomicU64::new(0);

/// Why a reconcile was asked for: decides whether a placeholder is downloaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Want {
    /// Keep the current local state (download only if pinned).
    Sync,
    /// The user opened the placeholder or asked to save it.
    Download,
}

/// What shows that the cloud still holds the content last synced.
pub(crate) struct Kept {
    /// Its digest, where the content was read.
    pub sum: Option<String>,
    /// The service's name for it, where the service gave one.
    pub tag: Option<String>,
}

impl Engine {
    pub(crate) fn rules(&self, d: &Drive) -> VersionRules {
        VersionRules::for_drive(d)
    }

    pub(crate) async fn stat_remote(&self, d: &Drive, p: &RelPath) -> Result<Option<RemoteMeta>> {
        let opts = ListOpts {
            hash_types: d.hash_type.iter().cloned().collect(),
            ..Default::default()
        };
        let found = match self.cloud(d).stat(p, &opts).await {
            Ok(found) => found.map(|e| remote_meta(&e, d.hash_type.as_deref())),
            Err(e) if self.folder_is_gone(d, p, &e).await => None,
            Err(e) => return Err(e.into()),
        };
        // Nothing there, on a drive showing one folder: make sure the folder
        // itself still exists before anything reads this as a delete (rule
        // 6 would remove the local copy) or uploads into a folder the user
        // removed (D-034).
        if found.is_none() && d.is_folder_drive() && !self.check_root(d.id).await? {
            anyhow::bail!(
                "the folder {} of {} is gone from the cloud; the drive is on hold",
                d.root_path,
                d.display_name
            );
        }
        Ok(found)
    }

    /// Whether a failed question about `p` is explained by a folder above
    /// it no longer existing. OneDrive answers a question about a path in
    /// a deleted folder with an error, not with "not there" (HTTP 500,
    /// "couldn't list files: itemNotFound"; the 8 Dec retest, D-051): the
    /// step failed fifty times and rule 6 never ran. The wording is not
    /// trusted: the folders above are asked about, nearest first, and only
    /// a plain "not there" for one of them makes `p` gone. Errors that say
    /// nothing about the file (no network, slow down, signed out) are
    /// never read this way.
    pub(crate) async fn folder_is_gone(&self, d: &Drive, p: &RelPath, e: &super::cloud::CloudError) -> bool {
        if e.kind() != Some(arborclone_rclone::ErrorKind::Other) {
            return false;
        }
        let mut above = p.parent();
        while let Some(a) = above {
            if a.is_root() {
                break;
            }
            match self.cloud(d).stat(&a, &ListOpts::default()).await {
                Ok(None) => {
                    tracing::info!("{p}: the cloud answered with an error ({e}); its folder {a} is gone, so it is too");
                    return true;
                }
                // A file where the folder was: nothing can be inside it.
                Ok(Some(found)) => return !found.is_dir,
                Err(e2) if e2.kind() == Some(arborclone_rclone::ErrorKind::Other) => above = a.parent(),
                Err(_) => return false,
            }
        }
        false
    }

    /// Record that the user keeps `p` on this device, or no longer does.
    /// Nothing is downloaded or freed.
    fn set_kept(&self, d: DriveId, p: &RelPath, kept: bool) -> Result<()> {
        if let Some(mut it) = self.db.item(d, p)? {
            if it.pinned != kept {
                it.pinned = kept;
                self.db.upsert_item(&it)?;
            }
            if kept {
                self.db.clear_freed(d, p)?;
            }
        }
        Ok(())
    }

    pub(crate) fn pinned(&self, d: DriveId, p: &RelPath) -> Result<bool> {
        if self.db.item(d, p)?.map(|i| i.pinned).unwrap_or(false) {
            return Ok(true);
        }
        // Freed by the user inside a kept folder: the folder's setting does
        // not bring it back (item 15).
        if self.db.is_freed(d, p)? {
            return Ok(false);
        }
        for a in p.ancestors() {
            if self.db.item(d, &a)?.map(|i| i.pinned).unwrap_or(false) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub(crate) fn pending_move_involving(&self, d: DriveId, p: &RelPath) -> Result<bool> {
        for op in self.db.ops_for(d)? {
            if op.kind != "move" || op.state != "pending" {
                continue;
            }
            let from = op.payload.get("from").and_then(|f| f.as_str()).and_then(RelPath::new);
            if p.starts_with(&op.path) || from.map(|f| p.starts_with(&f)).unwrap_or(false) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether the cloud showing the item recorded at `from` at `seen`
    /// is a rename made here seen half done, not a rename made in the
    /// cloud (a rename in the cloud to some other name is rule 11's
    /// business). It is when a rename made here of `from` (or of a folder
    /// above it) is
    /// - waiting or running, and `seen` is where it goes (2d on OneDrive in
    ///   the round of 10 Dec, D-056);
    /// - waiting or running, and `seen` is its new name with Drime's
    ///   temporary suffix, in the old folder or the new one: rclone's Drime
    ///   backend moves to another folder under a new name in three steps
    ///   through that name (10b on Drime in the round of 13 Dec, D-080);
    /// - being done in the cloud now, whatever `seen` is: the cloud is in
    ///   the middle of it. (Before its call, the step itself looks at the
    ///   cloud, and a rename made there then is rule 11's.)
    pub(crate) fn own_rename_under_way(&self, d: DriveId, from: &RelPath, seen: &RelPath) -> Result<bool> {
        for op in self.db.ops_for(d)? {
            if op.kind != "move" || op.state == "failed" {
                continue;
            }
            let Some(op_from) = op.payload.get("from").and_then(|f| f.as_str()).and_then(RelPath::new) else {
                continue;
            };
            if !from.starts_with(&op_from) {
                continue;
            }
            if self.renaming_now(d, &op_from) {
                return Ok(true);
            }
            // Where `from` goes with this rename, and where the item that
            // is renamed shows during Drime's steps.
            let under = &from.as_str()[op_from.as_str().len()..];
            let to = RelPath::new(&format!("{}{under}", op.path)).unwrap_or_else(|| op.path.clone());
            if &to == seen {
                return Ok(true);
            }
            let renamed_seen = match under.is_empty() {
                true => Some(seen.clone()),
                false => seen.as_str().strip_suffix(under).and_then(RelPath::new),
            };
            if let Some(r) = renamed_seen {
                let in_old_or_new = r.parent() == op_from.parent() || r.parent() == op.path.parent();
                if in_old_or_new && crate::names::is_drime_temporary_name(r.name(), op.path.name()) {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// Whether a rename made here of `p` (or of a folder above it) is
    /// being done in the cloud now: the cloud may not show it at `p` any
    /// more, nor yet at its new name. What a look finds missing then is
    /// left to that rename; the next look sees it done (D-080).
    pub(crate) fn own_rename_running(&self, d: DriveId, p: &RelPath) -> Result<bool> {
        Ok(self.renaming_now(d, p))
    }

    fn renaming_now(&self, d: DriveId, p: &RelPath) -> bool {
        let r = self.renaming.lock().unwrap();
        r.iter()
            .any(|(rd, from)| *rd == d && RelPath::new(from).is_some_and(|f| p.starts_with(&f)))
    }

    /// Ask for a reconcile of `p`, `delay_ms` from now (debounce).
    pub fn enqueue_reconcile(&self, d: DriveId, p: &RelPath, delay_ms: i64) -> Result<()> {
        self.db
            .enqueue_op("reconcile", d, p, &serde_json::json!({}), self.now() + delay_ms)?;
        Ok(())
    }

    // ------------------------------------------------------------------
    // Hooks from the indexer
    // ------------------------------------------------------------------

    pub(crate) fn on_remote_change(
        &self,
        d: &Drive,
        p: &RelPath,
        change: &RemoteChange,
        parent_pinned: bool,
    ) -> Result<()> {
        let Some(item) = self.db.item(d.id, p)? else {
            return Ok(());
        };
        if let RemoteChange::Renamed { from } = change {
            // Rule 11: the user renamed it here too; the remote name wins.
            if let Some(op) = self
                .db
                .ops_for(d.id)?
                .into_iter()
                .find(|o| o.kind == "move" && o.payload.get("from").and_then(|f| f.as_str()) == Some(from.as_str()))
            {
                let local_to = op.path.clone();
                self.db.finish_op(op.id)?;
                if self.relocate_local(d, &local_to, p, Some(op.id))? {
                    // Renames of what is in it, made before it was renamed
                    // here and after.
                    self.renames_follow(d, from, p, |o| o.id < op.id)?;
                    self.renames_follow(d, &local_to, p, |o| o.id > op.id)?;
                }
                self.settle_renamed(d, p, false)?;
                self.db.log_activity(
                    Some(d.id),
                    Some(p),
                    "rename",
                    &format!("{from} was renamed to {local_to} here and to {p} in the cloud; kept the cloud name"),
                    false,
                );
            } else {
                if self.relocate_local(d, from, p, None)? {
                    self.renames_follow(d, from, p, |_| true)?;
                }
                self.settle_renamed(d, p, false)?;
            }
            if !item.is_dir {
                self.enqueue_reconcile(d.id, p, 0)?;
            } else {
                for c in self.db.subtree(d.id, p)? {
                    if !c.is_dir && c.local_state != LocalState::Placeholder {
                        self.enqueue_reconcile(d.id, &c.path, 0)?;
                    }
                }
            }
            return Ok(());
        }
        if item.is_dir {
            if matches!(change, RemoteChange::Added) && parent_pinned {
                let mut it = item;
                it.pinned = true;
                self.db.upsert_item(&it)?;
            }
            return Ok(());
        }
        let needs_engine = item.local_state != LocalState::Placeholder || parent_pinned || item.pinned || item.dirty;
        if needs_engine {
            self.enqueue_reconcile(d.id, p, 0)?;
        }
        Ok(())
    }

    /// Whether the folder `p` holds anything on this computer that `known`,
    /// all of it cloud-only, does not say: a file made here and not looked
    /// at yet has no record, and must not go with a folder deleted in the
    /// cloud (22 Dec, D-092). What cannot be read counts as held.
    fn holds_more_than_recorded(&self, d: &Drive, p: &RelPath, known: &[Item]) -> Result<bool> {
        let scan = disk_step(|| self.provider.scan_under(d, p))?;
        Ok(!scan.unread.is_empty()
            || scan.entries.iter().any(|e| {
                !self.is_ignored_path(&e.path)
                    && match e.status {
                        LocalStatus::File(_) => true,
                        LocalStatus::Absent => false,
                        _ => !known.iter().any(|k| k.path == e.path),
                    }
            }))
    }

    pub(crate) fn on_remote_deleted(&self, d: &Drive, item: &Item) -> Result<()> {
        // Listed as not synced: it was never in the folder, so nothing on
        // disk is its own. What is at its name here belongs to another
        // item (of `a?.txt` and `a？.txt`, both shown as `a？.txt`, the one
        // left when the other goes; bug list, 15 Dec).
        if item.unsyncable.is_some() {
            self.db.delete_subtree(d.id, &item.path)?;
            return Ok(());
        }
        let subtree: Vec<Item> = if item.is_dir {
            let mut v = self.db.subtree(d.id, &item.path)?;
            if !v.iter().any(|i| i.path == item.path) {
                v.push(item.clone());
            }
            v
        } else {
            vec![item.clone()]
        };
        let has_local = subtree
            .iter()
            .any(|i| i.local_state != LocalState::Placeholder || i.dirty);
        if !has_local
            && self.db.pending_trash_covering(d.id, &item.path)?.is_none()
            && !(item.is_dir && self.holds_more_than_recorded(d, &item.path, &subtree)?)
        {
            // Placeholders only (rule 6 for placeholders): drop them.
            let here = self.status_here(d, &item.path)?;
            if !item.is_dir && matches!(here, LocalStatus::File(_)) {
                // Not the deleted item, which was only in the cloud: another
                // file was renamed or saved onto its name here, and nobody
                // has looked at it yet. It stays (found by the property
                // test, D-121).
                self.db.delete_item(d.id, &item.path)?;
                return self.enqueue_reconcile(d.id, &item.path, 0);
            }
            if here != LocalStatus::Absent {
                self.provider.remove_local(d, &item.path)?;
            }
            self.db.delete_subtree(d.id, &item.path)?;
            return Ok(());
        }
        for mut i in subtree {
            i.remote = None;
            self.db.upsert_item(&i)?;
            // Folders inside it too: each goes once it is empty. Left
            // out, a subfolder stayed for good and the folder above it
            // waited for it for good (the 8 Dec retest, D-051).
            self.enqueue_reconcile(d.id, &i.path, 0)?;
        }
        Ok(())
    }

    // ------------------------------------------------------------------
    // Local events
    // ------------------------------------------------------------------

    pub fn handle_event(&self, ev: crate::provider::ProviderEvent) -> Result<()> {
        use crate::provider::ProviderEvent as E;
        let deb = self.settings.debounce_ms;
        match ev {
            E::HydrationRequested { drive, path } => {
                self.touch_parent(drive, &path);
                self.db
                    .enqueue_op("hydrate", drive, &path, &serde_json::json!({}), self.now())?;
            }
            E::Hydrated {
                drive,
                path,
                size,
                mtime_ns,
                by,
                explicit,
            } => self.on_hydrated(
                drive,
                &path,
                LocalFingerprint { size, mtime_ns },
                by.as_deref(),
                explicit,
            )?,
            // A file that is never synced (desktop.ini, Thumbs.db): "Free
            // up space" or "Always keep" on its folder reached it too; it
            // goes back to showing no sync status.
            E::PinRequested { drive, path, .. } | E::FreeRequested { drive, path, .. }
                if !path.is_root() && self.ignore.is_ignored(path.name()) =>
            {
                self.enqueue_reconcile(drive, &path, 0)?;
            }
            // A file that is here already: only the setting changes.
            E::PinRequested {
                drive,
                path,
                recursive: false,
            } if self
                .db
                .item(drive, &path)?
                .is_some_and(|i| !i.is_dir && i.local_state == LocalState::Downloaded) =>
            {
                self.set_kept(drive, &path, true)?;
            }
            E::UnpinRequested { drive, path } => self.set_kept(drive, &path, false)?,
            E::PinRequested { drive, path, recursive } => {
                self.db.enqueue_op(
                    "pin",
                    drive,
                    &path,
                    &serde_json::json!({ "recursive": recursive }),
                    self.now(),
                )?;
            }
            E::FreeRequested { drive, path, recursive } => {
                self.free(drive, &path, recursive)?;
            }
            // What went away with the folder was not deleted; the scan when
            // it is back finds every real change.
            E::LocalCreated { .. }
            | E::LocalModified { .. }
            | E::LocalDeleted { .. }
            | E::LocalDeletedWithDrive { .. }
                if !self.folder_there() => {}
            E::LocalDeletedWithDrive { drive, path } => {
                self.touch_parent(drive, &path);
                self.deleted_with_drive(drive, &path)?;
            }
            E::LocalCreated { drive, path } | E::LocalModified { drive, path } => {
                if self.said_deleted(drive, &path)
                    && self.status_here(&self.drive(drive)?, &path)? != LocalStatus::Absent
                {
                    self.forget_said_deleted(drive, &path);
                }
                self.touch_parent(drive, &path);
                self.enqueue_reconcile(drive, &path, deb)?;
            }
            E::LocalDeleted { drive, path } => {
                self.touch_parent(drive, &path);
                self.note_said_deleted(drive, &path);
                self.enqueue_reconcile(drive, &path, deb)?;
                self.db.note_gone(drive, &path, self.now(), true)?;
            }
            E::LocalRenamed { drive, from, to } => {
                self.forget_came_in(drive, &from);
                self.touch_parent(drive, &from);
                self.touch_parent(drive, &to);
                self.deletes_go_along(drive, &from, &to)?;
                // Remember which cloud object (if any) was at `from` when the
                // user renamed it: by the time the move runs, a cloud rename
                // may have put a different item's record there.
                //
                // Renamed again before an earlier rename of the same file ran
                // (or finished): nothing is recorded at `from` yet, but it is
                // the item that earlier rename carries. Take what that one
                // remembered; `run_due` runs the two one after the other
                // (finding 8 of the 4 Dec retest: the second rename was
                // uploaded as a new file and both names stayed in the cloud).
                //
                // That earlier rename comes first even when there is a record
                // at `from`: the record is then whatever was at that name
                // before, such as a folder deleted here and waiting in
                // Arborclone's Trash. Taken for the renamed item, that deleted
                // folder was moved in the cloud to the new name, with the
                // files the user had deleted (found next to issue #31).
                let earlier = self
                    .db
                    .ops_for(drive)?
                    .into_iter()
                    .filter(|o| o.kind == "move" && o.state != "failed" && o.path == from)
                    .max_by_key(|o| o.id);
                let was = match &earlier {
                    Some(o) => o
                        .payload
                        .get("was")
                        .cloned()
                        .and_then(|w| serde_json::from_value::<Option<(Option<RemoteMeta>, Option<String>)>>(w).ok())
                        .flatten(),
                    None => self
                        .db
                        .item(drive, &from)?
                        .map(|i| (i.synced, i.remote.and_then(|r| r.id))),
                };
                // An earlier rename onto `from` that has not started yet,
                // where the cloud still holds another file at `from` (one
                // deleted here, in Arborclone's Trash or with its step waiting), is
                // folded into this one: the file goes from where it was to
                // `to` in one step. Run one after the other, the first is
                // refused at that name, and the file stayed under its first
                // name in the cloud (found next to issue #31). Any other
                // renames in a row still run one after the other, oldest
                // first (D-056).
                let inside = if earlier.is_none() && was.is_none() {
                    self.on_record_inside(drive, &from)?
                } else {
                    Vec::new()
                };
                let over = self.db.item(drive, &to)?.filter(|i| i.seen_here).and_then(|i| i.remote);
                let old = from.clone();
                let mut from = from;
                let taken_in_cloud = self
                    .db
                    .trash(Some("pending"))?
                    .iter()
                    .any(|t| t.drive_id == drive && t.path == from)
                    || self.db.item(drive, &from)?.is_some_and(|i| i.synced.is_some())
                    || self
                        .db
                        .ops_for(drive)?
                        .iter()
                        .any(|o| o.path == from && o.kind != "move" && o.state != "failed");
                if let Some(o) = earlier.filter(|o| o.state == "pending" && taken_in_cloud) {
                    let first = o.payload.get("from").and_then(|f| f.as_str()).and_then(RelPath::new);
                    if let Some(first) = first {
                        if self.db.take_pending_op(o.id)? {
                            tracing::info!(
                                "renamed here: {from} to {to} in drive {drive}, before the rename of {first} to {from} ran: one rename of {first} to {to}"
                            );
                            self.stood_in_front(drive, &from, &o)?;
                            from = first;
                        }
                    }
                }
                if from == to {
                    // Renamed back before anything ran.
                    self.enqueue_reconcile(drive, &to, deb)?;
                    return Ok(());
                }
                tracing::info!(
                    "renamed here: {from} to {to} in drive {drive}{}",
                    if was.is_some() { "" } else { " (not in the cloud yet)" }
                );
                self.db.enqueue_op(
                    "move",
                    drive,
                    &to,
                    &serde_json::json!({ "from": from.as_str(), "was": was, "over": over }),
                    self.now() + deb,
                )?;
                for i in inside {
                    let Some(there) = i.path.rebase(&old, &to) else {
                        continue;
                    };
                    let was = (i.synced, i.remote.and_then(|r| r.id));
                    self.db.enqueue_op(
                        "move",
                        drive,
                        &there,
                        &serde_json::json!({ "from": i.path.as_str(), "was": was }),
                        self.now() + deb,
                    )?;
                }
            }
            E::LocalMovedOut { drive, path } => {
                self.forget_came_in(drive, &path);
                self.touch_parent(drive, &path);
                // After the OS finished the move (and before the watcher's
                // own reconciles, which wait for this one).
                self.db
                    .enqueue_op("movedout", drive, &path, &serde_json::json!({}), self.now() + 1_000)?;
            }
            E::LocalMovedIn {
                drive,
                path,
                from_drive,
                from,
            } => {
                self.note_came_in(drive, &path);
                self.touch_parent(drive, &path);
                self.db.enqueue_op(
                    "copyin",
                    drive,
                    &path,
                    &serde_json::json!({ "from_drive": from_drive, "from": from.as_str() }),
                    self.now() + deb,
                )?;
            }
            E::FolderEnumerated { drive, path } => {
                self.touch_folder(drive, &path);
                let stale = match self.db.listed_at(drive, &path)? {
                    Some(t) => self.now() - t > self.settings.relist_on_open_ms,
                    None => true,
                };
                if stale {
                    self.db
                        .enqueue_op("list", drive, &path, &serde_json::json!({}), self.now())?;
                }
            }
            E::MainFolderKept { drive } => self.main_folder_kept(drive)?,
            // With the whole Arborclone folder missing this says nothing
            // about the drive's own (D-092).
            E::DriveRootRemoved { .. } if !self.folder_there() => {}
            E::DriveRootRemoved { drive } => self.drive_folder_missing(drive)?,
            E::DriveRootRenamed { drive, new_name } => {
                self.rename_drive(drive, &new_name)?;
            }
        }
        Ok(())
    }

    /// The OS hydrated a placeholder on its own (D-021). If the file on disk
    /// is still exactly what the placeholder described, and that is the
    /// cloud version on record, it is now a downloaded copy of that version.
    /// Anything else is left to a normal reconcile, which re-derives it.
    fn on_hydrated(
        &self,
        drive: DriveId,
        p: &RelPath,
        served: LocalFingerprint,
        by: Option<&str>,
        explicit: Option<bool>,
    ) -> Result<()> {
        let d = self.drive(drive)?;
        let local = self.status_here(&d, p)?;
        let item = self.db.item(drive, p)?;
        let matches = match (&item, local) {
            (Some(it), LocalStatus::File(fp)) => {
                fp == served
                    && it.local_state == LocalState::Placeholder
                    && it.remote.as_ref().map(|r| r.size == fp.size).unwrap_or(false)
            }
            _ => false,
        };
        if !matches {
            return self.enqueue_reconcile(drive, p, 0);
        }
        let mut it = item.expect("checked above");
        self.db.clear_freed(drive, p)?;
        it.synced = it.remote.clone();
        // What Windows was just given is the cloud's content of this moment.
        // Its digest is read apart, after the record is written: this runs
        // as the event comes in, and a whole file must not be read here.
        it.synced_sum = None;
        it.synced_tag = None;
        let ask_for_tag = self.tags_work(&d);
        it.local_base = Some(served);
        it.local_state = LocalState::Downloaded;
        it.dirty = false;
        self.db.upsert_item(&it)?;
        if let Some(synced) = it.synced.clone() {
            self.keep_sum_apart(&d, p, served, synced);
        }
        // Downloads stay: keep it from being freed automatically.
        disk_step(|| self.provider.set_state(&d, p, LocalState::Downloaded))?;
        // A "hydrate" op queued for the same open is now done.
        self.db.cancel_ops(drive, "hydrate", p)?;
        if ask_for_tag {
            // The name of its content is asked for by a look at the file.
            self.enqueue_reconcile(drive, p, 0)?;
        }
        let details = by.map(|b| {
            let how = match explicit {
                Some(true) => {
                    ". Explicit request: Windows asked for the whole file, as it does when you open or copy a file."
                }
                Some(false) => ". Not an explicit request: the program read the file directly.",
                None => "",
            };
            format!(
                "Opened by {b}{how}
{}",
                crate::size_line(served.size)
            )
        });
        self.db.log_activity_with(
            Some(drive),
            Some(p),
            "download",
            &format!("Downloaded {p}"),
            details.as_deref(),
            false,
        );
        Ok(())
    }

    /// Compare the local folder with the DB and queue a reconcile for every
    /// difference (startup, and the stub provider's change detection).
    pub fn scan_drive(&self, drive_id: DriveId) -> Result<usize> {
        self.look_through(drive_id, false)
    }

    /// `closed`: what is found was changed while Arborclone was closed, and
    /// nobody reported it.
    pub(crate) fn look_through(&self, drive_id: DriveId, closed: bool) -> Result<usize> {
        let d = self.drive(drive_id)?;
        let Some(_work) = self.begin_work() else {
            return Ok(0);
        };
        if d.state != DriveState::Connected || !self.folder_there() {
            return Ok(0);
        }
        if disk_step(|| self.provider.local_status(&d, &RelPath::root()))? == LocalStatus::Absent {
            // The whole folder is gone: that is a disconnect, never a mass delete.
            self.drive_folder_missing(drive_id)?;
            return Ok(0);
        }
        let scan = disk_step(|| self.provider.scan_known(&d))?;
        if let Some(p) = scan.unread.first() {
            // Neither there nor gone: left as recorded (D-092).
            tracing::warn!(
                "{}: {} file(s) or folder(s) cannot be read now and are left as they are, {p} for one",
                d.display_name,
                scan.unread.len()
            );
        }
        let entries = &scan.entries;
        let mut seen = std::collections::HashSet::new();
        if closed {
            seen.extend(self.renamed_unseen(&d, entries)?);
        }
        let mut queued = 0;
        for e in entries {
            seen.insert(e.path.clone());
            if e.path.is_root() {
                continue;
            }
            if self.ignore.is_ignored(e.path.name()) {
                // Never synced: no sync status for it (retest bug 3).
                if let Err(err) = disk_step(|| self.provider.mark_excluded(&d, &e.path)) {
                    tracing::debug!("{err:#}");
                }
                continue;
            }
            let item = self.db.item(d.id, &e.path)?;
            // In sync by the engine's record: make sure the OS shows it so.
            // Whatever left a mark off (a write by another program that put
            // the same bytes back, a step that gave up while a file was
            // busy) is repaired here, so nothing keeps sync arrows for good.
            match (&item, e.status) {
                (Some(i), LocalStatus::File(fp))
                    if i.local_state == LocalState::Downloaded && i.synced.is_some() && i.local_base == Some(fp) =>
                {
                    if let Err(err) = disk_step(|| self.provider.refresh_in_sync(&d, &e.path)) {
                        tracing::debug!("{err:#}");
                    }
                }
                (Some(i), LocalStatus::Dir) if i.is_dir && i.synced.is_some() => {
                    if let Err(err) = disk_step(|| self.provider.mark_dir_synced(&d, &e.path)) {
                        tracing::debug!("{err:#}");
                    }
                }
                _ => {}
            }
            if item.as_ref().is_some_and(|i| !i.seen_here) {
                self.seen_here_now(&d, &e.path)?;
            }
            let differs = match (&item, e.status) {
                (None, LocalStatus::File(_) | LocalStatus::Dir) => true,
                (None, _) => false,
                // Saved again under the name of a deleted file, and no event
                // said so (the service was stopped): an edit (D-121).
                (Some(i), LocalStatus::File(_)) if i.local_state == LocalState::Trashed => !i.is_dir,
                (Some(i), _) if i.local_state == LocalState::Trashed => false,
                (Some(i), LocalStatus::File(fp)) => {
                    i.local_base != Some(fp) || i.local_state == LocalState::Placeholder
                }
                (Some(i), LocalStatus::Placeholder) => i.local_state == LocalState::Downloaded,
                (Some(i), LocalStatus::Dir) => !i.is_dir,
                (Some(_), LocalStatus::Absent) => false,
            };
            if differs {
                self.enqueue_reconcile(d.id, &e.path, self.settings.debounce_ms)?;
                queued += 1;
            }
        }
        // Once per drive, for data from 0.1.0-alpha.3 and before: a cloud
        // item whose "can't sync" reason went while the cloud file stayed as
        // it was got no placeholder (bug list, 15 Dec). Such a record says
        // cloud-only and never synced, and nothing is on disk; it is put in
        // the folder now rather than taken for a delete made here. Not one
        // whose delete was reported: that one was there (D-124).
        let repair_key = missing_placeholders_key(d.id);
        let repair = self.db.setting(&repair_key)?.as_deref() != Some("done");
        let mut put_back: std::collections::BTreeMap<RelPath, Vec<ItemMeta>> = Default::default();
        // Known items that vanished locally (only in folders the OS populated).
        let mut stack = vec![RelPath::root()];
        while let Some(dir) = stack.pop() {
            if !disk_step(|| self.provider.is_populated(&d, &dir)) {
                continue;
            }
            for c in self.db.children(d.id, &dir)? {
                if c.local_state == LocalState::Trashed || c.unsyncable.is_some() || scan.is_unread(&c.path) {
                    continue;
                }
                if !seen.contains(&c.path)
                    && repair
                    && c.local_state == LocalState::Placeholder
                    && c.remote.is_some()
                    && c.synced.is_none()
                    && self.db.gone_at(d.id, &c.path)?.is_none()
                {
                    put_back.entry(dir.clone()).or_default().push(c.meta());
                    continue;
                }
                if !seen.contains(&c.path) {
                    if c.remote.is_some() || c.synced.is_some() {
                        self.enqueue_reconcile(d.id, &c.path, self.settings.debounce_ms)?;
                        // One that never was there is put there by its step.
                        if c.seen_here {
                            self.db.note_gone(d.id, &c.path, self.now(), false)?;
                        }
                        queued += 1;
                    }
                    continue;
                }
                if c.is_dir {
                    stack.push(c.path.clone());
                }
            }
        }
        for (parent, items) in &put_back {
            tracing::info!(
                "{}: {} cloud-only item(s) in {parent} were never put in the folder; putting them there",
                d.display_name,
                items.len()
            );
            if let Err(err) = self.show_here(&d, parent, items) {
                tracing::warn!("placeholders in {parent}: {err:#}");
            }
        }
        if repair {
            self.db.set_setting(&repair_key, "done")?;
        }
        Ok(queued)
    }

    /// A cloud-only entry that nothing is on record for, and that no step is
    /// about: a cloud-only file was renamed or moved here and nobody said so,
    /// because Arborclone was closed. The entry doesn't say which file it was,
    /// but it has that one's name (its folder was renamed) or is in its
    /// folder (it was renamed itself). Every cloud-only file it can be, and
    /// whose delete nobody reported, counts as renamed: shown again where the
    /// cloud has it, never put in the Trash, and a new file under its name is
    /// kept beside it instead of overwriting it (D-141). Returns what was put
    /// back. A delete made while Arborclone was closed can come back this way,
    /// never the other way round.
    fn renamed_unseen(&self, d: &Drive, entries: &[crate::provider::LocalEntry]) -> Result<Vec<RelPath>> {
        let mut steps: Option<Vec<RelPath>> = None;
        let (mut names, mut folders) = (std::collections::HashSet::new(), std::collections::HashSet::new());
        for e in entries {
            if e.status != LocalStatus::Placeholder || self.is_ignored_path(&e.path) || e.path.is_root() {
                continue;
            }
            if self.db.item(d.id, &e.path)?.is_some() {
                continue;
            }
            if steps.is_none() {
                steps = Some(self.db.ops_for(d.id)?.into_iter().map(|o| o.path).collect());
            }
            if steps.iter().flatten().any(|s| !s.is_root() && e.path.starts_with(s)) {
                continue;
            }
            names.insert(e.path.name().to_string());
            folders.insert(e.path.parent().unwrap_or_default());
        }
        let mut back = Vec::new();
        if names.is_empty() {
            return Ok(back);
        }
        let mut rows = self.db.subtree(d.id, &RelPath::root())?;
        rows.sort_by_key(|r| r.path.depth());
        for r in rows {
            let fits = names.contains(r.path.name()) || folders.contains(&r.path.parent().unwrap_or_default());
            if !fits
                || r.is_dir
                || r.local_state != LocalState::Placeholder
                || r.remote.is_none()
                || r.unsyncable.is_some()
                || self.pending_move_involving(d.id, &r.path)?
                || self.pending_move_out_covering(d.id, &r.path)?
                || self.delete_reported(d.id, &r.path)?
            {
                continue;
            }
            match self.status_here(d, &r.path)? {
                LocalStatus::File(fp) if r.local_base != Some(fp) => self.show_again(d, &r)?,
                LocalStatus::Absent => {
                    let gone = self.deleted_folder_above(d, &r.path)?;
                    let parent = r.path.parent().unwrap_or_default();
                    if gone.is_none() && !disk_step(|| self.provider.is_populated(d, &parent)) {
                        // Its folder was never opened: not created yet.
                        continue;
                    }
                    let top = gone.unwrap_or_else(|| r.path.clone());
                    tracing::info!(
                        "{top} in {} was renamed while nobody looked; showing it as cloud-only",
                        d.display_name
                    );
                    self.cloud_only_below(d, &top, true)?;
                    back.push(top);
                }
                _ => {}
            }
        }
        Ok(back)
    }

    /// Whether the delete of `p`, or of a folder above it, was reported and
    /// is still to be looked at.
    fn delete_reported(&self, d: DriveId, p: &RelPath) -> Result<bool> {
        for a in std::iter::once(p.clone()).chain(p.ancestors()) {
            if !a.is_root() && (self.said_deleted(d, &a) || self.db.gone_at(d, &a)?.is_some()) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    // ------------------------------------------------------------------
    // Reconcile
    // ------------------------------------------------------------------

    pub async fn reconcile(&self, d: &Drive, p: &RelPath, want: Want) -> Result<Outcome> {
        if p.is_root() {
            return Ok(Outcome::Done);
        }
        // A pending local rename covers this path: the move op handles it
        // (otherwise the old name would look deleted and the new one new).
        if self.pending_move_involving(d.id, p)? {
            return Ok(Outcome::Done);
        }
        // It left the drive: the "moved out" op shows the cloud original
        // again; its absence is not a delete (item 13, D-037).
        if self.pending_move_out_covering(d.id, p)? {
            return Ok(Outcome::Done);
        }
        if self.ignore.is_ignored(p.name()) {
            if self.status_here(d, p)? != LocalStatus::Absent {
                // Never synced: no sync status for it (retest bug 3).
                if let Err(e) = disk_step(|| self.provider.mark_excluded(d, p)) {
                    tracing::debug!("{e:#}");
                }
            }
            return Ok(Outcome::Done);
        }
        if p.ancestors()
            .iter()
            .any(|a| !a.is_root() && self.ignore.is_ignored(a.name()))
        {
            return Ok(Outcome::Done);
        }
        // The drive's whole folder is gone: that is a disconnect, never a
        // pile of deletes (the OS may report each child before the folder).
        if disk_step(|| self.provider.local_status(d, &RelPath::root()))? == LocalStatus::Absent {
            self.drive_folder_missing(d.id)?;
            // Wait for that check: either the drive is disconnected (and this
            // op dropped) or the folder is back under its current name.
            return Ok(Outcome::Defer {
                ms: crate::engine::drives::ROOT_CHECK_DELAY_MS + 500,
                why: "the drive's folder is missing".into(),
            });
        }
        let item = self.db.item(d.id, p)?;
        if item.as_ref().map(|i| i.unsyncable.is_some()).unwrap_or(false) {
            return Ok(Outcome::Done);
        }
        let local = self.status_here(d, p)?;
        if local != LocalStatus::Absent && item.as_ref().is_some_and(|i| !i.seen_here) {
            self.db.note_seen_here(d.id, [p], true)?;
        }
        // A folder made again under the name of one in the Trash, and a file
        // in it: the folder comes out of the Trash, and what else went with
        // it stays there as entries of its own (D-121). Until then nothing
        // in the new folder was uploaded before the Trash was emptied.
        if matches!(local, LocalStatus::File(_)) && !self.db.pending_trash_above(d.id, p)?.is_empty() {
            self.open_folders_above(d, p)?;
            if self.db.pending_trash_covering(d.id, p)?.is_none() {
                if let Some(mut it) = item.clone().filter(|i| i.local_state == LocalState::Trashed) {
                    // It was in that folder and is saved again: an edit, as
                    // for a file deleted on its own, below.
                    it.local_state = LocalState::Downloaded;
                    self.db.upsert_item(&it)?;
                }
            }
        }
        if let Some(t) = self.db.pending_trash_covering(d.id, p)? {
            if &t.path == p && !t.is_dir && matches!(local, LocalStatus::File(_)) {
                // Deleted, then a file was saved under the same name again
                // (editors save this way): it is an edit, not a delete.
                self.db
                    .set_trash_status(t.id, "replaced", Some("a new file was saved with the same name"))?;
                if let Some(mut it) = item.clone() {
                    it.local_state = LocalState::Downloaded;
                    self.db.upsert_item(&it)?;
                }
            } else {
                return self.reconcile_trashed(d, p, &t).await;
            }
        }
        let item = self.db.item(d.id, p)?;
        // It went with a folder above it that was deleted here. Clearly gone
        // (`status_here`), so the cloud need not be asked about each file:
        // the folder's own step asks about the folder and takes everything
        // in it to the Trash (81 questions for 80 files until D-099). Not
        // for one with a change the cloud does not have.
        if let (LocalStatus::Absent, Some(it)) = (local, &item) {
            let in_cloud = it.remote.is_some() && (it.synced.is_some() || it.local_state == LocalState::Placeholder);
            if in_cloud && !it.dirty && want != Want::Download {
                if let Some(folder) = self.deleted_folder_above(d, p)? {
                    self.enqueue_reconcile(d.id, &folder, 0)?;
                    if let Some(at) = self.db.gone_at(d.id, p)? {
                        self.db.note_gone(d.id, &folder, at, false)?;
                    }
                    return Ok(Outcome::Done);
                }
            }
        }
        let remote = self.stat_remote(d, p).await?;
        let is_dir = matches!(local, LocalStatus::Dir)
            || remote.as_ref().map(|r| r.is_dir).unwrap_or(false)
            || item.as_ref().map(|i| i.is_dir).unwrap_or(false);
        if is_dir {
            return self.reconcile_dir(d, p, item, local, remote).await;
        }
        let r = self.reconcile_file(d, p, item, local, remote, want).await;
        if let (Err(e), LocalStatus::File(_)) = (&r, local) {
            // The file was renamed, moved, deleted or saved again while this
            // ran (typing a name for a new file takes longer than the wait
            // before its first upload): not a failure. Look again shortly:
            // what is there now decides, and a file that is gone needs
            // nothing (F6 of the 5 Dec retest: "Failed: uploading New Text
            // Document.txt ... object not found", and "Attention needed").
            let now = self.status_here(d, p)?;
            if now != local {
                tracing::info!(
                    "{p} in {} changed or went away while it was being synced ({now:?}); looking again: {e:#}",
                    d.display_name
                );
                // After the usual short wait, not at once: a file that a
                // program keeps writing would otherwise be tried again and
                // again without a pause.
                return Ok(self.defer("changed here meanwhile"));
            }
        }
        r
    }

    /// The topmost folder above `p` that is on record and no longer on this
    /// computer, although the folder it is in has been listed (so it is not
    /// just "not created yet").
    pub(crate) fn deleted_folder_above(&self, d: &Drive, p: &RelPath) -> Result<Option<RelPath>> {
        let mut found = None;
        let mut above = p.parent();
        while let Some(a) = above {
            if a.is_root() {
                break;
            }
            let parent = a.parent().unwrap_or_default();
            if self.status_here(d, &a)? == LocalStatus::Absent
                && disk_step(|| self.provider.is_populated(d, &parent))
                // One that never was there is "not created yet" too (D-120).
                && self.db.item(d.id, &a)?.is_some_and(|i| i.seen_here)
            {
                found = Some(a);
            }
            above = Some(parent);
        }
        Ok(found)
    }

    async fn reconcile_file(
        &self,
        d: &Drive,
        p: &RelPath,
        item: Option<Item>,
        local: LocalStatus,
        remote: Option<RemoteMeta>,
        want: Want,
    ) -> Result<Outcome> {
        let rules = self.rules(d);
        let parent_populated = disk_step(|| self.provider.is_populated(d, &p.parent().unwrap_or_default()));
        // What a download may replace: exactly what is on disk now. A
        // placeholder that vanishes before the download lands was deleted
        // by the user, so the download must not bring it back.
        let on_disk = if local == LocalStatus::Absent {
            LocalStatus::Absent
        } else {
            LocalStatus::Placeholder
        };
        // Not there because a folder above it was deleted here: that folder
        // goes to the Trash, whole. Read as "not created yet" (below), a
        // file marked "Always keep" was downloaded again and brought the
        // deleted folder back (machine round 20261222-021824, D-092).
        if let (LocalStatus::Absent, false, Some(it), Some(_)) = (local, parent_populated, &item, &remote) {
            if let Some(folder) = self.deleted_folder_above(d, p)? {
                if it.local_state == LocalState::Downloaded {
                    // The folder's step takes it along; nothing to wait for.
                    self.enqueue_reconcile(d.id, &folder, 0)?;
                    return Ok(Outcome::Done);
                }
                if want == Want::Download || self.pinned(d.id, p)? {
                    return Ok(self.defer("its folder is gone here"));
                }
            }
        }
        // On platforms that create placeholders on demand, "absent" in an
        // unbrowsed folder just means "not created yet".
        let local = if local == LocalStatus::Absent && !parent_populated && item.is_some() {
            LocalStatus::Placeholder
        } else {
            local
        };
        match (item, local) {
            // ---------- not known yet ----------
            (None, LocalStatus::File(fp)) => match remote {
                None => {
                    // A rename the OS reported only as two changes.
                    if let Some(from) = self.unreported_rename_from(d, p, fp)? {
                        self.note_unreported_rename(d, &from, p)?;
                        return Ok(Outcome::Defer {
                            ms: self.settings.debounce_ms.max(1),
                            why: "renamed".into(),
                        });
                    }
                    self.upload(d, p, fp, None).await
                }
                Some(r) if r.is_dir => Ok(self.unsyncable(d, p, "a folder in the cloud has the same name")?),
                Some(r) => {
                    // Rule 9: created on both sides.
                    if self.same_content(d, p, fp, &r).await? {
                        self.adopt(d, p, fp, r).await
                    } else if self
                        .db
                        .conflicts(true)?
                        .iter()
                        .any(|c| c.drive_id == d.id && &c.conflict_copy_path == p)
                    {
                        // A conflict copy Arborclone made itself, whose upload
                        // did not finish (stopped half-way, or the cloud
                        // shows it before it is whole): what the cloud has
                        // under this name is that upload. It is sent again,
                        // never kept as "the cloud's version" beside a copy
                        // of the copy (B1 of the 8 Dec retest, D-051).
                        tracing::info!(
                            "{p} is a conflict copy made here; the cloud has {} bytes of it, sending it again",
                            r.size
                        );
                        self.upload(d, p, fp, Some(&r)).await
                    } else {
                        self.keep_both(d, p, None, fp, r).await
                    }
                }
            },
            (None, LocalStatus::Absent | LocalStatus::Placeholder) => {
                if let Some(r) = remote {
                    let mut it = Item::new_remote(d.id, p.clone(), r);
                    if let Some(reason) = crate::names::unsyncable_reason(p.name(), self.provider.name_rules()) {
                        it.unsyncable = Some(reason);
                        self.db.upsert_item(&it)?;
                        return Ok(Outcome::Done);
                    }
                    self.db.upsert_item(&it)?;
                    if parent_populated {
                        self.show_here(d, &p.parent().unwrap_or_default(), &[it.meta()])?;
                    }
                    if want == Want::Download || self.pinned(d.id, p)? {
                        return self.download(d, p, &it, on_disk, want).await;
                    }
                }
                Ok(Outcome::Done)
            }
            (None, LocalStatus::Dir) => Ok(Outcome::Done),

            // ---------- trashed rows without a trash entry (restored) ----------
            (Some(mut it), _) if it.local_state == LocalState::Trashed => {
                it.local_state = LocalState::Placeholder;
                self.db.upsert_item(&it)?;
                Ok(Outcome::Done)
            }

            // ---------- on record, and never seen in its folder ----------
            (Some(mut it), LocalStatus::Absent) if remote.is_some() && !it.seen_here => {
                // New in the cloud, or back from the Trash, and something
                // went wrong before it was in its folder (D-120): nobody
                // can have deleted it here. It is put there now.
                tracing::info!("{p} in {} was not in its folder yet; putting it there", d.display_name);
                it.remote = remote;
                self.db.upsert_item(&it)?;
                self.show_here(d, &p.parent().unwrap_or_default(), &[it.meta()])?;
                if want == Want::Download || it.pinned || self.pinned(d.id, p)? {
                    return self.download(d, p, &it, LocalStatus::Placeholder, want).await;
                }
                Ok(Outcome::Done)
            }

            // ---------- local copy gone ----------
            (Some(it), LocalStatus::Absent) => {
                match (&remote, &it.synced) {
                    // Never uploaded and now deleted: a plain local delete.
                    (None, None) => {
                        self.db.delete_item(d.id, p)?;
                        Ok(Outcome::Done)
                    }
                    // Gone on both sides.
                    (None, Some(_)) => {
                        self.db.delete_item(d.id, p)?;
                        Ok(Outcome::Done)
                    }
                    // Deleted here: into the trash queue, nothing sent (§4.6).
                    (Some(r), _) => {
                        // Unless it was renamed and the OS reported that
                        // only as two changes: then it is moved in the
                        // cloud, like any rename.
                        if let Some(to) = self.unreported_rename_to(d, &it)? {
                            self.note_unreported_rename(d, p, &to)?;
                            return Ok(Outcome::Done);
                        }
                        let mut it = it;
                        it.remote = Some(r.clone());
                        self.db.upsert_item(&it)?;
                        self.trash_local_delete(d, &it)?;
                        Ok(Outcome::Done)
                    }
                }
            }

            // ---------- placeholder ----------
            (Some(mut it), LocalStatus::Placeholder) => match remote {
                None => {
                    // Rule 6 (placeholder): remove it.
                    self.provider.remove_local(d, p)?;
                    self.db.delete_item(d.id, p)?;
                    Ok(Outcome::Done)
                }
                Some(r) => {
                    // A new time alone (Drime) does not rewrite the
                    // placeholder: there is no content here to compare,
                    // and opening the file fetches what the cloud has.
                    let changed = it
                        .remote
                        .as_ref()
                        .map(|x| rules.compare(x, &r) == Verdict::Changed)
                        .unwrap_or(true);
                    if it.local_state == LocalState::Downloaded {
                        // Freed by the OS behind our back: record it.
                        it.local_state = LocalState::Placeholder;
                    }
                    it.remote = Some(r.clone());
                    self.db.upsert_item(&it)?;
                    if changed && parent_populated {
                        // Rule 1: update placeholder metadata.
                        self.show_here(d, &p.parent().unwrap_or_default(), &[it.meta()])?;
                    }
                    if want == Want::Download || it.pinned || self.pinned(d.id, p)? {
                        return self.download(d, p, &it, on_disk, want).await;
                    }
                    if on_disk == LocalStatus::Placeholder && !changed {
                        // A placeholder of the current version: shown in sync
                        // (a rename clears that mark too).
                        disk_step(|| self.provider.refresh_in_sync(d, p))?;
                    }
                    Ok(Outcome::Done)
                }
            },

            // ---------- local file ----------
            (Some(it), LocalStatus::File(fp)) => {
                let local_changed = it.synced.is_none() || it.local_base != Some(fp);
                let Some(r) = remote else {
                    if it.synced.is_none() || local_changed {
                        // Never uploaded, or rule 7: remote deleted, local dirty → upload as new.
                        let mut it2 = it.clone();
                        it2.synced = None;
                        it2.remote = None;
                        it2.dirty = true;
                        self.db.upsert_item(&it2)?;
                        return self.upload(d, p, fp, None).await;
                    }
                    // Rule 6: remote deleted, local clean → remove the local copy (to the OS trash).
                    if disk_step(|| self.provider.is_open(d, p))? {
                        return Ok(self.defer("open"));
                    }
                    self.provider.remove_local(d, p)?;
                    self.db.delete_item(d.id, p)?;
                    self.db.log_activity(
                        Some(d.id),
                        Some(p),
                        "remove",
                        &format!(
                            "{p} was deleted in the cloud; moved the local copy to {}",
                            crate::system_bin_name()
                        ),
                        false,
                    );
                    return Ok(Outcome::Done);
                };
                if r.is_dir {
                    return self.unsyncable(d, p, "a folder in the cloud has the same name");
                }
                let Some(base) = it.synced.clone() else {
                    // Local file never synced, remote file exists: rule 9.
                    if self.same_content(d, p, fp, &r).await? {
                        return self.adopt(d, p, fp, r).await;
                    }
                    return self.keep_both(d, p, Some(it), fp, r).await;
                };
                // A new time on the same ID and size, on a service whose
                // time is not the content's (Drime): restamped by the
                // service, or edited in place by its website's editor.
                // The content decides, before anything else is decided
                // from it (T1 of the 7 Dec retest).
                let (mut it, mut base) = (it, base);
                let remote_changed = match rules.compare(&base, &r) {
                    Verdict::Same => {
                        // In sync with this very version and its content's
                        // name not on record yet (synced before names were
                        // kept, or opened through Windows): ask once, so
                        // that a later new time costs no read.
                        if it.synced_tag.is_none() {
                            if let Some(t) = self.tag_to_keep(d, &r).await {
                                it.synced_tag = Some(t.tag);
                                self.db.upsert_item(&it)?;
                            }
                        }
                        false
                    }
                    Verdict::Changed => true,
                    Verdict::Restamped => {
                        let clean = (!local_changed).then_some(fp);
                        match self.synced_content_still_there(d, p, &it, clean, &r).await? {
                            Some(kept) => {
                                // The same content under a new time: that
                                // time is now the synced version's.
                                it.synced = Some(r.clone());
                                it.remote = Some(r.clone());
                                it.synced_sum = kept.sum;
                                it.synced_tag = kept.tag;
                                self.db.upsert_item(&it)?;
                                base = r.clone();
                                false
                            }
                            None => true,
                        }
                    }
                };
                // Cloud-only on record (freed), and now a file of exactly the
                // freed size and time, with no download through Arborclone:
                // nobody edited it, the OS made it a file again. That is all
                // an empty file needs; for anything else the bytes on disk
                // are only trusted once they are checked against the cloud.
                // They are never uploaded: Windows once handed back zeros
                // for such a file (F9 of the 5 Dec retest).
                if it.local_state == LocalState::Placeholder && !local_changed && !remote_changed {
                    if self.verified_same(d, p, fp, &r).await? {
                        let mut it = it;
                        it.local_state = LocalState::Downloaded;
                        it.dirty = false;
                        it.remote = Some(r);
                        self.db.upsert_item(&it)?;
                        self.db.clear_freed(d.id, p)?;
                        disk_step(|| self.provider.set_state(d, p, LocalState::Downloaded))?;
                        return Ok(Outcome::Done);
                    }
                    if disk_step(|| self.provider.is_open(d, p))? {
                        return Ok(self.defer("open"));
                    }
                    tracing::warn!(
                        "{p} in {} was freed and is a file again whose content is not the cloud's; downloading it again, uploading nothing",
                        d.display_name
                    );
                    let mut it = it;
                    it.remote = Some(r);
                    self.db.upsert_item(&it)?;
                    // Its row is written once the file is replaced (D-105).
                    return self
                        .download_said(d, p, &it, LocalStatus::File(fp), |size| {
                            (
                                format!("Fetched {p} again and replaced it with the cloud's copy"),
                                format!("The copy on this device did not match the cloud although nothing had edited it. It was replaced with the cloud's copy; nothing was uploaded.\n{size}"),
                            )
                        })
                        .await;
                }
                match (remote_changed, local_changed) {
                    (false, false) => {
                        let mut it = it;
                        if it.local_state != LocalState::Downloaded || it.dirty || it.remote.as_ref() != Some(&r) {
                            it.local_state = LocalState::Downloaded;
                            it.dirty = false;
                            it.remote = Some(r);
                            self.db.upsert_item(&it)?;
                        }
                        // In sync: make sure the OS shows it so. Windows clears
                        // a file's in-sync mark when it is renamed or moved
                        // (bug 2 of the alpha.1 trial).
                        disk_step(|| self.provider.refresh_in_sync(d, p))?;
                        Ok(Outcome::Done)
                    }
                    // Rule 5.
                    (false, true) => {
                        let mut it = it;
                        // Saved again with the same bytes, or only its time
                        // changed (one save in Notepad touched the file
                        // twice): nothing to upload. Each needless upload is
                        // one more version of the file in the cloud (F10 of
                        // the 5 Dec retest).
                        if it.local_state == LocalState::Downloaded
                            && fp.size == r.size
                            && self.cheap_to_verify(d, &r)
                            && !disk_step(|| self.provider.is_open(d, p))?
                            && self.verified_same(d, p, fp, &r).await?
                            && self.status_here(d, p)? == LocalStatus::File(fp)
                        {
                            tracing::info!(
                                "{p} in {}: touched, same content as the cloud's; not uploaded again",
                                d.display_name
                            );
                            it.local_base = Some(fp);
                            it.dirty = false;
                            it.remote = Some(r);
                            self.db.upsert_item(&it)?;
                            disk_step(|| self.provider.set_state(d, p, LocalState::Downloaded))?;
                            return Ok(Outcome::Done);
                        }
                        it.dirty = true;
                        self.db.upsert_item(&it)?;
                        self.upload(d, p, fp, Some(&base)).await
                    }
                    // Rule 2 (or 3 when open).
                    (true, false) => {
                        if disk_step(|| self.provider.is_open(d, p))? {
                            return Ok(self.defer("open"));
                        }
                        let mut it = it;
                        it.remote = Some(r);
                        self.db.upsert_item(&it)?;
                        self.download(d, p, &it, LocalStatus::File(fp), Want::Sync).await
                    }
                    // Rule 4.
                    (true, true) => {
                        if self.same_content(d, p, fp, &r).await? {
                            return self.adopt(d, p, fp, r).await;
                        }
                        self.keep_both(d, p, Some(it), fp, r).await
                    }
                }
            }
            (Some(it), LocalStatus::Dir) => {
                if !it.is_dir {
                    return self.unsyncable(d, p, "a local folder has the same name as a cloud file");
                }
                Ok(Outcome::Done)
            }
        }
    }

    async fn reconcile_dir(
        &self,
        d: &Drive,
        p: &RelPath,
        item: Option<Item>,
        local: LocalStatus,
        remote: Option<RemoteMeta>,
    ) -> Result<Outcome> {
        let parent_populated = disk_step(|| self.provider.is_populated(d, &p.parent().unwrap_or_default()));
        match (item, local, remote) {
            (None, LocalStatus::Dir, None) => {
                // New local folder.
                self.cloud(d).mkdir(p).await?;
                let r = self.stat_remote(d, p).await?.unwrap_or(RemoteMeta {
                    is_dir: true,
                    size: 0,
                    mtime_ns: None,
                    hash: None,
                    id: None,
                });
                let mut it = Item::new_remote(d.id, p.clone(), r.clone());
                it.synced = Some(r);
                it.local_state = LocalState::Downloaded;
                self.db.upsert_item(&it)?;
                disk_step(|| self.provider.mark_dir_synced(d, p))?;
                self.queue_local_children(d, p)?;
                Ok(Outcome::Done)
            }
            (None, LocalStatus::Dir, Some(r)) => {
                if !r.is_dir {
                    return self.unsyncable(d, p, "a cloud file has the same name as this folder");
                }
                let mut it = Item::new_remote(d.id, p.clone(), r.clone());
                it.synced = Some(r);
                it.local_state = LocalState::Downloaded;
                self.db.upsert_item(&it)?;
                disk_step(|| self.provider.mark_dir_synced(d, p))?;
                self.queue_local_children(d, p)?;
                Ok(Outcome::Done)
            }
            (None, _, Some(r)) => {
                if !r.is_dir {
                    return Ok(Outcome::Done);
                }
                let it = Item::new_remote(d.id, p.clone(), r);
                self.db.upsert_item(&it)?;
                if parent_populated {
                    self.show_here(d, &p.parent().unwrap_or_default(), &[it.meta()])?;
                }
                Ok(Outcome::Done)
            }
            (None, _, None) => Ok(Outcome::Done),
            // As for a file: never seen there, so not deleted there (D-120).
            (Some(mut it), LocalStatus::Absent, Some(r)) if parent_populated && !it.seen_here => {
                tracing::info!("{p} in {} was not in its folder yet; putting it there", d.display_name);
                it.remote = Some(r);
                self.db.upsert_item(&it)?;
                self.show_here(d, &p.parent().unwrap_or_default(), &[it.meta()])?;
                if disk_step(|| self.provider.is_populated(d, p)) {
                    // And at once what is known to be in it.
                    self.cloud_only_below(d, p, false)?;
                }
                Ok(Outcome::Done)
            }
            (Some(it), LocalStatus::Absent, remote) if parent_populated => match remote {
                Some(r) => {
                    let mut it = it;
                    it.remote = Some(r);
                    self.db.upsert_item(&it)?;
                    self.trash_local_delete(d, &it)?;
                    Ok(Outcome::Done)
                }
                None => {
                    self.db.delete_subtree(d.id, p)?;
                    Ok(Outcome::Done)
                }
            },
            (Some(_), LocalStatus::Absent, None) => {
                // In a folder that nobody has opened yet, and not in the
                // cloud any more: only the record is left. The folder waited
                // for it for good.
                self.db.delete_subtree(d.id, p)?;
                Ok(Outcome::Done)
            }
            (Some(_), LocalStatus::Absent, _) => Ok(Outcome::Done),
            (Some(it), LocalStatus::Dir | LocalStatus::Placeholder, None) => {
                // Deleted in the cloud. Children with local edits were kept
                // (rule 7) and are uploaded again; the folder goes only when
                // nothing is left in it.
                let children = self.db.children(d.id, p)?;
                let local_children: Vec<_> = disk_step(|| self.provider.scan(d))?
                    .into_iter()
                    .filter(|e| e.path.parent().as_ref() == Some(p) && !self.ignore.is_ignored(e.path.name()))
                    .collect();
                // What is on this computer and not known yet. A listing
                // can still show a folder that was removed a moment ago;
                // that is not something to keep.
                let mut unknown = Vec::new();
                for e in &local_children {
                    if !children.iter().any(|c| c.path == e.path)
                        && self.status_here(d, &e.path)? != LocalStatus::Absent
                    {
                        unknown.push(e.path.clone());
                    }
                }
                if children.is_empty() && unknown.is_empty() {
                    self.provider.remove_local(d, p)?;
                    self.db.delete_subtree(d.id, p)?;
                    return Ok(Outcome::Done);
                }
                // The folder is kept, and made again in the cloud, only
                // for something that is on this computer alone: a file not
                // uploaded yet (new, or edited and kept under rule 7), a
                // name that cannot sync, or something not known yet.
                // Everything else in it went with the folder and is waited
                // for: files that were in sync, folders (synced or only
                // ever shown), and a child still recorded as being in the
                // cloud, which cannot be true of a folder that is gone
                // there (a look at the child that began before the delete
                // was seen can write that record back). Until D-051 only
                // files that had been in sync were waited for, and the
                // folder was made again in the cloud for the rest.
                // An entry that was only ever shown (cloud-only) has no
                // synced state either, but nothing of it is on this
                // computer: it went with the folder too. Counted as
                // something to keep, it had every folder of a deleted
                // tree made again in the cloud, empty (found on 10 Dec by
                // the test PR #24 lacked, D-053).
                let only_here = |c: &Item| {
                    c.unsyncable.is_some()
                        || (!c.is_dir
                            && c.remote.is_none()
                            && c.synced.is_none()
                            && c.local_state != LocalState::Placeholder)
                };
                let waiting: Vec<&Item> = children.iter().filter(|c| !only_here(c)).collect();
                if !waiting.is_empty() {
                    // Look again shortly. Each of them is looked at for
                    // sure: a state left by a build that never queued the
                    // folders among them would otherwise wait here for
                    // good.
                    for c in waiting {
                        self.enqueue_reconcile(d.id, &c.path, 0)?;
                    }
                    return Ok(self.defer("children pending"));
                }
                self.cloud(d).mkdir(p).await?;
                let r = self.stat_remote(d, p).await?;
                let mut it = it;
                it.remote = r.clone();
                it.synced = r;
                self.db.upsert_item(&it)?;
                Ok(Outcome::Done)
            }
            (Some(mut it), _, Some(r)) => {
                if !r.is_dir {
                    return self.unsyncable(d, p, "a cloud file has the same name as this folder");
                }
                if it.synced.is_none() || it.remote.as_ref() != Some(&r) {
                    it.remote = Some(r.clone());
                    it.synced = Some(r);
                    self.db.upsert_item(&it)?;
                }
                if local == LocalStatus::Dir {
                    disk_step(|| self.provider.mark_dir_synced(d, p))?;
                }
                Ok(Outcome::Done)
            }
            (Some(_), LocalStatus::File(_), None) => Ok(Outcome::Done),
        }
    }

    /// A folder new to the drive may have arrived whole (moved in from
    /// elsewhere on the disk: one rename, no event for what is inside), so
    /// queue what it holds; each subfolder does the same in turn.
    fn queue_local_children(&self, d: &Drive, p: &RelPath) -> Result<()> {
        let found: Vec<_> = disk_step(|| {
            std::fs::read_dir(self.provider.content_path(d, p))
                .into_iter()
                .flatten()
                .flatten()
                .collect()
        });
        for e in found {
            let name = e.file_name().to_string_lossy().to_string();
            let child = p.join(&name);
            if self.ignore.is_ignored(&name) {
                if let Err(e) = disk_step(|| self.provider.mark_excluded(d, &child)) {
                    tracing::debug!("{e:#}");
                }
                continue;
            }
            if self.db.item(d.id, &child)?.is_none() {
                self.enqueue_reconcile(d.id, &child, 0)?;
            }
        }
        Ok(())
    }

    /// A synced, downloaded file is gone. If a file that is not synced yet,
    /// with exactly its size and modified time, is waiting to be looked at
    /// in the same folder, the file was renamed to that name.
    ///
    /// Windows reports a rename as a rename only for a file it already
    /// knows as a cloud file. One renamed while its first upload was still
    /// running is reported as two changed paths; taken as a delete and a
    /// new file, the cloud kept both names, the old one in Arborclone's Trash
    /// (found by CI on PR #18; D-046).
    fn unreported_rename_to(&self, d: &Drive, gone: &Item) -> Result<Option<RelPath>> {
        let Some(fp) = gone.local_base else { return Ok(None) };
        if gone.is_dir || gone.local_state != LocalState::Downloaded || gone.synced.is_none() {
            return Ok(None);
        }
        // It left for another place: its cloud original stays (D-037), and
        // a file of its size and time beside it is another file (D-056).
        if self.pending_move_out_covering(d.id, &gone.path)? {
            return Ok(None);
        }
        let parent = gone.path.parent();
        let mut found: Vec<RelPath> = Vec::new();
        for op in self.db.ops_for(d.id)? {
            if op.kind != "reconcile"
                || op.state == "failed"
                || op.path == gone.path
                || op.path.parent() != parent
                || found.contains(&op.path)
            {
                continue;
            }
            let unsynced = match self.db.item(d.id, &op.path)? {
                None => true,
                Some(i) => i.synced.is_none() && i.remote.is_none(),
            };
            if self.came_from_another_drive(d.id, &op.path) {
                tracing::info!(
                    "{} is gone and {} is of its size and time, but that one came from another drive: not a rename",
                    gone.path,
                    op.path
                );
                continue;
            }
            if unsynced && self.status_here(d, &op.path)? == LocalStatus::File(fp) {
                found.push(op.path);
            }
        }
        // Two candidates: not known which; leave it a delete.
        Ok(if found.len() == 1 { found.pop() } else { None })
    }

    /// The same seen from the new name: a file not synced yet at `p`, and
    /// in its folder a synced, downloaded file of exactly this size and
    /// modified time that is gone.
    fn unreported_rename_from(&self, d: &Drive, p: &RelPath, fp: LocalFingerprint) -> Result<Option<RelPath>> {
        // A file that came from another drive is not one of this drive's
        // under a new name, whatever is missing beside it (8a of the
        // rounds of 9 and 10 Dec; D-056).
        if self.came_from_another_drive(d.id, p) {
            return Ok(None);
        }
        let mut found = Vec::new();
        for it in self.db.children(d.id, &p.parent().unwrap_or_default())? {
            if it.path != *p
                && !it.is_dir
                && it.local_state == LocalState::Downloaded
                && it.synced.is_some()
                && it.local_base == Some(fp)
                && self.status_here(d, &it.path)? == LocalStatus::Absent
                && !self.pending_move_out_covering(d.id, &it.path)?
            {
                found.push(it.path);
            }
        }
        Ok(if found.len() == 1 { found.pop() } else { None })
    }

    /// Queue the rename `from` to `to` as if the OS had reported it, once.
    fn note_unreported_rename(&self, d: &Drive, from: &RelPath, to: &RelPath) -> Result<()> {
        let queued = self.db.ops_for(d.id)?.iter().any(|o| {
            o.kind == "move"
                && o.state != "failed"
                && o.payload.get("from").and_then(|f| f.as_str()) == Some(from.as_str())
        });
        if !queued {
            tracing::info!("{from} is gone and {to} is the same file: a rename");
            self.handle_event(crate::provider::ProviderEvent::LocalRenamed {
                drive: d.id,
                from: from.clone(),
                to: to.clone(),
            })?;
        }
        Ok(())
    }

    pub(crate) fn defer(&self, why: &str) -> Outcome {
        Outcome::Defer {
            ms: self.settings.open_retry_ms,
            why: why.into(),
        }
    }

    fn unsyncable(&self, d: &Drive, p: &RelPath, why: &str) -> Result<Outcome> {
        let mut it = self.db.item(d.id, p)?.unwrap_or(Item {
            drive_id: d.id,
            path: p.clone(),
            is_dir: false,
            remote: None,
            local_state: LocalState::Downloaded,
            pinned: false,
            synced: None,
            local_base: None,
            dirty: false,
            unsyncable: None,
            synced_sum: None,
            synced_tag: None,
            seen_here: true,
        });
        it.unsyncable = Some(why.into());
        self.db.upsert_item(&it)?;
        self.db.log_activity(
            Some(d.id),
            Some(p),
            "unsyncable",
            &format!("{p} is not synced: {why}"),
            true,
        );
        Ok(Outcome::Done)
    }

    /// Record a local file and remote object as already in sync.
    async fn adopt(&self, d: &Drive, p: &RelPath, fp: LocalFingerprint, r: RemoteMeta) -> Result<Outcome> {
        let mut it = self
            .db
            .item(d.id, p)?
            .unwrap_or_else(|| Item::new_remote(d.id, p.clone(), r.clone()));
        it.remote = Some(r.clone());
        it.synced = Some(r);
        // The local file was just found to hold the cloud's content.
        it.synced_sum = self.sum_to_keep(d, p, fp).await;
        it.synced_tag = None;
        if self.tags_work(d) {
            // Its content's name is asked for by a look at the file.
            self.enqueue_reconcile(d.id, p, 0)?;
        }
        it.local_base = Some(fp);
        it.local_state = LocalState::Downloaded;
        it.dirty = false;
        self.db.upsert_item(&it)?;
        disk_step(|| self.provider.set_state(d, p, LocalState::Downloaded))?;
        Ok(Outcome::Done)
    }

    /// How long a drive whose service did not answer about content is not
    /// asked again. Until then every question is settled the slow way, by
    /// comparing content.
    pub(crate) const TAG_RETRY_MS: i64 = 10 * 60 * 1000;

    /// Whether asking the service of `d` about more files is worth a
    /// request each: it has answered in this run, or has not been asked
    /// yet. Once it fails to answer, only a question that needs an answer
    /// (a new time on a synced file) tries it again, after a while.
    pub(crate) fn tags_work(&self, d: &Drive) -> bool {
        self.rules(d).service_names_content && !matches!(self.tags.lock().unwrap().get(&d.id), Some(Some(_)))
    }

    /// What the service itself reports about the content of the cloud
    /// file `r` (see `arborclone_rclone::drime`, D-048). `None` whenever it
    /// reports nothing usable: another kind of drive, no ID, the request
    /// failed, the file is in the service's trash. Nothing may depend on
    /// an answer: every caller has the content comparison of D-047 to
    /// fall back on.
    pub(crate) async fn content_tag_of(&self, d: &Drive, r: &RemoteMeta) -> Option<ContentTag> {
        if !self.rules(d).service_names_content {
            return None;
        }
        let id = r.id.as_deref()?;
        if let Some(Some(until)) = self.tags.lock().unwrap().get(&d.id) {
            if self.now() < *until {
                return None;
            }
        }
        let answer = match self.api.content_tag(&d.fs(), id).await {
            Ok(t) => t,
            // One file that is gone says nothing about the service.
            Err(e) if e.is_not_found() => return None,
            Err(e) => {
                tracing::info!(
                    "{} did not say which content a file holds ({e}); comparing content instead for a while",
                    d.display_name
                );
                None
            }
        };
        let state = if answer.is_some() {
            None
        } else {
            Some(self.now() + Self::TAG_RETRY_MS)
        };
        self.tags.lock().unwrap().insert(d.id, state);
        answer.filter(|t| !t.deleted)
    }

    /// The service's name for the content of `r`, to keep as the name of
    /// what is in sync here: only when it was read while the file still
    /// had the time `r` reports. Anything that changes a file moves that
    /// time, so a name read under the same time is the name of the content
    /// `r` describes.
    async fn tag_to_keep(&self, d: &Drive, r: &RemoteMeta) -> Option<ContentTag> {
        let t = self.content_tag_of(d, r).await?;
        let stamped = r.mtime_ns.map(|ns| ns.div_euclid(1_000_000_000));
        (t.mtime_s.is_some() && t.mtime_s == stamped).then_some(t)
    }

    /// The digest to keep of the local file at `p`, which holds the content
    /// being recorded as synced: only on a service that reports nothing
    /// about content itself, and only if the file is still `fp` after it
    /// was read.
    async fn sum_to_keep(&self, d: &Drive, p: &RelPath, fp: LocalFingerprint) -> Option<String> {
        if !self.rules(d).content_decides {
            return None;
        }
        let sum = file_sum_apart(self.provider.content_path(d, p)).await.ok()?;
        (self.status_here(d, p).ok()? == LocalStatus::File(fp)).then_some(sum)
    }

    /// [`Self::sum_to_keep`] for a record already written with `synced`
    /// and `fp` and no digest, from code that may not wait: the file is
    /// read on a thread of its own, and the digest is kept only if the
    /// record and the file are still the same then.
    fn keep_sum_apart(&self, d: &Drive, p: &RelPath, fp: LocalFingerprint, synced: RemoteMeta) {
        if !self.rules(d).content_decides {
            return;
        }
        let (db, provider, d, p) = (self.db.clone(), self.provider.clone(), d.clone(), p.clone());
        let work = move || {
            let Ok(sum) = file_sum(&provider.content_path(&d, &p)) else {
                return;
            };
            if provider.local_status(&d, &p).ok() != Some(LocalStatus::File(fp)) {
                return;
            }
            if let Err(e) = db.keep_synced_sum(d.id, &p, &synced, fp, &sum) {
                tracing::warn!("{p} in {}: its digest was not kept: {e}", d.display_name);
            }
        };
        match tokio::runtime::Handle::try_current() {
            Ok(h) => {
                h.spawn_blocking(work);
            }
            Err(_) => work(),
        }
    }

    /// The cloud reports a new time for `p` with the ID and size of the
    /// version last synced ([`Verdict::Restamped`]). Read the cloud's copy
    /// and say whether it is still that version's content: its digest if
    /// so, `None` if it is other content or if nothing here can show what
    /// was synced. That record is the digest kept at the last sync, or,
    /// for a file synced before digests were kept, the local file itself
    /// when it has not changed since (`clean`).
    ///
    /// Through rclone this is the only way to tell Drime restamping a file
    /// from an edit made in its website's editor (D-047). It costs one read
    /// of the cloud's copy; nothing on this computer is touched. It is the
    /// fallback: where the service itself names the content and that name
    /// was kept at the last sync, the name answers instead (D-048).
    pub(crate) async fn synced_content_still_there(
        &self,
        d: &Drive,
        p: &RelPath,
        it: &Item,
        clean: Option<LocalFingerprint>,
        now: &RemoteMeta,
    ) -> Result<Option<Kept>> {
        // Where the service names the stored content (Drime, D-048), that
        // name settles it with one small request and nothing read back:
        // it is new after every content change, a save in place included,
        // and the same through renames, moves and new times.
        let tag = self.content_tag_of(d, now).await.map(|t| t.tag);
        if let (Some(known), Some(t)) = (&it.synced_tag, &tag) {
            let same = known == t;
            tracing::info!(
                "{p} in {}: the cloud reports a new time for the same file and size; the service says its content is {}",
                d.display_name,
                if same { "the same" } else { "new" }
            );
            return Ok(same.then(|| Kept {
                sum: it.synced_sum.clone(),
                tag,
            }));
        }
        let (stage_dir, stage_name) = self.stage_path(d)?;
        let staged = stage_dir.join(&stage_name);
        let cloud_sum = async {
            self.cloud(d)
                .download(
                    p,
                    &crate::names::rclone_local_path(&stage_dir.display().to_string()),
                    &stage_name,
                )
                .await
                .with_context(|| format!("comparing {p} with the cloud"))?;
            if now.size >= 0 && disk_step(|| std::fs::metadata(&staged))?.len() as i64 != now.size {
                // Changed again while it was read: the next look decides.
                return Ok::<_, anyhow::Error>(None);
            }
            Ok(Some(file_sum_apart(staged.clone()).await?))
        }
        .await;
        let _ = std::fs::remove_file(&staged);
        let Some(cloud_sum) = cloud_sum? else {
            return Ok(None);
        };
        let known = match (&it.synced_sum, clean) {
            (Some(s), _) => Some(s.clone()),
            (None, Some(fp)) => self.sum_to_keep(d, p, fp).await,
            (None, None) => None,
        };
        let same = known.as_deref() == Some(cloud_sum.as_str());
        tracing::info!(
            "{p} in {}: the cloud reports a new time for the same file and size; its content was compared with what was synced: {}",
            d.display_name,
            match (same, known.is_some()) {
                (true, _) => "the same",
                (false, true) => "changed",
                (false, false) => "not known here, so taken as changed",
            }
        );
        // A name read before the content was: if the content is still what
        // was synced, the name is its name (a save in between would have
        // made the content differ; a later one gets a newer name). With
        // no answer, the name on record stays: at worst it is the name of
        // an older save of the same bytes, and the file is fetched once.
        Ok(same.then_some(Kept {
            sum: Some(cloud_sum),
            tag: tag.or_else(|| it.synced_tag.clone()),
        }))
    }

    /// Whether the local file has the same content as the remote object.
    /// Uses the remote's hash where there is one (computed locally by
    /// rclone), else size + time.
    async fn same_content(&self, d: &Drive, p: &RelPath, fp: LocalFingerprint, r: &RemoteMeta) -> Result<bool> {
        if fp.size != r.size {
            return Ok(false);
        }
        if let (Some(ht), Some(rh)) = (&d.hash_type, &r.hash) {
            let path = self.provider.content_path(d, p);
            let (dir, name) = split_local(&path)?;
            if let Some(lh) = self.api.hashsum_file(&dir, &name, ht).await? {
                return Ok(lh.eq_ignore_ascii_case(rh));
            }
        }
        if let Some(t) = r.mtime_ns {
            if d.keeps_mod_times && (t - fp.mtime_ns).abs() < d.time_tolerance_ns {
                return Ok(true);
            }
        }
        if d.hash_type.is_some() && r.hash.is_some() {
            return Ok(false);
        }
        // Nothing cheap to go on: a service with no hash that cannot keep
        // times (Drime) would make every such question "different", and a
        // conflict copy of an unchanged file (bug 4 of the alpha.1 trial).
        // Compare the bytes instead.
        self.same_bytes(d, p, r).await
    }

    /// Whether the local file really holds the cloud's bytes: by the
    /// cloud's hash where it has one (rclone hashes the local file), else
    /// byte for byte. Unlike [`Self::same_content`], equal sizes and times
    /// are not taken as proof.
    async fn verified_same(&self, d: &Drive, p: &RelPath, fp: LocalFingerprint, r: &RemoteMeta) -> Result<bool> {
        if fp.size != r.size {
            return Ok(false);
        }
        if fp.size == 0 {
            return Ok(true);
        }
        if let (Some(ht), Some(rh)) = (&d.hash_type, &r.hash) {
            let path = self.provider.content_path(d, p);
            let (dir, name) = split_local(&path)?;
            if let Some(lh) = self.api.hashsum_file(&dir, &name, ht).await? {
                return Ok(lh.eq_ignore_ascii_case(rh));
            }
        }
        self.same_bytes(d, p, r).await
    }

    /// Whether [`Self::verified_same`] costs little next to an upload: a
    /// hash to compare with, or a file small enough to fetch.
    fn cheap_to_verify(&self, d: &Drive, r: &RemoteMeta) -> bool {
        (d.hash_type.is_some() && r.hash.is_some()) || r.size <= 8 * 1024 * 1024
    }

    /// Download the cloud copy of `p` to staging and compare it with the
    /// local file, byte for byte.
    async fn same_bytes(&self, d: &Drive, p: &RelPath, r: &RemoteMeta) -> Result<bool> {
        let (stage_dir, stage_name) = self.stage_path(d)?;
        let staged = stage_dir.join(&stage_name);
        let result = async {
            self.cloud(d)
                .download(
                    p,
                    &crate::names::rclone_local_path(&stage_dir.display().to_string()),
                    &stage_name,
                )
                .await
                .with_context(|| format!("comparing {p} with the cloud"))?;
            if r.size >= 0 && disk_step(|| std::fs::metadata(&staged))?.len() as i64 != r.size {
                return Ok(false);
            }
            let local = self.provider.content_path(d, p);
            let other = staged.clone();
            Ok(
                tokio::task::spawn_blocking(move || files_equal_streaming(&local, &other))
                    .await
                    .unwrap_or(false),
            )
        }
        .await;
        let _ = std::fs::remove_file(&staged);
        result
    }

    // ------------------------------------------------------------------
    // Transfers
    // ------------------------------------------------------------------

    /// Upload the local file at `p`. `base` is the synced remote version
    /// the upload is allowed to replace (None: the remote must not exist).
    async fn upload(&self, d: &Drive, p: &RelPath, fp: LocalFingerprint, base: Option<&RemoteMeta>) -> Result<Outcome> {
        if d.paused {
            return Ok(self.defer("paused"));
        }
        if disk_step(|| self.provider.is_open(d, p))? {
            return Ok(self.defer("open"));
        }
        // The size and time this step took may be of a file still being
        // written, whose writer closed it just before the look above: sent
        // with those, it reads as changed afterwards and is sent again
        // (4 GB twice on Drime, 11 Dec). Look again once it holds still.
        if self.status_here(d, p)? != LocalStatus::File(fp) {
            return Ok(self.defer("changed while it was looked at"));
        }
        // Re-stat right before writing: if the remote moved on since the
        // decision, start over rather than overwrite (§4.4).
        let now_remote = self.stat_remote(d, p).await?;
        let rules = self.rules(d);
        match (base, &now_remote) {
            (None, Some(_)) => {
                return Ok(Outcome::Defer {
                    ms: 0,
                    why: "remote appeared".into(),
                })
            }
            (Some(b), Some(r)) if !rules.same(b, r) => {
                return Ok(Outcome::Defer {
                    ms: 0,
                    why: "remote changed".into(),
                })
            }
            (Some(_), None) => {
                return Ok(Outcome::Defer {
                    ms: 0,
                    why: "remote deleted".into(),
                })
            }
            _ => {}
        }
        let path = self.provider.content_path(d, p);
        let (dir, name) = split_local(&path)?;
        // What is about to be sent, for telling later whether the cloud
        // still has it (only where the service reports nothing of the kind).
        let sum = self.sum_to_keep(d, p, fp).await;
        self.cloud(d)
            .upload(&dir, &name, p)
            .await
            .with_context(|| format!("uploading {p}"))?;
        let r = self
            .stat_remote(d, p)
            .await?
            .ok_or_else(|| anyhow!("{p} is not in the cloud after uploading it"))?;
        let after = self.status_here(d, p)?;
        let mut it = self
            .db
            .item(d.id, p)?
            .unwrap_or_else(|| Item::new_remote(d.id, p.clone(), r.clone()));
        it.is_dir = false;
        it.remote = Some(r.clone());
        // The server's own stat is the baseline (servers re-stamp times).
        it.synced = Some(r);
        // The local baseline is the snapshot from before the upload, so a
        // write during the upload still reads as an edit next time.
        it.local_base = Some(fp);
        it.local_state = LocalState::Downloaded;
        it.dirty = after != LocalStatus::File(fp);
        // Written to while it was sent: what arrived is not known.
        it.synced_sum = sum.filter(|_| !it.dirty);
        // The service's name for what arrived. A file as it was uploaded
        // has never been saved in place: one that has was edited on the
        // website in the moment since, and its name is not this upload's.
        it.synced_tag = match (&it.synced, it.dirty) {
            (Some(r), false) => self
                .tag_to_keep(d, r)
                .await
                .filter(|t| !t.edited_in_place)
                .map(|t| t.tag),
            _ => None,
        };
        self.db.upsert_item(&it)?;
        disk_step(|| self.provider.set_state(d, p, LocalState::Downloaded))?;
        self.db.log_activity_with(
            Some(d.id),
            Some(p),
            "upload",
            &format!("Uploaded {p}"),
            Some(&crate::size_line(fp.size)),
            false,
        );
        if it.dirty {
            self.enqueue_reconcile(d.id, p, self.settings.debounce_ms)?;
        }
        Ok(Outcome::Done)
    }

    /// Download the remote version of `p` and put it in place, provided the
    /// local file still matches `expected`.
    /// A fresh staging file for drive `d`: (folder, file name).
    pub(crate) fn stage_path(&self, d: &Drive) -> Result<(std::path::PathBuf, String)> {
        let stage_dir = self.staging_dir.join(d.id.to_string());
        std::fs::create_dir_all(&stage_dir)?;
        let stage_name = format!(
            "{}-{}.partial",
            std::process::id(),
            STAGING_SEQ.fetch_add(1, Ordering::Relaxed)
        );
        Ok((stage_dir, stage_name))
    }

    async fn download(&self, d: &Drive, p: &RelPath, it: &Item, expected: LocalStatus, _want: Want) -> Result<Outcome> {
        self.download_said(d, p, it, expected, |size| (format!("Downloaded {p}"), size))
            .await
    }

    /// The same; `said` makes the activity row's message and details, from
    /// the line with the file's size.
    async fn download_said(
        &self,
        d: &Drive,
        p: &RelPath,
        it: &Item,
        expected: LocalStatus,
        said: impl FnOnce(String) -> (String, String),
    ) -> Result<Outcome> {
        if d.paused {
            return Ok(self.defer("paused"));
        }
        let r = it.remote.clone().ok_or_else(|| anyhow!("{p} is not in the cloud"))?;
        // The service's name for the content, asked before it is read: if
        // the file is saved again in between, what arrives is newer than
        // the name, and the next new time finds another name and fetches
        // it again. Asked afterwards, such a save could go unseen.
        let tag = self.content_tag_of(d, &r).await.map(|t| t.tag);
        let (stage_dir, stage_name) = self.stage_path(d)?;
        let staged = stage_dir.join(&stage_name);
        let result = async {
            self.cloud(d)
                .download(
                    p,
                    &crate::names::rclone_local_path(&stage_dir.display().to_string()),
                    &stage_name,
                )
                .await
                .with_context(|| format!("downloading {p}"))?;
            let meta =
                disk_step(|| std::fs::metadata(&staged)).with_context(|| format!("downloaded {p} is missing"))?;
            if r.size >= 0 && meta.len() as i64 != r.size {
                // The remote changed under us; the next reconcile sees the new version.
                return Ok(Outcome::Defer {
                    ms: 0,
                    why: "size changed while downloading".into(),
                });
            }
            if let (Some(ht), Some(rh)) = (&d.hash_type, &r.hash) {
                if let Some(h) = self
                    .api
                    .hashsum_file(
                        &crate::names::rclone_local_path(&stage_dir.display().to_string()),
                        &stage_name,
                        ht,
                    )
                    .await?
                {
                    if !h.eq_ignore_ascii_case(rh) {
                        return Ok(Outcome::Defer {
                            ms: 0,
                            why: "content changed while downloading".into(),
                        });
                    }
                }
            }
            let sum = if self.rules(d).content_decides {
                file_sum_apart(staged.clone()).await.ok()
            } else {
                None
            };
            // Handing the file to the system (on Windows, filling the
            // placeholder from the staged copy) reads all of it: on a
            // thread of its own, not on the service's async workers (D-065).
            let handed = {
                let (provider, dd, pp, st, meta) =
                    (self.provider.clone(), d.clone(), p.clone(), staged.clone(), it.meta());
                tokio::task::spawn_blocking(move || provider.commit_download(&dd, &pp, &st, &meta, expected))
                    .await
                    .map_err(|e| anyhow!("writing the downloaded {p}: {e}"))?
            };
            let fp = match handed {
                Ok(fp) => fp,
                Err(e) => {
                    // Changed meanwhile, or a program holds it (Explorer reads
                    // photos and audio for previews): look again shortly,
                    // rather than at once and over and over.
                    tracing::info!("not replacing {p}: {e:#}");
                    return Ok(Outcome::Defer {
                        ms: self.settings.open_retry_ms.min(2_000),
                        why: "local file changed or in use".into(),
                    });
                }
            };
            let mut it = self.db.item(d.id, p)?.unwrap_or_else(|| it.clone());
            it.remote = Some(r.clone());
            it.synced = Some(r.clone());
            it.synced_sum = sum;
            it.synced_tag = tag;
            it.local_base = Some(fp);
            it.local_state = LocalState::Downloaded;
            it.dirty = false;
            self.db.upsert_item(&it)?;
            let (message, details) = said(crate::size_line(fp.size));
            self.db
                .log_activity_with(Some(d.id), Some(p), "download", &message, Some(&details), false);
            Ok(Outcome::Done)
        }
        .await;
        let _ = std::fs::remove_file(&staged);
        result
    }

    /// Rules 4 and 9: keep both. The local version is copied to a conflict
    /// name and uploaded as a new file; the remote version takes the
    /// original name.
    async fn keep_both(
        &self,
        d: &Drive,
        p: &RelPath,
        it: Option<Item>,
        fp: LocalFingerprint,
        r: RemoteMeta,
    ) -> Result<Outcome> {
        if disk_step(|| self.provider.is_open(d, p))? {
            return Ok(self.defer("open"));
        }
        // This local version may be saved as a copy already: an earlier try
        // that had to wait (a program was reading the file), or a crash
        // mid-way. Never copy it twice, even if the user deleted the copy
        // meanwhile (bug 4 of the alpha.1 trial).
        let saved = self.db.conflict_saving(d.id, p, fp)?;
        let already_saved = saved.is_some();
        let existing = saved.or(self
            .db
            .conflicts(false)?
            .into_iter()
            .filter(|c| c.drive_id == d.id && &c.path == p)
            .find(|c| {
                // (Reads both files.)
                disk_step(|| {
                    files_equal(
                        &self.provider.content_path(d, p),
                        &self.provider.content_path(d, &c.conflict_copy_path),
                    )
                })
            }));
        let (copy, fresh) = match existing {
            Some(c) => {
                self.db.set_conflict_source(c.id, fp)?;
                (c.conflict_copy_path, false)
            }
            None => (
                conflict_path(p, &self.device, chrono::Local::now(), &|cand| {
                    disk_step(|| self.provider.local_status(d, cand))
                        .map(|s| s != LocalStatus::Absent)
                        .unwrap_or(true)
                        || self.db.item(d.id, cand).ok().flatten().is_some()
                }),
                true,
            ),
        };
        // The copy's name belongs to this step until it is done: the folder
        // watcher reports the new file at once, and a look at it running
        // beside this step met the copy's own upload half done. It uploaded
        // the copy a second time, or took the unfinished upload for another
        // version and made a conflict copy of the conflict copy, and so on
        // (B1 of the 8 Dec retest, D-051).
        let Some(_copy_is_ours) = self.claim(d.id, &copy) else {
            return Ok(self.defer("conflict copy busy"));
        };
        tracing::info!(
            "conflict at {p}: here {} bytes (time {}), in the cloud {} bytes (time {:?}, hash {:?}); this computer's version is kept as {copy}",
            fp.size,
            fp.mtime_ns,
            r.size,
            r.mtime_ns,
            r.hash
        );
        if fresh {
            let id = self.db.insert_conflict(d.id, p, &copy)?;
            disk_step(|| self.provider.copy_local(d, p, &copy))?;
            self.db.set_conflict_source(id, fp)?;
        }
        // Upload the conflict copy as a new file.
        if let LocalStatus::File(cfp) = self.status_here(d, &copy)? {
            if self.stat_remote(d, &copy).await?.is_none() {
                self.upload(d, &copy, cfp, None).await?;
            }
        }
        // The remote version becomes the canonical name.
        // Read again: the copy's upload took time, and the record may have
        // been written meanwhile.
        let mut item = self
            .db
            .item(d.id, p)?
            .or(it)
            .unwrap_or_else(|| Item::new_remote(d.id, p.clone(), r.clone()));
        item.remote = Some(r);
        self.db.upsert_item(&item)?;
        if !already_saved {
            self.db.log_activity(
                Some(d.id),
                Some(p),
                "conflict",
                &format!("{p} was changed here and in the cloud; your version was saved as {copy}"),
                true,
            );
        }
        self.download(d, p, &item, LocalStatus::File(fp), Want::Sync).await
    }

    // ------------------------------------------------------------------
    // Pin / free / hydrate / move
    // ------------------------------------------------------------------

    /// Save to device. Folders: everything beneath, and new children later.
    pub async fn pin(&self, drive_id: DriveId, p: &RelPath, recursive: bool) -> Result<Outcome> {
        self.require_folder()?;
        let d = self.drive(drive_id)?;
        let mut it = match self.db.item(d.id, p)? {
            Some(i) => i,
            None if p.is_root() => {
                self.db.ensure_root(d.id)?;
                self.db.item(d.id, p)?.unwrap()
            }
            None => {
                // Maybe not indexed yet.
                self.index_dir(&d, &p.parent().unwrap_or_default()).await?;
                self.db.item(d.id, p)?.ok_or_else(|| anyhow!("{p} was not found"))?
            }
        };
        it.pinned = true;
        self.db.upsert_item(&it)?;
        self.db.clear_freed(d.id, p)?;
        if !it.is_dir {
            return self.reconcile(&d, p, Want::Download).await;
        }
        // Index the folder fully, then queue every file beneath.
        let mut queue = vec![p.clone()];
        while let Some(dir) = queue.pop() {
            self.index_dir(&d, &dir).await?;
            for c in self.db.children(d.id, &dir)? {
                if c.unsyncable.is_some() || c.local_state == LocalState::Trashed {
                    continue;
                }
                if c.is_dir {
                    if recursive {
                        queue.push(c.path.clone());
                    }
                } else if c.local_state == LocalState::Placeholder {
                    self.db
                        .enqueue_op("hydrate", d.id, &c.path, &serde_json::json!({}), self.now())?;
                }
            }
        }
        self.db
            .log_activity(Some(d.id), Some(p), "pin", &format!("Saving {p} to this device"), false);
        Ok(Outcome::Done)
    }

    /// Remove from device. Files with unsynced edits or open files are
    /// kept; their paths are returned.
    pub fn free(&self, drive_id: DriveId, p: &RelPath, recursive: bool) -> Result<Vec<RelPath>> {
        self.require_folder()?;
        let d = self.drive(drive_id)?;
        let targets: Vec<Item> = match self.db.item(d.id, p)? {
            Some(i) if !i.is_dir => vec![i],
            Some(_) | None if p.is_root() || self.db.item(d.id, p)?.is_some() => {
                if recursive {
                    self.db.subtree(d.id, p)?
                } else {
                    self.db.children(d.id, p)?
                }
            }
            _ => return Err(anyhow!("{p} was not found")),
        };
        if let Some(mut it) = self.db.item(d.id, p)? {
            it.pinned = false;
            self.db.upsert_item(&it)?;
        }
        let mut kept = Vec::new();
        for mut t in targets {
            if t.is_dir {
                if t.pinned {
                    t.pinned = false;
                    self.db.upsert_item(&t)?;
                }
                continue;
            }
            t.pinned = false;
            if t.local_state != LocalState::Downloaded {
                self.db.upsert_item(&t)?;
                continue;
            }
            if !self.free_file(&d, &mut t)? {
                kept.push(t.path.clone());
            }
        }
        self.db.log_activity(
            Some(d.id),
            Some(p),
            "free",
            &format!("Removed {p} from this device"),
            false,
        );
        Ok(kept)
    }

    /// Take a downloaded file's content off this computer. `false`: it stays,
    /// because it changed here, is open in a program, or the system refused.
    pub(crate) fn free_file(&self, d: &Drive, t: &mut Item) -> Result<bool> {
        let dirty = match self.status_here(d, &t.path)? {
            LocalStatus::File(fp) => t.local_base != Some(fp) || t.synced.is_none(),
            _ => false,
        };
        if dirty || disk_step(|| self.provider.is_open(d, &t.path))? {
            self.db.upsert_item(t)?;
            return Ok(false);
        }
        // One file that cannot be freed (open in a program, changed
        // meanwhile) must not stop the rest (bug 3 of the alpha.1 trial).
        if let Err(e) = disk_step(|| self.provider.set_state(d, &t.path, LocalState::Placeholder)) {
            tracing::info!("not freeing {}: {e:#}", t.path);
            self.db.upsert_item(t)?;
            return Ok(false);
        }
        // `local_base` stays: it is the size and time of the version
        // this placeholder now stands for. A file found here later with
        // exactly that size and time was filled in by the OS, not
        // edited (F9 of the 5 Dec retest).
        t.local_state = LocalState::Placeholder;
        self.db.upsert_item(t)?;
        if self.pinned(d.id, &t.path)? {
            // Inside a folder kept on this device: this file stays free.
            self.db.set_freed(d.id, &t.path)?;
        }
        Ok(true)
    }

    /// A local rename (`from` → `to`), journaled as a "move" op.
    pub async fn apply_local_move(&self, d: &Drive, from: &RelPath, to: &RelPath) -> Result<Outcome> {
        self.apply_local_move_checked(d, from, to, None).await
    }

    /// Whether the cloud's copy of `p` is no longer the version last synced
    /// (changed or gone).
    async fn cloud_changed_since_sync(&self, d: &Drive, p: &RelPath, it: &Item) -> Result<bool> {
        let Some(synced) = &it.synced else { return Ok(false) };
        Ok(match self.stat_remote(d, p).await? {
            Some(now) => match self.rules(d).compare(synced, &now) {
                Verdict::Same => false,
                Verdict::Changed => true,
                Verdict::Restamped => self.synced_content_still_there(d, p, it, None, &now).await?.is_none(),
            },
            None => true,
        })
    }

    /// Whether the name, or a folder above it, is one that is never synced.
    pub(crate) fn is_ignored_path(&self, p: &RelPath) -> bool {
        !p.is_root()
            && (self.ignore.is_ignored(p.name())
                || p.ancestors()
                    .iter()
                    .any(|a| !a.is_root() && self.ignore.is_ignored(a.name())))
    }

    /// `was`: the record at `from` when the rename happened (see
    /// `handle_event`). If the record there now is a different item, the
    /// renamed local file is not it (found by the property test on macOS CI).
    pub async fn apply_local_move_checked(
        &self,
        d: &Drive,
        from: &RelPath,
        to: &RelPath,
        was: Option<Option<(Option<RemoteMeta>, Option<String>)>>,
    ) -> Result<Outcome> {
        let Some(it) = self.db.item(d.id, from)? else {
            // Never synced: the new name is just a new local item.
            tracing::info!(
                "rename {from} to {to} in {}: not in the cloud yet; uploading {to} (renames waiting: {:?})",
                d.display_name,
                self.db
                    .ops_for(d.id)?
                    .iter()
                    .filter(|o| o.kind == "move")
                    .map(|o| format!("{} {} {} {}", o.id, o.path, o.state, o.attempts))
                    .collect::<Vec<_>>()
            );
            // Something in the folder can be on record all the same, and it
            // left with it: not deleted (D-127).
            self.cloud_only_below(d, from, false)?;
            return self.reconcile(d, to, Want::Sync).await;
        };
        // Renamed to a name that is never synced (a temporary file's): the
        // cloud's copy is not moved there. Windows' ReplaceFile without a
        // backup name, and Office, save this way: the file is renamed to
        // "name~RF1a2b.TMP" or "~WRL0001.tmp", the new version takes its
        // name, the temporary one is deleted. Moved in the cloud, the
        // temporary name stayed there for good, since nothing about an
        // ignored name is ever synced, its delete included (found by the
        // retest kit's check 3b, D-049). What is at the old name now is
        // compared with its record instead: a file there is an edit, none
        // is a delete, which keeps the cloud's copy in Arborclone's Trash.
        //
        // A folder, or a cloud-only file, that is still there under such a
        // name was saved by no program that way: the person renamed it, and
        // what it stands for is only in the cloud. It is shown there again,
        // as for every rename that isn't done in the cloud, and never goes
        // to the Trash (D-141).
        if self.is_ignored_path(to) && !self.is_ignored_path(from) {
            tracing::info!(
                "rename {from} to {to} in {}: {to} is a name that is never synced; not renamed in the cloud",
                d.display_name
            );
            let there = self.status_here(d, to)?;
            if there != LocalStatus::Absent {
                if let Err(e) = disk_step(|| self.provider.mark_excluded(d, to)) {
                    tracing::debug!("{e:#}");
                }
            }
            if matches!(there, LocalStatus::Dir | LocalStatus::Placeholder) {
                self.restore_placeholder_at(d, &it)?;
            }
            return self.reconcile(d, from, Want::Sync).await;
        }
        // The new name is gone again already: nothing to rename in the
        // cloud. Editors save this way (Windows' ReplaceFile: the file is
        // renamed to a backup name, the new version takes its name, the
        // backup is deleted). Moving the cloud file to the backup name
        // would take the cloud's version out of the way of the three-way
        // rules: a file changed on both sides lost the cloud's change with
        // no conflict copy (found reproducing retest item 3, D-039). So
        // what is at the old name now is compared with its record, as an
        // edit. (Only when something is at the old name again: a file
        // renamed twice in a row still moves, one step after the other.)
        //
        // Only when the cloud's copy changed too: then it is a conflict, and
        // both versions are kept. Otherwise the rename and the delete run as
        // they came, so the old content stays in Arborclone's Trash: the same
        // steps are also a user renaming a file, deleting it and making a
        // new one under the old name (found by the property test).
        if !it.is_dir
            && self.status_here(d, to)? == LocalStatus::Absent
            && matches!(self.status_here(d, from)?, LocalStatus::File(_))
            && self.cloud_changed_since_sync(d, from, &it).await?
        {
            self.db.log_activity(
                Some(d.id),
                Some(from),
                "rename",
                &format!("{from} was saved by replacing it{}", crate::db::NOT_RENAMED_END),
                false,
            );
            return self.reconcile(d, from, Want::Sync).await;
        }
        if let Some(was) = was {
            let now = (it.synced.clone(), it.remote.as_ref().and_then(|r| r.id.clone()));
            let same = match was {
                // Nothing was recorded at `from` when the user renamed it.
                // The record there now is still this file if it was made by
                // uploading exactly the file now at `to`: renamed while its
                // first upload was on its way (finding 8). A cloud item renamed
                // onto `from` meanwhile has another file's fingerprint.
                None => {
                    it.synced.is_some()
                        && !it.is_dir
                        && matches!(self.status_here(d, to)?, LocalStatus::File(fp) if it.local_base == Some(fp))
                }
                Some((synced, id)) => id == now.1 && (id.is_some() || synced == now.0),
            };
            if !same {
                tracing::info!(
                    "rename {from} to {to} in {}: {from} is now a different cloud item; {to} is uploaded as a new file",
                    d.display_name
                );
                self.restore_placeholder_at(d, &it)?;
                return self.reconcile(d, to, Want::Sync).await;
            }
        }
        if it.synced.is_none() && it.remote.is_none() {
            tracing::info!(
                "rename {from} to {to} in {}: {from} was never in the cloud; {to} is uploaded",
                d.display_name
            );
            self.db.delete_subtree(d.id, from)?;
            return self.reconcile(d, to, Want::Sync).await;
        }
        // Only rename in the cloud what the local item really is: a synced
        // file or folder, or a placeholder that stayed a placeholder. A new
        // local file that happens to sit where a cloud file appeared is not
        // that cloud file (found by the property test).
        let to_status = self.status_here(d, to)?;
        let corresponds = if it.is_dir {
            it.synced.is_some() || it.remote.as_ref().map(|r| r.is_dir).unwrap_or(false)
        } else {
            // Or deleted right after the rename, under its new name: renamed
            // in the cloud, and then its delete counts (D-127).
            let deleted_since = to_status == LocalStatus::Absent && self.reported_gone(d.id, to, to)?;
            it.synced.is_some()
                || (it.local_state == LocalState::Placeholder
                    && (to_status == LocalStatus::Placeholder || deleted_since))
        };
        if !corresponds {
            tracing::info!(
                "rename {from} to {to} in {}: {to} is not the cloud item at {from}; {to} is uploaded as a new file",
                d.display_name
            );
            self.restore_placeholder_at(d, &it)?;
            return self.reconcile(d, to, Want::Sync).await;
        }
        // Never move onto something that exists in the cloud.
        let expected_id = it.remote.as_ref().or(it.synced.as_ref()).and_then(|m| m.id.clone());
        if let Some(there) = self.stat_remote(d, to).await? {
            if expected_id.is_some() && there.id == expected_id && there.is_dir == it.is_dir {
                // This very item: it got the same new name in the cloud. The
                // record follows, and there is nothing to rename any more.
                self.db.move_subtree(d.id, from, to)?;
                if let Some(mut moved) = self.db.item(d.id, to)? {
                    moved.remote = Some(there);
                    self.db.upsert_item(&moved)?;
                }
                self.settle_renamed(d, to, true)?;
                self.db.log_activity(
                    Some(d.id),
                    Some(to),
                    "rename",
                    &format!("Renamed {from} to {to}"),
                    false,
                );
                if it.is_dir && disk_step(|| self.provider.is_populated(d, to)) {
                    self.queue_local_children(d, to)?;
                }
                return self.reconcile(d, to, Want::Sync).await;
            }
            tracing::info!(
                "rename {from} to {to} in {}: {to} already exists in the cloud; not renamed there",
                d.display_name
            );
            self.restore_placeholder_at(d, &it)?;
            return self.reconcile(d, to, Want::Sync).await;
        }
        let r = self.stat_remote(d, from).await?;
        let same_object = match (&r, &expected_id) {
            (Some(r), Some(id)) => r.id.as_deref() == Some(id.as_str()),
            (Some(r), None) => r.is_dir == it.is_dir,
            (None, _) => false,
        };
        if !same_object {
            // Moved or deleted remotely too. A listing tells which (rule 11).
            self.index_dir(d, &from.parent().unwrap_or_default()).await?;
            if let Some(id) = &expected_id {
                if let Some(moved) = self.db.item_by_remote_id(d.id, id)? {
                    if &moved.path != from && &moved.path != to {
                        // Remote name wins.
                        self.relocate_local(d, to, &moved.path, None)?;
                        self.settle_renamed(d, &moved.path, false)?;
                        if let Some(new) = self.db.item(d.id, from)? {
                            // The cloud has made something new under the old
                            // name since; that was never here.
                            self.restore_placeholder_at(d, &new)?;
                        }
                        self.db.log_activity(
                            Some(d.id),
                            Some(&moved.path),
                            "rename",
                            &format!(
                                "{from} was renamed to {to} here and to {} in the cloud; kept the cloud name",
                                moved.path
                            ),
                            false,
                        );
                        return self.reconcile(d, &moved.path, Want::Sync).await;
                    }
                }
            }
            // Deleted remotely: keep the local item and upload it as new.
            tracing::info!(
                "rename {from} to {to} in {}: {from} was deleted in the cloud; {to} is uploaded as a new file",
                d.display_name
            );
            self.db.delete_subtree(d.id, from)?;
            return self.reconcile(d, to, Want::Sync).await;
        }
        // The cloud's copy, looked at a moment ago, is still the version
        // last synced: then what the rename does to its record (services
        // stamp a renamed file with the rename's time; Drime does) is this
        // rename's doing and not a new version (N4 of the 6 Dec retest:
        // "Renamed big.jpg to big2.jpg", then "Downloaded big2.jpg").
        let unchanged_before = match (&r, &it.synced) {
            (Some(r), Some(s)) => !it.is_dir && self.rules(d).same(s, r),
            _ => false,
        };
        // While the call is under way a look at the cloud may find the
        // item at neither name, or at Drime's temporary one (D-080).
        let renaming = Renaming::start(self, d.id, from);
        let moved = if it.is_dir {
            self.cloud(d).movedir(from, to).await.map_err(anyhow::Error::from)
        } else {
            self.cloud(d)
                .movefile(from, to)
                .await
                .with_context(|| format!("renaming {from} to {to}"))
        };
        moved?;
        // The record follows, unless a look at the cloud between the
        // rename and its answer has taken it to the new name already:
        // moving "nothing" there would remove it, and the next rename of
        // a chain would upload the file as a new one (2d on OneDrive in
        // the round of 10 Dec, D-056).
        if self.db.item(d.id, from)?.is_some() {
            self.db.move_subtree(d.id, from, to)?;
        } else {
            tracing::info!(
                "rename {from} to {to} in {}: the record was no longer at {from} when the cloud answered",
                d.display_name
            );
            if self.db.item(d.id, to)?.is_none() {
                let mut back = it.clone();
                back.path = to.clone();
                self.db.upsert_item(&back)?;
            }
        }
        // The record is at the new name: a look now finds it there.
        drop(renaming);
        self.settle_renamed(d, to, true)?;
        if !it.is_dir && self.status_here(d, from)? == LocalStatus::Placeholder && self.is_empty_entry(d, from)? {
            // Shown there again while the rename could not be done.
            self.provider.remove_local(d, from)?;
        }
        // Remote metadata at the new path (IDs usually survive a move).
        if let Some(nr) = self.stat_remote(d, to).await? {
            if let Some(mut moved) = self.db.item(d.id, to)? {
                // Same size and, where there is one, the same hash as
                // before the rename: the same content under its new name.
                let same_content = unchanged_before
                    && r.as_ref().is_some_and(|b| {
                        b.size == nr.size && (b.hash.is_none() || nr.hash.is_none() || b.hash == nr.hash)
                    });
                if same_content && moved.synced.is_some() {
                    moved.synced = Some(nr.clone());
                }
                moved.remote = Some(nr);
                self.db.upsert_item(&moved)?;
            }
        }
        tracing::info!("renamed {from} to {to} in {}", d.display_name);
        self.db.log_activity(
            Some(d.id),
            Some(to),
            "rename",
            &format!("Renamed {from} to {to}"),
            false,
        );
        // Rule 10: the content may have changed remotely too.
        if it.is_dir {
            // Something written into the folder just before the rename is
            // reported by Windows' folder watcher after the rename, under
            // the old name, which no longer exists: look in the folder and
            // each known subfolder for what is not recorded yet (13 Dec),
            // rather than leave it to the scan a minute later. Only folders
            // Windows has filled: reading one it has not would make it ask
            // for the cloud's listing, and nothing new can be in it.
            if disk_step(|| self.provider.is_populated(d, to)) {
                self.queue_local_children(d, to)?;
            }
            for c in self.db.subtree(d.id, to)? {
                if c.is_dir {
                    if c.path != *to && disk_step(|| self.provider.is_populated(d, &c.path)) {
                        self.queue_local_children(d, &c.path)?;
                    }
                } else if c.local_state != LocalState::Placeholder {
                    self.enqueue_reconcile(d.id, &c.path, 0)?;
                }
            }
            Ok(Outcome::Done)
        } else {
            self.reconcile(d, to, Want::Sync).await
        }
    }
}

impl Engine {
    /// Follow a cloud rename locally: move `from` to `to`, but never over
    /// something that exists at `to`. In that case the local item at `from`
    /// stays (and is uploaded as new) and the rows now at `to` lose their
    /// baseline, so the next reconcile keeps both versions (rule 9).
    /// Whether the local item was moved.
    ///
    /// `after`: the rename made here that gave the item the name `from`, if
    /// one did.
    pub(crate) fn relocate_local(&self, d: &Drive, from: &RelPath, to: &RelPath, after: Option<i64>) -> Result<bool> {
        let src = self.status_here(d, from)?;
        let dst = self.status_here(d, to)?;
        // A file at `from` that is not the renamed item: that one was only in
        // the cloud, and another file was renamed or saved onto its name
        // here. It stays (found by the property test, D-121). So does a new
        // file saved there after a rename made here, still waiting, took the
        // item away, or after it was deleted here: moved along, it overwrote
        // the item in the cloud, or became a conflict copy of it (D-141).
        let other = match (src, self.db.item(d.id, to)?) {
            (LocalStatus::File(fp), Some(it)) => {
                !it.is_dir
                    && it.local_base != Some(fp)
                    && (matches!(it.local_state, LocalState::Placeholder | LocalState::Trashed)
                        || self.left_by_rename(d.id, from, after)?)
            }
            _ => false,
        };
        // A folder doesn't go into itself: the cloud moved it into another
        // one that has the name it was given here (D-127).
        let into_itself = to.starts_with(from);
        if src != LocalStatus::Absent && dst == LocalStatus::Absent && !other && !into_itself {
            self.provider.rename_local(d, from, to)?;
            self.show_what_was_hidden(d, from)?;
            return Ok(true);
        }
        if src == LocalStatus::Placeholder && self.is_empty_entry(d, from)? {
            // Only the entry of the renamed item, which has no content here
            // and is recorded at `to` now: left there, it stood for nothing
            // and couldn't be opened (D-125).
            self.provider.remove_local(d, from)?;
        } else if src != LocalStatus::Absent {
            // The local item stays at `from`. Nothing else may queue it: when
            // a pending local move is dropped (rule 11), its event is spent
            // (found by the property test on macOS CI).
            self.enqueue_reconcile(d.id, from, 0)?;
            for c in self.db.subtree(d.id, from)? {
                if !c.is_dir && c.local_state != LocalState::Placeholder {
                    self.enqueue_reconcile(d.id, &c.path, 0)?;
                }
            }
        }
        let mut rows = self.db.subtree(d.id, to)?;
        if let Some(it) = self.db.item(d.id, to)? {
            if !rows.iter().any(|r| r.path == it.path) {
                rows.push(it);
            }
        }
        rows.sort_by_key(|r| r.path.depth());
        for mut r in rows {
            let st = self.status_here(d, &r.path)?;
            if !r.is_dir {
                r.synced = None;
                r.local_base = None;
                r.dirty = false;
                r.local_state = if matches!(st, LocalStatus::File(_)) {
                    LocalState::Downloaded
                } else {
                    LocalState::Placeholder
                };
            }
            self.db.upsert_item(&r)?;
            if st == LocalStatus::Absent {
                self.not_seen_yet(d, &r.path)?;
                let parent = r.path.parent().unwrap_or_default();
                if disk_step(|| self.provider.is_populated(d, &parent)) {
                    self.show_here(d, &parent, &[r.meta()])?;
                }
            }
        }
        Ok(false)
    }

    /// Whether a rename made here that still waits took what was at `p` away,
    /// one newer than the step `after`.
    fn left_by_rename(&self, d: DriveId, p: &RelPath, after: Option<i64>) -> Result<bool> {
        let newer = |o: &crate::db::Op| after.is_none_or(|a| o.id > a);
        Ok(self.renamed_away(d, newer)?.iter().any(|m| p.starts_with(m)))
    }

    /// The rename `op` failed for good. What was cloud-only left the old name
    /// and is only in the cloud, still under it: a file saved there from now
    /// on, or already, is a new one and never an edit of it (D-141). One with
    /// content here keeps its record, by which the rename is found again.
    pub(crate) fn rename_failed(&self, op: &crate::db::Op) -> Result<()> {
        let Some(from) = super::ops::move_from(op) else {
            return Ok(());
        };
        let others = self.renamed_away(op.drive_id, |o| o.id != op.id && o.state != "failed")?;
        let mut rows = self.db.subtree(op.drive_id, &from)?;
        rows.extend(self.db.item(op.drive_id, &from)?);
        for mut r in rows {
            if r.is_dir
                || r.local_state != LocalState::Placeholder
                || r.remote.is_none()
                || r.synced.is_none()
                || others.iter().any(|m| r.path.starts_with(m))
            {
                continue;
            }
            r.synced = None;
            r.local_base = None;
            self.db.upsert_item(&r)?;
            if r.path == from {
                // Tried again, the rename must still know its file.
                let mut payload = op.payload.clone();
                let id = r.remote.and_then(|m| m.id);
                payload["was"] = serde_json::json!((None::<RemoteMeta>, id));
                self.db.redirect_op(op.id, &op.path, &payload)?;
            }
        }
        Ok(())
    }

    /// Whether the cloud-only entry at `p` stands for nothing: nothing is on
    /// record there, and nothing was renamed to that name here.
    fn is_empty_entry(&self, d: &Drive, p: &RelPath) -> Result<bool> {
        Ok(
            self.db.item(d.id, p)?.is_none()
                && !self.db.ops_for(d.id)?.iter().any(|o| o.kind == "move" && o.path == *p),
        )
    }

    /// Renames made here that still wait, of something in the folder the
    /// cloud renamed from `from` to `to` or into it, go on in the folder's
    /// new place: what they renamed is there now. Left with the old names,
    /// they found nothing on record and were dropped (D-127).
    fn renames_follow(
        &self,
        d: &Drive,
        from: &RelPath,
        to: &RelPath,
        which: impl Fn(&crate::db::Op) -> bool,
    ) -> Result<()> {
        let inside = |p: &RelPath| if p == from { None } else { p.rebase(from, to) };
        for op in self.db.ops_for(d.id)? {
            if op.kind != "move" || !which(&op) {
                continue;
            }
            let old_from = op.payload.get("from").and_then(|f| f.as_str()).and_then(RelPath::new);
            let (new_from, new_to) = (old_from.as_ref().and_then(inside), inside(&op.path));
            if new_from.is_none() && new_to.is_none() {
                continue;
            }
            let path = new_to.unwrap_or_else(|| op.path.clone());
            let mut payload = op.payload.clone();
            if let Some(f) = new_from {
                payload["from"] = f.as_str().into();
            }
            tracing::info!(
                "the rename to {} follows {from}, renamed to {to} in the cloud: now to {path}",
                op.path
            );
            self.db.redirect_op(op.id, &path, &payload)?;
        }
        Ok(())
    }

    /// The folder or file at `at` has just got this name, by a rename in the
    /// cloud or by one made here (`ours`). What is on record in it and isn't
    /// here went another way: renamed or moved here (its own step takes the
    /// record along), new in the cloud while the rename waited, or lost to
    /// another rename. Nobody deleted it, so it is shown as cloud-only and
    /// never goes to the Trash (D-127). Only a delete reported under the new
    /// name, while a rename made here waited, is one.
    fn settle_renamed(&self, d: &Drive, at: &RelPath, ours: bool) -> Result<()> {
        let mut rows = self.db.subtree(d.id, at)?;
        rows.sort_by_key(|r| r.path.depth());
        let moved_away = self.renamed_away(d.id, |o| o.path != *at)?;
        let mut here = Vec::new();
        for mut r in rows {
            if r.unsyncable.is_some() {
                continue;
            }
            if r.local_state == LocalState::Trashed {
                if self.db.pending_trash_covering(d.id, &r.path)?.is_some() {
                    continue;
                }
                // Deleted here before, under the old name. Its entry in the
                // Trash stands for nothing in the cloud any more, and left as
                // it was, this was shown nowhere.
                r.local_state = LocalState::Placeholder;
                self.db.upsert_item(&r)?;
                self.enqueue_reconcile(d.id, &r.path, 0)?;
            }
            if self.status_here(d, &r.path)? != LocalStatus::Absent {
                here.push(r.path);
                continue;
            }
            if moved_away.iter().any(|m| r.path.starts_with(m)) || (ours && self.reported_gone(d.id, &r.path, at)?) {
                continue;
            }
            if !r.is_dir && r.local_state != LocalState::Placeholder {
                tracing::info!(
                    "{} is not in {at}, renamed a moment ago; showing it as cloud-only",
                    r.path
                );
            }
            self.show_again(d, &r)?;
            if self.pinned(d.id, &r.path)? {
                self.enqueue_reconcile(d.id, &r.path, 0)?;
            }
        }
        // From here on, one of these that is missing was deleted.
        self.db.note_seen_here(d.id, &here, true)?;
        Ok(())
    }

    /// The system said that `p` was deleted here. Known until the step for
    /// it is done, and only while the service runs: a delete that is
    /// forgotten brings a file back, never the other way round (D-127).
    fn note_said_deleted(&self, d: DriveId, p: &RelPath) {
        self.said_deleted.lock().unwrap().insert((d, p.as_str().to_string()));
    }

    pub(crate) fn said_deleted(&self, d: DriveId, p: &RelPath) -> bool {
        let g = self.said_deleted.lock().unwrap();
        !g.is_empty() && g.contains(&(d, p.as_str().to_string()))
    }

    pub(crate) fn forget_said_deleted(&self, d: DriveId, p: &RelPath) {
        self.said_deleted.lock().unwrap().remove(&(d, p.as_str().to_string()));
    }

    /// `first` renamed something to `at` here, and before it ran, that was
    /// renamed again. What is on record at `at` now, and wasn't when it got
    /// that name, is new in the cloud: the renamed file or folder stood in
    /// front of it, and it was never here. The next look puts it there; not
    /// done at once, as a program can be about to use that name again. What
    /// was there before was deleted or replaced here (D-127).
    fn stood_in_front(&self, d: DriveId, at: &RelPath, first: &crate::db::Op) -> Result<()> {
        let over = first
            .payload
            .get("over")
            .cloned()
            .and_then(|o| serde_json::from_value::<Option<RemoteMeta>>(o).ok())
            .flatten();
        let Some(it) = self.db.item(d, at)? else { return Ok(()) };
        if it.local_state == LocalState::Trashed || (over.is_some() && it.remote == over) {
            return Ok(());
        }
        let drive = self.drive(d)?;
        for mut r in self.db.subtree(d, at)? {
            if r.local_state == LocalState::Trashed || self.status_here(&drive, &r.path)? != LocalStatus::Absent {
                continue;
            }
            r.local_state = LocalState::Placeholder;
            if !r.is_dir {
                r.local_base = None;
                r.synced = None;
                r.dirty = false;
            }
            self.db.upsert_item(&r)?;
            self.not_seen_yet(&drive, &r.path)?;
            self.enqueue_reconcile(d, &r.path, self.settings.debounce_ms)?;
        }
        Ok(())
    }

    /// What is on record in a folder that has no record of its own yet: a
    /// file in a new folder can be uploaded, and freed, before the folder is
    /// on record. Renamed then, each is renamed in the cloud by itself; the
    /// folder's own rename finds nothing to go by (D-127).
    fn on_record_inside(&self, d: DriveId, p: &RelPath) -> Result<Vec<Item>> {
        let mut rows = self.db.subtree(d, p)?;
        rows.retain(|r| r.local_state != LocalState::Trashed && r.unsyncable.is_none());
        rows.sort_by_key(|r| r.path.depth());
        let mut top: Vec<Item> = Vec::new();
        for r in rows {
            if r.path != *p && !top.iter().any(|t| r.path.starts_with(&t.path)) {
                top.push(r);
            }
        }
        Ok(top)
    }

    pub(crate) fn forget_all_said_deleted(&self, d: DriveId) {
        self.said_deleted.lock().unwrap().retain(|(id, _)| *id != d);
    }

    /// `from` was renamed to `to` here. What was deleted in it a moment
    /// before is a delete under the new name; what was deleted at the new
    /// name before was something else.
    fn deletes_go_along(&self, d: DriveId, from: &RelPath, to: &RelPath) -> Result<()> {
        let gone: Vec<RelPath> = {
            let mut g = self.said_deleted.lock().unwrap();
            g.retain(|(id, p)| *id != d || !RelPath::new(p).is_some_and(|p| p.starts_with(to)));
            let of = g.iter().filter(|(id, _)| *id == d);
            of.filter_map(|(_, p)| RelPath::new(p))
                .filter(|p| p != from)
                .filter_map(|p| p.rebase(from, to))
                .collect()
        };
        for p in gone {
            self.note_said_deleted(d, &p);
            self.enqueue_reconcile(d, &p, self.settings.debounce_ms)?;
            self.db.note_gone(d, &p, self.now(), false)?;
        }
        Ok(())
    }

    /// Whether the system said that `p`, or a folder above it inside `at`,
    /// was deleted here, and its step still waits.
    fn reported_gone(&self, d: DriveId, p: &RelPath, at: &RelPath) -> Result<bool> {
        for a in std::iter::once(p.clone()).chain(p.ancestors()) {
            if a.starts_with(at) && self.said_deleted(d, &a) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The old names of the renames made here that are not done yet.
    fn renamed_away(&self, d: DriveId, which: impl Fn(&crate::db::Op) -> bool) -> Result<Vec<RelPath>> {
        Ok(self
            .db
            .ops_for(d)?
            .iter()
            .filter(|o| o.kind == "move" && which(o))
            .filter_map(|o| o.payload.get("from").and_then(|f| f.as_str()).and_then(RelPath::new))
            .collect())
    }

    /// What was here at `at` has just moved to the name the cloud gave it.
    /// Whatever is on record at `at` now is something else, which the cloud
    /// has under that name and which that file or folder stood in front of:
    /// none of it was ever here, whatever the record says. It is put there,
    /// and is never taken for deleted (found by the property test, D-121 and
    /// D-125).
    pub(crate) fn show_what_was_hidden(&self, d: &Drive, at: &RelPath) -> Result<()> {
        self.cloud_only_below(d, at, true)
    }

    /// What is on record at `at` and in it (`itself`: `at` too), and isn't
    /// here: shown as cloud-only again, as something nobody has seen here. A
    /// new file under such a name is kept beside it.
    fn cloud_only_below(&self, d: &Drive, at: &RelPath, itself: bool) -> Result<()> {
        // Renamed away here: that rename's step takes the record along.
        let mut moved_away = self.renamed_away(d.id, |_| true)?;
        if !itself {
            // The rename of `at` itself is the step that asks.
            moved_away.retain(|m| m != at);
        }
        let mut rows = self.db.subtree(d.id, at)?;
        rows.sort_by_key(|r| r.path.depth());
        for r in rows {
            if (!itself && r.path == *at)
                || r.local_state == LocalState::Trashed
                || r.unsyncable.is_some()
                || moved_away.iter().any(|m| r.path.starts_with(m))
            {
                continue;
            }
            match self.status_here(d, &r.path)? {
                LocalStatus::Absent => {}
                // What was here has left, so a file here now is a new one and
                // no edit of the cloud's: without its baseline both are kept
                // (issue #81). With the recorded size and time it is the old
                // one, renamed back.
                LocalStatus::File(fp) if !r.is_dir && r.local_base != Some(fp) => {
                    self.enqueue_reconcile(d.id, &r.path, 0)?;
                }
                _ => continue,
            }
            self.show_again(d, &r)?;
        }
        Ok(())
    }

    /// The cloud item at `it.path` is still there but the local one moved
    /// away (or never was it): show it as a placeholder again.
    fn restore_placeholder_at(&self, d: &Drive, it: &Item) -> Result<()> {
        self.show_again(d, it)?;
        if it.is_dir {
            // What was in the folder went with it, and is still in the cloud
            // as well: without this it was taken for deleted (D-125).
            self.cloud_only_below(d, &it.path, false)?;
        }
        Ok(())
    }

    fn show_again(&self, d: &Drive, it: &Item) -> Result<()> {
        if it.remote.is_none() {
            self.db.delete_subtree(d.id, &it.path)?;
            return Ok(());
        }
        let mut it = it.clone();
        let absent = self.status_here(d, &it.path)? == LocalStatus::Absent;
        if !it.is_dir {
            it.local_base = None;
            it.synced = None;
            it.dirty = false;
        }
        if !it.is_dir || absent {
            // Also a folder: on record as being here, the next change of its
            // record would say that it was seen here.
            it.local_state = LocalState::Placeholder;
        }
        self.db.upsert_item(&it)?;
        if absent {
            self.not_seen_yet(d, &it.path)?;
            let parent = it.path.parent().unwrap_or_default();
            if disk_step(|| self.provider.is_populated(d, &parent)) {
                self.show_here(d, &parent, &[it.meta()])?;
            }
        }
        Ok(())
    }
}

/// Split a local file path into (directory as rclone fs, file name).
/// The setting that says the one-time repair of [`Engine::scan_drive`] is
/// done for a drive, or not needed.
pub(super) fn missing_placeholders_key(drive: DriveId) -> String {
    format!("repair:missing-placeholders:{drive}")
}

pub(crate) fn split_local(path: &Path) -> Result<(String, String)> {
    let dir = path
        .parent()
        .ok_or_else(|| anyhow!("{} has no parent folder", path.display()))?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| anyhow!("{} has no usable name", path.display()))?;
    // As rclone's local backend names them (D-071: on Windows `a？` on disk
    // is its `a?`).
    Ok((
        crate::names::rclone_local_path(&dir.display().to_string()),
        crate::names::rclone_local_path(name),
    ))
}

/// Whether two files hold the same bytes, read in chunks (audiobooks are
/// several GB).
fn files_equal_streaming(a: &Path, b: &Path) -> bool {
    use std::io::Read;
    let (Ok(mut x), Ok(mut y)) = (std::fs::File::open(a), std::fs::File::open(b)) else {
        return false;
    };
    let (mut bx, mut by) = (vec![0u8; 1 << 20], vec![0u8; 1 << 20]);
    loop {
        let Ok(n) = read_full(&mut x, &mut bx) else {
            return false;
        };
        let Ok(m) = read_full(&mut y, &mut by) else {
            return false;
        };
        if n != m || bx[..n] != by[..m] {
            return false;
        }
        if n == 0 {
            return true;
        }
    }
    fn read_full(f: &mut std::fs::File, buf: &mut [u8]) -> std::io::Result<usize> {
        let mut got = 0;
        while got < buf.len() {
            let n = f.read(&mut buf[got..])?;
            if n == 0 {
                break;
            }
            got += n;
        }
        Ok(got)
    }
}

/// [`file_sum`] on a thread of its own, never on the service's async
/// workers: a 4 GB file read there kept the service from answering for
/// seconds (round of 10 Dec, check 12 on Drime; D-065).
pub(crate) async fn file_sum_apart(path: PathBuf) -> std::io::Result<String> {
    tokio::task::spawn_blocking(move || file_sum(&path))
        .await
        .map_err(std::io::Error::other)?
}

/// SHA-256 of a file's content, in hex, read in chunks.
pub(crate) fn file_sum(path: &Path) -> std::io::Result<String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn files_equal(a: &Path, b: &Path) -> bool {
    match (std::fs::read(a), std::fs::read(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

/// Whether an error is worth retrying (rate limits, network, changing sources).
pub fn is_retryable(e: &anyhow::Error) -> bool {
    for cause in e.chain() {
        if let Some(r) = cause.downcast_ref::<RcloneError>() {
            return r.is_retryable();
        }
    }
    true
}

/// A rename made here being done in the cloud, in [`Engine::renaming`]
/// from its call until its record is at the new name (or the step ends
/// any other way).
struct Renaming<'a> {
    eng: &'a Engine,
    key: (DriveId, String),
}

impl<'a> Renaming<'a> {
    fn start(eng: &'a Engine, d: DriveId, from: &RelPath) -> Self {
        let key = (d, from.as_str().to_string());
        eng.renaming.lock().unwrap().insert(key.clone());
        Renaming { eng, key }
    }
}

impl Drop for Renaming<'_> {
    fn drop(&mut self) {
        self.eng.renaming.lock().unwrap().remove(&self.key);
    }
}

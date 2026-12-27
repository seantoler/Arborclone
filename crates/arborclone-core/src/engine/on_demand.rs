//! What the panel offers for one file or folder (the menus batch, D-114):
//! which actions make sense now, "Download now", "Free up space" and the
//! page on the web. The menu asks once, when it opens; each action looks
//! again for itself, since a file can change while a menu is open.

use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Result};
use serde::Serialize;
use serde_json::json;

use super::apart::disk_step;
use super::sync::Outcome;
use super::web;
use super::Engine;
use crate::moving::needed;
use crate::types::*;

/// What can be done with an item now. What can't is left out of the menu.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ItemActions {
    /// It is there, on this computer or in the cloud: Open, Show in folder.
    pub there: bool,
    pub is_dir: bool,
    pub download: bool,
    pub free: bool,
    pub web_url: Option<String>,
}

/// A download that doesn't start, or stops: not enough room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NoRoom {
    /// The disk that is too full, by a folder on it.
    pub at: PathBuf,
    /// Free bytes asked for, some to spare included.
    pub needed: u64,
    pub free: u64,
}

/// The answer to "Download now".
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadNow {
    Started,
    NoRoom(NoRoom),
}

/// What is under a folder, as the index has it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Under {
    /// Files only in the cloud, and their size.
    pub cloud_only: u64,
    pub cloud_only_bytes: u64,
    pub largest: u64,
    pub downloaded: u64,
    /// Files with something the cloud doesn't have yet.
    pub not_uploaded: u64,
}

fn now_payload() -> serde_json::Value {
    json!({ "now": true })
}

impl Engine {
    /// The record of an item that is there: in the index, not in the Trash,
    /// not deleted or renamed here a moment ago.
    fn item_there(&self, d: &Drive, p: &RelPath) -> Result<Option<crate::db::Item>> {
        if d.state != DriveState::Connected || p.is_root() || !self.folder_there() {
            return Ok(None);
        }
        let Some(it) = self.db.item(d.id, p)? else {
            return Ok(None);
        };
        if it.local_state == LocalState::Trashed || it.unsyncable.is_some() {
            return Ok(None);
        }
        if self.status_here(d, p)? == LocalStatus::Absent {
            // Not listed yet by Windows: the first listed folder above it
            // must still hold the way to it.
            let mut at = p.clone();
            loop {
                let above = at.parent().unwrap_or_default();
                if disk_step(|| self.provider.is_populated(d, &above)) {
                    if self.status_here(d, &at)? == LocalStatus::Absent {
                        return Ok(None);
                    }
                    break;
                }
                if above.is_root() {
                    break;
                }
                at = above;
            }
        }
        Ok(Some(it))
    }

    /// Whether the drive can download or change anything now.
    fn can_work(d: &Drive) -> bool {
        d.state == DriveState::Connected && !d.paused && d.attention.is_none()
    }

    /// What the menu of a file or folder offers. Reads only, and asks no
    /// cloud.
    pub async fn item_actions(&self, drive: DriveId, p: &RelPath) -> Result<ItemActions> {
        let d = self.drive(drive)?;
        let Some(it) = self.item_there(&d, p)? else {
            return Ok(ItemActions::default());
        };
        let under = self.under(&d, &it)?;
        let web_url = match it.remote.as_ref().and_then(|r| r.id.clone()) {
            Some(id) => self.page_of(&d, &id, it.is_dir).await,
            None => None,
        };
        Ok(ItemActions {
            there: true,
            is_dir: it.is_dir,
            download: Self::can_work(&d)
                && it.remote.is_some()
                && (under.cloud_only > 0 || (it.is_dir && self.db.listed_at(d.id, p)?.is_none())),
            free: under.downloaded > 0
                && under.not_uploaded == 0
                && !self.pinned(d.id, p)?
                && !self.freeable(&d, p)?.is_empty(),
            web_url,
        })
    }

    /// The page on the web of an item in the Trash, which the cloud still
    /// has.
    pub async fn trash_web_url(&self, id: i64) -> Result<Option<String>> {
        let Some(t) = self.db.trash_entry(id)?.filter(|t| t.status == "pending") else {
            return Ok(None);
        };
        let d = self.drive(t.drive_id)?;
        let of = t.snapshot.items.iter().find(|(p, _)| p == &t.path);
        Ok(match of.and_then(|(_, m)| m.id.clone()) {
            Some(id) => self.page_of(&d, &id, t.is_dir).await,
            None => None,
        })
    }

    async fn page_of(&self, d: &Drive, id: &str, is_dir: bool) -> Option<String> {
        let u = self.underlying(&d.remote_name, &d.root_path).await;
        if u.storage == "local:" {
            return None;
        }
        // rclone's own settings of the sign-in: not a question to the cloud.
        let cfg = self
            .api
            .config_get(u.storage.trim_end_matches(':'))
            .await
            .unwrap_or_default();
        let kind = cfg.get("type").and_then(|v| v.as_str()).unwrap_or("");
        web::item_page(kind, id, is_dir, &cfg)
    }

    fn under(&self, d: &Drive, it: &crate::db::Item) -> Result<Under> {
        let mut u = self.db.under(d.id, &it.path)?;
        // Changes that are still waiting to be looked at or sent.
        for op in self.db.ops_for(d.id)? {
            if matches!(op.kind.as_str(), "reconcile" | "move" | "copyin" | "recover") && op.path.starts_with(&it.path)
            {
                u.not_uploaded += 1;
            }
        }
        Ok(u)
    }

    /// The files at or under `p` that "Free up space" takes off this
    /// computer: downloaded, in the cloud as they are here, and not marked
    /// "Always keep" themselves or by a folder around them.
    fn freeable(&self, d: &Drive, p: &RelPath) -> Result<Vec<crate::db::Item>> {
        let it = self.db.item(d.id, p)?.ok_or_else(|| anyhow!("{p} was not found"))?;
        let rows = if it.is_dir { self.db.subtree(d.id, p)? } else { vec![it] };
        let kept_dirs: Vec<RelPath> = rows
            .iter()
            .filter(|r| r.is_dir && r.pinned)
            .map(|r| r.path.clone())
            .collect();
        let mut out = Vec::new();
        for r in rows {
            if r.is_dir || r.pinned || r.local_state != LocalState::Downloaded || r.dirty || r.synced.is_none() {
                continue;
            }
            if kept_dirs.iter().any(|k| r.path.starts_with(k)) && self.pinned(d.id, &r.path)? {
                continue;
            }
            out.push(r);
        }
        Ok(out)
    }

    /// "Free up space" in the panel. Unlike File Explorer's, it takes no
    /// "Always keep" mark away: what is kept stays. The files that couldn't
    /// be freed (changed, or open in a program) are returned.
    pub fn free_unkept(&self, drive: DriveId, p: &RelPath) -> Result<Vec<RelPath>> {
        self.require_folder()?;
        let d = self.drive(drive)?;
        if self.item_there(&d, p)?.is_none() {
            bail!("{} isn't there any more.", p.name());
        }
        if self.pinned(d.id, p)? {
            bail!("{} is always kept on this device.", p.name());
        }
        self.stop_downloads_now(drive, p)?;
        let mut left = Vec::new();
        for f in self.freeable(&d, p)? {
            // Read again: with thousands of files, one can have been synced
            // or changed since the list was made.
            let Some(mut f) = self
                .db
                .item(d.id, &f.path)?
                .filter(|i| i.local_state == LocalState::Downloaded)
            else {
                continue;
            };
            if f.dirty || !self.free_file(&d, &mut f)? {
                left.push(f.path);
            }
        }
        self.db.log_activity(
            Some(d.id),
            Some(p),
            "free",
            &format!("Removed {p} from this device"),
            false,
        );
        Ok(left)
    }

    /// Drop the downloads that "Download now" still has waiting under `p`.
    fn stop_downloads_now(&self, drive: DriveId, p: &RelPath) -> Result<()> {
        for op in self.db.ops_for(drive)? {
            let mine = op.kind == "download_now" || (op.kind == "hydrate" && op.payload == now_payload());
            if mine && op.state == "pending" && op.path.starts_with(p) {
                self.db.take_pending_op(op.id)?;
            }
        }
        Ok(())
    }

    /// Whether `bytes` fit, the largest file being `largest`. A download is
    /// written beside the data folder first and then into the Arborclone
    /// folder, so for a moment one file is there twice. A disk that doesn't
    /// say how full it is doesn't stop a download.
    fn no_room(&self, bytes: u64, largest: u64) -> Option<NoRoom> {
        let folder = self.provider.folder_path();
        let short = |at: &Path, bytes: u64| -> Option<NoRoom> {
            let free = disk_step(|| self.provider.free_bytes(at))?;
            let needed = needed(bytes);
            (free < needed).then(|| NoRoom {
                at: at.to_path_buf(),
                needed,
                free,
            })
        };
        short(&folder, bytes + largest).or_else(|| short(&self.staging_dir, largest))
    }

    /// "Download now": everything at or under `p` that is only in the cloud
    /// is downloaded once. No "Always keep" mark is set or taken away, and
    /// what is added later stays in the cloud. Whether there is room is
    /// known at once, from the index; the rest is a journaled step, so that
    /// a restart doesn't lose it.
    pub fn download_now(&self, drive: DriveId, p: &RelPath) -> Result<DownloadNow> {
        self.require_folder()?;
        let d = self.drive(drive)?;
        if !Self::can_work(&d) {
            bail!("{} can't download anything now.", d.display_name);
        }
        let Some(it) = self.item_there(&d, p)?.filter(|i| i.remote.is_some()) else {
            bail!("{} isn't in the cloud any more.", p.name());
        };
        let u = self.db.under(d.id, &it.path)?;
        if let Some(n) = self.no_room(u.cloud_only_bytes, u.largest) {
            return Ok(DownloadNow::NoRoom(n));
        }
        self.db.enqueue_op("download_now", d.id, p, &json!({}), self.now())?;
        Ok(DownloadNow::Started)
    }

    /// The step: look at what the cloud has in the folder now, and queue a
    /// download for each file.
    pub(crate) async fn download_now_step(&self, d: &Drive, p: &RelPath) -> Result<Outcome> {
        if self.item_there(d, p)?.is_none() {
            return Ok(Outcome::Done);
        }
        if self.db.item(d.id, p)?.is_some_and(|i| i.is_dir) {
            let mut queue = vec![p.clone()];
            while let Some(dir) = queue.pop() {
                self.index_dir(d, &dir).await?;
                queue.extend(
                    self.db
                        .children(d.id, &dir)?
                        .into_iter()
                        .filter(|c| c.is_dir && c.unsyncable.is_none() && c.local_state != LocalState::Trashed)
                        .map(|c| c.path),
                );
            }
        }
        let u = self.db.under(d.id, p)?;
        if let Some(n) = self.no_room(u.cloud_only_bytes, u.largest) {
            self.say_no_room(d, p, &n);
            return Ok(Outcome::Done);
        }
        let rows = match self.db.item(d.id, p)? {
            Some(i) if i.is_dir => self.db.subtree(d.id, p)?,
            i => i.into_iter().collect(),
        };
        for r in rows {
            if !r.is_dir && r.local_state == LocalState::Placeholder && r.unsyncable.is_none() && r.remote.is_some() {
                self.db
                    .enqueue_op("hydrate", d.id, &r.path, &now_payload(), self.now())?;
            }
        }
        Ok(Outcome::Done)
    }

    /// Right before one of those files is downloaded: is it still wanted,
    /// and is there still room? If not, this one and the others waiting on
    /// the drive are dropped, with one line in All activity.
    pub(crate) fn may_download_now(&self, d: &Drive, p: &RelPath) -> Result<bool> {
        let Some(it) = self.db.item(d.id, p)? else {
            return Ok(false);
        };
        if it.local_state != LocalState::Placeholder {
            return Ok(false);
        }
        let size = it.remote.as_ref().map(|r| r.size.max(0) as u64).unwrap_or(0);
        if let Some(n) = self.no_room(size, size) {
            self.stop_downloads_now(d.id, &RelPath::root())?;
            self.say_no_room(d, p, &n);
            return Ok(false);
        }
        Ok(true)
    }

    fn say_no_room(&self, d: &Drive, p: &RelPath, n: &NoRoom) {
        self.db.log_activity(
            Some(d.id),
            Some(p),
            "download",
            &format!(
                "Could not download {p}: not enough space. {}",
                room_line(n.needed, n.free)
            ),
            true,
        );
    }
}

/// "12.4 GB needed with room to spare, 3.1 GB free."
fn room_line(needed: u64, free: u64) -> String {
    let gb = |b: u64| format!("{:.1} GB", b as f64 / 1e9);
    format!("{} needed with room to spare, {} free.", gb(needed), gb(free))
}

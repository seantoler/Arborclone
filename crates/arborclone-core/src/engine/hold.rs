//! The whole Arborclone folder missing (D-092): at a start or while
//! running, everything waits. No step runs, no cloud is asked, no record
//! changes; when the folder is back, syncing goes on where it was.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Result;

use super::apart::disk_step;
use super::Engine;
use crate::folder::{DriveFolderMissing, FolderMissing};
use crate::types::*;

/// How long a step that met the missing folder waits before the next look.
pub(crate) const FOLDER_WAIT_MS: i64 = 2_000;

/// Older than this, the remembered look at the folder is made anew.
const SEEN_FOR: Duration = Duration::from_secs(3);

/// The last look at the Arborclone folder, for showing only (D-095).
#[derive(Default)]
pub(crate) struct FolderSeen(Mutex<Seen>);

#[derive(Default)]
struct Seen {
    /// What the look found and when it ended.
    last: Option<(bool, Instant)>,
    /// The number of the look `last` is from, and of the newest one begun:
    /// a slow look must not replace what a later one found.
    from: u64,
    begun: u64,
    /// A look in the background is under way.
    looking: bool,
}

/// Ends the look in the background, whatever became of it.
struct Looking(Arc<FolderSeen>);
impl Drop for Looking {
    fn drop(&mut self) {
        self.0 .0.lock().unwrap().looking = false;
    }
}

impl FolderSeen {
    fn begin(&self) -> u64 {
        let mut s = self.0.lock().unwrap();
        s.begun += 1;
        s.begun
    }
    fn found(&self, look: u64, there: bool) {
        let mut s = self.0.lock().unwrap();
        if look > s.from {
            s.from = look;
            s.last = Some((there, Instant::now()));
        }
    }
}

impl Engine {
    /// Whether the Arborclone folder is there, for **showing** only: the
    /// last look's answer, at once, never waiting for the disk. When that
    /// look is older than about 3 s, a new one starts on a thread of its
    /// own, one at a time; until it ends, however long that takes, the last
    /// answer stands. Nobody asking, nobody looks.
    ///
    /// Whatever changes files, records, the Trash or a cloud, or tells
    /// whether a file was deleted, asks `folder_there`.
    pub fn folder_there_shown(&self) -> bool {
        let (there, look) = {
            let mut s = self.folder_seen.0.lock().unwrap();
            let Some((there, at)) = s.last else {
                // Nothing known yet (the service looks at its start).
                drop(s);
                return self.folder_there_noted();
            };
            if s.looking || at.elapsed() < SEEN_FOR {
                return there;
            }
            s.looking = true;
            s.begun += 1;
            (there, s.begun)
        };
        // A plain thread and not one of tokio's: those are waited for when
        // the service stops, and a disk can keep a look for minutes.
        let done = Looking(self.folder_seen.clone());
        let (provider, was_missing) = (self.provider.clone(), self.folder_was_missing.clone());
        let started = std::thread::Builder::new().name("folder look".into()).spawn(move || {
            let there = provider.folder_there();
            if !there {
                was_missing.store(true, std::sync::atomic::Ordering::SeqCst);
            }
            done.0.found(look, there);
        });
        if let Err(e) = started {
            tracing::warn!("looking at the folder in the background: {e}");
        }
        there
    }

    /// `folder_there`, waited for, and its answer kept for showing.
    pub fn folder_there_noted(&self) -> bool {
        let look = self.folder_seen.begin();
        let there = self.folder_there();
        self.folder_seen.found(look, there);
        there
    }

    /// Whether the Arborclone folder, the same one as at the start, is
    /// there: looked at now, through the helper that keeps the worker free.
    pub fn folder_there(&self) -> bool {
        let there = disk_step(|| self.provider.folder_there());
        if !there {
            self.folder_was_missing.store(true, std::sync::atomic::Ordering::SeqCst);
        }
        there
    }

    /// Whether the folder was found missing since the last time this was
    /// asked, however shortly.
    pub fn take_folder_was_missing(&self) -> bool {
        self.folder_was_missing.swap(false, std::sync::atomic::Ordering::SeqCst)
    }

    /// Where it should be, for words about it.
    pub fn folder_path(&self) -> PathBuf {
        self.provider.folder_path()
    }

    /// For anything that acts on files or on the cloud: refuse, before
    /// anything is changed, while the folder is missing.
    pub(crate) fn require_folder(&self) -> Result<()> {
        if self.folder_there() {
            Ok(())
        } else {
            Err(FolderMissing(self.folder_path()).into())
        }
    }

    /// What is on disk at `p`, for anything that decides about a file by it.
    /// `Absent` only when the drive's folder and the Arborclone folder were
    /// both there *after* the system said "not found", and the file, looked
    /// at once more, was still not: "path not found" is also what a folder
    /// or a disk that has just gone away answers, and checking it before
    /// the look leaves a gap (22 Dec, D-092).
    pub(crate) fn status_here(&self, d: &Drive, p: &RelPath) -> Result<LocalStatus> {
        for _ in 0..2 {
            let st = disk_step(|| self.provider.local_status(d, p))?;
            if st != LocalStatus::Absent || p.is_root() {
                return Ok(st);
            }
            if disk_step(|| self.provider.local_status(d, &RelPath::root()))? == LocalStatus::Absent {
                return Err(DriveFolderMissing(d.display_name.clone()).into());
            }
            self.require_folder()?;
        }
        Ok(LocalStatus::Absent)
    }

    /// Files of a drive that may hold changes not in the cloud yet, by the
    /// records alone: the folder is missing, so the files cannot be looked
    /// at. A file with a change waiting to be looked at is named too,
    /// though it may turn out to be the same as in the cloud.
    pub fn unsynced_by_record(&self, id: DriveId) -> Result<Vec<RelPath>> {
        let mut out: Vec<RelPath> = self
            .db
            .dirty_items(id)?
            .into_iter()
            .filter(|i| !i.is_dir && i.local_state != LocalState::Trashed)
            .map(|i| i.path)
            .collect();
        for op in self.db.ops_for(id)? {
            if op.path.is_root() || !matches!(op.kind.as_str(), "reconcile" | "move" | "copyin") {
                continue;
            }
            // For a rename not done yet, the record is still at the old name.
            let from = op
                .payload
                .get("from")
                .and_then(|f| f.as_str())
                .and_then(RelPath::new)
                .filter(|_| op.kind == "move");
            let record = match self.db.item(id, &op.path)? {
                None => match from {
                    Some(f) => self.db.item(id, &f)?,
                    None => None,
                },
                r => r,
            };
            let may_differ = match record {
                None => true,
                Some(i) if i.is_dir => false,
                Some(i) => i.local_state == LocalState::Downloaded && (op.kind != "move" || i.synced.is_none()),
            };
            if may_differ && !self.is_ignored_path(&op.path) && !out.contains(&op.path) {
                out.push(op.path);
            }
        }
        out.sort();
        Ok(out)
    }

    /// The person gave the missing folder up: every connected drive is
    /// disconnected, as when its folder was removed, and can be connected
    /// again in a new folder. Its records say nothing about a new folder,
    /// so they go. Nothing is deleted from a cloud and no call is made to
    /// one; what is in the old folder, wherever it is, is not touched.
    pub fn give_up_folder(&self) -> Result<Vec<Drive>> {
        let mut out = Vec::new();
        for mut d in self.db.drives()? {
            if d.state != DriveState::Connected {
                continue;
            }
            self.db.clear_drive_state(d.id)?;
            d.state = DriveState::Disconnected;
            self.db.update_drive(&d)?;
            self.db.log_activity(
                Some(d.id),
                None,
                "drive",
                &format!(
                    "Disconnected {}: starting with a new {} folder. Nothing was deleted from the cloud.",
                    d.display_name,
                    crate::APP_NAME
                ),
                false,
            );
            out.push(d);
        }
        crate::folder::forget_folder(&self.db)?;
        Ok(out)
    }
}

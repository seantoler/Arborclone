//! Search of file and folder names (SERVICE-BATCH 3.1). The index holds
//! every name on every drive, cloud-only items included, so a search reads
//! only the database: no cloud call, no download. Names only, never a
//! file's contents.

use std::collections::HashSet;
use std::path::PathBuf;

use anyhow::{anyhow, Result};
use serde::Serialize;

use super::Engine;
use crate::types::{DriveId, RelPath};

/// The most results one search gives.
pub const MAX_LIMIT: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SearchHit {
    pub drive_id: DriveId,
    pub path: RelPath,
    pub name: String,
    pub is_dir: bool,
    /// A file's size; none for a folder.
    pub size: Option<i64>,
    /// A file downloaded, or a folder holding a downloaded file.
    pub on_computer: bool,
    /// Not synced, or its last upload or change failed.
    pub problem: bool,
}

impl Engine {
    /// Up to `limit` items whose name holds `q`, case ignored: the start of
    /// the name first, then the start of a word, then the rest.
    pub fn search(&self, q: &str, limit: usize) -> Result<Vec<SearchHit>> {
        let key = q.trim().to_lowercase();
        if key.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }
        let hits = self.db.search_names(&key, limit.min(MAX_LIMIT))?;
        let failed: HashSet<(DriveId, String)> = self
            .failed_steps()?
            .into_iter()
            .map(|o| (o.drive_id, o.path.to_string()))
            .collect();
        let mut out = Vec::with_capacity(hits.len());
        for h in hits {
            let on_computer = if h.is_dir {
                self.db.holds_downloaded(h.drive_id, &h.path)?
            } else {
                h.downloaded
            };
            out.push(SearchHit {
                drive_id: h.drive_id,
                name: h.path.name().to_string(),
                is_dir: h.is_dir,
                size: h.size,
                on_computer,
                problem: h.unsyncable || failed.contains(&(h.drive_id, h.path.to_string())),
                path: h.path,
            });
        }
        Ok(out)
    }

    /// Put an indexed item on this computer as a placeholder, with every
    /// folder on its path (for a folder Windows has never listed), without
    /// downloading anything; its path on this computer. Show in folder and
    /// Open on a search result start here.
    pub fn place(&self, drive: DriveId, path: &RelPath) -> Result<PathBuf> {
        let d = self.drive(drive)?;
        let it = self
            .db
            .item(drive, path)?
            .filter(|i| i.local_state != crate::types::LocalState::Trashed)
            .ok_or_else(|| anyhow!("{path} is not in {}", d.display_name))?;
        if !path.is_root() {
            // Missing folders on the way are made as placeholders that are
            // still to be filled: when Explorer opens one, Windows asks for
            // the rest of its contents as for any folder (layer 3 test
            // `search_place`).
            let parent = path.parent().unwrap_or_default();
            self.provider.upsert_placeholders(&d, &parent, &[it.meta()])?;
        }
        Ok(self.provider.content_path(&d, path))
    }
}

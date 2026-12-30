//! Clouds don't wait for each other (D-131).
//!
//! The waiting steps are run in lanes: one for each sign-in, and one for
//! what is copied from one sign-in to another. A lane takes up its next
//! steps when those it began are done, whatever the other lanes are doing.
//! So a cloud that says nothing, or an upload that takes an hour, holds up
//! its own lane only.
//!
//! Within a lane the order is as it always was (see `run_lane`). Steps of
//! two lanes touch the same files in one case only: something was moved from
//! one drive into another and is copied there ("copyin"). Which of the two
//! waits is decided here, by [`Batches`]:
//! - The copy waits for what was asked before it: a rename, in the drive it
//!   comes from, of what it copies, and a copy that brings it there first.
//! - What would take the original away (a rename, emptying the Trash) and
//!   was asked after the copy waits until the copy is done.
//! - While the copy runs, no other step touches the place it goes to.

use std::collections::HashMap;

use anyhow::Result;

use super::ops::move_from;
use super::Engine;
use crate::db::Op;
use crate::types::*;

/// Steps that run one batch after the other; see the module's notes.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Lane {
    /// The sign-in the steps are for.
    pub to: String,
    /// For copies out of another drive: the sign-in they come from.
    pub from: Option<String>,
}

/// The steps taken up now, by batch.
#[derive(Default)]
pub(crate) struct Batches {
    last: u64,
    ops: HashMap<u64, Vec<Op>>,
}

/// A batch of steps taken up; dropped when all of them are done.
pub(crate) struct Batch<'a> {
    engine: &'a Engine,
    id: u64,
}

impl Drop for Batch<'_> {
    fn drop(&mut self) {
        self.engine.batches.lock().unwrap().ops.remove(&self.id);
    }
}

/// Where a copied item comes from.
pub(crate) fn copied_from(op: &Op) -> Option<(DriveId, RelPath)> {
    if op.kind != "copyin" {
        return None;
    }
    let drive = op.payload.get("from_drive")?.as_i64()?;
    let from = op.payload.get("from")?.as_str().and_then(RelPath::new)?;
    Some((drive, from))
}

/// Whether `op` is about something at, in or around `p` of drive `d`.
fn touches(op: &Op, d: DriveId, p: &RelPath) -> bool {
    let near = |q: &RelPath| q.starts_with(p) || p.starts_with(q);
    op.drive_id == d && (near(&op.path) || (op.kind == "move" && move_from(op).is_some_and(|f| near(&f))))
}

/// Whether `op` takes something in the cloud away from where it was.
fn takes_away(op: &Op) -> bool {
    matches!(op.kind.as_str(), "move" | "empty_trash")
}

/// Whether `op` waits for `other`, which is unfinished; `under_way`: it was
/// taken up already. One of the two is a copy between drives.
fn waits_for(op: &Op, other: &Op, under_way: bool) -> bool {
    if op.id == other.id {
        return false;
    }
    if let Some((d, from)) = copied_from(op) {
        if under_way && touches(other, op.drive_id, &op.path) {
            return true;
        }
        if (under_way || other.id < op.id) && (takes_away(other) || other.kind == "copyin") && touches(other, d, &from)
        {
            return true;
        }
    }
    if let Some((d, from)) = copied_from(other) {
        if under_way && touches(op, other.drive_id, &other.path) {
            return true;
        }
        if (under_way || other.id < op.id) && takes_away(op) && touches(op, d, &from) {
            return true;
        }
    }
    false
}

impl Engine {
    /// The lanes with steps that wait, and when the first of each is due.
    pub fn lanes(&self) -> Result<HashMap<Lane, i64>> {
        Ok(self
            .db
            .lanes()?
            .into_iter()
            .map(|(to, from, at)| (Lane { to, from }, at))
            .collect())
    }

    /// Take up those of `due` that need not wait for a step of another lane.
    pub(crate) fn take_up(&self, due: &mut Vec<Op>) -> Result<Batch<'_>> {
        // Held while the waiting steps are read, so that of two lanes one
        // sees what the other took up.
        let mut g = self.batches.lock().unwrap();
        let copies = self.db.unfinished_copies()?;
        let mut moves: HashMap<DriveId, Vec<Op>> = HashMap::new();
        for d in due.iter().filter_map(copied_from).map(|(d, _)| d) {
            if let std::collections::hash_map::Entry::Vacant(e) = moves.entry(d) {
                e.insert(self.db.ops_for(d)?);
            }
        }
        due.retain(|op| {
            let from = copied_from(op).and_then(|(d, _)| moves.get(&d));
            let wait = g
                .ops
                .values()
                .flatten()
                .find(|o| waits_for(op, o, true))
                .or_else(|| copies.iter().find(|o| waits_for(op, o, false)))
                .or_else(|| from.into_iter().flatten().find(|o| waits_for(op, o, false)));
            if let Some(o) = wait {
                tracing::debug!(
                    "{} {} waits for {} {} (step {})",
                    op.kind,
                    op.path,
                    o.kind,
                    o.path,
                    o.id
                );
            }
            wait.is_none()
        });
        g.last += 1;
        let id = g.last;
        g.ops.insert(id, due.clone());
        Ok(Batch { engine: self, id })
    }
}

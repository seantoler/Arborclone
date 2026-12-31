//! The state database (SQLite, WAL). Schema per PLAN.md §2.6, with the
//! additions listed in DECISIONS.md D-011.

use std::collections::HashSet;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};

use crate::types::*;

pub type DbResult<T> = rusqlite::Result<T>;

/// How long a database that another program holds is waited for.
const PATIENCE: std::time::Duration = std::time::Duration::from_secs(10);

/// What SQLite says on Windows when another program has one of the database's
/// files open, or mapped: SQLite shortens the `-shm` file at the first start
/// after a crash, which Windows refuses as long as it is mapped.
fn held_by_another(e: &rusqlite::Error) -> bool {
    use rusqlite::ErrorCode::{CannotOpen, SystemIoFailure};
    cfg!(windows) && matches!(e.sqlite_error_code(), Some(CannotOpen | SystemIoFailure))
}

/// Migrations, applied in order; `PRAGMA user_version` records how many ran.
const MIGRATIONS: &[&str] = &[
    // 1: initial schema
    r#"
    CREATE TABLE drives (
        id INTEGER PRIMARY KEY,
        remote_name TEXT NOT NULL UNIQUE,
        display_name TEXT NOT NULL,
        root_path TEXT NOT NULL DEFAULT '',
        provider_type TEXT NOT NULL DEFAULT '',
        added_at INTEGER NOT NULL,
        paused INTEGER NOT NULL DEFAULT 0,
        state TEXT NOT NULL DEFAULT 'connected',
        imported INTEGER NOT NULL DEFAULT 0,
        hash_type TEXT,
        time_tolerance_ns INTEGER NOT NULL DEFAULT 1000000000,
        keeps_mod_times INTEGER NOT NULL DEFAULT 1,
        poll_interval_secs INTEGER NOT NULL DEFAULT 300,
        last_poll_at INTEGER,
        extra_options_json TEXT NOT NULL DEFAULT '{}'
    );
    CREATE TABLE items (
        drive_id INTEGER NOT NULL REFERENCES drives(id) ON DELETE CASCADE,
        path TEXT NOT NULL,
        parent_path TEXT NOT NULL,
        is_dir INTEGER NOT NULL,
        remote_id TEXT,
        remote_size INTEGER,
        remote_mtime INTEGER,
        remote_hash TEXT,
        local_state TEXT NOT NULL DEFAULT 'placeholder',
        pinned INTEGER NOT NULL DEFAULT 0,
        synced_size INTEGER,
        synced_mtime INTEGER,
        synced_hash TEXT,
        local_size INTEGER,
        local_mtime INTEGER,
        dirty INTEGER NOT NULL DEFAULT 0,
        last_seen_remote INTEGER,
        unsyncable TEXT,
        listed_at INTEGER,
        PRIMARY KEY (drive_id, path)
    ) WITHOUT ROWID;
    CREATE INDEX items_parent ON items(drive_id, parent_path);
    CREATE INDEX items_remote_id ON items(drive_id, remote_id);
    CREATE TABLE trash (
        id INTEGER PRIMARY KEY,
        drive_id INTEGER NOT NULL REFERENCES drives(id) ON DELETE CASCADE,
        path TEXT NOT NULL,
        is_dir INTEGER NOT NULL,
        size INTEGER NOT NULL DEFAULT 0,
        deleted_at INTEGER NOT NULL,
        remote_snapshot_json TEXT NOT NULL,
        status TEXT NOT NULL DEFAULT 'pending',
        note TEXT
    );
    CREATE INDEX trash_pending ON trash(drive_id, path) WHERE status = 'pending';
    CREATE TABLE ops (
        id INTEGER PRIMARY KEY,
        kind TEXT NOT NULL,
        drive_id INTEGER NOT NULL REFERENCES drives(id) ON DELETE CASCADE,
        path TEXT NOT NULL,
        payload_json TEXT NOT NULL DEFAULT '{}',
        state TEXT NOT NULL DEFAULT 'pending',
        attempts INTEGER NOT NULL DEFAULT 0,
        last_error TEXT,
        created_at INTEGER NOT NULL,
        not_before INTEGER NOT NULL DEFAULT 0,
        updated_at INTEGER NOT NULL DEFAULT 0
    );
    CREATE INDEX ops_due ON ops(state, not_before);
    CREATE INDEX ops_path ON ops(drive_id, path);
    CREATE TABLE conflicts (
        id INTEGER PRIMARY KEY,
        drive_id INTEGER NOT NULL REFERENCES drives(id) ON DELETE CASCADE,
        path TEXT NOT NULL,
        conflict_copy_path TEXT NOT NULL,
        detected_at INTEGER NOT NULL,
        resolved INTEGER NOT NULL DEFAULT 0
    );
    CREATE TABLE settings (
        key TEXT PRIMARY KEY,
        value TEXT NOT NULL
    );
    CREATE TABLE activity (
        id INTEGER PRIMARY KEY,
        at INTEGER NOT NULL,
        drive_id INTEGER,
        path TEXT,
        kind TEXT NOT NULL,
        message TEXT NOT NULL,
        is_error INTEGER NOT NULL DEFAULT 0
    );
    "#,
    // 2: one cloud account can back several drives, each showing its own
    // folder (D-034): `remote_name` is no longer unique. A drive can need
    // attention (its folder is gone from the cloud). SQLite cannot drop a
    // constraint, so the table is rebuilt (foreign keys are off meanwhile,
    // see `migrate`).
    r#"
    CREATE TABLE drives_new (
        id INTEGER PRIMARY KEY,
        remote_name TEXT NOT NULL,
        display_name TEXT NOT NULL,
        root_path TEXT NOT NULL DEFAULT '',
        provider_type TEXT NOT NULL DEFAULT '',
        added_at INTEGER NOT NULL,
        paused INTEGER NOT NULL DEFAULT 0,
        state TEXT NOT NULL DEFAULT 'connected',
        imported INTEGER NOT NULL DEFAULT 0,
        hash_type TEXT,
        time_tolerance_ns INTEGER NOT NULL DEFAULT 1000000000,
        keeps_mod_times INTEGER NOT NULL DEFAULT 1,
        poll_interval_secs INTEGER NOT NULL DEFAULT 300,
        last_poll_at INTEGER,
        extra_options_json TEXT NOT NULL DEFAULT '{}',
        attention TEXT
    );
    INSERT INTO drives_new (id, remote_name, display_name, root_path, provider_type, added_at, paused, state, imported, hash_type, time_tolerance_ns, keeps_mod_times, poll_interval_secs, last_poll_at, extra_options_json)
        SELECT id, remote_name, display_name, root_path, provider_type, added_at, paused, state, imported, hash_type, time_tolerance_ns, keeps_mod_times, poll_interval_secs, last_poll_at, extra_options_json FROM drives;
    DROP TABLE drives;
    ALTER TABLE drives_new RENAME TO drives;
    CREATE INDEX drives_remote ON drives(remote_name, root_path);
    "#,
    // 3: which local version a conflict copy was made of (D-037). A retry
    // with the same local version never makes another copy, even if the
    // user deleted the first one (bug 4 of the alpha.1 trial).
    r#"
    ALTER TABLE conflicts ADD COLUMN local_size INTEGER;
    ALTER TABLE conflicts ADD COLUMN local_mtime INTEGER;
    "#,
    // 4: files the user freed ("Free up space") inside a folder kept with
    // "Always keep on this device": the folder's setting does not download
    // them again (the owner's rule, item 15; D-037).
    r#"
    CREATE TABLE freed (
        drive_id INTEGER NOT NULL REFERENCES drives(id) ON DELETE CASCADE,
        path TEXT NOT NULL,
        PRIMARY KEY (drive_id, path)
    );
    "#,
    // 5: more about an activity entry, shown when it is opened in Recent
    // activity: which program asked for a download (finding 7 of the 4 Dec
    // retest).
    r#"
    ALTER TABLE activity ADD COLUMN details TEXT;
    "#,
    // 6: the ID of the version last synced, apart from the ID the cloud
    // reports now. On Drime a file whose content is replaced gets a new
    // ID, and that is the only thing that tells the new version from the
    // old one (N4 of the 6 Dec retest, D-046). Until now the two shared
    // one column, so existing rows start with the same ID in both.
    r#"
    ALTER TABLE items ADD COLUMN synced_id TEXT;
    UPDATE items SET synced_id = remote_id WHERE synced_size IS NOT NULL;
    "#,
    // 7: a digest (SHA-256) of the content last synced, kept for files on
    // a service that reports nothing about a file's content (Drime; T1 of
    // the 7 Dec retest, D-047). A new time on the same ID and size is then
    // checked against it. Rows from before start without one.
    r#"
    ALTER TABLE items ADD COLUMN synced_sum TEXT;
    "#,
    // 8: the service's own name for the stored content last synced, where
    // it reports one (Drime, asked directly; D-048). A new time on the
    // same ID and size is settled by it, without reading the file back.
    r#"
    ALTER TABLE items ADD COLUMN synced_tag TEXT;
    "#,
    // 9: data from 0.1.0-alpha.2 and before (Synclone, D-078). It wrote a
    // name made on this PC as it is on disk; since D-071 the database holds
    // cloud names, where a look-alike (the characters rclone's local
    // backend uses for <>:"|?*\\, control characters, a trailing space or
    // dot) is a real character. Every alpha.2 step on such a path failed
    // (rclone read the look-alike as the plain character); retried now it
    // would upload a second file under the look-alike name. The steps go,
    // and so do records of such names that never reached the cloud; the
    // folder scan finds the files again under the new mapping. A cloud
    // item really named with a look-alike (it has a cloud ID) stays.
    r#"
    DELETE FROM ops WHERE path GLOB '*[＜＞：＂｜？＊＼．␁␂␃␄␅␆␇␈␉␊␋␌␍␎␏␐␑␒␓␔␕␖␗␘␙␚␛␜␝␞␟␠]*' OR payload_json GLOB '*[＜＞：＂｜？＊＼．␁␂␃␄␅␆␇␈␉␊␋␌␍␎␏␐␑␒␓␔␕␖␗␘␙␚␛␜␝␞␟␠]*';
    DELETE FROM items WHERE remote_id IS NULL AND path GLOB '*[＜＞：＂｜？＊＼．␁␂␃␄␅␆␇␈␉␊␋␌␍␎␏␐␑␒␓␔␕␖␗␘␙␚␛␜␝␞␟␠]*';
    "#,
    // 10: a drive's own check interval, in seconds; NULL is "Same as
    // General" (SERVICE-BATCH 1.5). `poll_interval_secs` stays the value
    // in force, which the poll loop reads.
    r#"
    ALTER TABLE drives ADD COLUMN own_poll_secs INTEGER;
    "#,
    // 11: All activity's sizes and folders, and each drive's rows kept on
    // their own (SERVICE-BATCH 2.4). Rows from before have no size.
    r#"
    ALTER TABLE activity ADD COLUMN size INTEGER;
    ALTER TABLE activity ADD COLUMN is_dir INTEGER NOT NULL DEFAULT 0;
    CREATE INDEX activity_drive ON activity (drive_id, id);
    "#,
    // 12: search of names (SERVICE-BATCH 3.1): each item's name, lowercased
    // by Rust's Unicode rules (SQLite's lower() knows only A to Z). Filled
    // for the rows from before by `fill_name_keys` at open.
    r#"
    ALTER TABLE items ADD COLUMN name_key TEXT;
    CREATE INDEX items_name ON items (name_key);
    "#,
    // 13: many files deleted at once (D-118). `ops.gone_at`: when the file
    // a step is about was seen to be gone here. `trash.gone_at` the same,
    // `files` how many files went with the entry, `mass` the mass delete it
    // is part of. Entries from before are part of none.
    r#"
    ALTER TABLE ops ADD COLUMN gone_at INTEGER;
    ALTER TABLE trash ADD COLUMN gone_at INTEGER;
    ALTER TABLE trash ADD COLUMN files INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE trash ADD COLUMN mass INTEGER;
    CREATE INDEX trash_mass ON trash(mass) WHERE mass IS NOT NULL;
    CREATE TABLE mass_deletes (
        id INTEGER PRIMARY KEY,
        drive_id INTEGER NOT NULL REFERENCES drives(id) ON DELETE CASCADE,
        first_at INTEGER NOT NULL,
        last_at INTEGER NOT NULL,
        added_at INTEGER NOT NULL,
        answered_at INTEGER
    );
    "#,
    // 14: whether an item was seen in its folder on this computer since it
    // is on record there or came back there (D-120). What is on record from
    // before counts as seen, as it did.
    "ALTER TABLE items ADD COLUMN seen_here INTEGER NOT NULL DEFAULT 1;",
    // 15: when an item came into its folder in the cloud while that folder
    // was already gone here (D-133); NULL for all others.
    "ALTER TABLE items ADD COLUMN came_late INTEGER;",
];

/// What search compares: an item's name, lowercased (Unicode).
pub fn name_key(path: &str) -> String {
    path.rsplit('/').next().unwrap_or("").to_lowercase()
}

/// [`Db::note_came_late`], within a transaction.
pub(crate) fn came_late_on(c: &Connection, drive: DriveId, path: &RelPath, at: Option<i64>) -> DbResult<()> {
    c.prepare_cached("UPDATE items SET came_late = ?3 WHERE drive_id = ?1 AND path = ?2 AND came_late IS NOT ?3")?
        .execute(params![drive, path.as_str(), at])?;
    Ok(())
}

/// One row [`Db::search_names`] gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameHit {
    pub drive_id: DriveId,
    pub path: RelPath,
    pub is_dir: bool,
    pub size: Option<i64>,
    pub downloaded: bool,
    pub unsyncable: bool,
}

/// Rows of All activity kept for each drive (and for those of no drive).
pub const ACTIVITY_KEPT_PER_DRIVE: i64 = 1000;

/// One entry of a mass delete ([`Db::unanswered_entries`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MassEntry {
    pub id: i64,
    pub drive_id: DriveId,
    pub path: RelPath,
    pub files: i64,
    pub mass: i64,
}

/// A mass delete as the database keeps it ([`Db::open_mass_deletes`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MassRow {
    pub id: i64,
    pub drive_id: DriveId,
    pub first_at: i64,
    /// When the last entry was added to it.
    pub added_at: i64,
    /// Its files still in the Trash.
    pub files: i64,
}

/// The kind of a row that says a file was NOT downloaded: a program asked
/// for it in the background and was refused.
pub const REFUSED_KIND: &str = "refused";

/// How the message of such a row starts. 0.1.0-alpha.4 and before filed
/// them as "download", so the panel said "Downloaded" (D-098).
pub const REFUSED_MESSAGE: &str = "Not downloaded: ";

/// Whether an activity row says that a file was not downloaded.
pub fn is_refusal(kind: &str, message: &str) -> bool {
    kind == REFUSED_KIND || (kind == "download" && message.starts_with(REFUSED_MESSAGE))
}

/// How a row ends that says a program saved a file by replacing it, so
/// nothing was renamed in the cloud. It stays in the log; the panel said
/// "Renamed" (D-105).
pub const NOT_RENAMED_END: &str = "; not renamed in the cloud";

/// How 0.1.0-alpha.4 and before began and ended the row about a copy that
/// did not match the cloud, written before the file was fetched again. The
/// row of the download itself follows it, if there was one (D-105).
pub const FETCHING_AGAIN: (&str, &str) = ("Fetched ", " again from the cloud");

/// Whether an activity row says that nothing happened to the file, or not
/// yet: the panel does not show it.
pub fn nothing_happened(kind: &str, message: &str) -> bool {
    is_refusal(kind, message)
        || (kind == "rename" && message.ends_with(NOT_RENAMED_END))
        || (kind == "download" && message.starts_with(FETCHING_AGAIN.0) && message.ends_with(FETCHING_AGAIN.1))
}

/// What [`Db::activity_query`] gives.
#[derive(Debug, Clone, Default)]
pub struct ActivityQuery {
    /// One drive's rows only.
    pub drive_id: Option<DriveId>,
    /// Only rows of these kinds (`upload`, `download`, `trash`, …).
    pub kinds: Option<Vec<String>>,
    /// Files only, no folders.
    pub files_only: bool,
    /// Without the rows of [`nothing_happened`] (refused downloads first of
    /// all, hence the name).
    /// Left out here and not by the reader, so that many of them cannot
    /// push real rows past the limits.
    pub without_refusals: bool,
    /// At most this many of each drive's newest (the home page's latest
    /// files).
    pub per_drive: Option<usize>,
    /// At most this many rows in all, newest first.
    pub limit: usize,
}

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// One row of `items`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub drive_id: DriveId,
    pub path: RelPath,
    pub is_dir: bool,
    /// Last seen on the remote.
    pub remote: Option<RemoteMeta>,
    pub local_state: LocalState,
    pub pinned: bool,
    /// Remote version at the last sync (the conflict baseline). `None`
    /// means the item has never been in sync with the remote.
    pub synced: Option<RemoteMeta>,
    /// Local (size, mtime) at the last sync.
    pub local_base: Option<LocalFingerprint>,
    pub dirty: bool,
    pub unsyncable: Option<String>,
    /// SHA-256 of the content last synced (`synced`), where Arborclone has
    /// read it: the only record of that content on a service without
    /// hashes whose times are not the content's (D-047). `None`: not known.
    #[serde(default)]
    pub synced_sum: Option<String>,
    /// The service's own name for the stored content of `synced`, where it
    /// reports one that changes with the content and with nothing else
    /// (Drime; D-048). `None`: not known, and content is compared instead.
    #[serde(default)]
    pub synced_tag: Option<String>,
    /// Seen in its folder on this computer since it is on record or came
    /// back (D-120). While it was not, its absence says nothing: it is put
    /// there, and never taken for a delete made here. Read only:
    /// [`Db::upsert_item`] sets it by its own rules, [`Db::note_seen_here`]
    /// by hand.
    #[serde(default)]
    pub seen_here: bool,
}

impl Item {
    pub fn new_remote(drive_id: DriveId, path: RelPath, meta: RemoteMeta) -> Self {
        Self {
            drive_id,
            is_dir: meta.is_dir,
            path,
            remote: Some(meta),
            local_state: LocalState::Placeholder,
            pinned: false,
            synced: None,
            local_base: None,
            dirty: false,
            unsyncable: None,
            synced_sum: None,
            synced_tag: None,
            seen_here: false,
        }
    }

    pub fn meta(&self) -> ItemMeta {
        let r = self.remote.as_ref().or(self.synced.as_ref());
        ItemMeta {
            path: self.path.clone(),
            is_dir: self.is_dir,
            size: r.map(|r| r.size).unwrap_or(0),
            mtime_ns: r.and_then(|r| r.mtime_ns),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrashEntry {
    pub id: i64,
    pub drive_id: DriveId,
    pub path: RelPath,
    pub is_dir: bool,
    pub size: i64,
    pub deleted_at: i64,
    /// Remote metadata at the time of the local delete; for folders, every
    /// item beneath (path → meta).
    pub snapshot: TrashSnapshot,
    pub status: String,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct TrashSnapshot {
    pub items: Vec<(RelPath, RemoteMeta)>,
    /// Files that were downloaded when deleted: their local (size, mtime)
    /// at the last sync, so a restore can find the deleted copy (D-032).
    #[serde(default)]
    pub downloaded: Vec<(RelPath, LocalFingerprint)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Op {
    pub id: i64,
    pub kind: String,
    pub drive_id: DriveId,
    pub path: RelPath,
    pub payload: serde_json::Value,
    pub state: String,
    pub attempts: i64,
    pub last_error: Option<String>,
    pub created_at: i64,
    pub not_before: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Conflict {
    pub id: i64,
    pub drive_id: DriveId,
    pub path: RelPath,
    pub conflict_copy_path: RelPath,
    pub detected_at: i64,
    pub resolved: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Activity {
    pub id: i64,
    pub at: i64,
    pub drive_id: Option<DriveId>,
    pub path: Option<String>,
    pub kind: String,
    pub message: String,
    pub is_error: bool,
    /// More about it (which program asked for a download, for example).
    pub details: Option<String>,
    /// The file's size when it was logged; none for a folder, or a row
    /// from before sizes were kept.
    pub size: Option<i64>,
    pub is_dir: bool,
}

thread_local! {
    static LOCKED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Whether this thread holds a database's lock now.
pub(crate) fn locked_by_this_thread() -> bool {
    LOCKED.get() > 0
}

/// The database, locked until this is dropped (always on the thread that
/// took it: a lock cannot be sent to another).
pub struct Locked<'a>(MutexGuard<'a, Connection>);

impl std::ops::Deref for Locked<'_> {
    type Target = Connection;
    fn deref(&self) -> &Connection {
        &self.0
    }
}
impl std::ops::DerefMut for Locked<'_> {
    fn deref_mut(&mut self) -> &mut Connection {
        &mut self.0
    }
}
impl Drop for Locked<'_> {
    fn drop(&mut self) {
        LOCKED.set(LOCKED.get() - 1);
    }
}

pub struct Db {
    conn: Mutex<Connection>,
}

fn remote_from(
    size: Option<i64>,
    mtime: Option<i64>,
    hash: Option<String>,
    id: Option<String>,
    is_dir: bool,
) -> Option<RemoteMeta> {
    size.map(|size| RemoteMeta {
        is_dir,
        size,
        mtime_ns: mtime,
        hash,
        id,
    })
}

pub(crate) const ITEM_COLS: &str = "drive_id, path, is_dir, remote_id, remote_size, remote_mtime, remote_hash, local_state, pinned, synced_size, synced_mtime, synced_hash, local_size, local_mtime, dirty, unsyncable, synced_id, synced_sum, synced_tag, seen_here";

pub(crate) fn item_row(r: &Row) -> DbResult<Item> {
    item_from_row(r)
}

fn item_from_row(r: &Row) -> DbResult<Item> {
    let is_dir: bool = r.get(2)?;
    let remote_id: Option<String> = r.get(3)?;
    let local_size: Option<i64> = r.get(12)?;
    let local_mtime: Option<i64> = r.get(13)?;
    Ok(Item {
        drive_id: r.get(0)?,
        path: RelPath::from_normalized(r.get(1)?),
        is_dir,
        remote: remote_from(r.get(4)?, r.get(5)?, r.get(6)?, remote_id, is_dir),
        local_state: LocalState::parse(&r.get::<_, String>(7)?),
        pinned: r.get(8)?,
        synced: remote_from(r.get(9)?, r.get(10)?, r.get(11)?, r.get(16)?, is_dir),
        local_base: match (local_size, local_mtime) {
            (Some(size), Some(mtime_ns)) => Some(LocalFingerprint { size, mtime_ns }),
            _ => None,
        },
        dirty: r.get(14)?,
        unsyncable: r.get(15)?,
        synced_sum: r.get(17)?,
        synced_tag: r.get(18)?,
        seen_here: r.get(19)?,
    })
}

const DRIVE_COLS: &str = "id, remote_name, display_name, root_path, provider_type, added_at, paused, state, imported, hash_type, time_tolerance_ns, keeps_mod_times, poll_interval_secs, attention";

fn drive_from_row(r: &Row) -> DbResult<Drive> {
    Ok(Drive {
        id: r.get(0)?,
        remote_name: r.get(1)?,
        display_name: r.get(2)?,
        root_path: r.get(3)?,
        provider_type: r.get(4)?,
        added_at: r.get(5)?,
        paused: r.get(6)?,
        state: DriveState::parse(&r.get::<_, String>(7)?),
        imported: r.get(8)?,
        hash_type: r.get(9)?,
        time_tolerance_ns: r.get(10)?,
        keeps_mod_times: r.get(11)?,
        poll_interval_secs: r.get(12)?,
        attention: r.get(13)?,
    })
}

/// The sign-in a waiting copy between two drives comes from ("" when that
/// drive is gone); NULL for every other step.
const COPIED_FROM: &str = "CASE WHEN ops.kind = 'copyin' THEN coalesce((SELECT s.remote_name FROM drives s \
     WHERE s.id = json_extract(ops.payload_json, '$.from_drive')), '') END";

const OP_COLS: &str = "id, kind, drive_id, path, payload_json, state, attempts, last_error, created_at, not_before";

fn op_from_row(r: &Row) -> DbResult<Op> {
    let payload: String = r.get(4)?;
    Ok(Op {
        id: r.get(0)?,
        kind: r.get(1)?,
        drive_id: r.get(2)?,
        path: RelPath::from_normalized(r.get(3)?),
        payload: serde_json::from_str(&payload).unwrap_or(serde_json::Value::Null),
        state: r.get(5)?,
        attempts: r.get(6)?,
        last_error: r.get(7)?,
        created_at: r.get(8)?,
        not_before: r.get(9)?,
    })
}

fn trash_from_row(r: &Row) -> DbResult<TrashEntry> {
    let snap: String = r.get(6)?;
    Ok(TrashEntry {
        id: r.get(0)?,
        drive_id: r.get(1)?,
        path: RelPath::from_normalized(r.get(2)?),
        is_dir: r.get(3)?,
        size: r.get(4)?,
        deleted_at: r.get(5)?,
        snapshot: serde_json::from_str(&snap).unwrap_or_default(),
        status: r.get(7)?,
        note: r.get(8)?,
    })
}

fn insert_trash_row(c: &Connection, t: &TrashEntry) -> DbResult<i64> {
    c.execute(
        "INSERT INTO trash (drive_id, path, is_dir, size, deleted_at, remote_snapshot_json, status, note) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            t.drive_id,
            t.path.as_str(),
            t.is_dir,
            t.size,
            t.deleted_at,
            serde_json::to_string(&t.snapshot).unwrap_or_default(),
            t.status,
            t.note
        ],
    )?;
    Ok(c.last_insert_rowid())
}

/// SQL condition "path is `?n` or below it", without LIKE (names may contain `%` or `_`).
fn subtree_sql(col: &str, n: usize) -> String {
    format!("({col} = ?{n} OR ?{n} = '' OR substr({col}, 1, length(?{n}) + 1) = ?{n} || '/')")
}

impl Db {
    /// Another program may have one of its files open for a moment: a virus
    /// scanner, or a service that crashed and is not all gone yet. It is
    /// waited for, up to [`PATIENCE`].
    pub fn open(path: &Path) -> DbResult<Self> {
        let t = std::time::Instant::now();
        let mut waited = false;
        loop {
            match Connection::open(path).and_then(Self::init) {
                Err(e) if held_by_another(&e) && path.exists() && t.elapsed() < PATIENCE => {
                    if !waited {
                        tracing::warn!("the state database can't be opened yet: {e}; trying again");
                        waited = true;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                r => return r,
            }
        }
    }

    /// A copy of the whole database as it is now, at `to` (one that is
    /// there is replaced).
    pub fn copy_to(&self, to: &Path) -> anyhow::Result<()> {
        match std::fs::remove_file(to) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
        self.lock().execute("VACUUM INTO ?1", [to.to_string_lossy()])?;
        Ok(())
    }

    pub fn open_in_memory() -> DbResult<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> DbResult<Self> {
        conn.busy_timeout(std::time::Duration::from_secs(10))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let db = Self { conn: Mutex::new(conn) };
        db.migrate()?;
        db.fill_name_keys()?;
        Ok(db)
    }

    /// Rows written before migration 12 (or by an older build after it)
    /// get their name key; at a normal start there are none.
    fn fill_name_keys(&self) -> DbResult<()> {
        let mut c = self.lock();
        let rows: Vec<(DriveId, String)> = {
            let mut st = c.prepare("SELECT drive_id, path FROM items WHERE name_key IS NULL")?;
            let rows = st
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<Result<_, _>>()?;
            rows
        };
        if rows.is_empty() {
            return Ok(());
        }
        let tx = c.transaction()?;
        {
            let mut st = tx.prepare("UPDATE items SET name_key = ?3 WHERE drive_id = ?1 AND path = ?2")?;
            for (d, p) in &rows {
                st.execute(params![d, p, name_key(p)])?;
            }
        }
        tx.commit()
    }

    /// Items whose name holds `key` (already lowercased; matched as plain
    /// text, so % and _ are letters): those whose name starts with it
    /// first, then those where a word starts with it, then the rest; by
    /// name within each. Never the drive's own top, never an item in the
    /// Trash.
    pub fn search_names(&self, key: &str, limit: usize) -> DbResult<Vec<NameHit>> {
        let c = self.lock();
        // First the names alone, from the index (it holds the name and the
        // item's key, so the table is not read), sorted and cut; then the
        // rows of those few. Items in the Trash are left out after, so a
        // few more are asked for, and again with more if that was short.
        let mut names = c.prepare_cached(
            "SELECT drive_id, path FROM items INDEXED BY items_name
             WHERE path != '' AND instr(name_key, ?1) > 0
             ORDER BY CASE WHEN substr(name_key, 1, length(?1)) = ?1 THEN 0
                           WHEN instr(' ' || replace(replace(replace(replace(replace(replace(replace(name_key, '-', ' '), '_', ' '), '.', ' '), '(', ' '), '[', ' '), ',', ' '), '+', ' '), ' ' || ?1) > 0 THEN 1
                           ELSE 2 END,
                      name_key, drive_id, path
             LIMIT ?2",
        )?;
        let mut row = c.prepare_cached(
            "SELECT is_dir, COALESCE(local_size, synced_size, remote_size), local_state, unsyncable IS NOT NULL
             FROM items WHERE drive_id = ?1 AND path = ?2",
        )?;
        let mut ask = limit + 16;
        loop {
            let keys: Vec<(DriveId, String)> = names
                .query_map(params![key, ask as i64], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<Result<_, _>>()?;
            let mut out = Vec::new();
            for (drive_id, path) in &keys {
                let (is_dir, size, state, unsyncable): (bool, Option<i64>, String, bool) = row
                    .query_row(params![drive_id, path], |r| {
                        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
                    })?;
                if state == "trashed" {
                    continue;
                }
                out.push(NameHit {
                    drive_id: *drive_id,
                    path: RelPath::new(path).unwrap_or_default(),
                    is_dir,
                    size: if is_dir { None } else { size },
                    downloaded: state == "downloaded",
                    unsyncable,
                });
                if out.len() == limit {
                    return Ok(out);
                }
            }
            if keys.len() < ask {
                return Ok(out);
            }
            ask *= 4;
        }
    }

    /// Whether any file under the folder `dir` is downloaded.
    pub fn holds_downloaded(&self, drive: DriveId, dir: &RelPath) -> DbResult<bool> {
        let c = self.lock();
        c.query_row(
            "SELECT EXISTS (SELECT 1 FROM items WHERE drive_id = ?1 AND path > ?2 || '/' AND path < ?2 || '0' AND is_dir = 0 AND local_state = 'downloaded')",
            params![drive, dir.as_str()],
            |r| r.get(0),
        )
    }

    /// What is at or under `p`: how much is only in the cloud, how much is
    /// here, and how much of that the cloud doesn't have yet.
    pub fn under(&self, drive: DriveId, p: &RelPath) -> DbResult<crate::engine::on_demand::Under> {
        let c = self.lock();
        let mut st = c.prepare_cached(
            "SELECT count(*) FILTER (WHERE local_state = 'placeholder' AND remote_size IS NOT NULL),
                    COALESCE(sum(max(remote_size, 0)) FILTER (WHERE local_state = 'placeholder'), 0),
                    COALESCE(max(remote_size) FILTER (WHERE local_state = 'placeholder'), 0),
                    count(*) FILTER (WHERE local_state = 'downloaded'),
                    count(*) FILTER (WHERE local_state = 'downloaded' AND (dirty OR synced_size IS NULL))
             FROM items WHERE drive_id = ?1 AND is_dir = 0 AND unsyncable IS NULL
              AND (path = ?2 OR (path > ?2 || '/' AND path < ?2 || '0'))",
        )?;
        st.query_row(params![drive, p.as_str()], |r| {
            let n = |i: usize| -> DbResult<u64> { Ok(r.get::<_, i64>(i)?.max(0) as u64) };
            Ok(crate::engine::on_demand::Under {
                cloud_only: n(0)?,
                cloud_only_bytes: n(1)?,
                largest: n(2)?,
                downloaded: n(3)?,
                not_uploaded: n(4)?,
            })
        })
    }

    fn migrate(&self) -> DbResult<()> {
        let mut c = self.lock();
        let v: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if v as usize >= MIGRATIONS.len() {
            return Ok(());
        }
        // Rebuilding a table others refer to (migration 2) must not cascade
        // its DROP into them. The pragma has no effect inside a transaction,
        // so it is set around them, and the references are checked after.
        c.pragma_update(None, "foreign_keys", "OFF")?;
        let mut result = Ok(());
        for (i, m) in MIGRATIONS.iter().enumerate().skip(v as usize) {
            result = (|| {
                let tx = c.transaction()?;
                tx.execute_batch(m)?;
                tx.pragma_update(None, "user_version", (i + 1) as i64)?;
                tx.commit()
            })();
            if result.is_err() {
                break;
            }
        }
        if result.is_ok() {
            let broken: i64 = c.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| r.get(0))?;
            if broken > 0 {
                result = Err(rusqlite::Error::SqliteFailure(
                    rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CONSTRAINT),
                    Some(format!("{broken} broken references after migrating")),
                ));
            }
        }
        c.pragma_update(None, "foreign_keys", "ON")?;
        result
    }

    pub fn schema_version(&self) -> i64 {
        self.lock()
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap_or(0)
    }

    pub fn lock(&self) -> Locked<'_> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        LOCKED.set(LOCKED.get() + 1);
        Locked(conn)
    }

    // ---------------- settings ----------------

    pub fn setting(&self, key: &str) -> DbResult<Option<String>> {
        self.lock()
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0))
            .optional()
    }

    pub fn set_setting(&self, key: &str, value: &str) -> DbResult<()> {
        self.lock().execute(
            "INSERT INTO settings(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    /// Every path the database knows inside the drives (files, steps,
    /// conflicts, conflict copies, the Trash, Recent activity), and the
    /// drives' cloud folders: what a troubleshooting report codes
    /// (SERVICE-BATCH 1.7).
    pub fn known_paths(&self) -> DbResult<Vec<String>> {
        let c = self.lock();
        let mut st = c.prepare(
            "SELECT path FROM items UNION SELECT path FROM ops UNION SELECT path FROM conflicts \
             UNION SELECT conflict_copy_path FROM conflicts UNION SELECT path FROM trash \
             UNION SELECT path FROM activity WHERE path IS NOT NULL UNION SELECT root_path FROM drives",
        )?;
        let rows = st.query_map([], |r| r.get::<_, String>(0))?;
        rows.collect()
    }

    pub fn delete_setting(&self, key: &str) -> DbResult<()> {
        self.lock().execute("DELETE FROM settings WHERE key = ?1", [key])?;
        Ok(())
    }

    // ---------------- drives ----------------

    pub fn insert_drive(&self, d: &Drive) -> DbResult<DriveId> {
        let c = self.lock();
        c.execute(
            "INSERT INTO drives (remote_name, display_name, root_path, provider_type, added_at, paused, state, imported, hash_type, time_tolerance_ns, keeps_mod_times, poll_interval_secs, attention)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                d.remote_name,
                d.display_name,
                d.root_path,
                d.provider_type,
                d.added_at,
                d.paused,
                d.state.as_str(),
                d.imported,
                d.hash_type,
                d.time_tolerance_ns,
                d.keeps_mod_times,
                d.poll_interval_secs,
                d.attention
            ],
        )?;
        Ok(c.last_insert_rowid())
    }

    pub fn update_drive(&self, d: &Drive) -> DbResult<()> {
        self.lock().execute(
            // Not `paused`: only `set_paused` changes it, so an older copy
            // of the drive written back here can never resume it (D-039).
            "UPDATE drives SET display_name=?2, root_path=?3, provider_type=?4, state=?5, imported=?6, hash_type=?7, time_tolerance_ns=?8, keeps_mod_times=?9, poll_interval_secs=?10, attention=?11 WHERE id=?1",
            params![
                d.id,
                d.display_name,
                d.root_path,
                d.provider_type,
                d.state.as_str(),
                d.imported,
                d.hash_type,
                d.time_tolerance_ns,
                d.keeps_mod_times,
                d.poll_interval_secs,
                d.attention
            ],
        )?;
        Ok(())
    }

    /// Only the paused flag: other code holding an older copy of the drive
    /// must not undo it.
    pub fn set_paused(&self, id: DriveId, paused: bool) -> DbResult<()> {
        self.lock()
            .execute("UPDATE drives SET paused = ?2 WHERE id = ?1", params![id, paused])?;
        Ok(())
    }

    /// Make every waiting op of drive `id` due now (a drive resumed).
    /// The drive is reached through another sign-in from now on (the user
    /// signed in again, D-056). Nothing else about it changes.
    pub fn set_drive_remote(&self, id: DriveId, remote: &str) -> DbResult<()> {
        self.lock()
            .execute("UPDATE drives SET remote_name = ?2 WHERE id = ?1", params![id, remote])?;
        Ok(())
    }

    pub fn run_drive_ops_now(&self, id: DriveId) -> DbResult<()> {
        self.lock().execute(
            "UPDATE ops SET not_before = 0 WHERE drive_id = ?1 AND state = 'pending'",
            [id],
        )?;
        Ok(())
    }

    /// Set or clear why a drive needs attention (D-034).
    pub fn set_attention(&self, id: DriveId, why: Option<&str>) -> DbResult<()> {
        self.lock()
            .execute("UPDATE drives SET attention = ?2 WHERE id = ?1", params![id, why])?;
        Ok(())
    }

    pub fn drives(&self) -> DbResult<Vec<Drive>> {
        let c = self.lock();
        let mut st = c.prepare(&format!("SELECT {DRIVE_COLS} FROM drives ORDER BY id"))?;
        let rows = st.query_map([], drive_from_row)?;
        rows.collect()
    }

    pub fn drive(&self, id: DriveId) -> DbResult<Option<Drive>> {
        self.lock()
            .query_row(
                &format!("SELECT {DRIVE_COLS} FROM drives WHERE id = ?1"),
                [id],
                drive_from_row,
            )
            .optional()
    }

    /// The first drive on a remote (any folder of it).
    pub fn drive_by_remote(&self, remote: &str) -> DbResult<Option<Drive>> {
        Ok(self.drives_on_remote(remote)?.into_iter().next())
    }

    /// Every drive that uses one remote (one sign-in, several folders).
    pub fn drives_on_remote(&self, remote: &str) -> DbResult<Vec<Drive>> {
        let c = self.lock();
        let mut st = c.prepare(&format!(
            "SELECT {DRIVE_COLS} FROM drives WHERE remote_name = ?1 ORDER BY id"
        ))?;
        let rows = st.query_map([remote], drive_from_row)?;
        rows.collect()
    }

    /// The drive showing exactly this folder of this remote.
    pub fn drive_by_location(&self, remote: &str, root: &str) -> DbResult<Option<Drive>> {
        Ok(self
            .drives_on_remote(remote)?
            .into_iter()
            .find(|d| d.root_path.trim_matches('/') == root.trim_matches('/')))
    }

    pub fn delete_drive(&self, id: DriveId) -> DbResult<()> {
        self.lock().execute("DELETE FROM drives WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Forget everything Arborclone knew about a drive's files (on disconnect).
    /// Drop a drive's queued work (it is re-derived when it reconnects).
    pub fn clear_ops(&self, id: DriveId) -> DbResult<()> {
        self.lock().execute("DELETE FROM ops WHERE drive_id = ?1", [id])?;
        Ok(())
    }

    pub fn clear_drive_state(&self, id: DriveId) -> DbResult<()> {
        let mut c = self.lock();
        let tx = c.transaction()?;
        for t in ["items", "trash", "mass_deletes", "ops", "conflicts"] {
            tx.execute(&format!("DELETE FROM {t} WHERE drive_id = ?1"), [id])?;
        }
        tx.commit()
    }

    /// A drive's own check interval in seconds, or `None` for "Same as
    /// General".
    pub fn own_poll_secs(&self, id: DriveId) -> DbResult<Option<i64>> {
        Ok(self
            .lock()
            .query_row("SELECT own_poll_secs FROM drives WHERE id = ?1", [id], |r| r.get(0))
            .optional()?
            .flatten())
    }

    pub fn set_own_poll_secs(&self, id: DriveId, secs: Option<i64>) -> DbResult<()> {
        self.lock()
            .execute("UPDATE drives SET own_poll_secs = ?2 WHERE id = ?1", params![id, secs])?;
        Ok(())
    }

    pub fn set_last_poll(&self, id: DriveId, at: i64) -> DbResult<()> {
        self.lock()
            .execute("UPDATE drives SET last_poll_at = ?2 WHERE id = ?1", params![id, at])?;
        Ok(())
    }

    pub fn last_poll(&self, id: DriveId) -> DbResult<Option<i64>> {
        self.lock()
            .query_row("SELECT last_poll_at FROM drives WHERE id = ?1", [id], |r| r.get(0))
            .optional()
            .map(|o| o.flatten())
    }

    // ---------------- items ----------------

    pub fn item(&self, drive: DriveId, path: &RelPath) -> DbResult<Option<Item>> {
        self.lock()
            .query_row(
                &format!("SELECT {ITEM_COLS} FROM items WHERE drive_id = ?1 AND path = ?2"),
                params![drive, path.as_str()],
                item_from_row,
            )
            .optional()
    }

    /// Forget every content name of a drive: its files are then as a
    /// version of Arborclone before schema 8 left them. For tests.
    #[doc(hidden)]
    pub fn forget_synced_tags_for_test(&self, drive: DriveId) -> DbResult<usize> {
        self.lock()
            .execute("UPDATE items SET synced_tag = NULL WHERE drive_id = ?1", params![drive])
    }

    /// Forget every content digest of a drive: its files are then as an
    /// older version of Arborclone left them (schema 6 and before). For tests.
    #[doc(hidden)]
    pub fn forget_synced_sums_for_test(&self, drive: DriveId) -> DbResult<usize> {
        self.lock()
            .execute("UPDATE items SET synced_sum = NULL WHERE drive_id = ?1", params![drive])
    }

    pub fn upsert_item(&self, it: &Item) -> DbResult<()> {
        let c = self.lock();
        Self::upsert_item_on(&c, it)
    }

    /// `seen_here` is not taken from `it`, whose copy can be old: a new item
    /// was not seen here yet unless its content is here; one that comes back
    /// out of the Trash has to be seen again; content that is here was seen.
    pub fn upsert_item_on(c: &Connection, it: &Item) -> DbResult<()> {
        let parent = it.path.parent().map(|p| p.as_str().to_string()).unwrap_or_default();
        let r = it.remote.as_ref();
        let s = it.synced.as_ref();
        let id = r.and_then(|r| r.id.clone()).or_else(|| s.and_then(|s| s.id.clone()));
        c.execute(
            "INSERT INTO items (drive_id, path, parent_path, is_dir, remote_id, remote_size, remote_mtime, remote_hash, local_state, pinned, synced_size, synced_mtime, synced_hash, local_size, local_mtime, dirty, unsyncable, last_seen_remote, synced_id, synced_sum, synced_tag, name_key, seen_here)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?9 = 'downloaded')
             ON CONFLICT(drive_id, path) DO UPDATE SET
               is_dir=excluded.is_dir, remote_id=excluded.remote_id, remote_size=excluded.remote_size, remote_mtime=excluded.remote_mtime,
               remote_hash=excluded.remote_hash, local_state=excluded.local_state, pinned=excluded.pinned, synced_size=excluded.synced_size,
               synced_mtime=excluded.synced_mtime, synced_hash=excluded.synced_hash, local_size=excluded.local_size, local_mtime=excluded.local_mtime,
               dirty=excluded.dirty, unsyncable=excluded.unsyncable, last_seen_remote=excluded.last_seen_remote,
               synced_id=excluded.synced_id, synced_sum=excluded.synced_sum, synced_tag=excluded.synced_tag, name_key=excluded.name_key,
               seen_here = CASE WHEN excluded.local_state = 'downloaded' THEN 1
                                WHEN items.local_state = 'trashed' AND excluded.local_state != 'trashed' THEN 0
                                ELSE items.seen_here END",
            params![
                it.drive_id,
                it.path.as_str(),
                parent,
                it.is_dir,
                id,
                r.map(|r| r.size),
                r.and_then(|r| r.mtime_ns),
                r.and_then(|r| r.hash.clone()),
                it.local_state.as_str(),
                it.pinned,
                s.map(|s| s.size),
                s.and_then(|s| s.mtime_ns),
                s.and_then(|s| s.hash.clone()),
                it.local_base.map(|l| l.size),
                it.local_base.map(|l| l.mtime_ns),
                it.dirty,
                it.unsyncable,
                now_ms(),
                s.and_then(|s| s.id.clone()),
                // A digest describes a synced version; without one it is void.
                it.synced_sum.as_ref().filter(|_| s.is_some()),
                it.synced_tag.as_ref().filter(|_| s.is_some()),
                name_key(it.path.as_str()),
            ],
        )?;
        Ok(())
    }

    /// `paths` are in their folders on this computer now (`seen`), or are to
    /// come there and were not seen there yet (D-120). Paths not on record
    /// are left out.
    pub fn note_seen_here<'a>(
        &self,
        drive: DriveId,
        paths: impl IntoIterator<Item = &'a RelPath>,
        seen: bool,
    ) -> DbResult<usize> {
        let mut c = self.lock();
        let tx = c.transaction()?;
        let mut n = 0;
        {
            let mut st = tx.prepare_cached(
                "UPDATE items SET seen_here = ?3 WHERE drive_id = ?1 AND path = ?2 AND seen_here != ?3",
            )?;
            for p in paths {
                n += st.execute(params![drive, p.as_str(), seen])?;
                if seen {
                    came_late_on(&tx, drive, p, None)?;
                }
            }
        }
        tx.commit()?;
        Ok(n)
    }

    /// `path` came into its folder in the cloud at `at`, when that folder was
    /// already gone here (D-133); `None`: that is settled.
    pub fn note_came_late(&self, drive: DriveId, path: &RelPath, at: Option<i64>) -> DbResult<()> {
        came_late_on(&self.lock(), drive, path, at)
    }

    /// What came into `dir`, or into a folder in it, after it was gone here,
    /// since `since`.
    pub fn came_late(&self, drive: DriveId, dir: &RelPath, since: i64) -> DbResult<HashSet<RelPath>> {
        let c = self.lock();
        let mut st = c.prepare(&format!(
            "SELECT path FROM items WHERE drive_id = ?1 AND {} AND path != ?2 AND came_late >= ?3",
            subtree_sql("path", 2)
        ))?;
        let rows = st.query_map(params![drive, dir.as_str(), since], |r| r.get::<_, String>(0))?;
        let paths: DbResult<Vec<String>> = rows.collect();
        Ok(paths?.iter().filter_map(|p| RelPath::new(p)).collect())
    }

    /// Keep the digest of a synced file that was read after its record was
    /// written: only while the record still holds that synced version and
    /// that local copy, and no digest yet. Returns whether it was kept.
    pub fn keep_synced_sum(
        &self,
        drive: DriveId,
        path: &RelPath,
        synced: &RemoteMeta,
        local: LocalFingerprint,
        sum: &str,
    ) -> DbResult<bool> {
        let n = self.lock().execute(
            "UPDATE items SET synced_sum = ?1
             WHERE drive_id = ?2 AND path = ?3 AND synced_sum IS NULL
               AND synced_size IS ?4 AND synced_mtime IS ?5 AND synced_id IS ?6
               AND local_size IS ?7 AND local_mtime IS ?8",
            params![
                sum,
                drive,
                path.as_str(),
                synced.size,
                synced.mtime_ns,
                synced.id,
                local.size,
                local.mtime_ns
            ],
        )?;
        Ok(n == 1)
    }

    pub fn delete_item(&self, drive: DriveId, path: &RelPath) -> DbResult<()> {
        self.lock().execute(
            "DELETE FROM items WHERE drive_id = ?1 AND path = ?2",
            params![drive, path.as_str()],
        )?;
        Ok(())
    }

    /// Delete an item and everything beneath it.
    pub fn delete_subtree(&self, drive: DriveId, path: &RelPath) -> DbResult<usize> {
        let c = self.lock();
        Self::delete_subtree_on(&c, drive, path)
    }

    pub fn delete_subtree_on(c: &Connection, drive: DriveId, path: &RelPath) -> DbResult<usize> {
        c.execute(
            &format!("DELETE FROM items WHERE drive_id = ?1 AND {}", subtree_sql("path", 2)),
            params![drive, path.as_str()],
        )
    }

    /// Move an item and its subtree to a new path (a rename).
    pub fn move_subtree(&self, drive: DriveId, from: &RelPath, to: &RelPath) -> DbResult<usize> {
        let c = self.lock();
        Self::move_subtree_on(&c, drive, from, to)
    }

    pub fn move_subtree_on(c: &Connection, drive: DriveId, from: &RelPath, to: &RelPath) -> DbResult<usize> {
        // Anything already at the destination is replaced.
        c.execute(
            &format!("DELETE FROM items WHERE drive_id = ?1 AND {}", subtree_sql("path", 2)),
            params![drive, to.as_str()],
        )?;
        let n = c.execute(
            "UPDATE items SET path = ?3 || substr(path, length(?2) + 1),
                              parent_path = CASE WHEN path = ?2 THEN ?4 ELSE ?3 || substr(parent_path, length(?2) + 1) END,
                              name_key = CASE WHEN path = ?2 THEN ?5 ELSE name_key END
             WHERE drive_id = ?1 AND (path = ?2 OR substr(path, 1, length(?2) + 1) = ?2 || '/')",
            params![
                drive,
                from.as_str(),
                to.as_str(),
                to.parent().map(|p| p.as_str().to_string()).unwrap_or_default(),
                name_key(to.as_str())
            ],
        )?;
        Ok(n)
    }

    /// Children of a folder, ordered by name. This answers the OS's folder
    /// listing requests, so it must be fast (index on parent_path).
    pub fn children(&self, drive: DriveId, parent: &RelPath) -> DbResult<Vec<Item>> {
        let c = self.lock();
        Self::children_on(&c, drive, parent)
    }

    /// The index is named: left to choose, SQLite reads the whole drive in
    /// the order of its paths (D-130).
    fn children_sql() -> String {
        format!(
            "SELECT {ITEM_COLS} FROM items INDEXED BY items_parent
             WHERE drive_id = ?1 AND parent_path = ?2 AND path != '' ORDER BY path"
        )
    }

    pub fn children_on(c: &Connection, drive: DriveId, parent: &RelPath) -> DbResult<Vec<Item>> {
        let mut st = c.prepare_cached(&Self::children_sql())?;
        let rows = st.query_map(params![drive, parent.as_str()], item_from_row)?;
        rows.collect()
    }

    /// Every item at or below `path`.
    pub fn subtree(&self, drive: DriveId, path: &RelPath) -> DbResult<Vec<Item>> {
        let c = self.lock();
        let mut st = c.prepare(&format!(
            "SELECT {ITEM_COLS} FROM items WHERE drive_id = ?1 AND {} AND path != '' ORDER BY path",
            subtree_sql("path", 2)
        ))?;
        let rows = st.query_map(params![drive, path.as_str()], item_from_row)?;
        rows.collect()
    }

    pub fn item_by_remote_id(&self, drive: DriveId, id: &str) -> DbResult<Option<Item>> {
        self.lock()
            .query_row(
                &format!("SELECT {ITEM_COLS} FROM items INDEXED BY items_remote_id WHERE drive_id = ?1 AND remote_id = ?2 LIMIT 1"),
                params![drive, id],
                item_from_row,
            )
            .optional()
    }

    /// When a folder was last listed from the remote (None: never).
    pub fn listed_at(&self, drive: DriveId, dir: &RelPath) -> DbResult<Option<i64>> {
        self.lock()
            .query_row(
                "SELECT listed_at FROM items WHERE drive_id = ?1 AND path = ?2",
                params![drive, dir.as_str()],
                |r| r.get(0),
            )
            .optional()
            .map(|o| o.flatten())
    }

    pub fn set_listed_at_on(c: &Connection, drive: DriveId, dir: &RelPath, at: i64) -> DbResult<()> {
        c.execute(
            "UPDATE items SET listed_at = ?3 WHERE drive_id = ?1 AND path = ?2",
            params![drive, dir.as_str(), at],
        )?;
        Ok(())
    }

    /// Make sure the drive's root folder has a row (it carries `pinned` and `listed_at`).
    pub fn ensure_root(&self, drive: DriveId) -> DbResult<()> {
        self.lock().execute(
            "INSERT OR IGNORE INTO items (drive_id, path, parent_path, is_dir, local_state, remote_size) VALUES (?1, '', '', 1, 'downloaded', 0)",
            [drive],
        )?;
        Ok(())
    }

    /// Whether any record below the drive's top is in the cloud (one row
    /// read, whatever the drive's size).
    pub fn any_in_cloud(&self, drive: DriveId) -> DbResult<bool> {
        self.lock().query_row(
            "SELECT EXISTS (SELECT 1 FROM items WHERE drive_id = ?1 AND path <> '' AND remote_size IS NOT NULL)",
            [drive],
            |r| r.get(0),
        )
    }

    /// Files in the cloud below the folder `dir`, counted in the database.
    pub fn count_files_in_cloud_under(&self, drive: DriveId, dir: &RelPath) -> DbResult<i64> {
        let prefix = format!("{}/", dir.as_str());
        self.lock().query_row(
            "SELECT count(*) FROM items WHERE drive_id = ?1 AND is_dir = 0 AND remote_size IS NOT NULL \
             AND substr(path, 1, length(?2)) = ?2",
            rusqlite::params![drive, prefix],
            |r| r.get(0),
        )
    }

    pub fn count_items(&self, drive: DriveId) -> DbResult<i64> {
        self.lock()
            .query_row("SELECT count(*) FROM items WHERE drive_id = ?1", [drive], |r| r.get(0))
    }

    pub fn unsyncable_items(&self, drive: DriveId) -> DbResult<Vec<Item>> {
        let c = self.lock();
        let mut st = c.prepare(&format!(
            "SELECT {ITEM_COLS} FROM items WHERE drive_id = ?1 AND unsyncable IS NOT NULL ORDER BY path"
        ))?;
        let rows = st.query_map([drive], item_from_row)?;
        rows.collect()
    }

    /// Items with local changes not yet uploaded.
    pub fn dirty_items(&self, drive: DriveId) -> DbResult<Vec<Item>> {
        let c = self.lock();
        let mut st = c.prepare(&format!(
            "SELECT {ITEM_COLS} FROM items WHERE drive_id = ?1 AND dirty = 1 ORDER BY path"
        ))?;
        let rows = st.query_map([drive], item_from_row)?;
        rows.collect()
    }

    // ---------------- trash ----------------

    pub fn insert_trash(&self, t: &TrashEntry) -> DbResult<i64> {
        insert_trash_row(&self.lock(), t)
    }

    pub fn trash(&self, status: Option<&str>) -> DbResult<Vec<TrashEntry>> {
        let c = self.lock();
        let mut st = c.prepare(
            "SELECT id, drive_id, path, is_dir, size, deleted_at, remote_snapshot_json, status, note FROM trash WHERE (?1 IS NULL OR status = ?1) ORDER BY id",
        )?;
        let rows = st.query_map([status], trash_from_row)?;
        rows.collect()
    }

    pub fn trash_entry(&self, id: i64) -> DbResult<Option<TrashEntry>> {
        self.lock()
            .query_row(
                "SELECT id, drive_id, path, is_dir, size, deleted_at, remote_snapshot_json, status, note FROM trash WHERE id = ?1",
                [id],
                trash_from_row,
            )
            .optional()
    }

    /// The pending trash entry covering `path` (the path itself or a folder above it).
    pub fn pending_trash_covering(&self, drive: DriveId, path: &RelPath) -> DbResult<Option<TrashEntry>> {
        let c = self.lock();
        let mut st = c.prepare_cached(
            "SELECT id, drive_id, path, is_dir, size, deleted_at, remote_snapshot_json, status, note FROM trash
             WHERE drive_id = ?1 AND status = 'pending' AND (path = ?2 OR path = '' OR substr(?2, 1, length(path) + 1) = path || '/')
             ORDER BY length(path) LIMIT 1",
        )?;
        st.query_row(params![drive, path.as_str()], trash_from_row).optional()
    }

    /// Whether `path` is in the Trash since `since` or later, on its own or
    /// with a folder it is in.
    pub(crate) fn trashed_since_on(c: &Connection, drive: DriveId, path: &RelPath, since: i64) -> DbResult<bool> {
        c.prepare_cached(
            "SELECT EXISTS (SELECT 1 FROM trash WHERE drive_id = ?1 AND status = 'pending' AND deleted_at >= ?3
             AND (path = ?2 OR substr(?2, 1, length(path) + 1) = path || '/'))",
        )?
        .query_row(params![drive, path.as_str(), since], |r| r.get(0))
    }

    /// The pending entries of the folders `path` is in, the outermost first.
    pub fn pending_trash_above(&self, drive: DriveId, path: &RelPath) -> DbResult<Vec<TrashEntry>> {
        let c = self.lock();
        let mut st = c.prepare_cached(
            "SELECT id, drive_id, path, is_dir, size, deleted_at, remote_snapshot_json, status, note FROM trash
             WHERE drive_id = ?1 AND status = 'pending' AND is_dir AND path <> ''
             AND substr(?2, 1, length(path) + 1) = path || '/' ORDER BY length(path)",
        )?;
        let rows = st.query_map(params![drive, path.as_str()], trash_from_row)?;
        rows.collect()
    }

    /// The folder entry `id` becomes `parts`, each with how many files it
    /// holds: deleted when it was, and part of the same mass delete.
    pub fn split_trash(&self, id: i64, parts: &[(TrashEntry, i64)]) -> DbResult<()> {
        let mut c = self.lock();
        let tx = c.transaction()?;
        for (t, files) in parts {
            let new = insert_trash_row(&tx, t)?;
            tx.execute(
                "UPDATE trash SET files = ?2, (gone_at, mass) = (SELECT gone_at, mass FROM trash WHERE id = ?3) WHERE id = ?1",
                params![new, files, id],
            )?;
        }
        // Its files are counted with the parts from now on.
        tx.execute(
            "UPDATE trash SET status = 'restored', note = NULL, files = 0 WHERE id = ?1",
            [id],
        )?;
        tx.commit()
    }

    pub fn set_trash_status(&self, id: i64, status: &str, note: Option<&str>) -> DbResult<()> {
        self.lock().execute(
            "UPDATE trash SET status = ?2, note = ?3 WHERE id = ?1",
            params![id, status, note],
        )?;
        Ok(())
    }

    // ---------------- many files deleted at once (D-118) ----------------

    /// The step for `path` is there because the file was seen to be gone at
    /// `at`. `again`: reported now, so this is the time that counts;
    /// otherwise a time noted before stays.
    pub fn note_gone(&self, drive: DriveId, path: &RelPath, at: i64, again: bool) -> DbResult<()> {
        self.lock().execute(
            "UPDATE ops SET gone_at = CASE WHEN ?4 THEN ?3 ELSE coalesce(gone_at, ?3) END
             WHERE drive_id = ?1 AND path = ?2 AND kind = 'reconcile' AND state = 'pending'",
            params![drive, path.as_str(), at, again],
        )?;
        Ok(())
    }

    /// When `path` was seen to be gone, as its step has it.
    pub fn gone_at(&self, drive: DriveId, path: &RelPath) -> DbResult<Option<i64>> {
        self.lock()
            .prepare_cached("SELECT max(gone_at) FROM ops WHERE drive_id = ?1 AND path = ?2 AND kind = 'reconcile'")?
            .query_row(params![drive, path.as_str()], |r| r.get(0))
    }

    /// Whether steps for files that went are still on their way to the
    /// Trash, or back out of it (D-113). One that was tried and waits for
    /// its next try isn't counted.
    pub fn deletes_under_way(&self, drive: DriveId) -> DbResult<bool> {
        self.lock()
            .prepare_cached(
                "SELECT EXISTS (SELECT 1 FROM ops WHERE drive_id = ?1
                 AND (kind = 'putback' OR (kind = 'reconcile' AND gone_at IS NOT NULL))
                 AND (state = 'running' OR (state = 'pending' AND attempts = 0)))",
            )?
            .query_row([drive], |r| r.get(0))
    }

    /// A delete made here goes into the Trash: `files` files that went at
    /// `gone_at`. With more than `many` of them within `within` ms it is
    /// part of a mass delete: the one still open around that time, or a new
    /// one with all the entries of that time.
    pub fn insert_deleted(
        &self,
        t: &TrashEntry,
        gone_at: i64,
        files: i64,
        now: i64,
        (many, within): (i64, i64),
    ) -> DbResult<i64> {
        let mut c = self.lock();
        let tx = c.transaction()?;
        let id = insert_trash_row(&tx, t)?;
        tx.execute(
            "UPDATE trash SET gone_at = ?2, files = ?3 WHERE id = ?1",
            params![id, gone_at, files],
        )?;
        let open: Option<i64> = tx
            .prepare_cached(
                "SELECT m.id FROM mass_deletes m WHERE m.drive_id = ?1 AND m.answered_at IS NULL
                 AND ?2 BETWEEN m.first_at - ?3 AND m.last_at + ?3
                 AND EXISTS (SELECT 1 FROM trash t WHERE t.mass = m.id AND t.status = 'pending' AND t.files > 0)
                 ORDER BY m.id DESC LIMIT 1",
            )?
            .query_row(params![t.drive_id, gone_at, within], |r| r.get(0))
            .optional()?;
        let (mass, add) = match open {
            Some(m) => (Some(m), vec![(id, gone_at)]),
            None => {
                let near: Vec<(i64, i64, i64)> = tx
                    .prepare_cached(
                        "SELECT id, gone_at, files FROM trash WHERE drive_id = ?1 AND status = 'pending'
                         AND mass IS NULL AND gone_at BETWEEN ?2 - ?3 AND ?2 + ?3 ORDER BY gone_at, id",
                    )?
                    .query_map(params![t.drive_id, gone_at, within], |r| {
                        Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                    })?
                    .collect::<DbResult<_>>()?;
                // Every stretch of that length with enough files in it.
                let mut add = std::collections::BTreeMap::new();
                for (i, (_, from, _)) in near.iter().enumerate() {
                    let stretch: Vec<_> = near[i..].iter().take_while(|(_, at, _)| *at <= from + within).collect();
                    if stretch.iter().map(|(_, _, n)| n).sum::<i64>() > many {
                        add.extend(stretch.iter().map(|(id, at, _)| (*id, *at)));
                    }
                }
                if add.is_empty() {
                    (None, Vec::new())
                } else {
                    tx.execute(
                        "INSERT INTO mass_deletes (drive_id, first_at, last_at, added_at) VALUES (?1, ?2, ?2, ?3)",
                        params![t.drive_id, gone_at, now],
                    )?;
                    (Some(tx.last_insert_rowid()), add.into_iter().collect())
                }
            }
        };
        if let Some(m) = mass {
            for (id, at) in add {
                tx.execute("UPDATE trash SET mass = ?2 WHERE id = ?1", params![id, m])?;
                tx.execute(
                    "UPDATE mass_deletes SET first_at = min(first_at, ?2), last_at = max(last_at, ?2), added_at = ?3 WHERE id = ?1",
                    params![m, at, now],
                )?;
            }
        }
        tx.commit()?;
        Ok(id)
    }

    /// The mass deletes nobody has answered yet that still have files in
    /// the Trash, the first one first.
    pub fn open_mass_deletes(&self) -> DbResult<Vec<MassRow>> {
        let c = self.lock();
        let mut st = c.prepare_cached(
            "SELECT m.id, m.drive_id, m.first_at, m.added_at, sum(t.files) AS n
             FROM mass_deletes m JOIN trash t ON t.mass = m.id
             WHERE m.answered_at IS NULL AND t.status = 'pending'
             GROUP BY m.id HAVING n > 0 ORDER BY m.id",
        )?;
        let rows = st.query_map([], |r| {
            Ok(MassRow {
                id: r.get(0)?,
                drive_id: r.get(1)?,
                first_at: r.get(2)?,
                added_at: r.get(3)?,
                files: r.get(4)?,
            })
        })?;
        rows.collect()
    }

    /// The entries of a mass delete still in the Trash, folders before what
    /// is in them.
    pub fn mass_delete_entries(&self, mass: i64) -> DbResult<Vec<i64>> {
        let c = self.lock();
        let mut st = c.prepare_cached(
            "SELECT id FROM trash WHERE mass = ?1 AND status = 'pending'
             ORDER BY length(path) - length(replace(path, '/', '')), id",
        )?;
        let rows = st.query_map([mass], |r| r.get(0))?;
        rows.collect()
    }

    /// The files of entry `id` came back because their main folder was not
    /// deleted: nobody deleted them, so they are part of no mass delete. One
    /// that is not more than `many` files without them was none.
    pub fn was_no_delete(&self, id: i64, many: i64) -> DbResult<()> {
        let mut c = self.lock();
        let tx = c.transaction()?;
        let mass: Option<i64> = tx
            .query_row("SELECT mass FROM trash WHERE id = ?1", [id], |r| r.get(0))
            .optional()?
            .flatten();
        if let Some(m) = mass {
            tx.execute("UPDATE trash SET mass = NULL WHERE id = ?1", [id])?;
            // Those restored or emptied by hand meanwhile were deleted too.
            let left: i64 = tx.query_row("SELECT coalesce(sum(files), 0) FROM trash WHERE mass = ?1", [m], |r| {
                r.get(0)
            })?;
            if left <= many && tx.execute("DELETE FROM mass_deletes WHERE id = ?1 AND answered_at IS NULL", [m])? > 0 {
                tx.execute("UPDATE trash SET mass = NULL WHERE mass = ?1", [m])?;
            }
        }
        tx.commit()
    }

    pub fn answer_mass_delete(&self, mass: i64, at: i64) -> DbResult<()> {
        self.lock().execute(
            "UPDATE mass_deletes SET answered_at = ?2 WHERE id = ?1 AND answered_at IS NULL",
            params![mass, at],
        )?;
        Ok(())
    }

    /// What is still in the Trash of the mass deletes nobody has answered.
    pub fn unanswered_entries(&self) -> DbResult<Vec<MassEntry>> {
        let c = self.lock();
        let mut st = c.prepare_cached(
            "SELECT t.id, t.drive_id, t.path, t.files, t.mass FROM trash t JOIN mass_deletes m ON m.id = t.mass
             WHERE t.status = 'pending' AND m.answered_at IS NULL ORDER BY t.id",
        )?;
        let rows = st.query_map([], |r| {
            Ok(MassEntry {
                id: r.get(0)?,
                drive_id: r.get(1)?,
                path: RelPath::from_normalized(r.get(2)?),
                files: r.get(3)?,
                mass: r.get(4)?,
            })
        })?;
        rows.collect()
    }

    /// The entries of answered mass deletes still in the Trash: which
    /// drive, which path, and when they were answered about.
    pub fn mass_answers(&self) -> DbResult<Vec<(DriveId, RelPath, i64)>> {
        let c = self.lock();
        let mut st = c.prepare_cached(
            "SELECT t.drive_id, t.path, m.answered_at FROM trash t JOIN mass_deletes m ON m.id = t.mass
             WHERE t.status = 'pending' AND m.answered_at IS NOT NULL",
        )?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, RelPath::from_normalized(r.get(1)?), r.get(2)?)))?;
        rows.collect()
    }

    /// The paths of the pending entries beneath the folder `path`.
    pub fn pending_trash_beneath(&self, drive: DriveId, path: &RelPath) -> DbResult<Vec<RelPath>> {
        let c = self.lock();
        let mut st = c.prepare_cached(&format!(
            "SELECT path FROM trash WHERE drive_id = ?1 AND status = 'pending' AND path <> ?2 AND {}",
            subtree_sql("path", 2)
        ))?;
        let rows = st.query_map(params![drive, path.as_str()], |r| {
            Ok(RelPath::from_normalized(r.get(0)?))
        })?;
        rows.collect()
    }

    // ---------------- ops journal ----------------

    /// Add an op. A pending op of the same kind for the same path is
    /// reused (its `not_before` moves to the later time: debounce).
    pub fn enqueue_op(
        &self,
        kind: &str,
        drive: DriveId,
        path: &RelPath,
        payload: &serde_json::Value,
        not_before: i64,
    ) -> DbResult<i64> {
        let c = self.lock();
        let p = serde_json::to_string(payload).unwrap_or_else(|_| "{}".into());
        if let Some(id) = c
            .query_row(
                "SELECT id FROM ops WHERE kind = ?1 AND drive_id = ?2 AND path = ?3 AND state = 'pending' AND payload_json = ?4",
                params![kind, drive, path.as_str(), p],
                |r| r.get::<_, i64>(0),
            )
            .optional()?
        {
            c.execute("UPDATE ops SET not_before = max(not_before, ?2), updated_at = ?3 WHERE id = ?1", params![id, not_before, now_ms()])?;
            return Ok(id);
        }
        c.execute(
            "INSERT INTO ops (kind, drive_id, path, payload_json, state, created_at, not_before, updated_at) VALUES (?1, ?2, ?3, ?4, 'pending', ?5, ?6, ?5)",
            params![kind, drive, path.as_str(), p, now_ms(), not_before],
        )?;
        Ok(c.last_insert_rowid())
    }

    /// Pending ops whose time has come, of the drives that can sync now
    /// (connected, not paused, not held): each drive's oldest first, and the
    /// drives take turns, so that one with thousands of waiting steps holds
    /// up no other. Taken oldest first over all drives, the steps of a drive
    /// that couldn't run them filled every batch and nothing synced any more
    /// (D-112). The check of a drive's missing folder comes before the steps
    /// that wait for it.
    ///
    /// Only those of the sign-in `to`: what is copied into its drives from
    /// the sign-in `from`, or, without one, everything else.
    pub fn due_ops(&self, to: &str, from: Option<&str>, now: i64, limit: usize) -> DbResult<Vec<Op>> {
        let c = self.lock();
        let drives: Vec<DriveId> = c
            .prepare_cached(
                "SELECT id FROM drives WHERE state = 'connected' AND paused = 0 AND attention IS NULL
                 AND remote_name = ?1 ORDER BY id",
            )?
            .query_map([to], |r| r.get(0))?
            .collect::<DbResult<_>>()?;
        let mut st = c.prepare_cached(&format!(
            "SELECT {OP_COLS} FROM ops WHERE drive_id = ?1 AND state = 'pending' AND not_before <= ?2
             AND {COPIED_FROM} IS ?4
             ORDER BY kind = 'rootcheck' DESC, id LIMIT ?3"
        ))?;
        let mut waiting = Vec::new();
        for d in drives {
            let ops: Vec<Op> = st
                .query_map(params![d, now, limit as i64, from], op_from_row)?
                .collect::<DbResult<_>>()?;
            waiting.push(ops.into_iter());
        }
        let mut out = Vec::new();
        while out.len() < limit {
            let before = out.len();
            for ops in &mut waiting {
                out.extend(ops.next());
            }
            if out.len() == before {
                break;
            }
        }
        out.truncate(limit);
        Ok(out)
    }

    pub fn ops(&self, state: Option<&str>) -> DbResult<Vec<Op>> {
        let c = self.lock();
        let mut st = c.prepare(&format!(
            "SELECT {OP_COLS} FROM ops WHERE (?1 IS NULL OR state = ?1) ORDER BY id"
        ))?;
        let rows = st.query_map([state], op_from_row)?;
        rows.collect()
    }

    pub fn ops_for(&self, drive: DriveId) -> DbResult<Vec<Op>> {
        let c = self.lock();
        let mut st = c.prepare(&format!(
            "SELECT {OP_COLS} FROM ops WHERE drive_id = ?1 AND state IN ('pending','running') ORDER BY id"
        ))?;
        let rows = st.query_map([drive], op_from_row)?;
        rows.collect()
    }

    /// The waiting op `id` is about `path` now, with this payload.
    pub fn redirect_op(&self, id: i64, path: &RelPath, payload: &serde_json::Value) -> DbResult<()> {
        self.lock().execute(
            "UPDATE ops SET path = ?2, payload_json = ?3, updated_at = ?4 WHERE id = ?1",
            params![id, path.as_str(), payload.to_string(), now_ms()],
        )?;
        Ok(())
    }

    /// Whether another unfinished op of this kind than `not_this` waits.
    pub fn other_op_of_kind(&self, drive: DriveId, kind: &str, not_this: i64) -> DbResult<bool> {
        self.lock()
            .prepare_cached(
                "SELECT EXISTS (SELECT 1 FROM ops WHERE drive_id = ?1 AND kind = ?2 AND id <> ?3 AND state <> 'failed')",
            )?
            .query_row(params![drive, kind, not_this], |r| r.get(0))
    }

    /// The earliest `not_before` of any pending op that can run: a paused
    /// or held drive's steps wait for the drive, not for a time.
    /// The sign-ins with waiting steps that can run, apart from each other
    /// what is copied in from another one: (the sign-in, the one copied
    /// from, when the first step is due).
    pub fn lanes(&self) -> DbResult<Vec<(String, Option<String>, i64)>> {
        let c = self.lock();
        let mut st = c.prepare_cached(&format!(
            "SELECT d.remote_name, {COPIED_FROM}, min(ops.not_before)
             FROM ops JOIN drives d ON d.id = ops.drive_id
             WHERE ops.state = 'pending' AND d.state = 'connected' AND d.paused = 0 AND d.attention IS NULL
             GROUP BY 1, 2"
        ))?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        rows.collect()
    }

    /// Whether, on one of `drives`, a step waits that was not tried yet, and
    /// whether one is running. Without copies from another drive, and without
    /// drives that cannot sync now.
    pub fn at_work(&self, drives: &[DriveId]) -> DbResult<(bool, bool)> {
        let c = self.lock();
        let mut st = c.prepare_cached(
            "SELECT coalesce(max(ops.state = 'pending' AND ops.attempts = 0 AND ops.last_error IS NULL), 0),
                    coalesce(max(ops.state = 'running'), 0)
             FROM ops JOIN drives d ON d.id = ops.drive_id
             WHERE d.id = ?1 AND ops.kind != 'copyin'
               AND d.state = 'connected' AND d.paused = 0 AND d.attention IS NULL",
        )?;
        let mut all = (false, false);
        for id in drives {
            let (waits, runs): (bool, bool) = st.query_row([id], |r| Ok((r.get(0)?, r.get(1)?)))?;
            all = (all.0 || waits, all.1 || runs);
        }
        Ok(all)
    }

    /// Copies from one drive into another that are not done yet.
    pub fn unfinished_copies(&self) -> DbResult<Vec<Op>> {
        let c = self.lock();
        let mut st = c.prepare_cached(&format!(
            "SELECT {OP_COLS} FROM ops WHERE kind = 'copyin' AND state IN ('pending','running') ORDER BY id"
        ))?;
        let rows = st.query_map([], op_from_row)?;
        rows.collect()
    }

    pub fn mark_op_running(&self, id: i64) -> DbResult<bool> {
        let n = self.lock().execute(
            "UPDATE ops SET state = 'running', attempts = attempts + 1, updated_at = ?2 WHERE id = ?1 AND state = 'pending'",
            params![id, now_ms()],
        )?;
        Ok(n == 1)
    }

    pub fn finish_op(&self, id: i64) -> DbResult<()> {
        // Finished ops are deleted: the journal holds only unfinished work.
        self.lock().execute("DELETE FROM ops WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn retry_op(&self, id: i64, error: &str, not_before: i64) -> DbResult<()> {
        self.lock().execute(
            "UPDATE ops SET state = 'pending', last_error = ?2, not_before = ?3, updated_at = ?4 WHERE id = ?1",
            params![id, error, not_before, now_ms()],
        )?;
        Ok(())
    }

    /// Failed ops (one, or all) run again from scratch. Returns how many.
    pub fn retry_failed(&self, id: Option<i64>) -> DbResult<usize> {
        self.lock().execute(
            "UPDATE ops SET state = 'pending', attempts = 0, not_before = 0, updated_at = ?2 WHERE state = 'failed' AND (?1 IS NULL OR id = ?1)",
            params![id, now_ms()],
        )
    }

    pub fn fail_op(&self, id: i64, error: &str) -> DbResult<()> {
        self.lock().execute(
            "UPDATE ops SET state = 'failed', last_error = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, error, now_ms()],
        )?;
        Ok(())
    }

    /// After a crash: ops left `running` go back to `pending`.
    pub fn reset_running_ops(&self) -> DbResult<usize> {
        self.lock()
            .execute("UPDATE ops SET state = 'pending' WHERE state = 'running'", [])
    }

    /// Removes one step if it has not started. Returns whether it was removed.
    pub fn take_pending_op(&self, id: i64) -> DbResult<bool> {
        let n = self
            .lock()
            .execute("DELETE FROM ops WHERE id = ?1 AND state = 'pending'", [id])?;
        Ok(n == 1)
    }

    pub fn cancel_ops(&self, drive: DriveId, kind: &str, path: &RelPath) -> DbResult<usize> {
        self.lock().execute(
            "DELETE FROM ops WHERE drive_id = ?1 AND kind = ?2 AND path = ?3 AND state = 'pending'",
            params![drive, kind, path.as_str()],
        )
    }

    // ---------------- freed inside kept folders ----------------

    pub fn set_freed(&self, drive: DriveId, path: &RelPath) -> DbResult<()> {
        self.lock().execute(
            "INSERT OR IGNORE INTO freed (drive_id, path) VALUES (?1, ?2)",
            params![drive, path.as_str()],
        )?;
        Ok(())
    }

    pub fn is_freed(&self, drive: DriveId, path: &RelPath) -> DbResult<bool> {
        Ok(self
            .lock()
            .query_row(
                "SELECT 1 FROM freed WHERE drive_id = ?1 AND path = ?2",
                params![drive, path.as_str()],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }

    /// Forget "freed" for `path` and everything beneath it.
    pub fn clear_freed(&self, drive: DriveId, path: &RelPath) -> DbResult<()> {
        let c = self.lock();
        c.execute(
            &format!("DELETE FROM freed WHERE drive_id = ?1 AND {}", subtree_sql("path", 2)),
            params![drive, path.as_str()],
        )?;
        Ok(())
    }

    // ---------------- conflicts ----------------

    pub fn insert_conflict(&self, drive: DriveId, path: &RelPath, copy: &RelPath) -> DbResult<i64> {
        let c = self.lock();
        c.execute(
            "INSERT INTO conflicts (drive_id, path, conflict_copy_path, detected_at) VALUES (?1, ?2, ?3, ?4)",
            params![drive, path.as_str(), copy.as_str(), now_ms()],
        )?;
        Ok(c.last_insert_rowid())
    }

    /// Record which local version (`fp`) conflict `id` saved as its copy.
    pub fn set_conflict_source(&self, id: i64, fp: LocalFingerprint) -> DbResult<()> {
        self.lock().execute(
            "UPDATE conflicts SET local_size = ?2, local_mtime = ?3 WHERE id = ?1",
            params![id, fp.size, fp.mtime_ns],
        )?;
        Ok(())
    }

    /// The conflict at `path` that already saved the local version `fp` as
    /// a copy, if any. Resolved ones count too: deleting the copy resolves
    /// a conflict, and that version must still not be copied again.
    pub fn conflict_saving(&self, drive: DriveId, path: &RelPath, fp: LocalFingerprint) -> DbResult<Option<Conflict>> {
        let c = self.lock();
        let mut st = c.prepare(
            "SELECT id, drive_id, path, conflict_copy_path, detected_at, resolved FROM conflicts \
             WHERE drive_id = ?1 AND path = ?2 AND local_size = ?3 AND local_mtime = ?4 ORDER BY id DESC LIMIT 1",
        )?;
        let mut rows = st.query_map(params![drive, path.as_str(), fp.size, fp.mtime_ns], |r| {
            Ok(Conflict {
                id: r.get(0)?,
                drive_id: r.get(1)?,
                path: RelPath::from_normalized(r.get(2)?),
                conflict_copy_path: RelPath::from_normalized(r.get(3)?),
                detected_at: r.get(4)?,
                resolved: r.get(5)?,
            })
        })?;
        rows.next().transpose()
    }

    pub fn conflicts(&self, include_resolved: bool) -> DbResult<Vec<Conflict>> {
        let c = self.lock();
        let mut st = c.prepare(
            "SELECT id, drive_id, path, conflict_copy_path, detected_at, resolved FROM conflicts WHERE (?1 OR resolved = 0) ORDER BY id",
        )?;
        let rows = st.query_map([include_resolved], |r| {
            Ok(Conflict {
                id: r.get(0)?,
                drive_id: r.get(1)?,
                path: RelPath::from_normalized(r.get(2)?),
                conflict_copy_path: RelPath::from_normalized(r.get(3)?),
                detected_at: r.get(4)?,
                resolved: r.get(5)?,
            })
        })?;
        rows.collect()
    }

    pub fn resolve_conflict(&self, id: i64) -> DbResult<()> {
        self.lock()
            .execute("UPDATE conflicts SET resolved = 1 WHERE id = ?1", [id])?;
        Ok(())
    }

    // ---------------- activity ----------------

    pub fn log_activity(
        &self,
        drive: Option<DriveId>,
        path: Option<&RelPath>,
        kind: &str,
        message: &str,
        is_error: bool,
    ) {
        self.log_activity_with(drive, path, kind, message, None, is_error)
    }

    /// [`Db::log_activity`] with `details`, shown when the entry is opened.
    pub fn log_activity_with(
        &self,
        drive: Option<DriveId>,
        path: Option<&RelPath>,
        kind: &str,
        message: &str,
        details: Option<&str>,
        is_error: bool,
    ) {
        let c = self.lock();
        // The size and kind of what it is about, as the database knows it
        // now (SERVICE-BATCH 2.4).
        let (is_dir, size): (bool, Option<i64>) = match (drive, path) {
            (Some(d), Some(p)) => c
                .query_row(
                    "SELECT is_dir, COALESCE(local_size, synced_size, remote_size) FROM items WHERE drive_id = ?1 AND path = ?2",
                    params![d, p.as_str()],
                    |r| Ok((r.get::<_, bool>(0)?, r.get::<_, Option<i64>>(1)?)),
                )
                .unwrap_or((false, None)),
            _ => (false, None),
        };
        let _ = c.execute(
            "INSERT INTO activity (at, drive_id, path, kind, message, details, is_error, size, is_dir) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                now_ms(),
                drive,
                path.map(|p| p.as_str().to_string()),
                kind,
                message,
                details,
                is_error,
                if is_dir { None } else { size },
                is_dir
            ],
        );
        // Keep each drive's last rows, so a quiet drive's do not drop out
        // of a busy week elsewhere; the panel shows 200 in all.
        let _ = c.execute(
            "DELETE FROM activity WHERE drive_id IS ?1 AND id <= (SELECT id FROM activity WHERE drive_id IS ?1 ORDER BY id DESC LIMIT 1 OFFSET ?2)",
            params![drive, ACTIVITY_KEPT_PER_DRIVE],
        );
    }

    /// The files and folders of a drive that the activity says were deleted,
    /// there or from the Trash, each with the last time.
    pub fn deletions(&self, drive: DriveId) -> DbResult<std::collections::HashMap<String, i64>> {
        let c = self.lock();
        let mut st = c.prepare(
            "SELECT path, MAX(at) FROM activity WHERE drive_id = ?1 AND path IS NOT NULL AND is_error = 0 \
             AND ((kind = 'remove' AND substr(message, 1, length(path) + 25) = path || ' was deleted in the cloud') \
               OR (kind = 'trash' AND substr(message, 1, 8) = 'Deleted ')) GROUP BY path",
        )?;
        let rows = st.query_map(params![drive], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect()
    }

    pub fn activity(&self, limit: usize) -> DbResult<Vec<Activity>> {
        self.activity_query(&ActivityQuery {
            limit,
            ..Default::default()
        })
    }

    /// All activity, newest first, filtered (SERVICE-BATCH 2.4).
    pub fn activity_query(&self, q: &ActivityQuery) -> DbResult<Vec<Activity>> {
        let c = self.lock();
        let mut wh: Vec<String> = Vec::new();
        let mut args: Vec<rusqlite::types::Value> = Vec::new();
        if let Some(d) = q.drive_id {
            args.push(d.into());
            wh.push(format!("drive_id = ?{}", args.len()));
        }
        if let Some(kinds) = &q.kinds {
            let mut marks = Vec::new();
            for k in kinds {
                args.push(k.clone().into());
                marks.push(format!("?{}", args.len()));
            }
            wh.push(if marks.is_empty() {
                "0".into()
            } else {
                format!("kind IN ({})", marks.join(", "))
            });
        }
        if q.files_only {
            wh.push("is_dir = 0".into());
        }
        if q.without_refusals {
            let mut arg = |s: &str| {
                args.push(s.to_string().into());
                args.len()
            };
            let starts = |n: usize| format!("substr(message, 1, length(?{n})) = ?{n}");
            let ends = |n: usize| format!("substr(message, -length(?{n})) = ?{n}");
            // The same rule as `nothing_happened`.
            wh.push(format!(
                "NOT (kind = ?{} OR (kind = 'download' AND ({} OR ({} AND {}))) OR (kind = 'rename' AND {}))",
                arg(REFUSED_KIND),
                starts(arg(REFUSED_MESSAGE)),
                starts(arg(FETCHING_AGAIN.0)),
                ends(arg(FETCHING_AGAIN.1)),
                ends(arg(NOT_RENAMED_END)),
            ));
        }
        let wh = if wh.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", wh.join(" AND "))
        };
        const COLS: &str = "id, at, drive_id, path, kind, message, is_error, details, size, is_dir";
        let sql = match q.per_drive {
            Some(n) => {
                args.push((n as i64).into());
                let per = args.len();
                format!(
                    "SELECT {COLS} FROM (SELECT {COLS}, ROW_NUMBER() OVER (PARTITION BY drive_id ORDER BY id DESC) AS nth FROM activity {wh}) \
                     WHERE nth <= ?{per} ORDER BY id DESC LIMIT ?{}",
                    per + 1
                )
            }
            None => format!(
                "SELECT {COLS} FROM activity {wh} ORDER BY id DESC LIMIT ?{}",
                args.len() + 1
            ),
        };
        args.push((q.limit as i64).into());
        let mut st = c.prepare(&sql)?;
        let rows = st.query_map(rusqlite::params_from_iter(args), |r| {
            Ok(Activity {
                id: r.get(0)?,
                at: r.get(1)?,
                drive_id: r.get(2)?,
                path: r.get(3)?,
                kind: r.get(4)?,
                message: r.get(5)?,
                is_error: r.get(6)?,
                details: r.get(7)?,
                size: r.get(8)?,
                is_dir: r.get(9)?,
            })
        })?;
        rows.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn test_drive(db: &Db) -> DriveId {
        db.insert_drive(&Drive {
            id: 0,
            remote_name: "r".into(),
            display_name: "R".into(),
            root_path: String::new(),
            provider_type: "memory".into(),
            added_at: 0,
            paused: false,
            state: DriveState::Connected,
            imported: false,
            hash_type: Some("md5".into()),
            time_tolerance_ns: 1_000_000_000,
            keeps_mod_times: true,
            poll_interval_secs: 300,
            attention: None,
        })
        .unwrap()
    }

    /// Schema 9 (D-078): data from 0.1.0-alpha.2 and before, which wrote
    /// names made on this PC as they are on disk. Since D-071 the database
    /// holds cloud names, and a look-alike in one is a real character in
    /// the cloud: alpha.2's steps for such a file (all failed, as rclone
    /// reads the look-alike as the plain character) would now upload a
    /// second file under the look-alike name, which the upgrade round of
    /// 13 Dec did on retry. They go; a cloud item really named with a
    /// look-alike stays, and so does everything else.
    /// alpha.3's database (9 migrations) upgraded: each drive follows
    /// General, its interval in force unchanged (SERVICE-BATCH 1.5).
    #[test]
    fn migration_11_keeps_activity_rows_and_gives_them_no_size() {
        let dir = arborclone_testdir::tempdir().unwrap();
        let p = dir.path().join("s.db");
        {
            let c = Connection::open(&p).unwrap();
            for m in &MIGRATIONS[..10] {
                c.execute_batch(m).unwrap();
            }
            c.pragma_update(None, "user_version", 10).unwrap();
            c.execute(
                "INSERT INTO activity (at, drive_id, path, kind, message, is_error) VALUES (5, 1, 'a.txt', 'upload', 'Uploaded a.txt', 0)",
                [],
            )
            .unwrap();
        }
        let db = Db::open(&p).unwrap();
        let rows = db.activity(10).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].size, rows[0].is_dir), (None, false));
        assert_eq!(rows[0].message, "Uploaded a.txt");
    }

    #[test]
    fn migration_12_gives_the_items_from_before_their_names_for_search() {
        let dir = arborclone_testdir::tempdir().unwrap();
        let p = dir.path().join("s.db");
        {
            let c = Connection::open(&p).unwrap();
            for m in &MIGRATIONS[..11] {
                c.execute_batch(m).unwrap();
            }
            c.pragma_update(None, "user_version", 11).unwrap();
            c.execute(
                "INSERT INTO drives (id, remote_name, display_name, added_at) VALUES (1, 'r', 'R', 0)",
                [],
            )
            .unwrap();
            for (path, parent, dir) in [("Été", "", 1), ("Été/Récital FINAL.pdf", "Été", 0)] {
                c.execute(
                    "INSERT INTO items (drive_id, path, parent_path, is_dir, local_state) VALUES (1, ?1, ?2, ?3, 'placeholder')",
                    params![path, parent, dir],
                )
                .unwrap();
            }
        }
        let db = Db::open(&p).unwrap();
        let hits = db.search_names("récital", 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path.as_str(), "Été/Récital FINAL.pdf");
        assert_eq!(db.search_names("été", 10).unwrap()[0].path.as_str(), "Été");
    }

    #[test]
    fn activity_keeps_the_last_1000_rows_of_each_drive() {
        let dir = arborclone_testdir::tempdir().unwrap();
        let db = Db::open(&dir.path().join("s.db")).unwrap();
        for i in 0..5 {
            db.log_activity(Some(2), None, "upload", &format!("quiet {i}"), false);
        }
        for i in 0..1_100 {
            db.log_activity(Some(1), None, "upload", &format!("busy {i}"), false);
        }
        let q = |d: i64| {
            db.activity_query(&ActivityQuery {
                drive_id: Some(d),
                limit: 5_000,
                ..Default::default()
            })
            .unwrap()
        };
        assert_eq!(q(2).len(), 5, "a quiet drive's rows stay through a busy week");
        let busy = q(1);
        assert_eq!(busy.len(), 1_000);
        assert_eq!(busy[0].message, "busy 1099", "newest first");
        assert_eq!(busy[999].message, "busy 100");
    }

    #[test]
    fn migration_10_gives_every_drive_same_as_general() {
        let dir = arborclone_testdir::tempdir().unwrap();
        let p = dir.path().join("s.db");
        {
            let c = Connection::open(&p).unwrap();
            for m in &MIGRATIONS[..9] {
                c.execute_batch(m).unwrap();
            }
            c.pragma_update(None, "user_version", 9).unwrap();
            c.execute(
                "INSERT INTO drives (id, remote_name, display_name, added_at, poll_interval_secs) VALUES (1, 'gd', 'Google Drive', 1, 900)",
                [],
            )
            .unwrap();
        }
        let db = Db::open(&p).unwrap();
        assert_eq!(db.own_poll_secs(1).unwrap(), None);
        assert_eq!(db.drive(1).unwrap().unwrap().poll_interval_secs, 900);
        db.set_own_poll_secs(1, Some(120)).unwrap();
        assert_eq!(db.own_poll_secs(1).unwrap(), Some(120));
    }

    #[test]
    fn migration_9_drops_alpha2_steps_for_names_with_look_alikes() {
        let dir = arborclone_testdir::tempdir().unwrap();
        let p = dir.path().join("s.db");
        {
            let c = Connection::open(&p).unwrap();
            for m in &MIGRATIONS[..8] {
                c.execute_batch(m).unwrap();
            }
            c.pragma_update(None, "user_version", 8).unwrap();
            c.execute(
                "INSERT INTO drives (id, remote_name, display_name, added_at) VALUES (1, 'gd', 'Google Drive', 1)",
                [],
            )
            .unwrap();
            for (path, state, payload) in [
                ("rename-state/report\u{FF1A}final.txt", "failed", "{}"),
                ("rename-state/report\u{FF1A}final.txt", "pending", "{}"),
                ("a/what\u{FF1F}.txt", "failed", "{}"),
                ("a/old.txt", "failed", "{\"to\":\"a/new\u{FF5C}.txt\"}"),
                ("a/x\u{2401}.txt", "pending", "{}"),
                ("rename-state/unsynced.txt", "pending", "{}"),
                ("a/plain.txt", "failed", "{}"),
            ] {
                c.execute(
                    "INSERT INTO ops (kind, drive_id, path, payload_json, state, created_at) VALUES ('reconcile', 1, ?1, ?2, ?3, 1)",
                    rusqlite::params![path, payload, state],
                )
                .unwrap();
            }
            for (path, remote_id) in [
                ("a/b\u{FF1F}.txt", Some("cloud-1")),
                ("a/made-here\u{FF1A}.txt", None),
                ("a/plain.txt", Some("cloud-2")),
                ("a/plain-new.txt", None),
            ] {
                c.execute(
                    "INSERT INTO items (drive_id, path, parent_path, is_dir, remote_id, local_state) VALUES (1, ?1, 'a', 0, ?2, 'downloaded')",
                    rusqlite::params![path, remote_id],
                )
                .unwrap();
            }
        }
        let db = Db::open(&p).unwrap();
        assert_eq!(db.schema_version(), MIGRATIONS.len() as i64);
        let ops: Vec<String> = db
            .ops(None)
            .unwrap()
            .iter()
            .map(|o| format!("{} {}", o.path, o.state))
            .collect();
        assert_eq!(ops, vec!["rename-state/unsynced.txt pending", "a/plain.txt failed"]);
        let c = db.lock();
        let mut st = c.prepare("SELECT path FROM items ORDER BY path").unwrap();
        let items: Vec<String> = st.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
        assert_eq!(items, vec!["a/b\u{FF1F}.txt", "a/plain-new.txt", "a/plain.txt"]);
    }

    /// A folder's listing reads that folder's items, not the whole drive's,
    /// and needs no sorting (D-130).
    #[test]
    fn a_listing_reads_only_its_folder() {
        let dir = arborclone_testdir::tempdir().unwrap();
        let db = Db::open(&dir.path().join("s.db")).unwrap();
        let c = db.lock();
        let mut st = c
            .prepare(&format!("EXPLAIN QUERY PLAN {}", Db::children_sql()))
            .unwrap();
        let plan: Vec<String> = st
            .query_map(params![1, "a"], |r| r.get(3))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(
            plan,
            ["SEARCH items USING INDEX items_parent (drive_id=? AND parent_path=?)"]
        );
    }

    /// Schema 7 (D-047): rows from before have no digest of what was
    /// synced; one that is stored is read back, and goes with the synced
    /// version it describes.
    #[test]
    fn migration_7_adds_the_synced_contents_digest() {
        let dir = arborclone_testdir::tempdir().unwrap();
        let p = dir.path().join("s.db");
        {
            let c = Connection::open(&p).unwrap();
            for m in &MIGRATIONS[..6] {
                c.execute_batch(m).unwrap();
            }
            c.pragma_update(None, "user_version", 6).unwrap();
            c.execute(
                "INSERT INTO drives (id, remote_name, display_name, added_at) VALUES (2, 'drime', 'Drime', 1)",
                [],
            )
            .unwrap();
            c.execute(
                "INSERT INTO items (drive_id, path, parent_path, is_dir, remote_id, remote_size, remote_mtime, local_state, synced_size, synced_mtime, synced_id)
                 VALUES (2, 'conf-d.txt', '', 0, '1299175556', 15, 9, 'downloaded', 15, 7, '1299175556')",
                [],
            )
            .unwrap();
        }
        let db = Db::open(&p).unwrap();
        assert_eq!(db.schema_version(), MIGRATIONS.len() as i64);
        let path = RelPath::new("conf-d.txt").unwrap();
        let mut it = db.item(2, &path).unwrap().unwrap();
        assert_eq!(it.synced_sum, None);
        assert_eq!(it.synced.as_ref().unwrap().mtime_ns, Some(7));
        it.synced_sum = Some("ab12".into());
        db.upsert_item(&it).unwrap();
        assert_eq!(db.item(2, &path).unwrap().unwrap().synced_sum.as_deref(), Some("ab12"));
        // No synced version, no digest.
        it.synced = None;
        db.upsert_item(&it).unwrap();
        assert_eq!(db.item(2, &path).unwrap().unwrap().synced_sum, None);
    }

    /// Schema 6 (D-046): rows written before it keep comparing as they
    /// did (the synced version has the ID the cloud reported), and from
    /// then on the two IDs are stored apart.
    #[test]
    fn migration_6_gives_synced_versions_their_own_id() {
        let dir = arborclone_testdir::tempdir().unwrap();
        let p = dir.path().join("s.db");
        {
            let c = Connection::open(&p).unwrap();
            for m in &MIGRATIONS[..5] {
                c.execute_batch(m).unwrap();
            }
            c.pragma_update(None, "user_version", 5).unwrap();
            c.execute(
                "INSERT INTO drives (id, remote_name, display_name, added_at) VALUES (2, 'drime', 'Drime', 1)",
                [],
            )
            .unwrap();
            c.execute(
                "INSERT INTO items (drive_id, path, parent_path, is_dir, remote_id, remote_size, remote_mtime, local_state, synced_size, synced_mtime)
                 VALUES (2, 'big.jpg', '', 0, '1289615962', 5, 9, 'downloaded', 5, 7),
                        (2, 'cloud-only.jpg', '', 0, '77', 5, 9, 'placeholder', NULL, NULL)",
                [],
            )
            .unwrap();
        }
        let db = Db::open(&p).unwrap();
        assert_eq!(db.schema_version(), MIGRATIONS.len() as i64);
        let mut it = db.item(2, &RelPath::new("big.jpg").unwrap()).unwrap().unwrap();
        assert_eq!(it.synced.as_ref().unwrap().id.as_deref(), Some("1289615962"));
        assert_eq!(it.synced.as_ref().unwrap().mtime_ns, Some(7));
        assert!(db
            .item(2, &RelPath::new("cloud-only.jpg").unwrap())
            .unwrap()
            .unwrap()
            .synced
            .is_none());
        // The cloud now reports another ID: the synced one stays.
        it.remote.as_mut().unwrap().id = Some("1289628050".into());
        db.upsert_item(&it).unwrap();
        let it = db.item(2, &RelPath::new("big.jpg").unwrap()).unwrap().unwrap();
        assert_eq!(it.remote.unwrap().id.as_deref(), Some("1289628050"));
        assert_eq!(it.synced.unwrap().id.as_deref(), Some("1289615962"));
    }

    #[test]
    fn migration_2_keeps_everything_and_allows_one_remote_twice() {
        let dir = arborclone_testdir::tempdir().unwrap();
        let p = dir.path().join("s.db");
        {
            // A database as the previous release left it (schema 1).
            let c = Connection::open(&p).unwrap();
            c.pragma_update(None, "foreign_keys", "ON").unwrap();
            c.execute_batch(MIGRATIONS[0]).unwrap();
            c.pragma_update(None, "user_version", 1).unwrap();
            c.execute(
                "INSERT INTO drives (id, remote_name, display_name, added_at) VALUES (7, 'gdrive', 'Google Drive', 1)",
                [],
            )
            .unwrap();
            c.execute(
                "INSERT INTO items (drive_id, path, parent_path, is_dir, local_state) VALUES (7, 'a.txt', '', 0, 'downloaded')",
                [],
            )
            .unwrap();
            c.execute(
                "INSERT INTO trash (drive_id, path, is_dir, deleted_at, remote_snapshot_json) VALUES (7, 'b.txt', 0, 1, '{}')",
                [],
            )
            .unwrap();
        }
        let db = Db::open(&p).unwrap();
        assert_eq!(db.schema_version(), MIGRATIONS.len() as i64);
        let d = db.drive(7).unwrap().unwrap();
        assert_eq!(
            (d.remote_name.as_str(), d.display_name.as_str()),
            ("gdrive", "Google Drive")
        );
        assert_eq!(d.attention, None);
        // Rebuilding `drives` did not cascade into the tables that refer to it.
        let it = db.item(7, &RelPath::new("a.txt").unwrap()).unwrap().unwrap();
        assert_eq!(it.local_state, LocalState::Downloaded);
        assert_eq!(db.trash(None).unwrap().len(), 1);
        // The same remote can now back a second drive, for another folder.
        let mut second = d.clone();
        second.root_path = "Work".into();
        second.display_name = "Work".into();
        let id2 = db.insert_drive(&second).unwrap();
        assert_eq!(db.drives_on_remote("gdrive").unwrap().len(), 2);
        assert_eq!(db.drive_by_location("gdrive", "Work").unwrap().unwrap().id, id2);
        assert_eq!(db.drive_by_location("gdrive", "").unwrap().unwrap().id, 7);
        db.set_attention(id2, Some("gone")).unwrap();
        assert_eq!(db.drive(id2).unwrap().unwrap().attention.as_deref(), Some("gone"));
        // Foreign keys are back on: deleting a drive still removes its rows.
        db.delete_drive(7).unwrap();
        assert!(db.item(7, &RelPath::new("a.txt").unwrap()).unwrap().is_none());
    }

    fn file(d: DriveId, p: &str) -> Item {
        Item::new_remote(
            d,
            RelPath::new(p).unwrap(),
            RemoteMeta {
                is_dir: false,
                size: 1,
                mtime_ns: Some(5),
                hash: None,
                id: Some(format!("id-{p}")),
            },
        )
    }

    /// The files of a database whose service crashed, held for a moment by
    /// another program (a virus scanner, or the crashed service that Windows
    /// has not cleared away yet): the next start waits, it doesn't give up.
    #[cfg(windows)]
    #[test]
    fn a_database_that_another_program_holds_for_a_moment_is_waited_for() {
        use std::os::windows::fs::OpenOptionsExt;
        use std::os::windows::io::AsRawHandle;
        use windows::Win32::Foundation::{CloseHandle, HANDLE};
        use windows::Win32::System::Memory::{
            CreateFileMappingW, MapViewOfFile, UnmapViewOfFile, FILE_MAP_READ, PAGE_READONLY,
        };
        for (held, mapped) in [
            ("s.db", false),
            ("s.db-wal", false),
            ("s.db-shm", false),
            ("s.db-shm", true),
        ] {
            let (dir, after) = (
                arborclone_testdir::tempdir().unwrap(),
                arborclone_testdir::tempdir().unwrap(),
            );
            let db = Db::open(&dir.path().join("s.db")).unwrap();
            db.set_setting("kept", "yes").unwrap();
            // As a crash leaves them: all three files, nothing put in order.
            for n in ["s.db", "s.db-wal", "s.db-shm"] {
                std::fs::copy(dir.path().join(n), after.path().join(n)).unwrap();
            }
            drop(db);
            let p = after.path().join(held);
            let (tx, rx) = std::sync::mpsc::channel();
            let other = std::thread::spawn(move || {
                let mut o = std::fs::OpenOptions::new();
                o.read(true).share_mode(if mapped { 7 } else { 0 });
                let f = o.open(&p).unwrap();
                let map = mapped.then(|| unsafe {
                    let m = CreateFileMappingW(HANDLE(f.as_raw_handle()), None, PAGE_READONLY, 0, 0, None).unwrap();
                    (m, MapViewOfFile(m, FILE_MAP_READ, 0, 0, 0))
                });
                tx.send(()).unwrap();
                std::thread::sleep(std::time::Duration::from_millis(1500));
                if let Some((m, view)) = map {
                    unsafe {
                        UnmapViewOfFile(view).unwrap();
                        CloseHandle(m).unwrap();
                    }
                }
            });
            rx.recv().unwrap();
            let db = Db::open(&after.path().join("s.db"));
            let db = db.unwrap_or_else(|e| panic!("{held}, mapped: {mapped}: {e}"));
            assert_eq!(db.setting("kept").unwrap().as_deref(), Some("yes"), "{held}");
            other.join().unwrap();
        }
        // One that can't be opened at all is said at once.
        let t = std::time::Instant::now();
        assert!(Db::open(Path::new(r"C:\no such folder\s.db")).is_err());
        assert!(t.elapsed() < std::time::Duration::from_secs(1));
    }

    #[test]
    fn migrations_are_idempotent() {
        let dir = arborclone_testdir::tempdir().unwrap();
        let p = dir.path().join("s.db");
        let db = Db::open(&p).unwrap();
        assert_eq!(db.schema_version(), MIGRATIONS.len() as i64);
        drop(db);
        let db = Db::open(&p).unwrap();
        assert_eq!(db.schema_version(), MIGRATIONS.len() as i64);
        let mode: String = db.lock().query_row("PRAGMA journal_mode", [], |r| r.get(0)).unwrap();
        assert_eq!(mode, "wal");
    }

    #[test]
    fn items_children_and_subtree_moves() {
        let db = Db::open_in_memory().unwrap();
        let d = test_drive(&db);
        for p in ["a", "a/x%y", "a/x%y/f", "a_b", "a/b"] {
            db.upsert_item(&file(d, p)).unwrap();
        }
        let kids: Vec<_> = db
            .children(d, &RelPath::new("a").unwrap())
            .unwrap()
            .into_iter()
            .map(|i| i.path.as_str().to_string())
            .collect();
        assert_eq!(kids, vec!["a/b", "a/x%y"]);
        assert_eq!(db.subtree(d, &RelPath::new("a").unwrap()).unwrap().len(), 4);
        db.move_subtree(d, &RelPath::new("a").unwrap(), &RelPath::new("z/q").unwrap())
            .unwrap();
        assert!(db.item(d, &RelPath::new("z/q/x%y/f").unwrap()).unwrap().is_some());
        assert_eq!(db.children(d, &RelPath::new("z/q/x%y").unwrap()).unwrap().len(), 1);
        assert_eq!(db.children(d, &RelPath::new("z").unwrap()).unwrap().len(), 1);
        assert!(
            db.item(d, &RelPath::new("a_b").unwrap()).unwrap().is_some(),
            "LIKE wildcards are not used"
        );
        assert_eq!(db.delete_subtree(d, &RelPath::new("z/q").unwrap()).unwrap(), 4);
        assert_eq!(db.count_items(d).unwrap(), 1);
        assert!(db.item_by_remote_id(d, "id-a_b").unwrap().is_some());
    }

    #[test]
    fn ops_dedupe_and_crash_reset() {
        let db = Db::open_in_memory().unwrap();
        let d = test_drive(&db);
        let p = RelPath::new("f").unwrap();
        let a = db.enqueue_op("reconcile", d, &p, &serde_json::json!({}), 10).unwrap();
        let b = db.enqueue_op("reconcile", d, &p, &serde_json::json!({}), 20).unwrap();
        assert_eq!(a, b);
        assert!(db.due_ops("r", None, 15, 10).unwrap().is_empty(), "debounced to 20");
        assert_eq!(db.due_ops("r", None, 20, 10).unwrap().len(), 1);
        assert_eq!(db.lanes().unwrap(), [("r".to_string(), None, 20)]);
        // A paused drive's steps are neither due nor waited for.
        db.set_paused(d, true).unwrap();
        assert!(db.due_ops("r", None, 20, 10).unwrap().is_empty());
        assert_eq!(db.lanes().unwrap(), []);
        db.set_paused(d, false).unwrap();
        assert!(db.mark_op_running(a).unwrap());
        assert!(!db.mark_op_running(a).unwrap());
        assert_eq!(db.reset_running_ops().unwrap(), 1);
        assert_eq!(db.due_ops("r", None, 20, 10).unwrap()[0].attempts, 1);
        db.finish_op(a).unwrap();
        assert!(db.ops(None).unwrap().is_empty());
    }

    #[test]
    fn trash_covering_lookup() {
        let db = Db::open_in_memory().unwrap();
        let d = test_drive(&db);
        db.insert_trash(&TrashEntry {
            id: 0,
            drive_id: d,
            path: RelPath::new("dir").unwrap(),
            is_dir: true,
            size: 0,
            deleted_at: 0,
            snapshot: TrashSnapshot::default(),
            status: "pending".into(),
            note: None,
        })
        .unwrap();
        assert!(db
            .pending_trash_covering(d, &RelPath::new("dir/x").unwrap())
            .unwrap()
            .is_some());
        assert!(db
            .pending_trash_covering(d, &RelPath::new("dir").unwrap())
            .unwrap()
            .is_some());
        assert!(db
            .pending_trash_covering(d, &RelPath::new("dirx").unwrap())
            .unwrap()
            .is_none());
    }
}

//! The tray panel's view (UI batch 1, D-087): everything the panel shows,
//! worked out here from the service's existing answers (`status`,
//! `drive.list`, `attention`, `conflicts.list`, `activity`, `ops`), so the
//! page only draws it and every rule is tested without a window.
//!
//! Nothing here changes the service or what it does; the service batch
//! will move some of these rules into the service (search, one Needs
//! attention item per conflict, the time and drive on every item, per-drive
//! status words).

use serde::Serialize;
use serde_json::Value;

use arborclone_core::APP_NAME;

/// The service's answers the panel is built from, as the service sent them.
#[derive(Debug, Clone, Default)]
pub struct Inputs {
    pub status: Value,
    pub drives: Value,
    pub attention: Value,
    pub conflicts: Value,
    pub activity: Value,
    pub ops: Value,
}

/// Now, and the local time zone (minutes east of UTC; the page sends
/// `-new Date().getTimezoneOffset()`).
#[derive(Debug, Clone, Copy, Default)]
pub struct Clock {
    pub now_ms: i64,
    pub utc_offset_min: i32,
}

/// The All activity tab's two filters.
#[derive(Debug, Clone, Default)]
pub struct Filter {
    pub drive_id: Option<i64>,
    /// `audio`, `image`, `doc`, `video` or `other`.
    pub kind: Option<String>,
}

/// A status word with its colour (DESIGN.md section 10).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Status {
    pub text: String,
    /// `ok`, `info`, `warn`, `danger`, `muted` (solid grey: paused),
    /// `hollow` (disconnected) or `notsetup` (the outlined leaf).
    pub tone: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Footer {
    pub text: String,
    pub tone: &'static str,
    /// Overall progress of the files moving now, when known.
    pub percent: Option<u8>,
    /// `pause` or `resume`; none before setup.
    pub button: Option<&'static str>,
}

/// One file or folder in a list (FileRow).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileRow {
    pub name: String,
    /// The extension in capitals for the type chip ("" for a folder).
    pub chip: String,
    /// `audio`, `image`, `doc`, `video`, `other` or `folder`.
    pub kind: &'static str,
    /// What happened, when, and (in All activity) on which drive.
    pub meta: String,
    /// `up`, `down`, `ok`, `problem`, `retry` or `none`.
    pub mark: &'static str,
    pub drive_id: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DriveLine {
    pub id: i64,
    pub name: String,
    /// The bundled logo's file under `logos/`, or none: a lettered tile.
    pub logo: Option<String>,
    pub letter: String,
    pub status: Status,
    pub connected: bool,
    pub paused: bool,
    /// The drive's folder on this computer (Open folder).
    pub folder: String,
    /// In progress first, then the latest finished; at most three.
    pub recent: Vec<FileRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Group {
    pub title: String,
    pub rows: Vec<FileRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Action {
    /// `retry`, `details`, `show`, `done`, `sign_in`, `emptied`, `remove`.
    pub id: &'static str,
    pub label: &'static str,
}

/// One item on Needs attention (NoticeRow).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Notice {
    /// For dismissing (`attention.dismiss`); none for conflict rows, which
    /// are marked done instead (batch 1 stopgap, D-087).
    pub key: Option<String>,
    /// `problem`, `conflict`, `action` or `info`.
    pub tone: &'static str,
    pub title: String,
    pub text: String,
    pub meta: Option<String>,
    pub details: Option<String>,
    pub actions: Vec<Action>,
    /// The step to try again, the conflict to mark done, or the drive.
    pub op_id: Option<i64>,
    pub conflict_id: Option<i64>,
    pub drive_id: Option<i64>,
    /// What Show in folder selects.
    pub path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Model {
    pub set_up: bool,
    pub sync_root: String,
    pub trash_count: i64,
    /// The bell's number: the rows on Needs attention (none before setup).
    pub attention_count: usize,
    pub footer: Footer,
    pub drives: Vec<DriveLine>,
    /// All activity, filtered.
    pub in_progress: Vec<FileRow>,
    pub groups: Vec<Group>,
    pub notices: Vec<Notice>,
}

/// How many files an open drive shows.
pub const RECENT_PER_DRIVE: usize = 3;

/// The panel's view of the service's answers.
pub fn model(i: &Inputs, clock: &Clock, filter: &Filter) -> Model {
    let _ = (i, clock, filter);
    Model {
        set_up: true,
        sync_root: String::new(),
        trash_count: 0,
        attention_count: 0,
        footer: Footer {
            text: String::new(),
            tone: "ok",
            percent: None,
            button: None,
        },
        drives: Vec::new(),
        in_progress: Vec::new(),
        groups: Vec::new(),
        notices: Vec::new(),
    }
}

/// A file's type for its chip and the type filter, from its name.
pub fn file_kind(name: &str) -> &'static str {
    let _ = name;
    "other"
}

/// Sizes as DESIGN.md section 3 writes them: KB, MB, GB, one decimal under 10.
pub fn size_text(bytes: u64) -> String {
    let _ = bytes;
    String::new()
}

/// The bundled logo for a drive of rclone type `kind`, if there is one.
pub fn logo_for(kind: &str) -> Option<&'static str> {
    let _ = kind;
    None
}

#[allow(dead_code)]
fn app() -> &'static str {
    APP_NAME
}

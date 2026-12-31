//! The tray panel's view (UI batch 1, D-087): everything the panel shows,
//! worked out here from the service's answers (`status`, `drive.list`,
//! `attention`, `activity`, `ops`), so the page only draws it and every
//! rule is tested without a window.
//!
//! The service gives each drive's status words and one Needs attention
//! item per conflict, with when, which drive and which service on every
//! item (SERVICE-BATCH 2.1 to 2.3); the panel shows them.

use serde::Serialize;
use serde_json::{json, Value};

use crate::move_view::{self, MoveView};

/// The service's answers the panel is built from, as the service sent them.
#[derive(Debug, Clone, Default)]
pub struct Inputs {
    pub status: Value,
    pub drives: Value,
    pub attention: Value,
    /// All activity: the newest rows, of the drive chosen in its filter.
    pub activity: Value,
    /// Each drive's newest files, for its open card (SERVICE-BATCH 2.4):
    /// asked of the service by drive, so a quiet drive still has its own.
    pub latest: Value,
    /// `trash.list` (UI batch 2: the Trash tab).
    pub trash: Value,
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

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Footer {
    pub text: String,
    pub tone: &'static str,
    /// Overall progress of the files moving now, when known.
    pub percent: Option<u8>,
    /// `pause` or `resume`; none before setup and during a move.
    pub button: Option<&'static str>,
    /// How far a move of the folder is ("3.1 of 12.4 GB"), and its bar.
    pub figure: Option<String>,
    pub bar: Option<u8>,
    /// Why it waits ("Waiting for Drime"), for its tooltip.
    pub why: Option<String>,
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
    /// `up`, `down`, `ok`, `problem`, `attention`, `retry` or `none`.
    pub mark: &'static str,
    pub drive_id: Option<i64>,
    /// The item in its drive, for the row's menu; empty: no menu.
    pub path: String,
    /// The same row on the next read, for the page.
    pub key: String,
    /// The tooltip's second line, under the full name: "Drime · Books ›
    /// Recitals › 2026".
    pub place: String,
    /// Where the item is now: `here`, `trash` or `gone`; empty when that
    /// can't be said (a disconnected drive): then no icons.
    pub now: &'static str,
    /// In the Trash: the entry Restore puts back and Show in Trash shows.
    pub trash_id: Option<i64>,
    /// While what went wrong is still open on Needs attention: how much of
    /// `meta` is the link to it, and the item's `id`.
    pub link: Option<Link>,
}

/// The first words of a row's `meta`, as a link to their item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Link {
    pub text: String,
    pub notice: String,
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
    /// The tooltip's second line: "Drime · D:\Arborclone\Books".
    pub place: String,
    /// Its page on the web, when the service knows it already.
    pub web_url: Option<String>,
    /// In progress first, then the latest finished; at most three.
    pub recent: Vec<FileRow>,
    /// Its items on Needs attention, by `id`: shown first after a click on
    /// "Needs attention".
    pub notices: Vec<String>,
    /// Why it waits ("Waiting for Drime"), for its tooltip.
    pub why: Option<String>,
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
    /// The item, for the page: also those that can't be dismissed.
    pub id: String,
    /// For dismissing (`attention.dismiss`), one conflict at a time too.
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
    /// The mass delete its buttons answer.
    pub mass_id: Option<i64>,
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
    /// Uploads moving now: the Quit question says they start again.
    pub uploads: usize,
    /// A move of the Arborclone folder, under way or over (D-101).
    pub moving: MoveView,
    /// The update card as the service gives it, or null.
    pub update: Value,
    /// The Trash tab (UI batch 2), newest first.
    pub trash: Vec<TrashRow>,
    /// The tab's name: "Trash · 4", or "Trash" when it is empty.
    pub trash_tab: String,
    /// "4 items · 1.3 GB".
    pub trash_summary: String,
}

/// One item waiting in the Trash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TrashRow {
    /// The service's id for `trash.restore` and `trash.empty`.
    pub id: i64,
    pub name: String,
    pub chip: String,
    pub kind: &'static str,
    pub is_dir: bool,
    /// "Yesterday · 48 MB · pCloud".
    pub meta: String,
    /// For the question "Delete from the cloud?"; empty for an empty folder.
    pub size: String,
    pub drive: String,
    pub place: String,
    /// Asked about even with "Ask before emptying the Trash" off (D-118).
    pub always_ask: bool,
}

/// How many files an open drive shows.
pub const RECENT_PER_DRIVE: usize = 3;

/// How many activity rows the panel reads: All activity shows them by day.
pub const ACTIVITY_LIMIT: u64 = 200;

/// Rows asked for each drive's card: more than it shows, as some rows
/// (checks, connections) are not about a file.
pub const LATEST_ASKED: u64 = 10;

/// Ask the service everything the panel shows, in one go (read-only
/// calls). All activity is asked for the drive chosen in its filter.
pub async fn gather(client: &crate::Client, drive_id: Option<i64>) -> anyhow::Result<Inputs> {
    use serde_json::json;
    // The status says whether the service is there at all.
    let status = client.call("status", json!({})).await?;
    let mut ask = json!({ "limit": ACTIVITY_LIMIT, "without_refusals": true, "now_at": true });
    if let Some(d) = drive_id {
        ask["drive_id"] = json!(d);
    }
    let (drives, attention, activity, latest, trash) = tokio::join!(
        client.call("drive.list", json!({})),
        client.call("attention", json!({})),
        client.call("activity", ask),
        client.call(
            "activity",
            json!({ "per_drive": LATEST_ASKED, "files_only": true, "without_refusals": true, "limit": 1000, "now_at": true })
        ),
        client.call("trash.list", json!({})),
    );
    let or_empty = |r: anyhow::Result<Value>, empty: Value| r.unwrap_or(empty);
    Ok(Inputs {
        status,
        drives: or_empty(drives, json!([])),
        attention: or_empty(attention, json!({ "items": [] })),
        activity: or_empty(activity, json!([])),
        latest: or_empty(latest, json!([])),
        trash: or_empty(trash, json!([])),
    })
}

/// The panel's view of the service's answers.
pub fn model(i: &Inputs, clock: &Clock, filter: &Filter) -> Model {
    let st = &i.status;
    let state = st["state"].as_str().unwrap_or("");
    let drives_json: Vec<&Value> = i.drives.as_array().map(|a| a.iter().collect()).unwrap_or_default();
    let set_up = state != "Not set up yet" && !drives_json.is_empty();
    let names: Vec<(i64, String)> = drives_json
        .iter()
        .map(|d| {
            (
                d["id"].as_i64().unwrap_or(0),
                d["name"].as_str().unwrap_or("").to_string(),
            )
        })
        .collect();
    let name_of = |id: i64| names.iter().find(|(d, _)| *d == id).map(|(_, n)| n.clone());

    let transfers: Vec<&Value> = st["transfers"]
        .as_array()
        .map(|a| a.iter().filter(|t| t["state"] == "running").collect())
        .unwrap_or_default();

    let notices = if set_up { notices(i, clock) } else { Vec::new() };

    let mut drives = Vec::new();
    for d in &drives_json {
        let id = d["id"].as_i64().unwrap_or(0);
        let name = d["name"].as_str().unwrap_or("").to_string();
        // The service the files are really in, through any alias or other
        // wrapper (SERVICE-BATCH 2.5); a service that does not say keeps
        // the rclone type.
        let kind = d["service_type"].as_str().or(d["type"].as_str()).unwrap_or("");
        let connected = d["state"] == "connected";
        let paused = d["paused"].as_bool().unwrap_or(false);
        let mine: Vec<&&Value> = transfers
            .iter()
            .filter(|t| t["drive_id"].as_i64() == Some(id))
            .collect();
        // The service's words for what the drive is doing (SERVICE-BATCH
        // 2.1), in the colour DESIGN.md section 10 gives them.
        let status = Status {
            text: d["status_text"].as_str().unwrap_or("").to_string(),
            tone: tone_for(d["status"].as_str().unwrap_or("")),
        };
        let mut recent: Vec<FileRow> = mine.iter().map(|t| moving_row(t, None, &i.drives)).collect();
        for a in activity_rows(&i.latest, &i.drives) {
            if recent.len() >= RECENT_PER_DRIVE {
                break;
            }
            if a.drive_id == Some(id) {
                recent.push(finished_row(&a, clock, None, i));
            }
        }
        recent.truncate(RECENT_PER_DRIVE);
        drives.push(DriveLine {
            id,
            // The service's letter (DESIGN.md section 12, logo tiles).
            letter: service_title(kind)
                .chars()
                .find(|c| c.is_alphanumeric())
                .map(|c| c.to_uppercase().collect())
                .unwrap_or_default(),
            name,
            logo: logo_for(kind).map(str::to_string),
            status,
            connected,
            paused,
            folder: d["folder"].as_str().unwrap_or("").to_string(),
            place: {
                let folder = d["folder"].as_str().unwrap_or("");
                match service_beside(d) {
                    Some(s) => format!("{s} \u{b7} {folder}"),
                    None => folder.to_string(),
                }
            },
            web_url: d["web_url"].as_str().map(str::to_string),
            recent,
            notices: attention_items(i)
                .filter(|(_, a)| {
                    a["drive_id"].as_i64() == Some(id)
                        || (a["kind"] == "sign_in" && a["remote"].is_string() && a["remote"] == d["remote"])
                })
                .map(|(id, _)| id)
                .collect(),
            why: waits_because(d),
        });
    }

    // All activity, filtered.
    let keep = |drive: Option<i64>, name: &str| -> bool {
        filter.drive_id.is_none_or(|f| drive == Some(f)) && filter.kind.as_deref().is_none_or(|k| file_kind(name) == k)
    };
    let in_progress: Vec<FileRow> = transfers
        .iter()
        .filter(|t| keep(t["drive_id"].as_i64(), t["name"].as_str().unwrap_or("")))
        .map(|t| moving_row(t, t["drive"].as_str(), &i.drives))
        .collect();
    let mut groups: Vec<Group> = Vec::new();
    for a in activity_rows(&i.activity, &i.drives) {
        if !keep(a.drive_id, &a.name) {
            continue;
        }
        let drive = a.drive_id.and_then(name_of).unwrap_or_default();
        let title = day_title(a.at, clock);
        let row = finished_row(&a, clock, Some(&drive), i);
        match groups.last_mut() {
            Some(g) if g.title == title => g.rows.push(row),
            _ => groups.push(Group { title, rows: vec![row] }),
        }
    }

    // The Trash tab, newest first.
    let mut waiting: Vec<&Value> = i.trash.as_array().map(|a| a.iter().collect()).unwrap_or_default();
    waiting.sort_by_key(|t| std::cmp::Reverse(t["deleted_at"].as_i64().unwrap_or(0)));
    let trash: Vec<TrashRow> = waiting
        .iter()
        .map(|t| {
            let name = last_segment(t["path"].as_str().unwrap_or("")).to_string();
            let is_dir = t["is_dir"].as_bool().unwrap_or(false);
            let mut meta = vec![deleted_when(t["deleted_at"].as_i64().unwrap_or(0), clock)];
            // A folder's size is that of everything in it; none in an
            // empty one.
            let size = t["size"].as_u64().unwrap_or(0);
            if !is_dir || size > 0 {
                meta.push(size_text(size));
            }
            if let Some(d) = t["drive"].as_str().filter(|d| !d.is_empty()) {
                meta.push(d.to_string());
            }
            TrashRow {
                id: t["id"].as_i64().unwrap_or(0),
                chip: if is_dir { String::new() } else { chip(&name) },
                kind: if is_dir { "folder" } else { file_kind(&name) },
                name,
                is_dir,
                meta: meta.join(" \u{b7} "),
                size: if is_dir && size == 0 {
                    String::new()
                } else {
                    size_text(size)
                },
                drive: t["drive"].as_str().unwrap_or("").to_string(),
                place: place_in(&i.drives, t["drive_id"].as_i64(), t["path"].as_str().unwrap_or("")),
                always_ask: t["always_ask"].as_bool().unwrap_or(false),
            }
        })
        .collect();
    let trash_bytes: u64 = waiting.iter().map(|t| t["size"].as_u64().unwrap_or(0)).sum();
    let trash_tab = if trash.is_empty() {
        "Trash".to_string()
    } else {
        format!("Trash \u{b7} {}", trash.len())
    };
    let trash_summary = format!("{} \u{b7} {}", count(trash.len(), "item"), size_text(trash_bytes));

    // Footer (DESIGN.md section 12, item 8, and the owner's rule of 17 Dec).
    let all_paused = set_up && drives_json.iter().all(|d| d["paused"].as_bool().unwrap_or(false));
    let syncing = st["pending"].as_u64().unwrap_or(0) as usize + transfers.len();
    let (done, total) = transfers.iter().fold((0u64, 0u64), |(d, t), x| {
        (
            d + x["done"].as_u64().unwrap_or(0),
            t + x["total"].as_u64().unwrap_or(0),
        )
    });
    let moving = move_view::view(st, &i.drives);
    let footer = if let Some(m) = &moving.now {
        // Pause all is gone, and the drives say Paused (D-101).
        let waits = m.stage == "open";
        Footer {
            text: if waits {
                "Needs attention"
            } else {
                move_view::MOVING_TITLE
            }
            .into(),
            tone: if waits { "warn" } else { "info" },
            figure: m.figure.clone(),
            bar: m.percent,
            ..Default::default()
        }
    } else if !set_up {
        Footer {
            text: "Not set up yet".into(),
            tone: "notsetup",
            percent: None,
            button: None,
            ..Default::default()
        }
    } else {
        let button = Some(if all_paused { "resume" } else { "pause" });
        if syncing > 0 && !all_paused {
            Footer {
                text: format!("Syncing {}", count(syncing, "item")),
                tone: "info",
                percent: (total > 0 && transfers.iter().all(|t| t["total"].as_u64().unwrap_or(0) > 0))
                    .then(|| ((done.min(total) as u128 * 100) / total as u128) as u8),
                button,
                ..Default::default()
            }
        } else if !notices.is_empty() || state == "Attention needed" {
            Footer {
                text: "Needs attention".into(),
                tone: "warn",
                percent: None,
                button,
                ..Default::default()
            }
        } else if all_paused || state == "Paused" {
            Footer {
                text: "Paused".into(),
                tone: "muted",
                percent: None,
                button,
                ..Default::default()
            }
        } else if state.starts_with("Waiting for") {
            Footer {
                text: state.to_string(),
                tone: "info",
                percent: None,
                button,
                why: drives_json.iter().find_map(|d| waits_because(d)),
                ..Default::default()
            }
        } else {
            Footer {
                text: "Up to date".into(),
                tone: "ok",
                percent: None,
                button,
                ..Default::default()
            }
        }
    };

    Model {
        set_up,
        sync_root: st["sync_root"].as_str().unwrap_or("").to_string(),
        trash_count: st["trash"]["count"].as_i64().unwrap_or(0),
        attention_count: notices.len(),
        footer,
        drives,
        in_progress,
        groups,
        notices,
        uploads: transfers.iter().filter(|t| t["direction"] == "upload").count(),
        moving,
        update: st["update"].clone(),
        trash,
        trash_tab,
        trash_summary,
    }
}

/// A service's name for the panel: the service's own.
fn service_title(kind: &str) -> String {
    arborclone_core::engine::drives::service_name(kind).to_string()
}

fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

pub(crate) fn last_segment(path: &str) -> &str {
    path.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(path)
}

pub(crate) fn chip(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && !ext.is_empty() && ext.len() <= 5 => ext.to_uppercase(),
        _ => String::new(),
    }
}

/// The service a drive is with, unless its name says so already ("OneDrive
/// · Studio").
pub(crate) fn service_beside(d: &Value) -> Option<&str> {
    let service = d["service"].as_str().filter(|s| !s.is_empty())?;
    let name = d["name"].as_str().unwrap_or("");
    (name != service && !name.starts_with(&format!("{service} \u{b7}"))).then_some(service)
}

/// Where something is: the service and the drive, then the folders above
/// it ("Drime · Books › Recitals › 2026").
pub(crate) fn place(service: Option<&str>, drive: &str, path: &str) -> String {
    let mut out = match service {
        Some(s) => format!("{s} \u{b7} {drive}"),
        None => drive.to_string(),
    };
    if let Some((parent, _)) = path.rsplit_once('/') {
        for f in parent.split('/') {
            out.push_str(" \u{203a} ");
            out.push_str(f);
        }
    }
    out
}

/// [`place`], of an item in the drive with this id.
pub(crate) fn place_in(drives: &Value, id: Option<i64>, path: &str) -> String {
    drives
        .as_array()
        .into_iter()
        .flatten()
        .find(|d| d["id"].as_i64() == id && id.is_some())
        .map(|d| place(service_beside(d), d["name"].as_str().unwrap_or(""), path))
        .unwrap_or_default()
}

fn moving_row(t: &Value, drive: Option<&str>, drives: &Value) -> FileRow {
    let name = t["name"].as_str().unwrap_or("").to_string();
    let up = t["direction"] == "upload";
    let total = t["total"].as_u64().unwrap_or(0);
    let mut meta = if up { "Uploading" } else { "Downloading" }.to_string();
    if total > 0 {
        meta.push_str(&format!(
            " · {}% of {}",
            t["percent"].as_u64().unwrap_or(0),
            size_text(total)
        ));
    }
    if let Some(d) = drive {
        meta.push_str(&format!(" · {d}"));
    }
    FileRow {
        chip: chip(&name),
        kind: file_kind(&name),
        name,
        meta,
        mark: if up { "up" } else { "down" },
        drive_id: t["drive_id"].as_i64(),
        path: t["path"].as_str().unwrap_or("").to_string(),
        key: format!("moving:{}", t["id"]),
        place: place_in(drives, t["drive_id"].as_i64(), t["path"].as_str().unwrap_or("")),
        now: "here",
        trash_id: None,
        link: None,
    }
}

/// One finished line of the activity list, with its verb.
struct Done {
    at: i64,
    drive_id: Option<i64>,
    name: String,
    path: String,
    /// The service's number of the row.
    id: i64,
    verb: String,
    mark: &'static str,
    conflict: bool,
    is_dir: bool,
    /// The file's size, as the service logged it (none for a folder).
    size: Option<u64>,
    /// Where it is now, as the service says it (`now_at`).
    now: Value,
}

/// "Copied from Drime", for a row "Copied 2 files of … from Drime to
/// OneDrive"; the drive's name is not read when no drive has it now.
fn copied_from(msg: &str, drives: &Value) -> String {
    let names: Vec<&str> = drives
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|d| d["name"].as_str())
        .collect();
    // The longest that fits: one drive's name can be the end of another's.
    names
        .iter()
        .filter_map(|to| msg.strip_suffix(&format!(" to {to}")))
        .flat_map(|rest| names.iter().filter(move |n| rest.ends_with(&format!(" from {n}"))))
        .max_by_key(|n| n.len())
        .map_or_else(|| "Copied from another drive".into(), |n| format!("Copied from {n}"))
}

/// The activity rows about files, newest first, each with what happened.
/// Every row the engine writes is listed in `tests/panel_model.rs`, those
/// of 0.1.0-alpha.4 too (D-105).
fn activity_rows(list: &Value, drives: &Value) -> Vec<Done> {
    let mut out: Vec<Done> = Vec::new();
    for a in list.as_array().into_iter().flatten() {
        let path = a["path"].as_str().unwrap_or("");
        if path.is_empty() {
            continue;
        }
        let kind = a["kind"].as_str().unwrap_or("");
        let msg = a["message"].as_str().unwrap_or("");
        // A download that was refused, for one.
        if arborclone_core::db::nothing_happened(kind, msg) {
            continue;
        }
        let trash = arborclone_core::trash_name();
        let bin = arborclone_core::system_bin_name();
        let (verb, mark) = if kind == "conflict" {
            // (Filed as an error, so that Needs attention can show it.)
            ("Changed in two places".to_string(), "none")
        } else if a["is_error"].as_bool().unwrap_or(false) {
            let first = msg.split(". ").next().unwrap_or(msg).trim_end_matches('.');
            if let Some(stem) = first.strip_suffix(" yet") {
                (format!("{stem} yet, will try again"), "retry")
            } else if first.starts_with("Could not") {
                (first.to_string(), "problem")
            } else {
                match kind {
                    "trash" => ("Kept in the cloud: it changed there".to_string(), "problem"),
                    _ => continue,
                }
            }
        } else {
            let v = match kind {
                "upload" => "Uploaded".to_string(),
                "download" if msg.starts_with("Fetched ") => "Replaced with the cloud's copy".to_string(),
                "download" => "Downloaded".to_string(),
                "rename" => "Renamed".to_string(),
                // What was chosen for the folder. The files then have rows
                // of their own.
                "pin" => "Always keep on this device".to_string(),
                "free" => "Removed from this device".to_string(),
                "remove" if msg.contains(" was deleted and restored in the cloud; ") => {
                    "Deleted and restored in the cloud".to_string()
                }
                "remove" => "Deleted in the cloud".to_string(),
                "move" if msg.starts_with("Copied ") && !msg.contains(" was moved out of ") => copied_from(msg, drives),
                "move" => match a["drive_id"].as_i64().and_then(|id| {
                    drives
                        .as_array()
                        .and_then(|d| d.iter().find(|d| d["id"].as_i64() == Some(id)))
                        .and_then(|d| d["name"].as_str())
                }) {
                    Some(d) => format!("Moved out of {d}"),
                    None => "Moved to another drive".to_string(),
                },
                "trash" if msg.starts_with("Deleted ") => "Deleted from the cloud".to_string(),
                "trash" if msg.starts_with("Restored ") && msg.ends_with(&format!(" from {bin}")) => {
                    format!("Restored from {bin}")
                }
                "trash" if msg.contains(" was restored") => format!("Restored from {trash}"),
                "trash" if msg.contains(" was moved out of ") => format!("Taken out of {trash}"),
                "trash" if msg.contains(&format!(" moved to {trash}")) => format!("Moved to {trash}"),
                "trash" => trash.clone(),
                _ => continue,
            };
            (v, "ok")
        };
        out.push(Done {
            at: a["at"].as_i64().unwrap_or(0),
            drive_id: a["drive_id"].as_i64(),
            name: last_segment(path).to_string(),
            path: path.to_string(),
            id: a["id"].as_i64().unwrap_or(0),
            verb,
            mark,
            conflict: kind == "conflict",
            is_dir: a["is_dir"].as_bool().unwrap_or(false),
            size: if a["is_dir"].as_bool().unwrap_or(false) {
                None
            } else {
                a["size"].as_u64()
            },
            now: a["now_at"].clone(),
        });
    }
    // Newest first by time (the service lists by entry, which is nearly so).
    out.sort_by_key(|a| std::cmp::Reverse(a.at));
    out
}

fn finished_row(a: &Done, clock: &Clock, drive: Option<&str>, i: &Inputs) -> FileRow {
    // What went wrong and is still open comes first; then where the file is
    // now, when that is not where the row left it (the feel batch, D-136).
    let link = open_item(a, i);
    let now = match a.now["is"].as_str() {
        Some("here") => "here",
        Some("trash") => "trash",
        Some("gone") => "gone",
        _ => "",
    };
    let (mut meta, mark) = match now {
        "trash" if link.is_none() => {
            let at = a.now["deleted_at"].as_i64().unwrap_or(a.at);
            (
                format!(
                    "In {} \u{b7} {}",
                    arborclone_core::trash_name(),
                    deleted_at_words(at, clock)
                ),
                "none",
            )
        }
        "gone" if link.is_none() => {
            let mut m = "No longer available".to_string();
            if let Some(at) = a.now["deleted_at"].as_i64() {
                m.push_str(&format!(" \u{b7} deleted {}", deleted_at_words(at, clock)));
            }
            (m, "none")
        }
        _ => {
            let mut m = format!("{} · {}", a.verb, when(a.at, clock));
            // Its size, where the service gave one (SERVICE-BATCH 2.4).
            if let Some(n) = a.size {
                m.push_str(&format!(" · {}", size_text(n)));
            }
            (m, a.mark)
        }
    };
    if let Some(d) = drive.filter(|d| !d.is_empty()) {
        meta.push_str(&format!(" · {d}"));
    }
    FileRow {
        chip: if a.is_dir { String::new() } else { chip(&a.name) },
        kind: if a.is_dir { "folder" } else { file_kind(&a.name) },
        name: a.name.clone(),
        meta,
        mark,
        drive_id: a.drive_id,
        path: a.path.clone(),
        key: format!("done:{}:{}", a.id, a.at),
        place: place_in(&i.drives, a.drive_id, &a.path),
        now,
        trash_id: a.now["trash_id"].as_i64().filter(|_| now == "trash"),
        link,
    }
}

/// Needs attention's items, each with its `id` for the page.
fn attention_items(i: &Inputs) -> impl Iterator<Item = (String, &Value)> {
    i.attention["items"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .map(|(n, a)| {
            let id = match a["key"].as_str() {
                Some(k) => k.to_string(),
                None => format!("{}:{n}", a["kind"].as_str().unwrap_or("")),
            };
            (id, a)
        })
}

/// The open item a row's "Could not …" or "Changed in two places" is about.
fn open_item(a: &Done, i: &Inputs) -> Option<Link> {
    let kind = match a.mark {
        "problem" if a.verb.starts_with("Could not") => "failed",
        "none" if a.conflict => "conflict",
        _ => return None,
    };
    attention_items(i)
        .find(|(_, x)| {
            x["kind"] == kind && x["drive_id"].as_i64() == a.drive_id && x["path"].as_str() == Some(a.path.as_str())
        })
        .map(|(id, _)| Link {
            text: a.verb.clone(),
            notice: id,
        })
}

/// Why a drive says "Waiting for …": the first sentence of the service's
/// words, and that it goes on by itself.
fn waits_because(d: &Value) -> Option<String> {
    let said = d["waiting"].as_str().filter(|_| d["status"] == "waiting")?;
    let first = said.split(". ").next().unwrap_or(said).trim_end_matches('.');
    Some(format!(
        "{first}. {} asks again every few minutes.",
        arborclone_core::APP_NAME
    ))
}

/// [`deleted_when`], in the middle of a sentence.
fn deleted_at_words(at: i64, clock: &Clock) -> String {
    match deleted_when(at, clock) {
        s if s == "Yesterday" => "yesterday".into(),
        s => s,
    }
}

const DAY_MS: i64 = 24 * 60 * 60 * 1000;

fn local_ms(ms: i64, clock: &Clock) -> i64 {
    ms + clock.utc_offset_min as i64 * 60_000
}

fn local_day(ms: i64, clock: &Clock) -> i64 {
    local_ms(ms, clock).div_euclid(DAY_MS)
}

/// Relative when recent, the time of day otherwise (DESIGN.md section 3).
fn when(at: i64, clock: &Clock) -> String {
    let ago = (clock.now_ms - at).max(0);
    if local_day(at, clock) == local_day(clock.now_ms, clock) {
        if ago < 60_000 {
            "just now".into()
        } else if ago < 60 * 60_000 {
            format!("{} min ago", ago / 60_000)
        } else {
            format!("{} hr ago", ago / (60 * 60_000))
        }
    } else {
        clock_time(at, clock)
    }
}

fn clock_time(at: i64, clock: &Clock) -> String {
    let mins = local_ms(at, clock).div_euclid(60_000).rem_euclid(24 * 60);
    let (h, m) = (mins / 60, mins % 60);
    let h12 = if h % 12 == 0 { 12 } else { h % 12 };
    format!("{h12}:{m:02} {}", if h < 12 { "AM" } else { "PM" })
}

const MONTH_NAMES: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

fn day_title(at: i64, clock: &Clock) -> String {
    let (day, today) = (local_day(at, clock), local_day(clock.now_ms, clock));
    if day == today {
        return "Today".into();
    }
    if day == today - 1 {
        return "Yesterday".into();
    }
    let (y, m, d) = civil(day);
    const WEEKDAYS: [&str; 7] = [
        "Thursday",
        "Friday",
        "Saturday",
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
    ];
    let weekday = WEEKDAYS[day.rem_euclid(7) as usize];
    let year = if y == civil(today).0 {
        String::new()
    } else {
        format!(", {y}")
    };
    format!("{weekday}, {} {d}{year}", MONTH_NAMES[(m - 1) as usize])
}

/// When an item went to the Trash: as [`when`] today, then "Yesterday",
/// "3 days ago" in the last week, and the date before that.
fn deleted_when(at: i64, clock: &Clock) -> String {
    let days = local_day(clock.now_ms, clock) - local_day(at, clock);
    match days {
        ..=0 => when(at, clock),
        1 => "Yesterday".into(),
        2..=6 => format!("{days} days ago"),
        _ => {
            let (y, m, d) = civil(local_day(at, clock));
            let year = if y == civil(local_day(clock.now_ms, clock)).0 {
                String::new()
            } else {
                format!(", {y}")
            };
            format!("{} {d}{year}", MONTH_NAMES[(m - 1) as usize])
        }
    }
}

/// Days since 1970-01-01 to (year, month, day) (H. Hinnant's algorithm).
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// Needs attention's rows: the service's items as they are, except that the
/// grouped conflicts item becomes one row per conflict from `conflicts.list`
/// (batch 1 stopgap, D-087).
/// The colour of a drive's status word (DESIGN.md section 10).
pub fn tone_for(status: &str) -> &'static str {
    match status {
        "disconnected" => "hollow",
        "attention" => "warn",
        "paused" | "waiting" => "muted",
        "uploading" | "downloading" | "syncing" => "info",
        "up_to_date" => "ok",
        _ => "muted",
    }
}

/// An item's meta line, "Google Drive · Audiobooks · 7:37 PM": the
/// service, the drive (once, when its name already starts with the
/// service's) and when it was first seen.
fn notice_meta(a: &Value, clock: &Clock) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    let service = a["service"].as_str().unwrap_or("");
    let drive = a["drive"].as_str().unwrap_or("");
    if !service.is_empty() && drive != service && !drive.starts_with(&format!("{service} \u{b7}")) {
        parts.push(service.to_string());
    }
    if !drive.is_empty() {
        parts.push(drive.to_string());
    }
    if let Some(at) = a["at"].as_i64().filter(|t| *t > 0) {
        parts.push(clock_time(at, clock));
    }
    (!parts.is_empty()).then(|| parts.join(" \u{b7} "))
}

fn notices(i: &Inputs, clock: &Clock) -> Vec<Notice> {
    let mut out = Vec::new();
    for (id, a) in attention_items(i) {
        let kind = a["kind"].as_str().unwrap_or("");
        let (tone, actions): (&'static str, Vec<Action>) = match kind {
            "failed" => {
                let mut v = vec![Action {
                    id: "retry",
                    label: "Try again",
                }];
                if a["details"].is_string() {
                    v.push(Action {
                        id: "details",
                        label: "Details",
                    });
                }
                ("problem", v)
            }
            "drive" => ("problem", vec![]),
            // One per conflict (SERVICE-BATCH 2.2): the copy beside it,
            // and Mark as done.
            "conflict" => (
                "conflict",
                vec![
                    Action {
                        id: "show",
                        label: "Show in folder",
                    },
                    Action {
                        id: "done",
                        label: "Mark as done",
                    },
                ],
            ),
            "unsyncable" if a["local_path"].is_string() => (
                "info",
                vec![Action {
                    id: "show",
                    label: "Show in folder",
                }],
            ),
            // The Arborclone folder is missing: it stays until that is
            // settled (D-092).
            "folder" => (
                "problem",
                vec![
                    Action {
                        id: "folder_retry",
                        label: "Try again",
                    },
                    Action {
                        id: "folder_new",
                        label: "Start with a new folder\u{2026}",
                    },
                ],
            ),
            // A move of the folder that did not work: Settings shows it
            // again. One that waits for a file is settled here too (D-101).
            "move" => (
                "problem",
                vec![Action {
                    id: "move_again",
                    label: "Try again",
                }],
            ),
            "move_open" => (
                "action",
                vec![
                    Action {
                        id: "move_retry",
                        label: "Try again",
                    },
                    Action {
                        id: "move_cancel",
                        label: "Cancel move",
                    },
                ],
            ),
            "sign_in" => (
                "action",
                vec![Action {
                    id: "sign_in",
                    label: "Sign in again",
                }],
            ),
            "empty" => (
                "action",
                vec![
                    Action {
                        id: "emptied",
                        label: "I emptied it",
                    },
                    Action {
                        id: "remove",
                        label: "Remove\u{2026}",
                    },
                ],
            ),
            // Many files deleted at once (D-118).
            "deleted" => (
                "action",
                vec![
                    Action {
                        id: "put_back",
                        label: "Put them back",
                    },
                    Action {
                        id: "leave",
                        label: "Leave in Trash",
                    },
                ],
            ),
            _ => ("info", vec![]),
        };
        out.push(Notice {
            id,
            key: a["key"]
                .as_str()
                .filter(|_| !matches!(kind, "folder" | "move_open" | "deleted"))
                .map(str::to_string),
            tone,
            title: a["title"].as_str().unwrap_or("").to_string(),
            text: a["text"].as_str().unwrap_or("").to_string(),
            meta: notice_meta(a, clock),
            details: a["details"].as_str().map(str::to_string),
            actions,
            op_id: (kind == "failed").then(|| a["id"].as_i64()).flatten(),
            conflict_id: a["conflict_id"].as_i64(),
            mass_id: a["mass_id"].as_i64(),
            drive_id: a["drive_id"].as_i64(),
            path: a["local_path"].as_str().map(str::to_string),
        });
    }
    out
}

/// One search result (SERVICE-BATCH 3.1): a FileRow with what Show in
/// folder and Open need.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SearchRow {
    pub name: String,
    pub chip: String,
    /// As FileRow's; `folder` for a folder.
    pub kind: &'static str,
    /// Folder or not, on this computer or cloud only, the size of a file
    /// that is not here, and where it is.
    pub meta: String,
    /// `local` (on this computer), `cloud` (cloud only) or `problem`.
    pub mark: &'static str,
    pub drive_id: i64,
    pub path: String,
    pub is_dir: bool,
    /// As FileRow's.
    pub place: String,
}

/// Search results grouped as the frame shows them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Default)]
pub struct SearchView {
    pub folders: Vec<SearchRow>,
    pub files: Vec<SearchRow>,
    /// How many, on how many drives: read out to a screen reader, not
    /// shown (DESIGN.md section 12: no sentences around the results).
    pub summary: String,
}

/// The service's `search` answer as rows, in its order within each group.
pub fn search_rows(hits: &Value) -> SearchView {
    let mut v = SearchView::default();
    let list = hits.as_array().cloned().unwrap_or_default();
    let mut drives = std::collections::HashSet::new();
    for h in &list {
        let drive_id = h["drive_id"].as_i64().unwrap_or(0);
        drives.insert(drive_id);
        let path = h["path"].as_str().unwrap_or("").to_string();
        let name = h["name"]
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| last_segment(&path).to_string());
        let is_dir = h["is_dir"].as_bool().unwrap_or(false);
        let here = h["on_computer"].as_bool().unwrap_or(false);
        // Where: the drive as Needs attention names it, then the folders
        // above the item.
        let service = h["service"].as_str().unwrap_or("");
        let drive = h["drive"].as_str().unwrap_or("");
        let place = place(
            service_beside(&json!({ "service": service, "name": drive })),
            drive,
            &path,
        );
        let meta = match (is_dir, here) {
            (true, true) => format!("Folder \u{b7} on this computer \u{b7} {place}"),
            (true, false) => format!("Folder \u{b7} cloud only \u{b7} {place}"),
            (false, true) => format!("On this computer \u{b7} {place}"),
            (false, false) => match h["size"].as_u64() {
                Some(n) => format!("Cloud only \u{b7} {} \u{b7} {place}", size_text(n)),
                None => format!("Cloud only \u{b7} {place}"),
            },
        };
        let row = SearchRow {
            chip: if is_dir { String::new() } else { chip(&name) },
            kind: if is_dir { "folder" } else { file_kind(&name) },
            meta,
            mark: if h["problem"].as_bool().unwrap_or(false) {
                "problem"
            } else if here {
                "local"
            } else {
                "cloud"
            },
            drive_id,
            path,
            is_dir,
            name,
            place,
        };
        if is_dir {
            v.folders.push(row);
        } else {
            v.files.push(row);
        }
    }
    let n = list.len();
    let m = drives.len();
    v.summary = match n {
        0 => "No file or folder names match".to_string(),
        1 => "1 file or folder on 1 drive".to_string(),
        _ => format!("{n} files and folders on {m} drive{}", if m == 1 { "" } else { "s" }),
    };
    v
}

/// A file's type for its chip and the type filter, from its name.
pub fn file_kind(name: &str) -> &'static str {
    let ext = match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => ext.to_ascii_lowercase(),
        _ => return "other",
    };
    const AUDIO: &[&str] = &[
        "mp3", "m4a", "m4b", "aac", "flac", "wav", "ogg", "oga", "opus", "wma", "aif", "aiff", "alac", "mid", "midi",
    ];
    const IMAGE: &[&str] = &[
        "jpg", "jpeg", "png", "gif", "webp", "heic", "heif", "bmp", "tif", "tiff", "svg", "avif", "raw", "cr2", "cr3",
        "nef", "arw", "dng", "ico",
    ];
    const VIDEO: &[&str] = &[
        "mp4", "mov", "m4v", "mkv", "avi", "wmv", "webm", "mpg", "mpeg", "3gp", "flv", "mts", "m2ts",
    ];
    const DOC: &[&str] = &[
        "pdf", "doc", "docx", "odt", "rtf", "txt", "md", "xls", "xlsx", "ods", "csv", "ppt", "pptx", "odp", "pages",
        "numbers", "key", "epub", "mobi", "azw3",
    ];
    let e = ext.as_str();
    if AUDIO.contains(&e) {
        "audio"
    } else if IMAGE.contains(&e) {
        "image"
    } else if VIDEO.contains(&e) {
        "video"
    } else if DOC.contains(&e) {
        "doc"
    } else {
        "other"
    }
}

/// Sizes as DESIGN.md section 3 writes them: KB, MB, GB, one decimal under 10.
pub fn size_text(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["bytes", "KB", "MB", "GB", "TB"];
    let mut x = bytes as f64;
    let mut u = 0;
    while x >= 1024.0 && u < UNITS.len() - 1 {
        x /= 1024.0;
        u += 1;
    }
    if u == 0 {
        format!("{bytes} bytes")
    } else if x < 10.0 {
        format!("{x:.1} {}", UNITS[u])
    } else {
        format!("{x:.0} {}", UNITS[u])
    }
}

/// The bundled logo for a drive of rclone type `kind`, if there is one
/// (`ui/logos/manifest.json`). Amazon S3's logo waits until the service
/// says which S3 provider a drive uses; alias and other wrappers get a
/// lettered tile until it says what is underneath (service batch).
pub fn logo_for(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "drime" => "drime.png",
        "onedrive" => "onedrive.svg",
        "drive" => "google-drive.svg",
        "dropbox" => "dropbox.svg",
        "box" => "box.svg",
        "pcloud" => "pcloud.svg",
        "mega" => "mega.svg",
        "protondrive" => "proton-drive.svg",
        "koofr" => "koofr.png",
        "b2" => "backblaze.svg",
        _ => return None,
    })
}

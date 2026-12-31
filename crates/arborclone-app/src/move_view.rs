//! What the windows show while the Arborclone folder is moved, and after it
//! (D-101, DESIGN.md section 12): worked out here from the service's
//! `status` and `drive.list`, so that Settings and the tray panel say the
//! same and every rule is tested without a window.

use arborclone_core::app_name;
use serde::Serialize;
use serde_json::Value;

use crate::panel::{chip, file_kind, last_segment, place, place_in, service_beside, FileRow};

pub const MOVING_TITLE: &str = concat!("Moving the ", app_name!(), " folder");

/// How many files a list names before "and 5 more".
const NAMED: usize = 3;

/// A move under way.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Moving {
    /// "waiting", "open", "copying", "checking" or "switching".
    pub stage: String,
    /// The dialog's title now.
    pub title: String,
    pub from: String,
    pub to: String,
    pub same_disk: bool,
    pub can_cancel: bool,
    /// The line at the bar: how far it is, or what is being done.
    pub line: String,
    /// What the person is asked to do ("open"), or "".
    pub ask: String,
    /// The bar; none while nothing is counted.
    pub percent: Option<u8>,
    /// "3.1 of 12.4 GB", for the panel's footer.
    pub figure: Option<String>,
    /// What is waited for, or the files that are open.
    pub rows: Vec<FileRow>,
    /// Those that are not among the rows.
    pub more: usize,
    /// How many uploads and downloads have to finish first.
    pub waiting_for: usize,
}

/// How the last move ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Ended {
    pub id: String,
    pub ok: bool,
    pub from: String,
    pub to: String,
    pub same_disk: bool,
    pub why: Option<String>,
    /// What became of all the old copies: "deleted", or "removed" when some
    /// went to the Recycle Bin. None when some are still there.
    pub old_copies: Option<&'static str>,
    /// The old folder could not be reached: nothing in it was deleted.
    pub not_cleared: bool,
    /// Something does sync: not every drive is paused or disconnected.
    pub syncing: bool,
    /// The sentence over the files that were left, or "".
    pub left_line: String,
    pub left: Vec<FileRow>,
    pub more: usize,
    pub count: usize,
    pub seen: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct MoveView {
    pub now: Option<Moving>,
    pub ended: Option<Ended>,
}

/// From the service's `status` and `drive.list`.
pub fn view(status: &Value, drives: &Value) -> MoveView {
    MoveView {
        now: status["move"].is_object().then(|| moving(status, drives)),
        ended: status["move_result"]
            .is_object()
            .then(|| ended(&status["move_result"], drives)),
    }
}

fn moving(status: &Value, drives: &Value) -> Moving {
    let m = &status["move"];
    let stage = m["stage"].as_str().unwrap_or("").to_string();
    let from = text(&m["from"]);
    let (done, total) = (m["done"].as_u64().unwrap_or(0), m["total"].as_u64().unwrap_or(0));
    let transfers: Vec<&Value> = status["transfers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|t| t["state"] == "running")
        .collect();
    let mut v = Moving {
        title: MOVING_TITLE.into(),
        to: text(&m["to"]),
        same_disk: m["same_disk"].as_bool().unwrap_or(false),
        can_cancel: m["can_cancel"].as_bool().unwrap_or(false),
        line: String::new(),
        ask: String::new(),
        percent: None,
        figure: None,
        rows: Vec::new(),
        more: 0,
        waiting_for: 0,
        from,
        stage,
    };
    match v.stage.as_str() {
        "copying" | "checking" => {
            // To the nearest; 100 only when it is.
            let p = (done as f64 * 100.0 / total.max(1) as f64).round() as u8;
            v.percent = Some(if done >= total { 100 } else { p.min(99) });
            v.figure = Some(of(done, total));
            v.line = if v.stage == "copying" {
                format!("{} of {} copied", size(done), size(total))
            } else {
                "Checking the copies".into()
            };
        }
        "switching" => v.line = "Switching to the new folder. This can take a minute.".into(),
        "open" => {
            let files: Vec<String> = m["files"].as_array().into_iter().flatten().map(text).collect();
            v.more = files.len().saturating_sub(NAMED);
            v.rows = files
                .iter()
                .take(NAMED)
                .map(|f| row(f, &v.from, drives, "attention", None))
                .collect();
            v.ask = "Save and close it, then try again.".into();
            if m["changing"] == true {
                v.title = "A file keeps changing".into();
                v.ask = "Another program keeps saving to it. Close that program, then try again.".into();
            } else if files.is_empty() {
                // Windows refuses, and does not say what is open.
                v.title = "Something in the folder is open in another program".into();
            } else if files.len() == 1 {
                v.title = "A file is open in another program".into();
            } else {
                v.title = format!("{} files are open in another program", files.len());
                v.ask = "Save and close them, then try again.".into();
            }
        }
        _ if transfers.is_empty() => v.line = "Getting ready".into(),
        _ => {
            let up = transfers.iter().filter(|t| t["direction"] == "upload").count();
            let n = transfers.len();
            let s = if n == 1 { "" } else { "s" };
            let what = match up {
                0 => format!("download{s}"),
                u if u == n => format!("upload{s}"),
                _ => "uploads and downloads".into(),
            };
            v.title = format!("Waiting for {n} {what} to finish");
            v.waiting_for = n;
            v.more = n.saturating_sub(NAMED);
            v.rows = transfers.iter().take(NAMED).map(|t| transfer(t, drives)).collect();
        }
    }
    v
}

fn ended(o: &Value, drives: &Value) -> Ended {
    let left: Vec<(String, &str)> = o["left"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|l| (text(&l["path"]), l["why"].as_str().unwrap_or("")))
        .collect();
    let n = left.len();
    let same_reason = left.windows(2).all(|w| w[0].1 == w[1].1);
    let left_line = match left.first() {
        None => String::new(),
        Some((_, why)) => {
            let files = if n == 1 {
                "1 file was"
            } else {
                &format!("{n} files were")
            };
            if same_reason {
                format!("{files} left in the old folder, because {}:", reason(why, n == 1))
            } else {
                format!("{files} left in the old folder:")
            }
        }
    };
    let to = text(&o["to"]);
    let ok = o["ok"].as_bool().unwrap_or(false);
    let same_disk = o["same_disk"].as_bool().unwrap_or(false);
    let not_cleared = o["not_cleared"].as_bool().unwrap_or(false);
    Ended {
        id: text(&o["id"]),
        ok,
        from: text(&o["from"]),
        same_disk,
        why: o["why"].as_str().map(str::to_string),
        old_copies: (ok && !same_disk && !not_cleared && n == 0).then(|| match o["recycled"].as_u64() {
            None | Some(0) => "deleted",
            Some(_) => "removed",
        }),
        not_cleared,
        syncing: drives
            .as_array()
            .into_iter()
            .flatten()
            .any(|d| d["state"] == "connected" && d["paused"] != true),
        left_line,
        left: left
            .iter()
            .take(NAMED)
            // Paths in the old folder; the drives are in the new one now.
            .map(|(p, why)| row(p, "", drives, "attention", (!same_reason).then(|| short_reason(why))))
            .collect(),
        more: n.saturating_sub(NAMED),
        count: n,
        seen: o["seen"].as_bool().unwrap_or(false),
        to,
    }
}

fn reason(why: &str, one: bool) -> &'static str {
    match (why, one) {
        ("changed", true) => "it changed after it was copied",
        ("changed", false) => "they changed after they were copied",
        ("recycle", true) => "the Recycle Bin could not take it",
        ("recycle", false) => "the Recycle Bin could not take them",
        ("new", true) => "it was added after the others were copied",
        ("new", false) => "they were added after the others were copied",
        (_, true) => "it could not be deleted",
        (_, false) => "they could not be deleted",
    }
}

fn short_reason(why: &str) -> &'static str {
    match why {
        "changed" => "changed after it was copied",
        "recycle" => "the Recycle Bin could not take it",
        "new" => "added after the others were copied",
        _ => "could not be deleted",
    }
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

/// A file of the folder: its name, and the drive it is in. `path` is whole,
/// or begins in the folder when `root` is "".
fn row(path: &str, root: &str, drives: &Value, mark: &'static str, why: Option<&str>) -> FileRow {
    let name = last_segment(path).to_string();
    let inside = path.get(root.len()..).unwrap_or(path);
    let first = inside.trim_start_matches(['/', '\\']).split(['/', '\\']).next();
    let drive = drives
        .as_array()
        .into_iter()
        .flatten()
        .find(|d| first.is_some_and(|f| last_segment(d["folder"].as_str().unwrap_or("")).eq_ignore_ascii_case(f)));
    let mut meta = match drive {
        Some(d) => drive_name(d),
        None => concat!(app_name!(), " folder").into(),
    };
    if let Some(w) = why {
        meta.push_str(&format!(" \u{b7} {w}"));
    }
    FileRow {
        chip: chip(&name),
        kind: file_kind(&name),
        drive_id: drive.and_then(|d| d["id"].as_i64()),
        key: format!("move:{path}"),
        // No menu while the folder is being moved.
        path: String::new(),
        place: drive.map_or_else(String::new, |d| {
            let rest = inside.trim_start_matches(['/', '\\']).replace('\\', "/");
            let rest = rest.split_once('/').map_or("", |(_, r)| r);
            place(service_beside(d), &text(&d["name"]), rest)
        }),
        name,
        meta,
        mark,
        now: "",
        trash_id: None,
        link: None,
    }
}

/// "Google Drive · Audiobooks": the service once.
fn drive_name(d: &Value) -> String {
    let (service, name) = (d["service"].as_str().unwrap_or(""), d["name"].as_str().unwrap_or(""));
    if service.is_empty() || name == service || name.starts_with(&format!("{service} \u{b7}")) {
        name.to_string()
    } else {
        format!("{service} \u{b7} {name}")
    }
}

fn transfer(t: &Value, drives: &Value) -> FileRow {
    let name = text(&t["name"]);
    let drive = drives
        .as_array()
        .and_then(|d| d.iter().find(|d| d["id"] == t["drive_id"]))
        .map(drive_name)
        .unwrap_or_else(|| text(&t["drive"]));
    let total = t["total"].as_u64().unwrap_or(0);
    let mut meta = drive;
    if total > 0 {
        let percent = t["percent"].as_u64().unwrap_or(0);
        meta.push_str(&format!(" \u{b7} {percent}% of {}", size(total)));
    }
    FileRow {
        chip: chip(&name),
        kind: file_kind(&name),
        name,
        meta,
        mark: if t["direction"] == "upload" { "up" } else { "down" },
        drive_id: t["drive_id"].as_i64(),
        path: String::new(),
        key: format!("moving:{}", t["id"]),
        place: place_in(drives, t["drive_id"].as_i64(), t["path"].as_str().unwrap_or("")),
        now: "",
        trash_id: None,
        link: None,
    }
}

/// "12.4 GB", "612 MB": one decimal below 100, as Cloud storage used.
fn size(n: u64) -> String {
    const UNITS: [&str; 6] = ["bytes", "KB", "MB", "GB", "TB", "PB"];
    let (mut x, mut u) = (n as f64, 0);
    while x >= 1024.0 && u < UNITS.len() - 1 {
        x /= 1024.0;
        u += 1;
    }
    if u == 0 || x >= 100.0 || (x - x.round()).abs() < 0.05 {
        format!("{x:.0} {}", UNITS[u])
    } else {
        format!("{x:.1} {}", UNITS[u])
    }
}

/// "3.1 of 12.4 GB": the unit once when both have it.
fn of(done: u64, total: u64) -> String {
    let (d, t) = (size(done), size(total));
    let unit = |s: &str| s.rsplit(' ').next().unwrap_or("").to_string();
    match d.strip_suffix(&format!(" {}", unit(&t))) {
        Some(n) => format!("{n} of {t}"),
        None => format!("{d} of {t}"),
    }
}

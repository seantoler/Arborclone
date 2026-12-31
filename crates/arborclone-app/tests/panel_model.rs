//! The tray panel's view (D-087), from the service's answers as the service
//! sends them. Every rule the panel shows is here: per-drive status words,
//! the footer, a drive's latest files, All activity, Needs attention and
//! the bell's count.

use arborclone_app::panel::{self, Clock, Filter, Inputs};
use serde_json::{json, Value};

/// 17 Dec 2026, 20:15 UTC.
const NOW: i64 = 1_797_538_500_000;
const MIN: i64 = 60_000;
const HOUR: i64 = 60 * MIN;

fn clock() -> Clock {
    Clock {
        now_ms: NOW,
        utc_offset_min: 0,
    }
}

fn status(state: &str) -> Value {
    json!({
        "state": state,
        "pending": 0,
        "trash": {"count": 4, "total_size": 1000},
        "transfers": [],
        "sync_root": "C:\\Users\\Sean\\Arborclone",
    })
}

fn drive(id: i64, name: &str, kind: &str) -> Value {
    json!({
        "id": id,
        "name": name,
        "type": kind,
        "service": kind,
        "remote": format!("r{id}"),
        "state": "connected",
        "paused": false,
        "attention": null,
        "waiting": null,
        "status": "up_to_date",
        "status_text": "Up to date",
        "folder": format!("C:\\Users\\Sean\\Arborclone\\{name}"),
    })
}

fn inputs(state: &str, drives: Vec<Value>) -> Inputs {
    Inputs {
        status: status(state),
        drives: Value::Array(drives),
        attention: json!({"items": [], "dismissed_still_going_on": 0}),
        activity: json!([]),
        latest: json!([]),
        trash: json!([]),
    }
}

fn transfer(drive_id: i64, drive: &str, path: &str, direction: &str, done: u64, total: u64) -> Value {
    json!({
        "id": 1, "drive_id": drive_id, "drive": drive, "path": path,
        "name": path.rsplit('/').next().unwrap(), "direction": direction,
        "done": done, "total": total,
        "percent": (done * 100).checked_div(total).unwrap_or(0),
        "state": "running", "started_at": NOW - MIN, "updated_at": NOW, "by": null,
    })
}

fn act(id: i64, at: i64, drive_id: i64, path: &str, kind: &str, message: &str, is_error: bool) -> Value {
    json!({"id": id, "at": at, "drive_id": drive_id, "path": path, "kind": kind,
           "message": message, "is_error": is_error, "details": null})
}

fn model(i: &Inputs) -> panel::Model {
    panel::model(i, &clock(), &Filter::default())
}

fn drive_status(m: &panel::Model, id: i64) -> (String, &'static str) {
    let d = m.drives.iter().find(|d| d.id == id).expect("drive shown");
    (d.status.text.clone(), d.status.tone)
}

// ------------------------------------------------------------ not set up

#[test]
fn before_setup_the_panel_says_not_set_up_yet_with_no_pause_and_no_bell() {
    let mut i = inputs("Not set up yet", vec![]);
    i.attention = json!({"items": [{"kind": "failed", "id": 3, "key": "failed:3", "title": "t", "text": "x"}]});
    let m = model(&i);
    assert!(!m.set_up);
    assert_eq!(m.footer.text, "Not set up yet");
    assert_eq!(m.footer.tone, "notsetup");
    assert_eq!(m.footer.button, None, "no Pause all before setup");
    assert_eq!(m.attention_count, 0, "no bell badge before setup");
    assert_eq!(m.sync_root, "C:\\Users\\Sean\\Arborclone");
}

// ------------------------------------------------------------ footer

#[test]
fn the_footer_shows_files_moving_with_their_progress() {
    let mut i = inputs("Syncing", vec![drive(1, "OneDrive", "onedrive")]);
    i.status["transfers"] = json!([transfer(
        1,
        "OneDrive",
        "Books/Project Hail Mary.m4b",
        "upload",
        41,
        100
    )]);
    let m = model(&i);
    assert_eq!(m.footer.text, "Syncing 1 item");
    assert_eq!(m.footer.tone, "info");
    assert_eq!(m.footer.percent, Some(41));
    assert_eq!(m.footer.button, Some("pause"));
}

#[test]
fn the_footer_counts_waiting_steps_and_moving_files_as_the_service_does() {
    let mut i = inputs("Syncing", vec![drive(1, "OneDrive", "onedrive")]);
    i.status["pending"] = json!(1);
    i.status["transfers"] = json!([transfer(1, "OneDrive", "a.txt", "download", 0, 0)]);
    let m = model(&i);
    assert_eq!(m.footer.text, "Syncing 2 items");
    assert_eq!(m.footer.percent, None, "no size known yet");
}

#[test]
fn activity_wins_the_footer_while_anything_syncs_even_with_items_open() {
    let mut i = inputs("Attention needed", vec![drive(1, "OneDrive", "onedrive")]);
    i.status["transfers"] = json!([transfer(1, "OneDrive", "a.txt", "upload", 5, 10)]);
    i.attention = json!({"items": [{"kind": "drive", "drive_id": 1, "key": "drive:1", "title": "t", "text": "x"}]});
    let m = model(&i);
    assert_eq!(m.footer.text, "Syncing 1 item");
    assert_eq!(m.attention_count, 1, "the bell still shows it");
}

#[test]
fn with_nothing_syncing_and_items_open_the_footer_says_needs_attention_never_up_to_date() {
    let mut i = inputs("Attention needed", vec![drive(1, "OneDrive", "onedrive")]);
    i.attention = json!({"items": [{"kind": "drive", "drive_id": 1, "key": "drive:1", "title": "t", "text": "x"}]});
    let m = model(&i);
    assert_eq!(m.footer.text, "Needs attention");
    assert_eq!(m.footer.tone, "warn");
}

#[test]
fn a_problem_dismissed_but_still_going_on_never_reads_up_to_date() {
    // D-072: the tray keeps saying so while it lasts; the footer agrees.
    let mut i = inputs("Attention needed", vec![drive(1, "OneDrive", "onedrive")]);
    i.attention = json!({"items": [], "dismissed_still_going_on": 1});
    let m = model(&i);
    assert_eq!(m.attention_count, 0);
    assert_eq!(m.footer.text, "Needs attention");
}

#[test]
fn up_to_date_and_paused() {
    let m = model(&inputs("Up to date", vec![drive(1, "Drime", "drime")]));
    assert_eq!((m.footer.text.as_str(), m.footer.tone), ("Up to date", "ok"));
    assert_eq!(m.footer.button, Some("pause"));

    let mut d = drive(1, "Drime", "drime");
    d["paused"] = json!(true);
    let mut i = inputs("Paused", vec![d]);
    i.status["pending"] = json!(3);
    let m = model(&i);
    assert_eq!((m.footer.text.as_str(), m.footer.tone), ("Paused", "muted"));
    assert_eq!(m.footer.button, Some("resume"), "Resume all when every drive is paused");
}

#[test]
fn a_service_that_refuses_for_now_is_named_in_the_footer() {
    let m = model(&inputs("Waiting for OneDrive", vec![drive(1, "OneDrive", "onedrive")]));
    assert_eq!(
        (m.footer.text.as_str(), m.footer.tone),
        ("Waiting for OneDrive", "info")
    );
}

// ------------------------------------------------------------ drive lines

// The status words are the service's (SERVICE-BATCH 2.1): their rules are
// tested there (provider-stub `drive_status.rs`, the daemon's
// `attention_items.rs`). The panel shows them, in their colours.
#[test]
fn each_drive_shows_the_words_the_service_gives_in_their_colours() {
    let cases = [
        ("up_to_date", "Up to date", "ok"),
        ("uploading", "Uploading 1 file", "info"),
        ("downloading", "Downloading 2 files", "info"),
        ("syncing", "Syncing 2 items", "info"),
        ("paused", "Paused", "muted"),
        ("waiting", "Waiting for Home NAS", "muted"),
        ("attention", "Needs attention", "warn"),
        ("disconnected", "Disconnected", "hollow"),
    ];
    let drives: Vec<Value> = cases
        .iter()
        .enumerate()
        .map(|(n, (key, text, _))| {
            let mut d = drive(n as i64 + 1, &format!("Drive {n}"), "drime");
            d["status"] = json!(key);
            d["status_text"] = json!(text);
            d
        })
        .collect();
    let m = model(&inputs("Syncing", drives));
    for (n, (_, text, tone)) in cases.iter().enumerate() {
        assert_eq!(drive_status(&m, n as i64 + 1), (text.to_string(), *tone));
    }
}

#[test]
fn an_unbranded_drive_has_its_services_letter() {
    let m = model(&inputs("Up to date", vec![drive(1, "Home NAS", "webdav")]));
    assert_eq!(m.drives[0].letter, "W");
    assert_eq!(m.drives[0].logo, None);
}

#[test]
fn drives_carry_their_logo_or_a_letter() {
    let m = model(&inputs(
        "Up to date",
        vec![
            drive(1, "OneDrive", "onedrive"),
            drive(2, "test drive", "alias"),
            drive(3, "Backups", "b2"),
            drive(4, "Media", "s3"),
            drive(5, "Google Drive · Audiobooks", "drive"),
        ],
    ));
    let d = |id: i64| m.drives.iter().find(|d| d.id == id).unwrap();
    assert_eq!(d(1).logo.as_deref(), Some("onedrive.svg"));
    assert_eq!(
        (d(2).logo.as_deref(), d(2).letter.as_str()),
        (None, "A"),
        "alias: a tile with the service's letter (DESIGN.md section 12, UI batch 2's frame)"
    );
    assert_eq!(d(3).logo.as_deref(), Some("backblaze.svg"));
    assert_eq!(
        d(4).logo,
        None,
        "S3: Amazon's logo only once the service says the provider is AWS"
    );
    assert_eq!(d(5).logo.as_deref(), Some("google-drive.svg"));
    assert_eq!(d(1).folder, "C:\\Users\\Sean\\Arborclone\\OneDrive");
}

#[test]
fn every_logo_type_has_a_logo() {
    for (kind, file) in [
        ("drime", "drime.png"),
        ("onedrive", "onedrive.svg"),
        ("drive", "google-drive.svg"),
        ("dropbox", "dropbox.svg"),
        ("box", "box.svg"),
        ("pcloud", "pcloud.svg"),
        ("mega", "mega.svg"),
        ("protondrive", "proton-drive.svg"),
        ("koofr", "koofr.png"),
        ("b2", "backblaze.svg"),
    ] {
        assert_eq!(panel::logo_for(kind), Some(file), "{kind}");
    }
    for kind in ["alias", "webdav", "sftp", "s3", "crypt", ""] {
        assert_eq!(panel::logo_for(kind), None, "{kind}");
    }
}

// ------------------------------------------------------------ a drive's latest files

#[test]
fn an_open_drive_shows_its_three_latest_files_moving_first() {
    let mut i = inputs(
        "Syncing",
        vec![drive(1, "OneDrive", "onedrive"), drive(2, "Drime", "drime")],
    );
    i.status["transfers"] = json!([transfer(
        1,
        "OneDrive",
        "Books/Project Hail Mary.m4b",
        "upload",
        263_108_690,
        612 * 1024 * 1024
    )]);
    // Each drive's newest files, as the service gives them (2.4).
    i.latest = json!([
        act(9, NOW - 2 * MIN, 2, "other.txt", "upload", "Uploaded other.txt", false),
        act(
            8,
            NOW - 9 * MIN,
            1,
            "Lessons/Lesson notes, Dec 8.docx",
            "upload",
            "Uploaded Lessons/Lesson notes, Dec 8.docx",
            false
        ),
        act(7, NOW - 20 * MIN, 1, "", "drive", "Connected OneDrive", false),
        act(
            6,
            NOW - HOUR,
            1,
            "Scale chart, two octaves.png",
            "download",
            "Downloaded Scale chart, two octaves.png",
            false
        ),
        act(5, NOW - 2 * HOUR, 1, "old.txt", "upload", "Uploaded old.txt", false),
    ]);
    let m = model(&i);
    let d = m.drives.iter().find(|d| d.id == 1).unwrap();
    let rows: Vec<(&str, &str, &str, &str)> = d
        .recent
        .iter()
        .map(|r| (r.name.as_str(), r.meta.as_str(), r.mark, r.chip.as_str()))
        .collect();
    assert_eq!(
        rows,
        vec![
            ("Project Hail Mary.m4b", "Uploading · 41% of 612 MB", "up", "M4B"),
            ("Lesson notes, Dec 8.docx", "Uploaded · 9 min ago", "ok", "DOCX"),
            ("Scale chart, two octaves.png", "Downloaded · 1 hr ago", "ok", "PNG"),
        ]
    );
    assert_eq!(d.recent[0].kind, "audio");
    assert_eq!(d.recent[1].kind, "doc");
    assert_eq!(d.recent[2].kind, "image");
    let drime = m.drives.iter().find(|d| d.id == 2).unwrap();
    assert_eq!(drime.recent.len(), 1);
}

#[test]
fn a_quiet_drive_keeps_its_own_rows_whatever_all_activity_holds() {
    let mut i = inputs(
        "Up to date",
        vec![drive(1, "OneDrive", "onedrive"), drive(2, "Drime", "drime")],
    );
    // All activity's newest rows are all OneDrive's; Drime's own come in
    // the service's per-drive answer.
    i.activity = json!([act(9, NOW - MIN, 1, "a.txt", "upload", "Uploaded a.txt", false)]);
    i.latest = json!([
        act(9, NOW - MIN, 1, "a.txt", "upload", "Uploaded a.txt", false),
        act(
            2,
            NOW - 3 * HOUR,
            2,
            "Scores/old.pdf",
            "download",
            "Downloaded Scores/old.pdf",
            false
        ),
    ]);
    let m = model(&i);
    let drime = m.drives.iter().find(|d| d.id == 2).unwrap();
    assert_eq!(drime.recent.len(), 1);
    assert_eq!(drime.recent[0].name, "old.pdf");
}

#[test]
fn rows_show_the_size_the_service_logged_and_none_for_a_folder() {
    let mut i = inputs("Up to date", vec![drive(1, "OneDrive", "onedrive")]);
    let mut file = act(
        9,
        NOW - 9 * MIN,
        1,
        "Lesson notes.docx",
        "upload",
        "Uploaded Lesson notes.docx",
        false,
    );
    file["size"] = json!(2_516_582);
    let mut folder = act(8, NOW - 10 * MIN, 1, "Photos", "rename", "Renamed Photos", false);
    folder["is_dir"] = json!(true);
    folder["size"] = json!(4096);
    let old = act(7, NOW - 11 * MIN, 1, "old.txt", "upload", "Uploaded old.txt", false);
    i.activity = json!([file, folder, old]);
    i.latest = i.activity.clone();
    let m = model(&i);
    let metas: Vec<&str> = m.groups[0].rows.iter().map(|r| r.meta.as_str()).collect();
    assert_eq!(
        metas,
        [
            "Uploaded · 9 min ago · 2.4 MB · OneDrive",
            "Renamed · 10 min ago · OneDrive",
            "Uploaded · 11 min ago · OneDrive",
        ],
        "a folder has no size; a row from before sizes were kept has none"
    );
    assert_eq!(m.drives[0].recent[0].meta, "Uploaded · 9 min ago · 2.4 MB");
}

#[test]
fn a_drive_with_nothing_in_the_activity_list_has_no_rows() {
    let m = model(&inputs("Up to date", vec![drive(1, "Drime", "drime")]));
    assert!(
        m.drives[0].recent.is_empty(),
        "the page says \u{201c}No recent activity\u{201d}"
    );
}

// ------------------------------------------------------------ All activity

#[test]
fn all_activity_groups_in_progress_today_yesterday_and_older() {
    let mut i = inputs(
        "Syncing",
        vec![drive(1, "OneDrive", "onedrive"), drive(2, "Drime", "drime")],
    );
    i.status["transfers"] = json!([transfer(2, "Drime", "Bach, Cello Suite No. 1.pdf", "download", 68, 100)]);
    i.activity = json!([
        act(10, NOW - 70 * MIN, 1, "Winter recital order.docx", "upload",
            "Could not upload. Arborclone stopped trying; see \u{201c}What needs attention\u{201d} to try again.", true),
        act(9, NOW - 9 * MIN, 1, "Lesson notes.docx", "upload", "Uploaded Lesson notes.docx", false),
        act(8, NOW - 3 * HOUR, 2, "PXL_1.jpg", "download", "Downloaded PXL_1.jpg", false),
        act(7, NOW - 21 * HOUR, 2, "Spring 2027 handouts.zip", "trash",
            "Spring 2027 handouts.zip moved to Arborclone's Trash (still in the cloud until you empty Arborclone's Trash)", false),
        act(6, NOW - 50 * HOUR, 1, "Studio tour.mp4", "upload", "Uploaded Studio tour.mp4", false),
        act(5, NOW - 4 * MIN, 2, "", "poll", "Checked Drime", false),
    ]);
    let m = model(&i);
    assert_eq!(m.in_progress.len(), 1);
    assert_eq!(m.in_progress[0].meta, "Downloading · 68% of 100 bytes · Drime");
    assert_eq!(m.in_progress[0].mark, "down");
    let titles: Vec<&str> = m.groups.iter().map(|g| g.title.as_str()).collect();
    assert_eq!(titles, vec!["Today", "Yesterday", "Tuesday, December 15"]);
    let today: Vec<(&str, &str, &str)> = m.groups[0]
        .rows
        .iter()
        .map(|r| (r.name.as_str(), r.meta.as_str(), r.mark))
        .collect();
    assert_eq!(
        today,
        vec![
            ("Lesson notes.docx", "Uploaded · 9 min ago · OneDrive", "ok"),
            (
                "Winter recital order.docx",
                "Could not upload · 1 hr ago · OneDrive",
                "problem"
            ),
            ("PXL_1.jpg", "Downloaded · 3 hr ago · Drime", "ok"),
        ]
    );
    assert_eq!(
        m.groups[1].rows[0].meta, "Moved to Arborclone's Trash · 11:15 PM · Drime",
        "older days give the time of day"
    );
    assert_eq!(m.groups[2].rows[0].meta, "Uploaded · 6:15 PM · OneDrive");
}

#[test]
fn days_follow_the_local_time_zone() {
    let mut i = inputs("Up to date", vec![drive(1, "Drime", "drime")]);
    // 14:00 UTC: 09:00 on the 17th in New York (now 15:15 there, the
    // same day), but 23:00 on the 17th in Tokyo, where it is already
    // 05:15 on the 18th.
    i.activity = json!([act(
        1,
        NOW - 6 * HOUR - 15 * MIN,
        1,
        "a.txt",
        "upload",
        "Uploaded a.txt",
        false
    )]);
    let ny = panel::model(
        &i,
        &Clock {
            now_ms: NOW,
            utc_offset_min: -300,
        },
        &Filter::default(),
    );
    assert_eq!(ny.groups[0].title, "Today", "09:00 in New York, the same day");
    let tokyo = panel::model(
        &i,
        &Clock {
            now_ms: NOW,
            utc_offset_min: 540,
        },
        &Filter::default(),
    );
    assert_eq!(tokyo.groups[0].title, "Yesterday", "23:00 the day before, in Tokyo");
}

#[test]
fn a_retry_still_to_come_is_not_a_problem_mark() {
    let mut i = inputs("Syncing", vec![drive(1, "OneDrive", "onedrive")]);
    i.activity = json!([act(
        1,
        NOW - MIN,
        1,
        "a.txt",
        "upload",
        "Could not upload yet. Arborclone will try again.",
        true
    )]);
    let m = model(&i);
    let r = &m.groups[0].rows[0];
    assert_eq!(
        (r.meta.as_str(), r.mark),
        ("Could not upload yet, will try again · 1 min ago · OneDrive", "retry")
    );
}

#[test]
fn the_other_kinds_of_activity_say_what_happened() {
    let mut i = inputs("Up to date", vec![drive(1, "Drime", "drime")]);
    let t = NOW - 5 * MIN;
    i.activity = json!([
        act(1, t, 1, "a.txt", "rename", "Renamed b.txt to a.txt", false),
        act(
            2,
            t,
            1,
            "c.txt",
            "conflict",
            "c.txt was changed here and in the cloud; your version was saved as c (conflict).txt",
            false
        ),
        act(3, t, 1, "Folder", "pin", "Saving Folder to this device", false),
        act(4, t, 1, "Folder", "free", "Removed Folder from this device", false),
        act(
            5,
            t,
            1,
            "d.txt",
            "remove",
            "d.txt was deleted in the cloud; moved the local copy to the Windows Recycle Bin",
            false
        ),
        act(
            6,
            t,
            1,
            "e.txt",
            "trash",
            "Deleted e.txt from the cloud (emptied from Arborclone's Trash)",
            false
        ),
        act(
            7,
            t,
            1,
            "f.txt",
            "trash",
            "f.txt was restored: it changed in the cloud after you deleted it",
            false
        ),
        act(
            8,
            t,
            1,
            "g.txt",
            "move",
            "g.txt was moved out of Drime; it stays in the cloud and shows here as a placeholder",
            false
        ),
    ]);
    let m = model(&i);
    let metas: Vec<String> = m.groups[0].rows.iter().map(|r| r.meta.clone()).collect();
    let verbs: Vec<&str> = metas.iter().map(|s| s.split(" · ").next().unwrap()).collect();
    assert_eq!(
        verbs,
        vec![
            "Renamed",
            "Changed in two places",
            "Always keep on this device",
            "Removed from this device",
            "Deleted in the cloud",
            "Deleted from the cloud",
            "Restored from Arborclone's Trash",
            "Moved out of Drime",
        ]
    );
}

/// Seven rows that had a wrong label, or none (D-105). The messages are the
/// engine's own (`activity_words.rs` of the stand-in's tests), as 0.1.0-alpha.4
/// saved them and as they are written now.
#[test]
fn rows_say_what_happened_also_those_alpha_4_saved() {
    let bin = arborclone_core::system_bin_name();
    let restored = format!("Restored a.txt from {bin}");
    let restored_label = format!("Restored from {bin}");
    let both = format!("a.txt was deleted and restored in the cloud; moved the local copy to {bin}");
    let deleted = format!("a.txt was deleted in the cloud; moved the local copy to {bin}");
    // Drive 1 is "Drime", drive 2 "My Drime": a name at the end of another.
    let cases: Vec<(i64, &str, &str, bool, Option<&str>)> = vec![
        // 1. A copy that did not match the cloud. alpha.4 wrote a row before
        // the download, whose own row follows; now there is one, after it.
        (1, "download", "Fetched a.txt again from the cloud", false, None),
        (
            1,
            "download",
            "Fetched a.txt again and replaced it with the cloud's copy",
            false,
            Some("Replaced with the cloud's copy"),
        ),
        (1, "download", "Downloaded a.txt", false, Some("Downloaded")),
        // 2. Copied from another drive.
        (
            1,
            "move",
            "Copied 1 file of a.txt from My Drime to Drime",
            false,
            Some("Copied from My Drime"),
        ),
        (
            2,
            "move",
            "Copied 12 files of from here to there from Drime to My Drime",
            false,
            Some("Copied from Drime"),
        ),
        (
            1,
            "move",
            "Copied 1 file of a.txt from Gone to Drime",
            false,
            Some("Copied from another drive"),
        ),
        (
            1,
            "move",
            "Copied 1 file.txt was moved out of Drime; it stays in the cloud and shows here as a placeholder",
            false,
            Some("Moved out of Drime"),
        ),
        // 3. Saved by replacing it: nothing was renamed.
        (
            1,
            "rename",
            "a.txt was saved by replacing it; not renamed in the cloud",
            false,
            None,
        ),
        // 4. Back from the system's own bin, not from Arborclone's Trash.
        (1, "trash", &restored, false, Some(&restored_label)),
        (
            1,
            "trash",
            "a.txt was restored: it changed in the cloud after you deleted it",
            false,
            Some("Restored from Arborclone's Trash"),
        ),
        // 5. Deleted and restored in the cloud.
        (1, "remove", &both, false, Some("Deleted and restored in the cloud")),
        (1, "remove", &deleted, false, Some("Deleted in the cloud")),
        // 6. A conflict, which the engine files as an error.
        (
            1,
            "conflict",
            "a.txt was changed here and in the cloud; your version was saved as a (conflict).txt",
            true,
            Some("Changed in two places"),
        ),
        // 7. Always keep on this device: a choice, not something going on.
        (
            1,
            "pin",
            "Saving Folder to this device",
            false,
            Some("Always keep on this device"),
        ),
    ];
    for (drive_id, kind, message, is_error, want) in cases {
        let mut i = inputs(
            "Up to date",
            vec![drive(1, "Drime", "drime"), drive(2, "My Drime", "drime")],
        );
        let row = json!([act(1, NOW - 5 * MIN, drive_id, "a.txt", kind, message, is_error)]);
        i.activity = row.clone();
        i.latest = row;
        let m = model(&i);
        let label = |meta: &str| meta.split(" · ").next().unwrap().to_string();
        let all: Vec<String> = m.groups.iter().flat_map(|g| &g.rows).map(|r| label(&r.meta)).collect();
        let of_drive = m.drives.iter().find(|d| d.id == drive_id).unwrap();
        let latest: Vec<String> = of_drive.recent.iter().map(|r| label(&r.meta)).collect();
        let want: Vec<&str> = want.into_iter().collect();
        assert_eq!(all, want, "All activity: {message}");
        assert_eq!(latest, want, "the drive's latest files: {message}");
    }
}

#[test]
fn all_activity_filters_by_drive_and_by_type() {
    let mut i = inputs(
        "Syncing",
        vec![drive(1, "OneDrive", "onedrive"), drive(2, "Drime", "drime")],
    );
    i.status["transfers"] = json!([
        transfer(1, "OneDrive", "Book.m4b", "upload", 1, 10),
        transfer(2, "Drime", "Score.pdf", "download", 1, 10),
    ]);
    i.activity = json!([
        act(3, NOW - MIN, 1, "Song.mp3", "upload", "Uploaded Song.mp3", false),
        act(2, NOW - MIN, 2, "Photo.JPG", "download", "Downloaded Photo.JPG", false),
        act(1, NOW - MIN, 2, "Talk.m4a", "upload", "Uploaded Talk.m4a", false),
    ]);
    let names = |m: &panel::Model| -> Vec<String> {
        m.in_progress
            .iter()
            .chain(m.groups.iter().flat_map(|g| g.rows.iter()))
            .map(|r| r.name.clone())
            .collect()
    };
    let by_drive = panel::model(
        &i,
        &clock(),
        &Filter {
            drive_id: Some(2),
            kind: None,
        },
    );
    assert_eq!(names(&by_drive), vec!["Score.pdf", "Photo.JPG", "Talk.m4a"]);
    let audio = panel::model(
        &i,
        &clock(),
        &Filter {
            drive_id: None,
            kind: Some("audio".into()),
        },
    );
    assert_eq!(names(&audio), vec!["Book.m4b", "Song.mp3", "Talk.m4a"]);
    let both = panel::model(
        &i,
        &clock(),
        &Filter {
            drive_id: Some(2),
            kind: Some("image".into()),
        },
    );
    assert_eq!(names(&both), vec!["Photo.JPG"]);
}

#[test]
fn file_types_and_sizes() {
    for (n, k) in [
        ("a.M4B", "audio"),
        ("a.flac", "audio"),
        ("a.heic", "image"),
        ("a.png", "image"),
        ("a.docx", "doc"),
        ("a.pdf", "doc"),
        ("a.xlsx", "doc"),
        ("a.mkv", "video"),
        ("a.zip", "other"),
        ("noext", "other"),
    ] {
        assert_eq!(panel::file_kind(n), k, "{n}");
    }
    assert_eq!(panel::size_text(100), "100 bytes");
    assert_eq!(panel::size_text(4_300_000), "4.1 MB");
    assert_eq!(panel::size_text(612 * 1024 * 1024), "612 MB");
    assert_eq!(panel::size_text(2_576_980_378), "2.4 GB");
    assert_eq!(panel::size_text(10 * 1024), "10 KB");
}

// ------------------------------------------------------------ Needs attention

#[test]
fn needs_attention_shows_one_row_per_item_and_one_per_conflict() {
    let mut i = inputs(
        "Attention needed",
        vec![
            drive(1, "Audiobooks", "drive"),
            drive(2, "OneDrive · Studio", "onedrive"),
        ],
    );
    let g = |v: Value| {
        let mut v = v;
        v["drive_id"] = json!(1);
        v["drive"] = json!("Audiobooks");
        v["service"] = json!("Google Drive");
        v
    };
    let o = |v: Value| {
        let mut v = v;
        v["drive_id"] = json!(2);
        v["drive"] = json!("OneDrive · Studio");
        v["service"] = json!("OneDrive");
        v
    };
    i.attention = json!({"items": [
        o(json!({"kind": "failed", "id": 12, "key": "failed:12", "title": "Could not upload \u{201c}Winter recital order.docx\u{201d}",
         "text": "Arborclone tried several times. The file is safe on this computer.", "details": "HTTP 503", "at": NOW - 10 * MIN})),
        g(json!({"kind": "conflict", "conflict_id": 7, "key": "conflict:7", "title": "\u{201c}Recital budget.xlsx\u{201d} changed in two places",
         "text": "Arborclone kept both. Yours is next to it as a conflict copy.", "at": NOW - 38 * MIN,
         "local_path": "C:\\A\\Audiobooks\\Budgets\\Recital budget (conflict).xlsx"})),
        o(json!({"kind": "conflict", "conflict_id": 8, "key": "conflict:8", "title": "\u{201c}Notes.txt\u{201d} changed in two places",
         "text": "x", "at": NOW - 2 * HOUR, "local_path": "C:\\A\\OneDrive · Studio\\Notes (conflict).txt"})),
        o(json!({"kind": "sign_in", "remote": "r2", "key": "sign_in:r2",
         "title": "Sign in to OneDrive again", "text": "Microsoft asked for your sign-in again.", "at": NOW - 3 * HOUR})),
        g(json!({"kind": "empty", "key": "empty:1", "title": "Nothing shows in the cloud", "text": "x", "at": NOW - HOUR})),
        g(json!({"kind": "unsyncable", "path": "a?.txt", "key": "unsyncable:1:a?.txt", "title": "\u{201c}a?.txt\u{201d} is not synced",
         "text": "x", "at": NOW - HOUR, "local_path": "C:\\A\\Audiobooks\\a？.txt"})),
        o(json!({"kind": "drive", "key": "drive:2", "title": "Syncing has stopped", "text": "x", "at": NOW - HOUR})),
        g(json!({"kind": "deleted", "key": "deleted:3", "mass_id": 3, "title": "251 files of Audiobooks were deleted",
         "text": "They're in Arborclone's Trash and still in the cloud.", "at": NOW - MIN})),
    ]});
    let m = model(&i);
    assert_eq!(m.attention_count, 8, "the bell counts the rows");
    let tones: Vec<&str> = m.notices.iter().map(|n| n.tone).collect();
    assert_eq!(
        tones,
        vec!["problem", "conflict", "conflict", "action", "action", "info", "problem", "action"]
    );

    let failed = &m.notices[0];
    assert_eq!(failed.key.as_deref(), Some("failed:12"));
    assert_eq!(failed.op_id, Some(12));
    assert_eq!(failed.details.as_deref(), Some("HTTP 503"));
    assert_eq!(ids(failed), vec!["retry", "details"]);
    // The frame's meta line: the drive's name already says OneDrive.
    assert_eq!(failed.meta.as_deref(), Some("OneDrive · Studio · 8:05 PM"));

    let c = &m.notices[1];
    assert_eq!(c.title, "\u{201c}Recital budget.xlsx\u{201d} changed in two places");
    assert_eq!(c.meta.as_deref(), Some("Google Drive · Audiobooks · 7:37 PM"));
    assert_eq!(
        c.key.as_deref(),
        Some("conflict:7"),
        "each conflict dismissed on its own"
    );
    assert_eq!(c.conflict_id, Some(7));
    assert_eq!(
        c.path.as_deref(),
        Some("C:\\A\\Audiobooks\\Budgets\\Recital budget (conflict).xlsx")
    );
    assert_eq!(ids(c), vec!["show", "done"]);
    assert_eq!(m.notices[2].conflict_id, Some(8));

    let s = &m.notices[3];
    assert_eq!(s.title, "Sign in to OneDrive again");
    assert_eq!(s.drive_id, Some(2));
    assert_eq!(ids(s), vec!["sign_in"]);
    assert_eq!(ids(&m.notices[4]), vec!["emptied", "remove"]);
    assert_eq!(
        ids(&m.notices[5]),
        vec!["show"],
        "a name that cannot sync: Show in folder"
    );
    assert_eq!(m.notices[5].path.as_deref(), Some("C:\\A\\Audiobooks\\a？.txt"));
    assert!(m.notices[6].actions.is_empty());
    // Many files deleted at once (D-118): one of its two buttons answers
    // it, so there is no x.
    let del = &m.notices[7];
    assert_eq!(del.title, "251 files of Audiobooks were deleted");
    let labels: Vec<_> = del.actions.iter().map(|a| (a.id, a.label)).collect();
    assert_eq!(labels, [("put_back", "Put them back"), ("leave", "Leave in Trash")]);
    assert_eq!((del.mass_id, del.key.as_deref()), (Some(3), None));
    assert!(m.notices[..7].iter().all(|n| n.key.is_some()));
}

#[test]
fn the_bell_counts_conflict_rows_only_while_they_show() {
    let mut i = inputs("Attention needed", vec![drive(1, "Drime", "drime")]);
    i.attention = json!({"items": [{"kind": "conflict", "conflict_id": 7, "key": "conflict:7", "drive_id": 1,
        "title": "\u{201c}a.txt\u{201d} changed in two places", "text": "x", "at": NOW - MIN}]});
    assert_eq!(model(&i).attention_count, 1);
    // Dismissed: the service no longer gives it.
    i.attention = json!({"items": [], "dismissed_still_going_on": 0});
    i.status["state"] = json!("Up to date");
    let m = model(&i);
    assert_eq!(m.attention_count, 0);
    assert!(m.notices.is_empty());
}

fn ids(n: &panel::Notice) -> Vec<&'static str> {
    n.actions.iter().map(|a| a.id).collect()
}

#[test]
fn the_trash_count_comes_from_the_service() {
    let m = model(&inputs("Up to date", vec![drive(1, "Drime", "drime")]));
    assert_eq!(m.trash_count, 4);
}

fn trashed(id: i64, drive_id: i64, drive: &str, path: &str, size: u64, at: i64) -> Value {
    json!({"id": id, "drive_id": drive_id, "drive": drive, "path": path, "is_dir": false, "size": size, "deleted_at": at})
}

/// UI batch 2: Trash is the panel's third tab (DESIGN.md section 12). Each
/// row says when it was deleted, its size and its drive; the tab and the
/// header count what is waiting. Newest first.
#[test]
fn the_trash_tab_lists_what_waits_with_when_size_and_drive() {
    let c = clock();
    let day = 24 * 60 * 60 * 1000;
    let mut i = inputs(
        "Up to date",
        vec![drive(1, "pCloud", "pcloud"), drive(2, "Drime", "drime")],
    );
    i.trash = json!([
        trashed(
            10,
            2,
            "Drime",
            "Lessons/Rehearsal take 3.m4a",
            1_288_490_189,
            c.now_ms - 2 * day
        ),
        trashed(11, 1, "pCloud", "Spring 2027 handouts.zip", 50_331_648, c.now_ms - day),
        trashed(12, 2, "Drime", "old/IMG_2041.jpg", 3_565_158, c.now_ms - 5 * day),
        trashed(13, 1, "pCloud", "notes.txt", 2_048, c.now_ms - 3 * 60_000),
        trashed(14, 1, "pCloud", "Taxes 2019.pdf", 1_000, c.now_ms - 40 * day),
    ]);
    let m = model(&i);
    let rows: Vec<(&str, &str, &str, i64)> = m
        .trash
        .iter()
        .map(|t| (t.name.as_str(), t.chip.as_str(), t.meta.as_str(), t.id))
        .collect();
    assert_eq!(
        rows,
        vec![
            ("notes.txt", "TXT", "3 min ago · 2.0 KB · pCloud", 13),
            ("Spring 2027 handouts.zip", "ZIP", "Yesterday · 48 MB · pCloud", 11),
            ("Rehearsal take 3.m4a", "M4A", "2 days ago · 1.2 GB · Drime", 10),
            ("IMG_2041.jpg", "JPG", "5 days ago · 3.4 MB · Drime", 12),
            ("Taxes 2019.pdf", "PDF", "November 7 · 1000 bytes · pCloud", 14),
        ]
    );
    assert_eq!(m.trash[2].kind, "audio");
    assert_eq!(m.trash_tab, "Trash \u{b7} 5");
    assert_eq!(m.trash_summary, "5 items \u{b7} 1.3 GB");
    // Empty: the tab says plain "Trash".
    let m = model(&inputs("Up to date", vec![drive(1, "pCloud", "pcloud")]));
    assert!(m.trash.is_empty());
    assert_eq!(m.trash_tab, "Trash");
}

/// UI batch 2's "more drive states" frame: a drive of a service with no
/// brand (WebDAV) gets its service's letter and waits for the drive by
/// name ("Waiting for Home NAS"); a branded one waits for the service.
/// The Quit question counts the uploads moving now (they start again from
/// the beginning next time), not downloads, and not with the filters.
#[test]
fn the_quit_question_counts_uploads_moving_now() {
    let mut i = inputs("Syncing", vec![drive(1, "OneDrive", "onedrive")]);
    i.status["transfers"] = json!([
        transfer(1, "OneDrive", "a.m4b", "upload", 1, 10),
        transfer(1, "OneDrive", "b.pdf", "download", 1, 10),
        transfer(1, "OneDrive", "c.pdf", "upload", 1, 10),
    ]);
    let filtered = panel::model(
        &i,
        &clock(),
        &Filter {
            drive_id: Some(99),
            kind: None,
        },
    );
    assert_eq!(filtered.uploads, 2);
}

#[test]
fn a_drive_on_a_wrapping_sign_in_carries_the_logo_of_the_service_underneath() {
    let mut over_google = drive(1, "Work", "alias");
    over_google["service_type"] = json!("drive");
    over_google["service"] = json!("Google Drive");
    let mut over_local = drive(2, "Scans", "alias");
    over_local["service_type"] = json!("local");
    over_local["service"] = json!("A folder on this computer");
    let m = model(&inputs("Up to date", vec![over_google, over_local]));
    let d = |id: i64| m.drives.iter().find(|d| d.id == id).unwrap();
    assert_eq!(
        d(1).logo.as_deref(),
        Some("google-drive.svg"),
        "the service's logo, not a letter"
    );
    assert_eq!((d(2).logo.as_deref(), d(2).letter.as_str()), (None, "A"));
}

/// SERVICE-BATCH 3.1: search results as the frame shows them, Folders and
/// then Files, each with where it is and whether it is on this computer.
#[test]
fn search_results_read_as_the_frame_shows_them() {
    let hits = json!([
        {"drive_id": 1, "drive": "OneDrive", "service": "OneDrive", "path": "Recital 2027", "name": "Recital 2027", "is_dir": true, "size": null, "on_computer": false, "problem": false},
        {"drive_id": 1, "drive": "OneDrive", "service": "OneDrive", "path": "Recital 2027/Spring recital, full.mp4", "name": "Spring recital, full.mp4", "is_dir": false, "size": 2_576_980_378u64, "on_computer": false, "problem": false},
        {"drive_id": 2, "drive": "Drime", "service": "Drime", "path": "Students/Winter recital", "name": "Winter recital", "is_dir": true, "size": null, "on_computer": true, "problem": false},
        {"drive_id": 3, "drive": "Studio", "service": "OneDrive", "path": "Winter recital order.docx", "name": "Winter recital order.docx", "is_dir": false, "size": 18000, "on_computer": true, "problem": true},
        {"drive_id": 4, "drive": "Google Drive · Audiobooks", "service": "Google Drive", "path": "Recital budget.xlsx", "name": "Recital budget.xlsx", "is_dir": false, "size": 9000, "on_computer": true, "problem": false}
    ]);
    let v = panel::search_rows(&hits);
    let line = |r: &panel::SearchRow| (r.name.clone(), r.chip.clone(), r.kind, r.meta.clone(), r.mark);
    assert_eq!(
        v.folders.iter().map(line).collect::<Vec<_>>(),
        [
            (
                "Recital 2027".into(),
                "".into(),
                "folder",
                "Folder \u{b7} cloud only \u{b7} OneDrive".into(),
                "cloud"
            ),
            (
                "Winter recital".into(),
                "".into(),
                "folder",
                "Folder \u{b7} on this computer \u{b7} Drime \u{203a} Students".into(),
                "local"
            ),
        ]
    );
    assert_eq!(
        v.files.iter().map(line).collect::<Vec<_>>(),
        [
            (
                "Spring recital, full.mp4".into(),
                "MP4".into(),
                "video",
                "Cloud only \u{b7} 2.4 GB \u{b7} OneDrive \u{203a} Recital 2027".into(),
                "cloud"
            ),
            (
                "Winter recital order.docx".into(),
                "DOCX".into(),
                "doc",
                "On this computer \u{b7} OneDrive \u{b7} Studio".into(),
                "problem"
            ),
            (
                "Recital budget.xlsx".into(),
                "XLSX".into(),
                "doc",
                "On this computer \u{b7} Google Drive \u{b7} Audiobooks".into(),
                "local"
            ),
        ]
    );
    // For Show in folder and Open.
    assert_eq!(
        (v.files[0].drive_id, v.files[0].path.as_str(), v.files[0].is_dir),
        (1, "Recital 2027/Spring recital, full.mp4", false)
    );
    // Read out to a screen reader, not shown (DESIGN.md: no sentences
    // around the results).
    assert_eq!(v.summary, "5 files and folders on 4 drives");
}

#[test]
fn search_counts_read_well_and_a_deep_item_shows_its_whole_path() {
    let one = json!([
        {"drive_id": 1, "drive": "Drime", "service": "Drime", "path": "a/b/c/notes.txt", "name": "notes.txt", "is_dir": false, "size": 12, "on_computer": false, "problem": false}
    ]);
    let v = panel::search_rows(&one);
    assert_eq!(v.summary, "1 file or folder on 1 drive");
    assert_eq!(
        v.files[0].meta,
        "Cloud only \u{b7} 12 bytes \u{b7} Drime \u{203a} a \u{203a} b \u{203a} c"
    );
    assert!(v.folders.is_empty());
    let none = panel::search_rows(&json!([]));
    assert_eq!(none.summary, "No file or folder names match");
    assert!(none.files.is_empty() && none.folders.is_empty());
}

/// The missing Arborclone folder (D-092): its two buttons, and no way to
/// put it away while nothing syncs.
#[test]
fn a_missing_folder_offers_try_again_and_a_new_folder_and_cannot_be_dismissed() {
    let mut i = inputs("Attention needed", vec![drive(1, "Audiobooks", "drive")]);
    i.attention = json!({"items": [
        {"kind": "folder", "key": "folder", "title": "Can't find the Arborclone folder", "at": NOW,
         "text": "It should be at D:\\Arborclone. Syncing is paused, and nothing has been deleted."},
    ]});
    let m = model(&i);
    assert_eq!(m.attention_count, 1);
    let n = &m.notices[0];
    assert_eq!(n.title, "Can't find the Arborclone folder");
    assert_eq!(n.key, None, "no Dismiss");
    let labels: Vec<&str> = n.actions.iter().map(|a| a.label).collect();
    assert_eq!(labels, ["Try again", "Start with a new folder\u{2026}"]);
}

/// A download Arborclone refused (Explorer asking for its own display) is
/// not a download: alpha.4's panel showed a second "Downloaded" row with a
/// green check for a 687 MB file that had stayed cloud-only. Rows alpha.4
/// saved are left out too.
#[test]
fn a_refused_download_is_no_row_of_the_panel() {
    let mut i = inputs("Up to date", vec![drive(1, "OneDrive", "onedrive")]);
    let refused = "Not downloaded: File Explorer wanted a preview of Books/Hail Mary.m4b";
    let rows = json!([
        act(9, NOW - MIN, 1, "Books/Hail Mary.m4b", "refused", refused, false),
        act(8, NOW - 2 * MIN, 1, "Books/Hail Mary.m4b", "download", refused, false),
        act(
            7,
            NOW - 6 * MIN,
            1,
            "Books/Hail Mary.m4b",
            "free",
            "Removed Books/Hail Mary.m4b from this device",
            false
        ),
        act(
            6,
            NOW - 9 * MIN,
            1,
            "Books/Hail Mary.m4b",
            "download",
            "Downloaded Books/Hail Mary.m4b",
            false
        ),
        // A file with that name was downloaded for real.
        act(
            5,
            NOW - 12 * MIN,
            1,
            "Not downloaded: x.txt",
            "download",
            "Downloaded Not downloaded: x.txt",
            false
        ),
    ]);
    i.activity = rows.clone();
    i.latest = rows;
    let m = model(&i);
    let want = [
        "Removed from this device · 6 min ago",
        "Downloaded · 9 min ago",
        "Downloaded · 12 min ago",
    ];
    let recent: Vec<&str> = m.drives[0].recent.iter().map(|r| r.meta.as_str()).collect();
    assert_eq!(recent, want, "the drive's latest files");
    let all: Vec<&str> = m.groups.iter().flat_map(|d| &d.rows).map(|r| r.meta.as_str()).collect();
    assert_eq!(all.len(), 3, "All activity: {all:?}");
}

/// The menus and the tooltips (D-114): each row names its item and drive,
/// keeps one key from one read to the next, and says where it is. The
/// service is left out where the drive's name says it.
#[test]
fn rows_name_their_item_keep_their_key_and_say_where_they_are() {
    let mut books = drive(2, "Books", "drime");
    books["service"] = json!("Drime");
    let mut studio = drive(3, "OneDrive \u{b7} Studio", "onedrive");
    studio["service"] = json!("OneDrive");
    let mut plain = drive(4, "Dropbox", "dropbox");
    plain["service"] = json!("Dropbox");
    plain["web_url"] = json!("https://www.dropbox.com/home");
    let mut i = inputs("Syncing", vec![books, studio, plain]);
    i.status["transfers"] = json!([transfer(2, "Books", "Recitals/2026/a.mp4", "download", 1, 10)]);
    let done = act(
        9,
        NOW - MIN,
        3,
        "Lessons/b.docx",
        "upload",
        "Uploaded Lessons/b.docx",
        false,
    );
    i.latest = json!([done]);
    i.activity = json!([act(12, NOW, 4, "c.txt", "upload", "Uploaded c.txt", false), done]);
    i.trash = json!([trashed(7, 2, "Books", "Old/2019/<b>x.txt", 2_048, NOW)]);
    let m = model(&i);
    let of = |id: i64| m.drives.iter().find(|d| d.id == id).unwrap();
    assert_eq!(of(2).place, "Drime \u{b7} C:\\Users\\Sean\\Arborclone\\Books");
    assert_eq!(
        of(3).place,
        "C:\\Users\\Sean\\Arborclone\\OneDrive \u{b7} Studio",
        "the name says the service"
    );
    assert_eq!(of(2).web_url, None);
    assert_eq!(of(4).web_url.as_deref(), Some("https://www.dropbox.com/home"));

    let moving = &of(2).recent[0];
    assert_eq!(
        (moving.path.as_str(), moving.drive_id),
        ("Recitals/2026/a.mp4", Some(2))
    );
    assert_eq!(moving.place, "Drime \u{b7} Books \u{203a} Recitals \u{203a} 2026");
    assert_eq!(m.in_progress[0].key, moving.key, "one key for one transfer");
    let finished = &of(3).recent[0];
    assert_eq!(finished.path, "Lessons/b.docx");
    assert_eq!(finished.place, "OneDrive \u{b7} Studio \u{203a} Lessons");
    let rows: Vec<_> = m.groups.iter().flat_map(|g| &g.rows).collect();
    assert_eq!(rows[0].place, "Dropbox", "at the top of a drive");
    assert_ne!(rows[0].key, rows[1].key);
    // Another read, with a newer row above: the same keys.
    let before = rows[1].key.clone();
    let mut later = i;
    later
        .activity
        .as_array_mut()
        .unwrap()
        .insert(0, act(13, NOW + MIN, 2, "d.txt", "upload", "Uploaded d.txt", false));
    let m2 = model(&later);
    let rows: Vec<_> = m2.groups.iter().flat_map(|g| &g.rows).collect();
    assert_eq!(rows[2].key, before);

    // A folder: its own tile, and the size of everything in it.
    later.trash = json!([
        {"id": 8, "drive_id": 2, "drive": "Books", "path": "Old/v1.2 drafts", "is_dir": true, "size": 50_331_648, "deleted_at": NOW - 9 * MIN},
        {"id": 9, "drive_id": 2, "drive": "Books", "path": "Empty", "is_dir": true, "size": 0, "deleted_at": NOW - 10 * MIN},
    ]);
    later.activity = json!([{"id": 20, "at": NOW - MIN, "drive_id": 2, "path": "New folder", "kind": "upload",
        "message": "Uploaded New folder", "is_error": false, "details": null, "is_dir": true}]);
    let folders = model(&later);
    let shown: Vec<_> = folders
        .trash
        .iter()
        .map(|t| (t.kind, t.chip.as_str(), t.meta.as_str()))
        .collect();
    assert_eq!(
        shown,
        [
            ("folder", "", "9 min ago \u{b7} 48 MB \u{b7} Books"),
            ("folder", "", "10 min ago \u{b7} Books")
        ]
    );
    assert_eq!(folders.groups[0].rows[0].kind, "folder");

    let t = &m.trash[0];
    assert_eq!(
        (t.name.as_str(), t.size.as_str(), t.drive.as_str()),
        ("<b>x.txt", "2.0 KB", "Books")
    );
    assert_eq!(t.place, "Drime \u{b7} Books \u{203a} Old \u{203a} 2019");
    let v = panel::search_rows(&json!([
        {"drive_id": 2, "drive": "Books", "service": "Drime", "path": "Old/x.txt", "name": "x.txt", "is_dir": false, "size": 1, "on_computer": false, "problem": false}
    ]));
    assert_eq!(v.files[0].place, "Drime \u{b7} Books \u{203a} Old");
}

// ------------------------------------------- drive rows and file rows (D-136)

/// One row of drive 1's card, for an activity row that says where its file
/// is now.
fn row_now(kind: &str, message: &str, is_error: bool, now_at: Value, items: Value) -> panel::FileRow {
    let mut i = inputs("Up to date", vec![drive(1, "Drime", "drime")]);
    let mut a = act(7, NOW - 2 * HOUR, 1, "Books/a.pdf", kind, message, is_error);
    a["now_at"] = now_at;
    i.latest = json!([a]);
    i.attention = json!({"items": items, "dismissed_still_going_on": 0});
    model(&i).drives[0].recent[0].clone()
}

#[test]
fn a_row_says_where_its_file_is_now() {
    let up = |now: Value| row_now("upload", "Uploaded Books/a.pdf", false, now, json!([]));
    let r = up(json!({"is": "here"}));
    assert_eq!((r.now, r.mark, r.meta.as_str()), ("here", "ok", "Uploaded · 2 hr ago"));
    // In the Trash: which entry, for Restore and Show in Trash.
    let r = up(json!({"is": "trash", "trash_id": 31, "deleted_at": NOW - HOUR}));
    assert_eq!((r.now, r.mark, r.trash_id), ("trash", "none", Some(31)));
    assert_eq!(r.meta, "In Arborclone's Trash · 1 hr ago");
    // Gone: with the time only when it is known.
    let r = up(json!({"is": "gone", "deleted_at": NOW - HOUR}));
    assert_eq!((r.now, r.mark, r.trash_id), ("gone", "none", None));
    assert_eq!(r.meta, "No longer available · deleted 1 hr ago");
    let r = up(json!({"is": "gone", "deleted_at": NOW - 26 * HOUR}));
    assert_eq!(r.meta, "No longer available · deleted yesterday");
    let r = up(json!({"is": "gone", "deleted_at": null}));
    assert_eq!(r.meta, "No longer available");
    // Nothing known (a disconnected drive): as before, with nothing to do.
    let r = up(Value::Null);
    assert_eq!((r.now, r.mark, r.meta.as_str()), ("", "ok", "Uploaded · 2 hr ago"));
}

#[test]
fn a_problem_is_a_link_only_while_its_item_is_open() {
    let failed = json!({"kind": "failed", "key": "failed:12", "id": 12, "drive_id": 1, "path": "Books/a.pdf"});
    let conflict =
        json!({"kind": "conflict", "key": "conflict:5", "conflict_id": 5, "drive_id": 1, "path": "Books/a.pdf"});
    let could_not =
        "Could not upload. Arborclone stopped trying; see \u{201c}What needs attention\u{201d} to try again.";
    let here = || json!({"is": "here"});
    let r = row_now("upload", could_not, true, here(), json!([conflict, failed]));
    let link = r.link.expect("a link");
    assert_eq!(
        (link.text.as_str(), link.notice.as_str()),
        ("Could not upload", "failed:12")
    );
    assert!(r.meta.starts_with(&link.text), "{}", r.meta);
    let both = "Books/a.pdf was changed here and in the cloud; your version was saved as Books/a (conflict).pdf";
    let r = row_now("conflict", both, true, here(), json!([failed, conflict]));
    let link = r.link.expect("a link");
    assert_eq!(
        (link.text.as_str(), link.notice.as_str()),
        ("Changed in two places", "conflict:5")
    );
    // Settled or dismissed, of another file, or of another drive: plain words.
    let mut other = failed.clone();
    other["path"] = json!("Books/b.pdf");
    let mut elsewhere = failed.clone();
    elsewhere["drive_id"] = json!(2);
    for items in [json!([]), json!([other]), json!([elsewhere]), json!([conflict])] {
        assert_eq!(row_now("upload", could_not, true, here(), items).link, None);
    }
    // One that is tried again by itself is no item, so no link either.
    let yet = "Could not upload yet. Arborclone will try again.";
    assert_eq!(row_now("upload", yet, true, here(), json!([])).link, None);
    // An open problem is said before where the file is.
    let r = row_now(
        "upload",
        could_not,
        true,
        json!({"is": "gone", "deleted_at": null}),
        json!([failed]),
    );
    assert!(r.meta.starts_with("Could not upload") && r.link.is_some(), "{r:?}");
}

#[test]
fn a_drive_knows_its_items_and_why_it_waits() {
    let mut one = drive(1, "Drime", "drime");
    one["status"] = json!("waiting");
    one["status_text"] = json!("Waiting for Drime");
    one["waiting"] = json!("Drime is not letting Arborclone in right now. Nothing is wrong with your files.");
    let (mut two, mut three) = (
        drive(2, "OneDrive", "onedrive"),
        drive(3, "OneDrive · Studio", "onedrive"),
    );
    two["remote"] = json!("od");
    three["remote"] = json!("od");
    let mut i = inputs("Waiting for Drime", vec![one, two, three]);
    i.attention = json!({"items": [
        {"kind": "folder", "key": "folder", "title": "t"},
        {"kind": "sign_in", "key": "sign_in:od", "drive_id": 2, "remote": "od", "title": "t"},
        {"kind": "failed", "key": "failed:9", "id": 9, "drive_id": 3, "path": "x", "title": "t"},
    ], "dismissed_still_going_on": 0});
    let m = model(&i);
    let of = |id: i64| m.drives.iter().find(|d| d.id == id).unwrap().notices.clone();
    assert!(of(1).is_empty());
    // One sign-in, two drives on it: both open on it.
    assert_eq!(of(2), ["sign_in:od"]);
    assert_eq!(of(3), ["sign_in:od", "failed:9"]);
    // Every item has an `id`, also those that can't be dismissed.
    let ids: Vec<&str> = m.notices.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, ["folder", "sign_in:od", "failed:9"]);
    let why = "Drime is not letting Arborclone in right now. Arborclone asks again every few minutes.";
    assert_eq!(m.drives[0].why.as_deref(), Some(why));
    assert_eq!(m.drives[1].why, None);
    i.attention = json!({"items": [], "dismissed_still_going_on": 0});
    assert_eq!(model(&i).footer.why.as_deref(), Some(why));
}

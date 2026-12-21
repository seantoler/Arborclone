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
        "folder": format!("C:\\Users\\Sean\\Arborclone\\{name}"),
    })
}

fn inputs(state: &str, drives: Vec<Value>) -> Inputs {
    Inputs {
        status: status(state),
        drives: Value::Array(drives),
        attention: json!({"items": [], "dismissed_still_going_on": 0}),
        conflicts: json!([]),
        activity: json!([]),
        ops: json!([]),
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

#[test]
fn each_drive_says_what_it_is_doing() {
    let mut paused = drive(3, "Dropbox", "dropbox");
    paused["paused"] = json!(true);
    let mut gone = drive(4, "pCloud", "pcloud");
    gone["state"] = json!("disconnected");
    let mut waiting = drive(5, "OneDrive · Studio", "onedrive");
    waiting["waiting"] = json!("OneDrive asks to wait");
    let mut i = inputs(
        "Syncing",
        vec![
            drive(1, "OneDrive", "onedrive"),
            drive(2, "Drime", "drime"),
            paused,
            gone,
            waiting,
            drive(6, "Google Drive", "drive"),
            drive(7, "Box", "box"),
        ],
    );
    i.status["transfers"] = json!([
        transfer(1, "OneDrive", "a.m4b", "upload", 1, 10),
        transfer(6, "Google Drive", "b.pdf", "download", 1, 10),
        transfer(6, "Google Drive", "c.pdf", "download", 1, 10),
        transfer(7, "Box", "d.pdf", "download", 1, 10),
        transfer(7, "Box", "e.pdf", "upload", 1, 10),
    ]);
    let m = model(&i);
    assert_eq!(drive_status(&m, 1), ("Uploading 1 file".into(), "info"));
    assert_eq!(drive_status(&m, 2), ("Up to date".into(), "ok"));
    assert_eq!(drive_status(&m, 3), ("Paused".into(), "muted"));
    assert_eq!(drive_status(&m, 4), ("Disconnected".into(), "hollow"));
    assert_eq!(drive_status(&m, 5), ("Waiting for OneDrive".into(), "muted"));
    assert_eq!(drive_status(&m, 6), ("Downloading 2 files".into(), "info"));
    assert_eq!(drive_status(&m, 7), ("Syncing 2 files".into(), "info"));
}

#[test]
fn a_drive_with_steps_waiting_says_syncing() {
    let mut i = inputs(
        "Syncing",
        vec![drive(1, "Drime", "drime"), drive(2, "OneDrive", "onedrive")],
    );
    i.ops = json!([
        {"id": 10, "kind": "upload", "drive_id": 1, "path": "a.txt", "state": "pending"},
        {"id": 11, "kind": "upload", "drive_id": 1, "path": "b.txt", "state": "running"},
        {"id": 12, "kind": "upload", "drive_id": 2, "path": "c.txt", "state": "failed"},
    ]);
    let m = model(&i);
    assert_eq!(drive_status(&m, 1), ("Syncing 2 items".into(), "info"));
    assert_eq!(
        drive_status(&m, 2),
        ("Up to date".into(), "ok"),
        "a failed step is not syncing"
    );
}

#[test]
fn a_drive_says_needs_attention_whenever_it_has_an_open_item() {
    let mut paused = drive(2, "Drime", "drime");
    paused["paused"] = json!(true);
    let mut i = inputs(
        "Attention needed",
        vec![
            drive(1, "OneDrive", "onedrive"),
            paused,
            drive(3, "Box", "box"),
            drive(4, "pCloud", "pcloud"),
        ],
    );
    // A held drive, a failed step (whose drive only the ops list knows),
    // and a name that cannot sync; drive 4 has nothing.
    i.attention = json!({"items": [
        {"kind": "drive", "drive_id": 1, "key": "drive:1", "title": "t", "text": "x"},
        {"kind": "failed", "id": 12, "key": "failed:12", "title": "Could not upload", "text": "x", "details": "boom"},
        {"kind": "unsyncable", "drive_id": 3, "path": "a?.txt", "key": "unsyncable:3:a?.txt", "title": "t", "text": "x"},
    ]});
    i.ops = json!([{"id": 12, "kind": "upload", "drive_id": 2, "path": "x.docx", "state": "failed"}]);
    i.status["transfers"] = json!([transfer(1, "OneDrive", "a.m4b", "upload", 1, 10)]);
    let m = model(&i);
    assert_eq!(
        drive_status(&m, 1),
        ("Needs attention".into(), "warn"),
        "over uploading"
    );
    assert_eq!(
        drive_status(&m, 2),
        ("Needs attention".into(), "warn"),
        "over paused, through the step"
    );
    assert_eq!(drive_status(&m, 3), ("Needs attention".into(), "warn"));
    assert_eq!(drive_status(&m, 4), ("Up to date".into(), "ok"));
}

#[test]
fn a_sign_in_to_make_again_marks_every_drive_on_that_sign_in() {
    let mut a = drive(1, "OneDrive", "onedrive");
    a["remote"] = json!("onedrive");
    let mut b = drive(2, "OneDrive · Studio", "onedrive");
    b["remote"] = json!("onedrive");
    let mut i = inputs("Attention needed", vec![a, b, drive(3, "Drime", "drime")]);
    i.attention = json!({"items": [{"kind": "sign_in", "drive_id": 1, "remote": "onedrive", "service": "OneDrive",
        "key": "sign_in:onedrive", "title": "Sign in to OneDrive again", "text": "x"}]});
    let m = model(&i);
    assert_eq!(drive_status(&m, 1).0, "Needs attention");
    assert_eq!(drive_status(&m, 2).0, "Needs attention");
    assert_eq!(drive_status(&m, 3).0, "Up to date");
}

fn conflict(id: i64, drive_id: i64, drive: &str, path: &str, at: i64) -> Value {
    json!({"id": id, "drive_id": drive_id, "path": path,
           "conflict_copy_path": format!("{path} (conflict)"), "detected_at": at, "resolved": false,
           "drive": drive, "copy_local_path": format!("C:\\A\\{drive}\\{path} (conflict)")})
}

#[test]
fn an_open_conflict_marks_its_drive_until_marked_done_or_dismissed() {
    let mut i = inputs(
        "Attention needed",
        vec![drive(1, "Google Drive", "drive"), drive(2, "Drime", "drime")],
    );
    i.conflicts = json!([conflict(7, 1, "Google Drive", "Recital budget.xlsx", NOW - HOUR)]);
    i.attention = json!({"items": [{"kind": "conflicts", "key": "conflicts", "title": "1 file changed in two places", "text": "x"}]});
    let m = model(&i);
    assert_eq!(drive_status(&m, 1).0, "Needs attention");
    assert_eq!(drive_status(&m, 2).0, "Up to date");

    // Dismissed (Dismiss all): the grouped item is no longer shown.
    i.attention = json!({"items": [], "dismissed_still_going_on": 0});
    i.status["state"] = json!("Up to date");
    let m = model(&i);
    assert_eq!(drive_status(&m, 1).0, "Up to date");
    assert!(m.notices.is_empty());
    assert_eq!(m.attention_count, 0);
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
    i.activity = json!([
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
            "Saving to this device",
            "Removed from this device",
            "Deleted in the cloud",
            "Deleted from the cloud",
            "Restored from Arborclone's Trash",
            "Moved out of Drime",
        ]
    );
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
            drive(1, "Google Drive · Audiobooks", "drive"),
            drive(2, "OneDrive · Studio", "onedrive"),
        ],
    );
    i.attention = json!({"items": [
        {"kind": "failed", "id": 12, "key": "failed:12", "title": "Could not upload \u{201c}Winter recital order.docx\u{201d} in OneDrive · Studio",
         "text": "Arborclone tried several times and stopped.", "details": "HTTP 503"},
        {"kind": "conflicts", "key": "conflicts", "title": "2 files changed in two places", "text": "x"},
        {"kind": "sign_in", "drive_id": 2, "remote": "r2", "service": "OneDrive", "key": "sign_in:r2",
         "title": "Sign in to OneDrive again", "text": "Microsoft asked for your sign-in again."},
        {"kind": "empty", "drive_id": 1, "key": "empty:1", "title": "shows nothing", "text": "x"},
        {"kind": "unsyncable", "drive_id": 1, "path": "a?.txt", "key": "unsyncable:1:a?.txt", "title": "not synced", "text": "x"},
        {"kind": "drive", "drive_id": 2, "key": "drive:2", "title": "OneDrive · Studio is not syncing", "text": "x"},
    ]});
    i.conflicts = json!([
        conflict(
            7,
            1,
            "Google Drive · Audiobooks",
            "Budgets/Recital budget.xlsx",
            NOW - 38 * MIN
        ),
        conflict(8, 2, "OneDrive · Studio", "Notes.txt", NOW - 2 * HOUR),
    ]);
    let m = model(&i);
    assert_eq!(m.attention_count, 7, "the bell counts the rows");
    let tones: Vec<&str> = m.notices.iter().map(|n| n.tone).collect();
    assert_eq!(
        tones,
        vec!["problem", "conflict", "conflict", "action", "action", "info", "problem"]
    );

    let failed = &m.notices[0];
    assert_eq!(failed.key.as_deref(), Some("failed:12"));
    assert_eq!(failed.op_id, Some(12));
    assert_eq!(failed.details.as_deref(), Some("HTTP 503"));
    assert_eq!(ids(failed), vec!["retry", "details"]);
    assert_eq!(failed.meta, None, "the service gives no time or drive line yet");

    let c = &m.notices[1];
    assert_eq!(c.title, "\u{201c}Recital budget.xlsx\u{201d} changed in two places");
    assert_eq!(
        c.text,
        format!(
            "{} kept both versions. Yours is saved next to it as a conflict copy.",
            arborclone_core::APP_NAME
        )
    );
    assert_eq!(c.meta.as_deref(), Some("Google Drive · Audiobooks · 7:37 PM"));
    assert_eq!(c.key, None, "no dismiss X on a conflict row");
    assert_eq!(c.conflict_id, Some(7));
    assert_eq!(
        c.path.as_deref(),
        Some("C:\\A\\Google Drive · Audiobooks\\Budgets/Recital budget.xlsx (conflict)")
    );
    assert_eq!(ids(c), vec!["show", "done"]);

    let s = &m.notices[3];
    assert_eq!(s.title, "Sign in to OneDrive again");
    assert_eq!(s.drive_id, Some(2));
    assert_eq!(ids(s), vec!["sign_in"]);
    assert_eq!(ids(&m.notices[4]), vec!["emptied", "remove"]);
    assert!(m.notices[5].actions.is_empty());
    assert!(m.notices[6].actions.is_empty());
    assert!(m
        .notices
        .iter()
        .filter(|n| n.tone != "conflict")
        .all(|n| n.key.is_some()));
}

#[test]
fn the_bell_counts_conflict_rows_only_while_they_show() {
    let mut i = inputs("Up to date", vec![drive(1, "Drime", "drime")]);
    i.conflicts = json!([conflict(7, 1, "Drime", "a.txt", NOW - MIN)]);
    let m = model(&i);
    assert_eq!(m.attention_count, 0, "the grouped item was dismissed: no conflict rows");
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

/// The service has no names of its own for Koofr and Backblaze B2 yet
/// (service batch); the panel names them as their logos do.
#[test]
fn services_the_service_cannot_name_yet_are_named_by_the_panel() {
    let mut k = drive(1, "Koofr", "koofr");
    k["waiting"] = json!("busy");
    let mut b = drive(2, "Backups", "b2");
    b["waiting"] = json!("busy");
    let m = model(&inputs("Up to date", vec![k, b]));
    assert_eq!(drive_status(&m, 1), ("Waiting for Koofr".into(), "muted"));
    assert_eq!(drive_status(&m, 2), ("Waiting for Backblaze B2".into(), "muted"));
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
#[test]
fn an_unbranded_drive_waits_by_its_own_name_with_its_services_letter() {
    let mut nas = drive(1, "Home NAS", "webdav");
    nas["waiting"] = json!("busy");
    let mut od = drive(2, "OneDrive \u{b7} Studio", "onedrive");
    od["waiting"] = json!("busy");
    let m = model(&inputs("Up to date", vec![nas, od]));
    assert_eq!(drive_status(&m, 1), ("Waiting for Home NAS".into(), "muted"));
    assert_eq!(m.drives[0].letter, "W");
    assert_eq!(m.drives[0].logo, None);
    assert_eq!(drive_status(&m, 2), ("Waiting for OneDrive".into(), "muted"));
}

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

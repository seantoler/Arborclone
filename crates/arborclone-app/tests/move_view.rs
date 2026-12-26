//! What the windows show of a move of the Arborclone folder (DESIGN.md
//! section 12, D-101): the dialog's changing words, the card in Settings,
//! the tray panel's footer and Needs attention, from the service's answers.

use arborclone_app::move_view::{view, Ended, Moving};
use arborclone_app::panel::{self, Clock, Filter, Inputs};
use serde_json::{json, Value};

const GB: u64 = 1 << 30;
const OLD: &str = r"C:\Users\Sean\Arborclone";
const NEW: &str = r"D:\Arborclone";

fn drives(root: &str) -> Value {
    let d = |id: i64, name: &str, service: &str| {
        json!({
            "id": id, "name": name, "type": "alias", "service": service, "state": "connected",
            "paused": false, "status": "paused", "status_text": "Paused",
            "folder": format!(r"{root}\{name}"),
        })
    };
    json!([d(1, "OneDrive", "OneDrive"), d(2, "Audiobooks", "Google Drive")])
}

fn status(m: Value) -> Value {
    json!({
        "state": "Syncing", "pending": 3, "transfers": [], "sync_root": OLD,
        "trash": {"count": 0, "total_size": 0}, "move": m, "move_result": null,
    })
}

fn going(stage: &str, same_disk: bool) -> Value {
    json!({
        "stage": stage, "from": OLD, "to": NEW, "same_disk": same_disk,
        "done": 124 * GB / 40, "total": 124 * GB / 10,
        "files": [], "can_cancel": stage != "switching",
    })
}

fn transfer(drive_id: i64, name: &str, direction: &str, percent: u64, total: u64) -> Value {
    json!({
        "id": 1, "drive_id": drive_id, "drive": "OneDrive", "name": name, "direction": direction,
        "done": total * percent / 100, "total": total, "percent": percent, "state": "running",
    })
}

fn moving(s: &Value) -> Moving {
    view(s, &drives(OLD)).now.expect("a move is under way")
}

fn ended(o: Value) -> Ended {
    let mut s = status(Value::Null);
    s["sync_root"] = o["to"].clone();
    let root = if o["ok"] == true { NEW } else { OLD };
    let base = json!({
        "id": "7", "from": OLD, "to": NEW, "same_disk": false, "why": null, "left": [],
        "recycled": 0, "not_cleared": false, "seen": false,
    });
    let mut whole = base;
    for (k, v) in o.as_object().unwrap() {
        whole[k] = v.clone();
    }
    s["move_result"] = whole;
    view(&s, &drives(root)).ended.expect("it ended")
}

fn model(s: &Value) -> panel::Model {
    let i = Inputs {
        status: s.clone(),
        drives: drives(OLD),
        attention: json!({"items": []}),
        activity: json!([]),
        latest: json!([]),
        trash: json!([]),
    };
    panel::model(&i, &Clock::default(), &Filter::default())
}

#[test]
fn copying_has_a_bar_with_sizes_and_percent() {
    let m = moving(&status(going("copying", false)));
    assert_eq!(m.title, "Moving the Arborclone folder");
    assert_eq!(m.line, "3.1 GB of 12.4 GB copied");
    assert_eq!(m.percent, Some(25));
    assert!(m.can_cancel);
    let m = moving(&status(going("checking", false)));
    assert_eq!(m.line, "Checking the copies");
    assert!(m.percent.is_some() && m.can_cancel);
}

#[test]
fn the_switch_has_its_own_line_and_no_cancel() {
    for same_disk in [false, true] {
        let m = moving(&status(going("switching", same_disk)));
        assert_eq!(m.title, "Moving the Arborclone folder");
        assert_eq!(m.line, "Switching to the new folder. This can take a minute.");
        assert_eq!(m.percent, None, "nothing is counted then");
        assert!(!m.can_cancel);
    }
}

#[test]
fn waiting_says_what_is_really_under_way() {
    let up = |n| transfer(1, n, "upload", 41, 612 << 20);
    let down = |n| transfer(2, n, "download", 5, 0);
    for (t, title) in [
        (vec![up("a.mp4")], "Waiting for 1 upload to finish"),
        (vec![down("a.m4b"), down("b.m4b")], "Waiting for 2 downloads to finish"),
        (
            vec![up("a.mp4"), up("b.mp4"), down("c.m4b")],
            "Waiting for 3 uploads and downloads to finish",
        ),
    ] {
        let mut s = status(going("waiting", false));
        s["transfers"] = json!(t);
        let m = moving(&s);
        assert_eq!(m.title, title);
        assert_eq!(m.rows.len(), t.len());
        assert_eq!(m.waiting_for, t.len());
    }
    let mut s = status(going("waiting", false));
    s["transfers"] = json!([up("Lake house.mp4"), down("Dune.m4b")]);
    let r = moving(&s).rows;
    assert_eq!(
        (r[0].name.as_str(), r[0].meta.as_str()),
        ("Lake house.mp4", "OneDrive \u{b7} 41% of 612 MB")
    );
    assert_eq!((r[0].chip.as_str(), r[0].kind, r[0].mark), ("MP4", "video", "up"));
    // Its size is not known yet.
    assert_eq!(
        (r[1].meta.as_str(), r[1].mark),
        ("Google Drive \u{b7} Audiobooks", "down")
    );
}

#[test]
fn waiting_for_nothing_that_can_be_named_is_getting_ready() {
    let m = moving(&status(going("waiting", false)));
    assert_eq!(m.title, "Moving the Arborclone folder");
    assert_eq!((m.line.as_str(), m.percent, m.waiting_for), ("Getting ready", None, 0));
}

#[test]
fn many_transfers_are_three_rows_and_a_number() {
    let mut s = status(going("waiting", false));
    s["transfers"] = (0..9)
        .map(|n| transfer(1, &format!("{n}.txt"), "upload", 1, 100))
        .collect();
    let m = moving(&s);
    assert_eq!((m.rows.len(), m.more, m.waiting_for), (3, 6, 9));
}

#[test]
fn an_open_file_is_named_with_its_drive() {
    let mut g = going("open", false);
    g["files"] = json!([format!(r"{OLD}\Audiobooks\Money\Recital budget.xlsx")]);
    let m = moving(&status(g.clone()));
    assert_eq!(m.title, "A file is open in another program");
    assert_eq!(m.rows.len(), 1);
    assert_eq!(m.rows[0].name, "Recital budget.xlsx");
    assert_eq!(m.rows[0].meta, "Google Drive \u{b7} Audiobooks");
    assert_eq!(m.rows[0].mark, "attention");
    // Beside the drives.
    g["files"] = json!([format!(r"{OLD}\my notes.txt")]);
    assert_eq!(moving(&status(g.clone())).rows[0].meta, "Arborclone folder");
    assert_eq!(m.ask, "Save and close it, then try again.");
    // Never open when it is looked at, and never the same twice.
    g["changing"] = json!(true);
    let c = moving(&status(g.clone()));
    assert_eq!(c.title, "A file keeps changing");
    assert_eq!(
        c.ask,
        "Another program keeps saving to it. Close that program, then try again."
    );
    assert_eq!(c.rows.len(), 1);
    g["changing"] = json!(false);
    // Windows does not say which.
    g["files"] = json!([]);
    let m = moving(&status(g));
    assert!(m.rows.is_empty());
    assert_eq!(m.title, "Something in the folder is open in another program");
    // Several: how many, and the first ones.
    let mut g = going("open", false);
    g["files"] = (0..5).map(|n| json!(format!(r"{OLD}\{n}.txt"))).collect();
    let m = moving(&status(g));
    assert_eq!(m.title, "5 files are open in another program");
    assert_eq!(m.ask, "Save and close them, then try again.");
    assert_eq!((m.rows.len(), m.more, m.waiting_for), (3, 2, 0));
}

#[test]
fn how_it_ended() {
    let e = ended(json!({"ok": true}));
    assert!(e.ok && e.syncing && !e.seen);
    assert_eq!(e.old_copies, Some("deleted"));
    assert_eq!((e.to.as_str(), e.from.as_str()), (NEW, OLD));
    // The words "were deleted" only when that is what happened.
    assert_eq!(ended(json!({"ok": true, "same_disk": true})).old_copies, None);
    assert_eq!(ended(json!({"ok": true, "recycled": 2})).old_copies, Some("removed"));
    assert_eq!(ended(json!({"ok": true, "not_cleared": true})).old_copies, None);
    let e = ended(json!({"ok": false, "why": "D: was disconnected while files were being copied."}));
    assert_eq!(
        e.why.as_deref(),
        Some("D: was disconnected while files were being copied.")
    );
    assert!(!e.ok);
    assert_eq!(e.old_copies, None);
}

#[test]
fn files_left_behind_say_the_true_reason() {
    let left = |list: &[(&str, &str)]| {
        let l: Vec<Value> = list.iter().map(|(p, w)| json!({"path": p, "why": w})).collect();
        ended(json!({"ok": true, "left": l}))
    };
    let e = left(&[(r"Audiobooks\a.txt", "changed"), (r"OneDrive\in\b.docx", "changed")]);
    assert_eq!(e.old_copies, None);
    assert_eq!(
        e.left_line,
        "2 files were left in the old folder, because they changed after they were copied:"
    );
    assert_eq!(e.left[0].name, "a.txt");
    assert_eq!(e.left[0].meta, "Google Drive \u{b7} Audiobooks");
    assert_eq!(
        (e.left[1].name.as_str(), e.left[1].meta.as_str()),
        ("b.docx", "OneDrive")
    );
    assert!(e.left.iter().all(|r| r.mark == "attention"), "the amber mark");
    let one = |w| left(&[(r"OneDrive\a.txt", w)]).left_line;
    assert_eq!(
        one("changed"),
        "1 file was left in the old folder, because it changed after it was copied:"
    );
    assert_eq!(
        one("recycle"),
        "1 file was left in the old folder, because the Recycle Bin could not take it:"
    );
    assert_eq!(
        one("new"),
        "1 file was left in the old folder, because it was added after the others were copied:"
    );
    assert_eq!(
        one("delete"),
        "1 file was left in the old folder, because it could not be deleted:"
    );
    // Several reasons: each file has its own.
    let e = left(&[(r"OneDrive\a.txt", "changed"), (r"OneDrive\b.txt", "recycle")]);
    assert_eq!(e.left_line, "2 files were left in the old folder:");
    assert_eq!(e.left[0].meta, "OneDrive \u{b7} changed after it was copied");
    assert_eq!(e.left[1].meta, "OneDrive \u{b7} the Recycle Bin could not take it");
    // Three, then a number.
    let many: Vec<(&str, &str)> = vec![(r"OneDrive\a.txt", "changed"); 8];
    let e = left(&many);
    assert_eq!((e.left.len(), e.more, e.count), (3, 5, 8));
}

#[test]
fn syncing_has_started_again_only_where_something_syncs() {
    let mut s = status(Value::Null);
    s["move_result"] = json!({"id": "7", "ok": true, "from": OLD, "to": NEW, "same_disk": true, "left": []});
    let mut d = drives(NEW);
    d[0]["paused"] = json!(true);
    assert!(view(&s, &d).ended.unwrap().syncing);
    d[1]["state"] = json!("disconnected");
    assert!(
        !view(&s, &d).ended.unwrap().syncing,
        "one is paused, the other disconnected"
    );
}

#[test]
fn the_panels_footer_shows_the_move() {
    let mut s = status(going("copying", false));
    let m = model(&s);
    assert_eq!(m.footer.text, "Moving the Arborclone folder");
    assert_eq!(m.footer.tone, "info");
    assert_eq!(m.footer.figure.as_deref(), Some("3.1 of 12.4 GB"));
    assert_eq!(m.footer.bar, Some(25));
    assert_eq!(m.footer.button, None, "no Pause all during a move");
    assert_eq!(m.footer.percent, None);
    assert!(m.moving.now.is_some(), "for Settings");
    // Another unit: both are said.
    s["move"]["done"] = json!(612u64 << 20);
    assert_eq!(model(&s).footer.figure.as_deref(), Some("612 MB of 12.4 GB"));
    for stage in ["waiting", "switching"] {
        let f = model(&status(going(stage, false))).footer;
        assert_eq!((f.figure, f.bar, f.button), (None, None, None), "{stage}");
        assert_eq!((f.text.as_str(), f.tone), ("Moving the Arborclone folder", "info"));
    }
    // It waits for the person.
    let f = model(&status(going("open", false))).footer;
    assert_eq!((f.text.as_str(), f.tone, f.button), ("Needs attention", "warn", None));
}

#[test]
fn needs_attention_offers_to_try_again() {
    let mut i = Inputs {
        status: status(Value::Null),
        drives: drives(OLD),
        attention: json!({"items": [
            {"kind": "move", "key": "move:7", "title": "The Arborclone folder could not be moved", "text": "Why.", "to": NEW},
        ]}),
        ..Default::default()
    };
    let m = panel::model(&i, &Clock::default(), &Filter::default());
    let n = &m.notices[0];
    assert_eq!((n.tone, n.key.as_deref()), ("problem", Some("move:7")));
    assert_eq!(
        n.actions.iter().map(|a| (a.id, a.label)).collect::<Vec<_>>(),
        [("move_again", "Try again")]
    );
    i.attention = json!({"items": [
        {"kind": "move_open", "key": "move_open", "title": "a.txt is open in another program", "text": "Close it.", "files": ["a.txt"]},
    ]});
    let m = panel::model(&i, &Clock::default(), &Filter::default());
    let n = &m.notices[0];
    assert_eq!((n.tone, n.key.as_deref()), ("action", None), "it cannot be put away");
    assert_eq!(
        n.actions.iter().map(|a| (a.id, a.label)).collect::<Vec<_>>(),
        [("move_retry", "Try again"), ("move_cancel", "Cancel move")]
    );
}

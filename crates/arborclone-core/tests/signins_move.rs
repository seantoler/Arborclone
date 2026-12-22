//! The sign-ins move (D-090), on throwaway files only: the person's rclone
//! file here is always a file this test writes in its own temp folder,
//! never the real one.

use std::path::{Path, PathBuf};

use arborclone_core::db::Db;
use arborclone_core::rclone_file::RcloneFile;
use arborclone_core::signins::{is_done, move_signins, not_copied, Step, Use};
use arborclone_core::types::{Drive, DriveState};

/// The person's file. CRLF line endings, a comment and odd spacing, so that
/// any change to a byte that should be kept shows.
const PERSON: &str = "# my own rclone setup\r\n\r\n\
[made]\r\ntype = drive\r\ntoken = {\"access_token\":\"m\"}\r\n\r\n\
[madeidle]\r\ntype = onedrive\r\ntoken = {\"access_token\":\"i\"}\r\ndrive_id = x1\r\n\r\n\
[theirs]\r\ntype = dropbox\r\ntoken = {\"access_token\":\"t\"}\r\n\r\n\
[theirsbox]\r\ntype = box\r\ntoken = {\"access_token\":\"b\"}\r\n\r\n\
[madebox]\r\ntype = box\r\ntoken = {\"access_token\":\"mb\"}\r\n\r\n\
[base]\r\ntype   =   drive\r\ntoken = {\"access_token\":\"base\"}\r\n\r\n\
[wrap]\r\ntype = alias\r\nremote = base:Docs\r\n\r\n\
[unused]\r\ntype = pcloud\r\ntoken = {\"access_token\":\"u\"}\r\n\r\n\
[removed]\r\ntype = drive\r\ntoken = {\"access_token\":\"r\"}\r\n\r\n\
[madeshared]\r\ntype = drime\r\naccess_token = s\r\n\r\n\
[theirsalias]\r\ntype = alias\r\nremote = madeshared:x\r\n\r\n\
[madepre]\r\ntype = drime\r\naccess_token = p\r\n";

/// Sections Arborclone made and nothing of the person's uses: taken out.
const TAKEN_OUT: [&str; 3] = ["made", "madeidle", "madebox"];
/// What Arborclone's own file holds afterwards.
const COPIED: [&str; 8] = [
    "made",
    "madeidle",
    "theirs",
    "madebox",
    "base",
    "wrap",
    "madeshared",
    "madepre",
];

struct W {
    _tmp: arborclone_testdir::TempDir,
    dir: PathBuf,
    person: PathBuf,
    ours: PathBuf,
    db_path: PathBuf,
}

impl W {
    fn new() -> Self {
        let tmp = arborclone_testdir::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        let person_dir = dir.join("person-rclone");
        std::fs::create_dir_all(&person_dir).unwrap();
        std::fs::create_dir_all(dir.join("state")).unwrap();
        let w = W {
            person: person_dir.join("rclone.conf"),
            ours: dir.join("state").join("rclone.conf"),
            db_path: dir.join("state").join("state.db"),
            dir,
            _tmp: tmp,
        };
        std::fs::write(&w.person, PERSON).unwrap();
        let db = w.db();
        for (remote, kind, imported) in [
            ("made", "drive", false),
            ("theirs", "dropbox", true),
            ("theirsbox", "box", true),
            ("madebox", "box", false),
            ("wrap", "alias", true),
            ("madeshared", "drime", false),
            ("madepre", "drime", false),
        ] {
            let mut d = drive(remote, kind, imported);
            if remote == "madeshared" {
                d.state = DriveState::Disconnected;
            }
            db.insert_drive(&d).unwrap();
        }
        // Made by Arborclone from alpha.2 on; `madepre` was made before
        // that list existed and counts as the person's.
        db.set_setting(
            "created_remotes",
            r#"["made","madeidle","madebox","madeshared","gone"]"#,
        )
        .unwrap();
        db.set_setting("hidden_remotes", r#"["removed"]"#).unwrap();
        w
    }

    fn db(&self) -> Db {
        Db::open(&self.db_path).unwrap()
    }

    fn run(&self) -> Use {
        move_signins(&self.db(), Some(&self.person), &self.ours, &|_| {})
            .unwrap()
            .0
    }

    fn person_now(&self) -> String {
        std::fs::read_to_string(&self.person).unwrap()
    }

    /// Every file in the person's rclone folder, by name.
    fn person_dir(&self) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(self.person.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    fn backups(&self) -> Vec<PathBuf> {
        std::fs::read_dir(self.person.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.file_name().unwrap().to_string_lossy().contains("arborclone-backup"))
            .collect()
    }

    fn assert_finished(&self) {
        let want_person = RcloneFile::parse(PERSON.as_bytes())
            .unwrap()
            .without(&TAKEN_OUT.map(String::from))
            .render();
        assert_eq!(
            self.person_now(),
            want_person,
            "the person's file: only what Arborclone made is taken out"
        );
        let ours = RcloneFile::parse(&std::fs::read(&self.ours).unwrap()).unwrap();
        let src = RcloneFile::parse(PERSON.as_bytes()).unwrap();
        let mut names = ours.names();
        names.sort();
        let mut want: Vec<String> = COPIED.iter().map(|s| s.to_string()).collect();
        want.sort();
        assert_eq!(
            names, want,
            "Arborclone's file holds the drives' sign-ins and what they wrap"
        );
        for n in COPIED {
            assert_eq!(ours.pairs(n), src.pairs(n), "{n} copied as it is");
        }
        let backups = self.backups();
        assert_eq!(backups.len(), 1, "one backup: {backups:?}");
        assert_eq!(
            std::fs::read_to_string(&backups[0]).unwrap(),
            PERSON,
            "the backup is the file as it was"
        );
        assert_eq!(
            self.person_dir().len(),
            2,
            "nothing else beside it: {:?}",
            self.person_dir()
        );
        let nc = not_copied(&self.db());
        assert_eq!(nc.len(), 1, "{nc:?}");
        assert_eq!((nc[0].remote.as_str(), nc[0].kind.as_str()), ("theirsbox", "box"));
        assert!(
            !std::fs::read_dir(self.ours.parent().unwrap()).unwrap().any(|e| e
                .unwrap()
                .file_name()
                .to_string_lossy()
                .contains(".arborclone-new")),
            "no half-written file left in the state folder"
        );
    }
}

fn drive(remote: &str, kind: &str, imported: bool) -> Drive {
    Drive {
        id: 0,
        remote_name: remote.into(),
        display_name: format!("{remote} drive"),
        root_path: String::new(),
        provider_type: kind.into(),
        added_at: 0,
        paused: false,
        state: DriveState::Connected,
        imported,
        hash_type: None,
        time_tolerance_ns: 1_000_000_000,
        keeps_mod_times: true,
        poll_interval_secs: 300,
        attention: None,
    }
}

#[test]
fn the_move_copies_the_drives_sign_ins_and_takes_out_only_what_arborclone_made() {
    let w = W::new();
    assert_eq!(w.run(), Use::Ours);
    w.assert_finished();
    // A second start does nothing at all.
    let person = w.person_now();
    let ours = std::fs::read(&w.ours).unwrap();
    let mtime = std::fs::metadata(&w.person).unwrap().modified().unwrap();
    assert_eq!(w.run(), Use::Ours);
    assert_eq!(w.person_now(), person);
    assert_eq!(std::fs::read(&w.ours).unwrap(), ours);
    assert_eq!(std::fs::metadata(&w.person).unwrap().modified().unwrap(), mtime);
    w.assert_finished();
}

#[test]
fn a_brought_in_alias_over_box_is_not_copied_and_names_box() {
    // The person's own alias over their own Box: copying the alias would
    // copy Box's sign-in with it, so neither is copied, and the person is
    // asked to sign in to Box (not to "alias") again.
    let w = W::new();
    let extra = "\r\n[mybox]\r\ntype = box\r\ntoken = {\"access_token\":\"x\"}\r\n\r\n[boxdocs]\r\ntype = alias\r\nremote = mybox:Docs\r\n";
    let person = format!("{PERSON}{extra}");
    std::fs::write(&w.person, &person).unwrap();
    w.db().insert_drive(&drive("boxdocs", "alias", true)).unwrap();
    assert_eq!(w.run(), Use::Ours);
    let nc = not_copied(&w.db());
    let got: Vec<(&str, &str)> = nc.iter().map(|n| (n.remote.as_str(), n.kind.as_str())).collect();
    assert_eq!(got, [("theirsbox", "box"), ("boxdocs", "box")]);
    let ours = RcloneFile::parse(&std::fs::read(&w.ours).unwrap()).unwrap();
    assert!(
        ours.section("boxdocs").is_none() && ours.section("mybox").is_none(),
        "{:?}",
        ours.names()
    );
    assert!(w.person_now().contains("[mybox]") && w.person_now().contains("[boxdocs]"));
}

#[test]
fn with_nothing_to_take_out_nothing_is_written_beside_the_persons_file() {
    let w = W::new();
    w.db().set_setting("created_remotes", "[]").unwrap();
    let before = std::fs::metadata(&w.person).unwrap().modified().unwrap();
    assert_eq!(w.run(), Use::Ours);
    assert_eq!(w.person_now(), PERSON);
    assert_eq!(std::fs::metadata(&w.person).unwrap().modified().unwrap(), before);
    assert_eq!(w.person_dir(), ["rclone.conf"], "no backup when nothing is taken out");
    let ours = RcloneFile::parse(&std::fs::read(&w.ours).unwrap()).unwrap();
    assert!(ours.section("made").is_some(), "the drives' sign-ins are still copied");
}

#[test]
fn a_sign_in_the_person_changed_meanwhile_is_not_taken_out() {
    let w = W::new();
    // Between the copy and the taking out, the person's own rclone renews
    // `made` (as a token refresh rewrites the file).
    let changed = PERSON.replace("\"access_token\":\"m\"", "\"access_token\":\"m2\"");
    let p = w.person.clone();
    let hook = move |s: Step| {
        if s == Step::Copied {
            std::fs::write(&p, &changed).unwrap();
        }
    };
    assert_eq!(
        move_signins(&w.db(), Some(&w.person), &w.ours, &hook).unwrap().0,
        Use::Ours
    );
    let after = RcloneFile::parse(w.person_now().as_bytes()).unwrap();
    assert!(after.section("made").is_some(), "changed since the copy: kept");
    assert!(after.section("madeidle").is_none() && after.section("madebox").is_none());
    assert!(after.value("made", "token").unwrap().contains("m2"));
}

#[test]
fn a_write_to_the_persons_file_during_the_taking_out_holds_it_back_until_the_next_start() {
    let w = W::new();
    let p = w.person.clone();
    let appended = format!("{PERSON}\r\n[new]\r\ntype = alias\r\nremote = C:\\n\r\n");
    let a2 = appended.clone();
    let hook = move |s: Step| {
        if s == Step::PersonWritten {
            std::fs::write(&p, &a2).unwrap();
        }
    };
    assert_eq!(
        move_signins(&w.db(), Some(&w.person), &w.ours, &hook).unwrap().0,
        Use::Ours
    );
    assert_eq!(w.person_now(), appended, "the person's write is never overwritten");
    assert_eq!(
        w.person_dir().len(),
        2,
        "the half-written copy is gone: {:?}",
        w.person_dir()
    );
    // The next start finishes the taking out, keeping the new section.
    assert_eq!(w.run(), Use::Ours);
    let after = RcloneFile::parse(w.person_now().as_bytes()).unwrap();
    assert!(after.section("new").is_some());
    for n in TAKEN_OUT {
        assert!(after.section(n).is_none(), "{n}");
    }
}

#[test]
fn an_encrypted_file_moves_nothing() {
    let w = W::new();
    let enc = "# Encrypted rclone configuration File\n\nRCLONE_ENCRYPT_V0:\nAAAA\n";
    std::fs::write(&w.person, enc).unwrap();
    assert_eq!(w.run(), Use::Ours);
    assert_eq!(w.person_now(), enc);
    assert_eq!(w.person_dir(), ["rclone.conf"]);
    let ours = RcloneFile::parse(&std::fs::read(&w.ours).unwrap()).unwrap();
    assert!(ours.sections.is_empty());
    let nc = not_copied(&w.db());
    assert!(
        nc.iter().any(|n| n.remote == "made" && n.reason == "encrypted"),
        "{nc:?}"
    );
}

#[test]
fn a_start_that_finds_no_persons_file_does_not_end_the_move_while_drives_need_it() {
    // A start that could not find the person's file (no RCLONE_CONFIG in a
    // developer build, `rclone config file` failing, the file gone for a
    // while) must not mark the move done while drives' sign-ins are not in
    // Arborclone's file: a later start that finds the file finishes it
    // (the round of 20 Dec found a move marked done with nothing copied).
    let w = W::new();
    assert_eq!(move_signins(&w.db(), None, &w.ours, &|_| {}).unwrap().0, Use::Ours);
    assert!(!is_done(&w.db()), "not done without the person's file");
    let hidden = w.dir.join("away.conf");
    std::fs::rename(&w.person, &hidden).unwrap();
    assert_eq!(w.run(), Use::Ours);
    assert!(!is_done(&w.db()), "not done while the file is missing");
    std::fs::rename(&hidden, &w.person).unwrap();
    assert_eq!(w.run(), Use::Ours);
    assert!(is_done(&w.db()));
    w.assert_finished();

    // Every drive's sign-in already in Arborclone's file: done.
    let w = W::new();
    let all = RcloneFile::parse(PERSON.as_bytes()).unwrap();
    std::fs::write(&w.ours, all.render()).unwrap();
    move_signins(&w.db(), None, &w.ours, &|_| {}).unwrap();
    assert!(is_done(&w.db()), "nothing left to copy");
}

#[test]
fn no_persons_file_or_the_same_file_moves_nothing() {
    let w = W::new();
    // No person's file to read (tests without RCLONE_CONFIG): nothing at all.
    assert_eq!(move_signins(&w.db(), None, &w.ours, &|_| {}).unwrap().0, Use::Ours);
    assert_eq!(w.person_now(), PERSON);
    // The same file on both sides (developer runs that point both at one
    // throwaway file): nothing is taken out of it.
    let w = W::new();
    assert_eq!(
        move_signins(&w.db(), Some(&w.person), &w.person, &|_| {}).unwrap().0,
        Use::Ours
    );
    assert_eq!(w.person_now(), PERSON);
    assert_eq!(w.person_dir(), ["rclone.conf"]);
    // No file at all where the person's would be: an empty file of ours.
    let w = W::new();
    std::fs::remove_file(&w.person).unwrap();
    assert_eq!(w.run(), Use::Ours);
    assert!(!w.person.exists(), "not created");
    assert_eq!(std::fs::read(&w.ours).unwrap(), b"");
}

#[test]
fn a_failure_leaves_the_persons_file_as_it_was_and_a_later_start_finishes() {
    let w = W::new();
    // Arborclone's file cannot be written: its folder is a file.
    let blocked = w.dir.join("blocked");
    std::fs::write(&blocked, "").unwrap();
    let ours = blocked.join("rclone.conf");
    let r = move_signins(&w.db(), Some(&w.person), &ours, &|_| {});
    assert_eq!(
        r.unwrap().0,
        Use::Person(w.person.clone()),
        "rclone carries on with the person's file"
    );
    assert_eq!(w.person_now(), PERSON);
    assert_eq!(w.person_dir(), ["rclone.conf"]);
    assert_eq!(w.run(), Use::Ours);
    w.assert_finished();
}

/// A crash or a power cut at each point of the move: the process is
/// stopped there (aborted, no clean-up of any kind). Right after, the
/// person's file is either as it was or as it ends; the next start then
/// finishes the move.
#[test]
fn the_move_survives_a_crash_at_every_point() {
    let exe = std::env::current_exe().unwrap();
    for step in Step::ALL {
        let w = W::new();
        let out = std::process::Command::new(&exe)
            .args(["--exact", "crash_child", "--nocapture", "--test-threads", "1"])
            .env(
                "SIGNINS_CRASH_CHILD",
                format!("{}|{}|{:?}", w.person.display(), w.ours.display(), step),
            )
            .env("SIGNINS_DB", &w.db_path)
            .output()
            .unwrap();
        assert!(
            !out.status.success() && String::from_utf8_lossy(&out.stderr).contains("CRASHING HERE"),
            "{step:?}: the child must stop at the point: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let finished = RcloneFile::parse(PERSON.as_bytes())
            .unwrap()
            .without(&TAKEN_OUT.map(String::from))
            .render();
        let now = w.person_now();
        assert!(
            now == PERSON || now == finished,
            "{step:?}: the person's file is half changed:\n{now}"
        );
        // The next start.
        assert_eq!(w.run(), Use::Ours, "{step:?}");
        w.assert_finished();
    }
}

/// Run only by `the_move_survives_a_crash_at_every_point`, in a process of
/// its own that it stops at the given point.
#[test]
fn crash_child() {
    let Ok(spec) = std::env::var("SIGNINS_CRASH_CHILD") else {
        return;
    };
    let mut parts = spec.split('|');
    let person = PathBuf::from(parts.next().unwrap());
    let ours = PathBuf::from(parts.next().unwrap());
    let at = parts.next().unwrap().to_string();
    let db = Db::open(Path::new(&std::env::var("SIGNINS_DB").unwrap())).unwrap();
    let hook = move |s: Step| {
        if format!("{s:?}") == at {
            eprintln!("CRASHING HERE at {s:?}");
            std::process::abort();
        }
    };
    let _ = move_signins(&db, Some(&person), &ours, &hook);
    eprintln!("the move ended without reaching {}", spec);
}

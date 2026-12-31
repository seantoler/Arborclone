//! The saved report against log lines the test machine really wrote
//! (tests/data/report-lines.txt): one line of each shape found in the logs
//! of its rounds from 9 to 23 December 2026, the oldest by Synclone
//! 0.1.0-alpha.1. Only the account's address, the services' IDs and the
//! sign-in codes in them were replaced by made-up ones of the same form.
//!
//! Every name must be gone also when the database no longer knows it: the
//! logs are older than a drive that was removed, or a file long deleted.

use std::path::Path;

use arborclone_daemon::report::Redactor;

const LINES: &str = include_str!("data/report-lines.txt");

/// The names of files and folders in the lines, and what else in them is
/// about the person: the user name, the computer's name, the address and
/// the account's ID at the service.
const PRIVATE: &[&str] = &[
    "tester",
    "SYNCLONE-VM",
    "robin.sample",
    "example.org",
    "0123456789ABCDEF",
    "Abc123Def456",
    "_retest-",
    "_synclone-test",
    "_synclone-benchmark",
    "New folder",
    "Personal Vault",
    "Pictures",
    "Getting started",
    "agent cloud-only",
    "opened.txt",
    "/a.txt",
    "/f.txt",
    "\\a.txt",
    "hamebox4",
    "made in the machine",
    "made through Microsoft",
    "New Text Document",
    "empty.txt",
    "three-megabytes",
    "synced-empty-first",
    "report final",
    "movie",
    "synced 0",
    "synced 1",
    "synced 2",
    "synced 3",
    "copy of notes",
    "notes.txt",
    "picture",
    "both changed",
    "delete me",
    "restore me",
    "from Google Drive",
    "from Drime",
    "from the cloud.txt",
    "held back",
    "look cloud only",
    "look on this device",
    "look always kept",
    "editor same size",
    "editor conflict",
    "zip one",
    "zip two",
    "compress to",
    "copied in",
    "home picture",
    "kept in the cloud",
    "replaced there",
    "replaced-on-save",
    "deleted there",
    "deleted.txt",
    "large.bin",
    "rename-state",
    "RF170772",
    ".partial",
];

/// What helps whoever reads the report, and must still be there.
const KEPT: &[&str] = &[
    "Copied (new) to: ",
    "Copied (replaced existing) to: ",
    "Moved (server-side) to: ",
    ": Deleted",
    ": Making directory",
    ": Removing failed copy",
    "operations/stat failed (500): ",
    "error listing: couldn't list files: itemNotFound: The resource could not be found.",
    "invalidRequest: invalidResourceId: ObjectHandle is Invalid",
    "accessDenied: Access denied",
    "This folder does not exist or you do not have access to it.",
    "corrupted on transfer: md5 hashes differ",
    "corrupted on transfer: quickxor hashes differ",
    "Failed to copy: failed to open source object: GetFileAttributesEx ",
    ": The system cannot find the file specified.",
    r#"rc: "operations/stat": error: "#,
    r#"rc: "operations/list": error: error in ListJSON: "#,
    "https://graph.microsoft.com/v1.0/drives/",
    "https://app.drime.cloud/api/v1/drive/file-entries",
    "couldn't fetch token: invalid_grant",
    "context canceled",
    r"%USERPROFILE%\\AppData\\Roaming\\rclone\\rclone.conf",
    r"%USERPROFILE%\AppData\Local\Arborclone\rclone.conf",
    "not found - using defaults",
    "arborclone_core::engine::sync: ",
    "changes are told by hash (hash: quickxor, keeps file times: true, time tolerance: 1000 ms)",
    "changes are told by content-name (hash: none, keeps file times: false, time tolerance: 1000 ms)",
    "changed or went away while it was being synced (Absent); looking again: ",
    "is gone, so it is too",
    "while a rename made here is under way; left to that rename",
    "is a name that is never synced; not renamed in the cloud",
    "will be tried again: ",
    "asking again in 500 ms",
    "requested by explorer.exe (process ",
    "requested by powershell.exe (process ",
    "File Explorer, for its own display of a file nobody selected",
    "emptied from the trash: deleted the file ",
    "resolved: one of its files is gone",
    "FOREIGN KEY constraint failed",
    "clean=true in_sync=false attr=0x20",
    "keep this computer awake: asked",
    "<Arborclone folder>",
    "Refresh answered after 30 s; the work goes on",
];

fn redactor(known: &[String]) -> Redactor {
    Redactor::new(
        Some(Path::new(r"C:\Users\tester")),
        Path::new(r"C:\Synclone"),
        &["google-drive".into(), "drime".into(), "onedrive2".into()],
        known,
        &[],
        [7; 16],
    )
}

/// The lines whole, as the report holds them.
fn through(mut r: Redactor, lines: &str) -> String {
    lines.lines().map(|l| r.line(l) + "\n").collect()
}

/// Every private text still in `out`, with the first line that holds it.
fn left<'a>(out: &'a str, private: &[&'a str]) -> Vec<(&'a str, &'a str)> {
    private
        .iter()
        .filter_map(|p| {
            let p_low = p.to_lowercase();
            out.lines().find(|l| l.to_lowercase().contains(&p_low)).map(|l| (*p, l))
        })
        .collect()
}

fn assert_clean(out: &str, private: &[&str]) {
    let left = left(out, private);
    assert!(
        left.is_empty(),
        "{} still in the report:\n{}",
        left.len(),
        left.iter()
            .map(|(p, l)| format!("  {p}  <=  {l}\n"))
            .collect::<String>()
    );
}

#[test]
fn real_lines_keep_no_name_when_the_database_knows_none() {
    let out = through(redactor(&[]), LINES);
    assert_clean(&out, PRIVATE);
}

#[test]
fn real_lines_keep_no_name_when_the_database_knows_them() {
    // The paths the database holds are those of the lines themselves.
    let known: Vec<String> = LINES
        .lines()
        .filter_map(|l| l.split(" INFO  : ").nth(1)?.split(": ").next().map(String::from))
        .chain(["Google Drive".into(), "Drime".into(), "OneDrive".into()])
        .collect();
    let out = through(redactor(&known), LINES);
    assert_clean(&out, PRIVATE);
}

#[test]
fn real_lines_still_say_what_happened() {
    let out = through(redactor(&[]), LINES);
    let gone: Vec<_> = KEPT.iter().filter(|k| !out.contains(**k)).collect();
    assert!(gone.is_empty(), "no longer in the report: {gone:#?}\n{out}");
}

/// The first line of the finding of 23 December: line 5 of the oldest
/// rclone.log, where rclone writes a path the way Go quotes it.
#[test]
fn the_user_name_in_doubled_backslashes() {
    let out = through(
        redactor(&[]),
        r#"2026/12/09 08:43:14 NOTICE: Config file "C:\\Users\\tester\\AppData\\Roaming\\rclone\\rclone.conf" not found - using defaults"#,
    );
    assert_eq!(
        out.trim_end(),
        r#"2026/12/09 08:43:14 NOTICE: Config file "%USERPROFILE%\\AppData\\Roaming\\rclone\\rclone.conf" not found - using defaults"#
    );
}

/// The other ways the same path or name can be written: as Rust, Go and
/// JSON quote it, inside another quoted text, as Windows' long and short
/// form, in an address, and by another program's slashes.
#[test]
fn every_way_a_path_can_be_written() {
    let head = "2026-12-23T09:00:00.000001Z  WARN arborclone_daemon: ";
    let rhead = "2026/12/23 09:00:00 ERROR : ";
    let lines = [
        format!(r#"{head}could not write (Some("C:\\Users\\tester\\Lisbon trip\\pass port.pdf")): Access is denied."#),
        format!(r#"{head}reply {{"path":"C:\\Users\\tester\\Lisbon trip\\pass port.pdf"}}"#),
        format!(r#"{head}reply "{{\"path\":\"C:\\\\Users\\\\tester\\\\Lisbon trip\\\\pass port.pdf\"}}""#),
        format!(r"{head}opening \\?\C:\Users\tester\Lisbon trip\pass port.pdf: Access is denied."),
        format!(r"{head}opening //?/C:/Users/tester/Lisbon trip/pass port.pdf: Access is denied."),
        format!(r"{head}opening c:\users\TESTER\Lisbon trip\pass port.pdf: Access is denied."),
        format!(r"{head}opening C:\Users\TESTER~1\AppData\Local\Temp\pass port.pdf: Access is denied."),
        format!(r"{head}opening C:/Users/tester/Lisbon trip/pass port.pdf: Access is denied."),
        format!(r"{head}opening D:\Lisbon trip\pass port.pdf: Access is denied."),
        format!(r"{head}opening \\nas-tester\Lisbon trip\pass port.pdf: Access is denied."),
        format!(r"{head}opening file:///C:/Users/tester/Lisbon%20trip/pass%20port.pdf failed"),
        format!(r"{head}opening /Users/tester/Lisbon trip/pass port.pdf: permission denied"),
        format!(r"{head}opening /home/tester/Lisbon trip/pass port.pdf: permission denied"),
        format!(r"{head}could not download C:\Synclone\Drime\Lisbon trip\pass port.pdf: timed out"),
        format!(r#"{head}not copied [("C:\\Synclone\\Drime\\Lisbon trip\\pass port.pdf", "x")]"#),
        format!(
            r#"{rhead}Lisbon trip/pass port.pdf: Failed to copy: Put "https://graph.microsoft.com/v1.0/drives/0123456789ABCDEF/root:/Lisbon%20trip/pass%20port.pdf:/content": EOF"#
        ),
        format!(
            r#"{rhead}Lisbon trip: error listing: Propfind "https://tester:pw@cloud.tester.example.org/remote.php/dav/files/tester/Lisbon%20trip/": 401 Unauthorized"#
        ),
        format!(r#"{rhead}rc: "Lisbon trip/pass port.pdf": error: object not found"#),
        format!(r"{rhead}Pass Port's (old, copy); 2.pdf: Failed to copy: EOF"),
        format!(r"{rhead}Lisbon trip/Pass Port's (old, copy); 2.pdf: Moved (server-side) to: Pass Port: the end"),
        r#"2026/12/23 09:00:00 DEBUG : rc: "operations/list": with parameters map[fs:drime: opt:map[recurse:false] remote:Lisbon trip/pass port]"#.to_string(),
        r#"2026/12/23 09:00:00 DEBUG : rc: "operations/list": reply map[list:[map[IsDir:false MimeType:application/pdf ModTime:2026-12-01T10:00:00Z Name:pass port.pdf Path:Lisbon trip/pass port.pdf Size:3]]]: <nil>"#.to_string(),
        r#"2026/12/23 09:00:00 DEBUG : Creating backend with remote "drime:Lisbon trip""#.to_string(),
        r#"2026/12/23 09:00:00 DEBUG : fs cache: renaming cache item "drime:Lisbon trip" to be canonical "drime:Lisbon trip""#.to_string(),
        r#"	"path": "Lisbon trip/pass port.pdf","#.to_string(),
        r#"	"path": "Lisbon trip/pass port \u0026 more.pdf","#.to_string(),
        format!(r"{head}the folder was given back to TESTER on TESTER-PC"),
        // tester is signed in under their own name.
        format!(r"{head}OneDrive is signed in to Tester Testerson"),
    ]
    .join("\n");
    let out = through(redactor(&[]), &lines);
    assert_clean(&out, &["tester", "Lisbon", "pass", "port", "old, copy", "the end"]);
    for kept in [
        "Access is denied.",
        "permission denied",
        "timed out",
        "401 Unauthorized",
        "EOF",
    ] {
        assert!(out.contains(kept), "{kept} is gone:\n{out}");
    }
}

/// A name the database knows, wherever it stands in a text: also written
/// for an address, and as part of a longer name.
#[test]
fn known_names_in_any_form() {
    let known = vec!["Müller & Söhne/Tax return.pdf".to_string(), "Geheim".to_string()];
    let head = "2026-12-23T09:00:00.000001Z  INFO arborclone_core::engine::ops: ";
    let lines = [
        format!("{head}something about Tax return.pdf went on"),
        format!("{head}something about Müller & Söhne went on"),
        format!("{head}something about M%C3%BCller%20%26%20S%C3%B6hne and Tax+return.pdf went on"),
        format!(r#"{head}something about "M\u00fcller \u0026 S\u00f6hne" went on"#),
        format!(r#"{head}something about "M\u{{fc}}ller & S\u{{f6}}hne" went on"#),
        format!("{head}something about Tax return.pdf.1a2b3c4d.partial went on"),
        format!("{head}something about Geheim, (Geheim) and Geheim.old went on"),
        format!("{head}something about Tax return (2).pdf went on"),
    ]
    .join("\n");
    let out = through(redactor(&known), &lines);
    assert_clean(&out, &["Tax", "return", "ller", "hne", "Geheim"]);
    assert_eq!(out.matches("something about ").count(), 8, "{out}");
}

/// Names that look like the messages around them: brackets, apostrophes,
/// commas, the messages' own words. In the real lines each name's place is
/// taken by one of these.
#[test]
fn awkward_names_in_the_real_lines() {
    let places = [
        "Personal Vault",
        "New folder",
        "New Text Document",
        "both changed",
        "held back",
        "look cloud only",
        "from Google Drive",
        "replaced-on-save",
        "agent cloud-only",
        "report final",
        "delete me",
    ];
    for awkward in [
        "Quibble's zebra (yonder, xylo)",
        "quibble zebra is gone and yonder to xylo",
        "Quibble [zebra] in yonder; xylo",
        "Quibble & zebra - yonder + xylo, 50% off",
        "quibble zebra not found yonder failed xylo",
        "Quibble \u{e9}t\u{e9} zebra \u{1f600} yonder xylo",
    ] {
        let mut lines = LINES.to_string();
        for p in places {
            lines = lines.replace(p, awkward);
        }
        let out = through(redactor(&[]), &lines);
        assert_clean(&out, &["quibble", "zebra", "yonder", "xylo"]);
        let whole = through(redactor(&[]), LINES);
        assert_eq!(out.lines().count(), whole.lines().count());
    }
    let out = through(
        redactor(&[]),
        "2026/12/23 09:00:00 INFO  : Quibble: zebra: yonder xylo: Copied (new) to: 1: quibble",
    );
    assert_clean(&out, &["quibble", "zebra", "yonder", "xylo"]);
}

/// What rclone 1.76.0 writes with detailed logging, for the steps
/// Arborclone asks of it: recorded on a local folder (only the folder's
/// place was replaced).
#[test]
fn rclones_detailed_lines() {
    let lines = include_str!("data/rclone-detailed-lines.txt");
    let out = through(redactor(&[]), lines);
    assert_clean(
        &out,
        &[
            "tester",
            "Lisbon",
            "trip",
            "beach",
            "old.jpg",
            "pass port",
            "port.pdf",
            "none here",
            "u1",
            "p1",
        ],
    );
    for kept in [
        "Need to transfer - File not found at Destination",
        "size = 3 OK",
        "Unchanged skipping",
        "Size and modification time the same (differ by 0s, within tolerance 100ns)",
        r#"rc: "operations/copyfile": with parameters <removed>"#,
        "Waiting for transfers to finish",
        "error in ListJSON: directory not found",
        r#"Version "v1.76.0" starting"#,
    ] {
        assert!(out.contains(kept), "{kept} is gone:\n{out}");
    }
}

/// The first reading of the logs learns names, not the messages: read
/// first or not, what happened can still be read.
#[test]
fn learning_the_names_leaves_the_messages() {
    let mut r = redactor(&[]);
    LINES.lines().for_each(|l| r.learn(l));
    let out = through(r, LINES);
    assert_clean(&out, PRIVATE);
    let gone: Vec<_> = KEPT.iter().filter(|k| !out.contains(**k)).collect();
    assert!(gone.is_empty(), "no longer in the report: {gone:#?}");
    // A name learned in one line is hidden where nothing says it is one.
    let mut r = redactor(&[]);
    r.learn("2026/12/23 09:00:00 INFO  : Lisbon trip: Making directory");
    let out = r.line("2026-12-23T09:00:00Z  INFO arborclone_daemon: about Lisbon trip and more");
    assert!(!out.contains("Lisbon") && out.ends_with(" and more"), "{out}");
}

/// What a move of the Arborclone folder writes (D-101), with names of the
/// person's own that nothing else in the logs or the database has.
#[test]
fn lines_of_a_move_keep_no_name() {
    use arborclone_core::moving::Blocked;
    let odd = std::path::PathBuf::from(r"E:\Orchard plans\Arborclone\Quince photos\Medlar, one & two.");
    let from = std::path::Path::new(r"E:\Orchard plans\Arborclone");
    let to = std::path::Path::new(r"F:\Walnut shed\Arborclone");
    let mut lines = vec![
        format!(
            "INFO arborclone_daemon::mover: moving the Arborclone folder from {} to {}",
            from.display(),
            to.display()
        ),
        format!(
            "WARN arborclone_daemon: the move from {} to {} was given up with it; what is at either place stays there",
            from.display(),
            to.display()
        ),
        format!(
            "WARN arborclone_daemon::mover: letting go of the copies in {}: Access is denied. (os error 5)",
            to.display()
        ),
        format!(
            "INFO arborclone_provider_windows::filter: refused listing {}: it is in no connected cloud drive",
            odd.display()
        ),
    ];
    for b in [
        Blocked::Open(vec![odd.clone(), odd.clone()]),
        Blocked::Unreadable(odd.clone(), "denied".into()),
        Blocked::Link(odd.clone()),
        Blocked::Encrypted(odd.clone()),
        Blocked::Taken(odd.clone()),
        Blocked::OddName(odd.clone()),
        Blocked::Twin(odd.clone()),
    ] {
        lines.push(format!(
            "WARN arborclone_daemon::mover: moving the Arborclone folder: {b}"
        ));
        lines.push(format!(
            "WARN arborclone_daemon::mover: the Arborclone folder was not moved: {b}"
        ));
    }
    let out = through(
        redactor(&[]),
        &lines
            .iter()
            .map(|l| format!("2026-12-24T23:58:45.692254Z  {l}\n"))
            .collect::<String>(),
    );
    assert_clean(&out, &["Orchard", "Quince", "Medlar", "one & two", "Walnut", "shed"]);
    for kept in [
        "given up with it",
        "most programs can't open",
        "capital letters",
        "os error 5",
    ] {
        assert!(out.contains(kept), "{kept}: {out}");
    }
}

/// The messages added since D-096, with names that no slash, ending or
/// other line gives away.
#[test]
fn lines_added_since_keep_no_name() {
    let i = "INFO arborclone_core::engine::sync: ";
    let w = "WARN arborclone_daemon: ";
    let lines = [
        "DEBUG arborclone_core::engine::lanes: upload Orchard plans waits for mkdir Quince photos (step 41)".to_string(),
        "DEBUG arborclone_core::engine::lanes: rename Orchard waits for upload waits for Quince (step 41)".to_string(),
        format!("{i}Orchard plans in Medlar shed was not in its folder yet; putting it there"),
        format!("{i}not freeing Orchard plans: the database is busy"),
        format!("{i}the rename to Orchard plans follows Quince photos, renamed to Medlar in the cloud: now to Walnut shed"),
        format!("{i}Orchard plans is not in Quince photos, renamed a moment ago; showing it as cloud-only"),
        format!("{i}Orchard plans could not be renamed to Quince photos in the cloud; showing it as cloud-only"),
        format!("{w}Medlar shed: could not look at its folder: Access is denied. (os error 5)"),
        format!("{w}Medlar shed at the start: the database is busy"),
        format!("{w}disconnecting Medlar shed: the database is busy; its records stay as they are"),
        format!("{w}disconnecting Medlar shed: the database is busy"),
        format!(r"{w}uninstall: no note in E:\Orchard plans\Walnut shed: Access is denied. (os error 5)"),
        format!(r"{w}update: E:\Orchard plans\Arborclone\rclone.exe can't be put back: Access is denied. (os error 5)"),
        format!(r"{w}E:\Orchard plans\Walnut shed stays for now: Access is denied. (os error 5)"),
        r"INFO arborclone_provider_windows::filter: refused deleting E:\Arborclone\Orchard plans\Quince".to_string(),
        r"WARN arborclone_provider_windows::filter: noting that Orchard plans\Quince photos was here: the database is busy".to_string(),
        "WARN arborclone_provider_windows::filter: noting that Quince photos was here: the database is busy".to_string(),
    ];
    // Each alone, so that no line gives away the names of another.
    let named: Vec<String> = lines
        .iter()
        .map(|l| through(redactor(&[]), &format!("2026-12-31T09:00:00.000001Z  {l}")))
        .filter(|out| {
            !left(
                out,
                &["Orchard", "plans", "Quince", "photos", "Medlar", "Walnut", "shed"],
            )
            .is_empty()
        })
        .collect();
    assert!(named.is_empty(), "names still in the report:\n{}", named.concat());
}

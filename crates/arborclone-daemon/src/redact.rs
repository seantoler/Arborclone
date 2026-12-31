//! What is private is taken out of a report's texts here (SERVICE-BATCH.md
//! 1.7, D-096; what a report holds: `report`).
//!
//! A log is written by many hands, and one name in many ways: as it is, the
//! way Go, Rust and JSON quote it (`C:\\Users\\…`, `\u00fc`), as part of an
//! address (`%20`), with either slash. And a name can be in the logs that
//! the database no longer holds. So a line is taken apart:
//!
//! 1. Where a line has a known shape (Arborclone's own messages in
//!    [`OWN`], rclone's `object: message`), what stands in a name's place is
//!    a name, whatever it looks like.
//! 2. In any other text, whatever is written like a path, an address or
//!    `sign-in:path` is one.
//! 3. Then every name known by itself, from the database or from a first
//!    reading of the logs ([`Redactor::learn`]), in every form it can be
//!    written in, and last the person's user name and the computer's name.
//!
//! In doubt more is hidden, never less.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use aho_corasick::AhoCorasick;
use arborclone_core::{APP_ID, APP_NAME, PREVIOUS_APP_NAME};
use regex::{Captures, Regex, RegexSet};
use sha2::{Digest, Sha256};

/// What a removed secret becomes.
pub const REMOVED: &str = "<removed>";
const HOME: &str = "%USERPROFILE%";

/// Names kept under the person's folder: Windows' own and Arborclone's
/// and rclone's, which say nothing about the person.
const KEPT_UNDER_HOME: &[&str] = &[
    "AppData",
    "Local",
    "LocalLow",
    "Roaming",
    "Temp",
    "Programs",
    "Microsoft",
    "Windows",
    "rclone",
    "logs",
    "Desktop",
    "Documents",
    "Downloads",
    "Pictures",
    "Music",
    "Videos",
    "OneDrive",
];

/// Names kept elsewhere on a disk, for the same reason.
const KEPT_ON_DISK: &[&str] = &[
    "Windows",
    "System32",
    "SysWOW64",
    "Program Files",
    "Program Files (x86)",
    "ProgramData",
    "Users",
    "Public",
    "home",
    "tmp",
    "pipe",
];

/// Files whose name ends a path: what follows is the message going on.
const KEPT_FILES: &[&str] = &["rclone.conf", "state.db", "rclone.exe", "folder.txt"];

/// What rclone puts in the place of an object's path in its log lines
/// (`2026/12/21 10:00:00 DEBUG : rc: ...`) that is not one.
const RCLONE_WORDS: &[&str] = &[
    "rc",
    "fs",
    "vfs",
    "webdav",
    "http",
    "serve",
    "config",
    "Config",
    "pacer",
    "union",
    "hasher",
    "accounting",
    "fs cache",
    "rclone",
    "error listing",
    "error reading source directory",
    "error reading destination directory",
    "Please go to the following link",
    "Transferred",
    "Writing sparse files",
];

/// Endings of names that are kept with a code: what kind of file it was
/// often matters, and none of these says more than that.
const KEPT_ENDINGS: &[&str] = &[
    "txt", "md", "rtf", "pdf", "doc", "docx", "docm", "dotx", "xls", "xlsx", "xlsm", "csv", "ppt", "pptx", "odt",
    "ods", "odp", "pages", "key", "one", "pst", "eml", "msg", "jpg", "jpeg", "png", "gif", "bmp", "tif", "tiff",
    "webp", "heic", "heif", "svg", "psd", "ai", "raw", "dng", "mp3", "wav", "flac", "m4a", "ogg", "aac", "mp4", "mov",
    "avi", "mkv", "webm", "m4v", "zip", "rar", "7z", "tar", "gz", "iso", "bin", "dat", "db", "log", "ini", "cfg",
    "conf", "json", "xml", "yaml", "yml", "html", "htm", "css", "js", "ts", "py", "rs", "c", "h", "cpp", "java", "sh",
    "bat", "ps1", "exe", "dll", "msi", "lnk", "url", "tmp", "bak", "part", "epub",
];

/// Servers whose name says only which service it is. Any other may be the
/// person's own.
const KNOWN_SERVERS: &[&str] = &[
    "127.0.0.1",
    "localhost",
    "graph.microsoft.com",
    "login.microsoftonline.com",
    "googleapis.com",
    "accounts.google.com",
    "drime.cloud",
    "dropboxapi.com",
    "api.box.com",
    "upload.box.com",
    "api.pcloud.com",
    "github.com",
    "api.github.com",
    "rclone.org",
];

/// Parts of a service's address that are its own, not a name in a drive.
const ADDRESS_WORDS: &[&str] = &[
    "api",
    "v1",
    "v1.0",
    "v2",
    "v3",
    "2",
    "drive",
    "drives",
    "me",
    "root",
    "items",
    "item",
    "children",
    "content",
    "createUploadSession",
    "delta",
    "copy",
    "files",
    "file",
    "folders",
    "upload",
    "uploads",
    "about",
    "changes",
    "startPageToken",
    "file-entries",
    "delete",
    "move",
    "duplicate",
    "restore",
    "search",
    "s3",
    "multipart",
    "sign-part-urls",
    "complete",
    "abort",
    "oauth2",
    "token",
    "auth",
    "repos",
    "releases",
    "tag",
    "issues",
    "blob",
    "main",
    "user",
    "space-usage",
    "remote.php",
    "dav",
    "webdav",
];

/// Arborclone's own messages that hold a name, those of earlier versions
/// too: the logs outlive an update. `{p}` a path in a drive or a drive's
/// name, `{a}` a path on the disk, `{r}` a `sign-in:folder`, `{w}` who is
/// signed in, `{q}` a list of waiting renames, `{o}` a kind of step, `{n}` a
/// number and what goes with it, `{k}` text that is no name, `{e}` any other
/// text (an error), `{app}` this app's name, now or before.
///
/// Each is one whole message; the first that fits is taken. A name can hold
/// the words of the message itself: it is then cut in the wrong place, and
/// both pieces are still hidden.
const OWN: &[&str] = &[
    "{p}: the cloud answered with an error ({e}); its folder {p} is gone, so it is too",
    "renamed here: {p} to {p} in drive {n}, before the rename of {p} to {p} ran: one rename of {p} to {p}",
    "renamed here: {p} to {p} in drive {n}",
    "renamed {p} to {p} in {p}",
    "rename to {p} waits for the rename to {p} (step {k}) to finish",
    "{o} {p} waits for {o} {p} (step {n})",
    "the rename to {p} follows {p}, renamed to {p} in the cloud: now to {p}",
    "{p} is not in {p}, renamed a moment ago; showing it as cloud-only",
    "{p} could not be renamed to {p} in the cloud; showing it as cloud-only",
    "{p} in {p} was not in its folder yet; putting it there",
    "noting that {p} was here: {e}",
    "rename {p} to {p} in {p}: not in the cloud yet; uploading {p} (renames waiting: {q})",
    "rename {p} to {p} in {p}: {p} is a name that is never synced; not renamed in the cloud",
    "rename {p} to {p} in {p}: {p} is now a different cloud item; {p} is uploaded as a new file",
    "rename {p} to {p} in {p}: {p} was never in the cloud; {p} is uploaded",
    "rename {p} to {p} in {p}: {p} is not the cloud item at {p}; {p} is uploaded as a new file",
    "rename {p} to {p} in {p}: {p} already exists in the cloud; not renamed there",
    "rename {p} to {p} in {p}: {p} was deleted in the cloud; {p} is uploaded as a new file",
    "rename {p} to {p} in {p}: the record was no longer at {p} when the cloud answered",
    "emptied from the trash: deleted the file {p} from the cloud ({p})",
    "emptied from the trash: deleted the folder {p} from the cloud ({p})",
    "conflict at {p}: here {n} bytes (time {k}), in the cloud {k}; this computer's version is kept as {p}",
    "conflict at {p} resolved: one of its files is gone",
    "{p} is listed as {p} while a rename made here is under way; left to that rename",
    "{p} is not listed while a rename made here is under way; left to that rename",
    "{p} is gone and {p} is the same file: a rename",
    "{p} is gone and {p} is of its size and time, but {k}",
    "{p} in {p} changed or went away while it was being synced ({k}); looking again: {e}",
    "{p} in {p} was freed and is a file again whose content is not the cloud's; {k}",
    "{p} in {p}: touched, {k}",
    "{p} in {p}: the cloud reports a new time {k}",
    "{p} in {p}: its digest was not kept: {e}",
    "{p} is a conflict copy made here; the cloud has {k}",
    "not replacing {p}: {e}",
    "not freeing {p}: {e}",
    "{p} is not marked as freed: {e}",
    "{p} changed before it could be marked synced ({k})",
    "{p} is busy, retrying: {e}",
    "{p} converted: {k}",
    "set_state downloaded {p}: clean={k}",
    "op {n} {o} on {p} deferred: {e}",
    "{o} {p} is gone from this computer and from the cloud; its failed step is cleared",
    "{o} {p} will be tried again: {e}",
    "{o} {p} failed: {e}",
    "{p}: the cloud does not know the folder {p} goes in yet ({e}); asking again in {k}",
    "{p}: could not list {p}, passed over until it changes: {e}",
    "{p}: could not list {p}, skipped at every check from now on: {e}",
    "{p}: could not list {p}, skipped this time: {e}",
    "{p}: could not list {p}, skipped: {e}",
    "{p}: {p} is still closed to {app}; not listed",
    "{p}: {p} is gone in the cloud: {e}",
    "{p}: {n} file(s) or folder(s) cannot be read now and are left as they are, {p} for one",
    "{p}: {n} cloud-only item(s) in {p} were never put in the folder; putting them there",
    "placeholders in {p}: {e}",
    "{p} is signed in to {w}",
    "{p}: could not ask which account it is signed in to{e}",
    "{p}: the cloud shows nothing at all, where it held {k}",
    "{p}: the service is limiting requests; {k}",
    "{p}: {k} refuses the account for now; waiting and asking again: {e}",
    "{p}: {k} answers again after {n} min; syncing again",
    "{p} ({k}): changes are told by {k}",
    "{p}: {r} is gone; holding the drive",
    "{p}: {r} is back; syncing again",
    "{p} did not say which content a file holds ({e}); comparing content instead for a while",
    "not importing {k}: its files are already synced by {p}",
    "checking open folders of {p}: {e}",
    "checking {p} for changes: {e}",
    "disconnected {p}: kept {n} file(s), removed {k}",
    "disconnecting {p}: left {a} as it was: {e}",
    "disconnecting {p}: {e}; its records stay as they are",
    "disconnecting {p}: {e}",
    "{p}: could not look at its folder: {e}",
    "{p} at the start: {e}",
    "downloading {a} ({n} bytes): requested by {k}",
    "not downloading {a} ({n} bytes): requested by {k}",
    "waiting for the download of {a} ({n} bytes): requested by {k}",
    "could not download {a}: {e}",
    "a request for part of {a} ended: {e}",
    "not serving {a}: {k}",
    "recording the download of {a}: {e}",
    "not yet dropping the part of {a} downloaded: {e}",
    "part of {a} stays downloaded: {k}",
    "{a}: the download ended partway; {k}",
    "refused moving {a} to {a}",
    "refused listing {a}: it is in no connected cloud drive",
    "refused deleting {a}",
    "listing {a}: {e}",
    "not marking {a} as not synced: {e}",
    "registered the {app} folder {a} ({k})",
    "the {app} folder will be {a}",
    "the {app} folder is missing ({a}): everything waits until it is back",
    "the {app} folder is not at {a}: everything waits until it is back",
    "the {app} folder was given up; {n} drive(s) disconnected, starting with {a}",
    // A move of the folder (D-101).
    "moving the {app} folder from {a} to {a}",
    "the {app} folder was moved to {a}; {n} file(s) stayed in the old one",
    "moving the {app} folder: {p} was renamed or moved here, and the cloud doesn't have that yet. Let syncing finish first.",
    "the {app} folder was not moved: {p} was renamed or moved here, and the cloud doesn't have that yet. Let syncing finish first.",
    "moving the {app} folder: {a} is open in another program. Close it, then try again.",
    "the {app} folder was not moved: {a} is open in another program. Close it, then try again.",
    "moving the {app} folder: {a} can't be read.",
    "the {app} folder was not moved: {a} can't be read.",
    "moving the {app} folder: {a} is a link to another place. Take it out of the folder first.",
    "the {app} folder was not moved: {a} is a link to another place. Take it out of the folder first.",
    "moving the {app} folder: {a} is encrypted by Windows, and its copy would not be. Take it out of the folder first.",
    "the {app} folder was not moved: {a} is encrypted by Windows, and its copy would not be. Take it out of the folder first.",
    "moving the {app} folder: There is already something at {a}.",
    "the {app} folder was not moved: There is already something at {a}.",
    "moving the {app} folder: {a} can't be reached.",
    "the {app} folder was not moved: {a} can't be reached.",
    "moving the {app} folder: {a} changed while it was copied",
    "moving the {app} folder: the copy of {a} is not the same as the file",
    "moving the {app} folder: the copy of {a} has another size or time",
    "{a} holds something new and stays",
    "moving the {app} folder: {a} has a name that most programs can't open. Take it out of the folder first.",
    "the {app} folder was not moved: {a} has a name that most programs can't open. Take it out of the folder first.",
    "moving the {app} folder: {a} has the same name as something beside it, except for capital letters. Rename one of them first.",
    "the {app} folder was not moved: {a} has the same name as something beside it, except for capital letters. Rename one of them first.",
    "the move from {a} to {a} was given up with it; what is at either place stays there",
    "letting go of the copies in {a}: {e}",
    "{a} is missing in the new folder; copied again",
    "the Recycle Bin did not take a file of the old folder: {a} is still there",
    "making {a} private: {e}",
    "looking through {p}: {e}",
    "{n} cloud-only item(s) of {p} are not back yet: {e}",
    "the mark of {p}: {e}",
    "{p} could not be put back as a cloud-only item; the next look at the cloud brings it",
    "first run: waiting for the {app} folder to be chosen before connecting anything ({a} suggested)",
    "released an {app} folder left registered by an earlier install: {a} ({k})",
    "uninstall: releasing {a} ({k})",
    "uninstall: no note in {a}: {e}",
    "update: {a} can't be put back: {e}",
    "{a} stays for now: {e}",
    "uninstall: released {a}: {k}",
    "sign-in for {k}: drive {n} of {n}: {p}, ID {k}",
    // Last: short, and so the easiest to fit by chance.
    "{p} shows {r}",
];

/// The kinds of steps ({o}).
const STEPS: &str =
    "reconcile|hydrate|upload|download|move|movedout|list|pin|unpin|recover|copyin|delete|mkdir|rename|free|restore";

/// What stands for a hidden text while a line is worked on: these around a
/// number (private use: no text means anything by them).
const OPEN: char = '\u{E000}';
const CLOSE: char = '\u{E001}';

/// Something already hidden: what it was, and what the report shows.
struct Hidden {
    was: String,
    shown: String,
}

/// The names known by themselves, each in the forms it can be written in.
struct Known {
    search: AhoCorasick,
    /// For each form: its name, and whether capitals must agree.
    forms: Vec<(String, usize, bool)>,
    names: Vec<String>,
}

pub struct Redactor {
    key: [u8; 16],
    root: Vec<String>,
    home: Vec<String>,
    /// Where a path on a disk can start.
    disk: Regex,
    sign_ins: Vec<String>,
    remotes: Option<Regex>,
    names: HashSet<String>,
    known: Option<Known>,
    learning: bool,
    accounts: Vec<String>,
    addresses: Vec<String>,
    people: Vec<(Regex, &'static str)>,
    named: HashMap<String, String>,
    hidden: Vec<Hidden>,
    own: Vec<(Regex, Vec<char>)>,
    own_set: RegexSet,
    p: Patterns,
}

/// The fixed patterns.
struct Patterns {
    ansi: Regex,
    own_head: Regex,
    rclone_head: Regex,
    tokens: Vec<(Regex, &'static str)>,
    /// Long opaque strings, removed once the paths are coded.
    opaque: Regex,
    email: Regex,
    url: Regex,
    json_field: Regex,
    doing: Regex,
    about: Regex,
    curly: Regex,
    quoted_root: Regex,
    named_quoted: Regex,
    double_quoted: Regex,
    rclone_fs: Regex,
    rclone_rc: Regex,
    rclone_root: Regex,
    rclone_said: Regex,
    rclone_to: Regex,
    quoted_step: Regex,
    after_path: Regex,
    separators: Regex,
    unicode: Regex,
    mark: Regex,
}

fn re(s: &str) -> Regex {
    Regex::new(s).expect("a fixed pattern")
}

impl Patterns {
    fn new() -> Self {
        Self {
            ansi: re("\u{1b}\\[[0-9;]*[A-Za-z]"),
            own_head: re(r"^\d{4}-\d\d-\d\dT[0-9:.]+Z?\s+(?:TRACE|DEBUG|INFO|WARN|ERROR)\s+[A-Za-z0-9_:]+: "),
            rclone_head: re(
                r"^\d{4}/\d\d/\d\d \d\d:\d\d:\d\d (?:DEBUG|INFO|NOTICE|ERROR|WARNING|CRITICAL|ALERT|EMERGENCY)\s*:\s",
            ),
            tokens: vec![
                (re(r"(?i)\b(Bearer|Basic)\s+[A-Za-z0-9._~+/=|-]+"), "$1 <removed>"),
                // "access_token":"…", refresh_token=…, password = …
                (
                    re(
                        r#"(?i)((?:access|refresh|id)_token|token|client_secret|password|pass|api_?key|secret|authorization)(\\?"?\s*[:=]\s*\\?"?)([^"\\\s,}&<]+)"#,
                    ),
                    "$1$2<removed>",
                ),
                (
                    re(r#"(?i)(--rc-pass|--rc-user|--user|RCLONE_RC_PASS|RCLONE_RC_USER)([= ]|\\?"\s+\\?")[^\s"\\]+"#),
                    "$1$2<removed>",
                ),
            ],
            // Anything long and opaque (Drime's tokens, keys, signatures).
            opaque: re(r"[A-Za-z0-9_\-+/=|.]{40,}"),
            email: re(r"[A-Za-z0-9._%+\-]+@[A-Za-z0-9\-]+(?:\.[A-Za-z0-9\-]+)+"),
            url: re(r#"(?i)\b([a-z][a-z0-9+.-]*)://([^/\s"'<>?#\x{E000}]*)([^\s"'<>\x{E000}]*)"#),
            json_field: re(
                r#"(\\*"(?:path|name|remote|dir|file|fs|srcFs|dstFs|srcRemote|dstRemote|Path|Name)\\*"\s*:\s*)(\\*)"((?:[^"\\]|\\+[^"\\]|\\"[^,:}\]])*)"#,
            ),
            // A step that names what it works on, then what went wrong.
            doing: re(
                r"(?P<verb>(?:^|[^/\w])(?:uploading|downloading|replacing|freeing|reading|writing the downloaded|writing|opening the copied|opening|creating the placeholder for|creating|removing the empty|removing|copying|placing|looking at|looking into|marking the folder|marking|comparing|keeping|converting|renaming|moving|taking|putting|setting the pin state of|updating the placeholder for|checking whether|dropping the part of|not freeing|not replacing|open|stat|lstat|mkdir|remove|rename|CreateFile|GetFileAttributesEx|FindFirstFile) )(?P<p>[^:\x{E000}]+?)(?P<then> as synced| with the cloud| back to an ordinary file| to the (?:Windows )?Recycle Bin| in place| is open| downloaded|:\s|:$|$)",
            ),
            about: re(
                r"(?P<before>^|: |; )(?P<p>[^:;]+?)(?P<then> (?:is not in |is not found in the cloud|changed locally|was not found|already exists locally|does not exist locally|cannot be read now|has no parent|changed in the cloud))",
            ),
            curly: re("\u{201c}([^\u{201d}]+)\u{201d}"),
            quoted_root: re(r"\b(root|directory|folder|object|file) '([^\x{E000}]+?)'(\W|$)"),
            named_quoted: re(
                r#"\b((?:dir|directory|folder|object|file|path|name|remote|item|source|destination)(?: = | ))"([^"\x{E000}]+)""#,
            ),
            double_quoted: re(r#"(\\*)"([^"]*?)(\\*)""#),
            rclone_fs: re(r#"\b(src|dst)\((.+?)\) ""#),
            rclone_rc: re(r#"^rc: "([^"]*)"(: .*)?$"#),
            rclone_root: re(r"^([A-Za-z0-9 ]+ root) '(.*?)'(: .*)?$"),
            // How rclone's messages about an object start: a name can hold
            // a ": " itself.
            rclone_said: re(
                r": (?:Copied|Moved|Renamed|Linked|Updated|Deleted|Making directory|Removing|Removed|Failed|Multi-thread|Skipped|Unchanged|Couldn't|Can't|Not |Need to|Size|Sizes|Modification|Src |Dst |Received|Reading|Writing|Open|open|error|corrupted|multi-thread|multi_thread|Starting|Uploading|Sending|md5|sha1|quickxor|hash|Object|Directory|Updating|Set |renamed|size = |Waiting for|Destination|Source|Duplicate|Excluded|Low level|Reopening|Server|Sync)",
            ),
            rclone_to: re(
                r"^((?:Multi-thread )?(?:Copied|Moved|Renamed|Linked|Updated|Moving|Copying|Renaming|renamed|copied|moved)(?: \([^)]*\))* to:? )(.+)$",
            ),
            quoted_step: re(r#""(\d+) (.+?) ([a-z]+) (\d+)""#),
            // What can only be the message going on after a path.
            after_path: re(
                r"^(?: \((?:\d+ (?:bytes|file|character|item)|process \d|default|backup|not in the cloud|kept after|os error)| -> |; its folder | is denied| was not found| is not found)",
            ),
            separators: re(r"(?:[\\/]|%5[Cc]|%2[Ff])+"),
            unicode: re(r"\\+u(?:\{([0-9a-fA-F]{1,6})\}|([0-9a-fA-F]{4}))"),
            mark: re(r"\x{E000}(\d+)\x{E001}"),
        }
    }
}

impl Redactor {
    pub fn new(
        home: Option<&Path>,
        root: &Path,
        remotes: &[String],
        known_paths: &[String],
        accounts: &[String],
        key: [u8; 16],
    ) -> Self {
        let p = Patterns::new();
        let parts = |x: &Path| -> Vec<String> {
            let s = x.display().to_string();
            let s = s.strip_prefix(r"\\?\").unwrap_or(&s);
            s.split(['\\', '/'])
                .filter(|s| !s.is_empty())
                .map(String::from)
                .collect()
        };
        let (root, home) = (parts(root), home.map(parts).unwrap_or_default());
        // A drive's letter, a long path's or a network path's start, the
        // folders of people on a Mac or Linux; and the two folders themselves.
        let mut starts = vec![
            r"(?:[\\/]{2,}[?.][\\/]+)?(?:\b[A-Za-z]:|\b[A-Za-z]%3[Aa])(?:[\\/]|%5[Cc]|%2[Ff])".to_string(),
            r"\\{2,}[?.]\\+".into(),
            r"\\{2,}[A-Za-z0-9][A-Za-z0-9._-]*\\".into(),
            r"/(?:Users|home)/".into(),
        ];
        for f in [&root, &home] {
            // On Windows these start with a letter, as above.
            if f.len() > 1 && !f[0].ends_with(':') {
                let any: Vec<String> = f.iter().map(|s| written(s)).collect();
                starts.push(format!("/(?i:{})", any.join(r"(?:[\\/]|%5C|%2F)+")));
            }
        }
        let disk = re(&starts.join("|"));
        let mut remotes: Vec<String> = remotes.iter().filter(|r| !r.is_empty()).cloned().collect();
        remotes.sort_by_key(|s| std::cmp::Reverse(s.len()));
        let sign_ins = remotes.clone();
        let remotes = (!remotes.is_empty()).then(|| {
            let any: Vec<String> = remotes.iter().map(|r| regex::escape(r)).collect();
            re(&format!(r"(^|[^\w-])({}):([^\s\x{{E000}}])", any.join("|")))
        });
        let mut names = HashSet::new();
        for path in known_paths {
            add_names(&mut names, path);
        }
        let mut accounts: Vec<String> = accounts.iter().filter(|a| a.len() >= 3).cloned().collect();
        accounts.sort_by_key(|s| std::cmp::Reverse(s.len()));
        let own: Vec<(String, Vec<char>)> = OWN.iter().map(|s| shape(s)).collect();
        let own_set = RegexSet::new(own.iter().map(|(s, _)| s)).expect("fixed patterns");
        let own = own.into_iter().map(|(s, k)| (re(&s), k)).collect();
        let mut r = Self {
            key,
            root,
            home,
            disk,
            sign_ins,
            remotes,
            names,
            known: None,
            learning: false,
            accounts,
            addresses: Vec::new(),
            people: Vec::new(),
            named: HashMap::new(),
            hidden: Vec::new(),
            own,
            own_set,
            p,
        };
        if let Some(user) = r.home.last().filter(|_| r.home.len() > 1).cloned() {
            r.person(&user, "<user>");
        }
        r
    }

    /// The person's user name (the folder's name is known already) and the
    /// computer's, hidden wherever they stand.
    pub fn with_people(mut self, users: &[String], computer: &str) -> Self {
        for u in users {
            self.person(u, "<user>");
        }
        self.person(computer, "<computer>");
        self
    }

    fn person(&mut self, name: &str, shown: &'static str) {
        let name = name.trim();
        // One letter names nobody, and would take every "a" with it.
        if name.chars().count() < 2 || name.eq_ignore_ascii_case(APP_NAME) {
            return;
        }
        // Two letters are also words ("al", "to"): only as written.
        let case = if name.chars().count() == 2 { "" } else { "(?i)" };
        // After \n, \r or \t in a quoted text the name follows a letter.
        self.people.push((
            re(&format!(r"{case}(^|\\[nrt]|[^\p{{L}}]){}($|[^\p{{L}}])", written(name))),
            shown,
        ));
    }

    /// Read a line for the names in it only, before any line is written:
    /// what is a name in one line is one in every other.
    pub fn learn(&mut self, l: &str) {
        self.learning = true;
        self.line(l);
        self.learning = false;
        self.known = None;
    }

    /// One name inside a drive: a code, with its ending when that is a
    /// common one.
    pub fn name(&mut self, seg: &str) -> String {
        if seg.is_empty() || seg == "." || seg == ".." || is_code(seg) {
            return seg.to_string();
        }
        if let Some(c) = self.named.get(seg) {
            return c.clone();
        }
        let mut h = Sha256::new();
        h.update(self.key);
        h.update(seg.as_bytes());
        let d = h.finalize();
        let mut code = format!("f-{:02x}{:02x}{:02x}", d[0], d[1], d[2]);
        if let Some((stem, ext)) = seg.rsplit_once('.') {
            if !stem.is_empty() && KEPT_ENDINGS.contains(&ext.to_ascii_lowercase().as_str()) {
                code.push('.');
                code.push_str(ext);
            }
        }
        self.named.insert(seg.to_string(), code.clone());
        code
    }

    /// A path inside a drive, each name coded.
    pub fn path(&mut self, p: &str) -> String {
        let mut out = String::with_capacity(p.len());
        let mut from = 0;
        let cuts: Vec<(usize, usize)> = self.p.separators.find_iter(p).map(|m| (m.start(), m.end())).collect();
        for (a, b) in cuts.into_iter().chain([(p.len(), p.len())]) {
            let seg = self.plain(&p[from..a]);
            if self.learning {
                self.learn_name(&seg);
            }
            out.push_str(&self.name(&seg));
            out.push_str(&p[a..b]);
            from = b;
        }
        out
    }

    /// A name as it is, from the ways it can be written: `%20`, `\u00fc`.
    fn plain(&self, seg: &str) -> String {
        let mut s = seg.to_string();
        if s.contains("\\u") {
            s = self
                .p
                .unicode
                .replace_all(&s, |c: &Captures| {
                    let hex = c.get(1).or(c.get(2)).map_or("", |m| m.as_str());
                    u32::from_str_radix(hex, 16)
                        .ok()
                        .and_then(char::from_u32)
                        .map(String::from)
                        .unwrap_or_else(|| c[0].to_string())
                })
                .into_owned();
        }
        percent_decoded(&s).unwrap_or(s)
    }

    /// A name found in a line. Small plain words are left out: they are
    /// hidden where a name stands, and are words everywhere else.
    fn learn_name(&mut self, seg: &str) {
        let word = seg.chars().all(|c| c.is_lowercase());
        let sign_in = self.sign_ins.iter().any(|x| x == seg);
        if seg.chars().count() >= 4 && !word && !sign_in && !is_code(seg) && !seg.contains(OPEN) {
            add_names(&mut self.names, seg);
        }
    }

    // ---------------------------------------------------------- one line

    /// One line of a log, or any other text in the report.
    pub fn line(&mut self, l: &str) -> String {
        self.hidden.clear();
        let l = l.replace([OPEN, CLOSE], "\u{FFFD}");
        let l = self.p.ansi.replace_all(&l, "").into_owned();
        // Who wrote the line and when is kept as it is.
        let own = self.p.own_head.find(&l).map(|m| m.end());
        let rclone = self.p.rclone_head.find(&l).map(|m| m.end());
        let (head, body) = l.split_at(own.or(rclone).unwrap_or(0));
        let mut s = body.to_string();
        for (re, with) in &self.p.tokens {
            s = re
                .replace_all(&s, |c: &Captures| {
                    // "couldn't fetch token: invalid_grant" is the answer.
                    if c.get(3).is_some_and(|v| v.as_str().starts_with("invalid_")) {
                        return c[0].to_string();
                    }
                    let mut out = String::new();
                    c.expand(with, &mut out);
                    out
                })
                .into_owned();
        }
        s = if rclone.is_some() {
            self.rclone(&s)
        } else {
            self.message(&s)
        };
        if !self.learning {
            s = self.known(&s);
        }
        s = self.people(&s);
        s = self.outside(&s, |r, t| r.p.opaque.replace_all(t, REMOVED).into_owned());
        format!("{head}{}", self.shown(&s))
    }

    /// Hide `was`, showing `shown`: nothing looks into it again.
    fn hide(&mut self, was: &str, shown: String) -> String {
        if was.is_empty() {
            return String::new();
        }
        self.hidden.push(Hidden {
            was: was.to_string(),
            shown,
        });
        format!("{OPEN}{}{CLOSE}", self.hidden.len() - 1)
    }

    fn unmark(&self, s: &str, f: impl Fn(&Hidden) -> &str) -> String {
        let mut s = s.to_string();
        // One thing hidden can be inside another.
        while s.contains(OPEN) {
            let next = self
                .p
                .mark
                .replace_all(&s, |c: &Captures| {
                    c[1].parse::<usize>()
                        .ok()
                        .and_then(|i| self.hidden.get(i))
                        .map(|h| f(h).to_string())
                        .unwrap_or_default()
                })
                .into_owned();
            if next == s {
                break;
            }
            s = next;
        }
        s
    }

    fn shown(&self, s: &str) -> String {
        self.unmark(s, |h| &h.shown)
    }

    fn was(&self, s: &str) -> String {
        self.unmark(s, |h| &h.was)
    }

    /// `f` on what is not hidden yet.
    fn outside(&mut self, s: &str, mut f: impl FnMut(&mut Self, &str) -> String) -> String {
        let mut out = String::with_capacity(s.len());
        let mut rest = s;
        while let Some(i) = rest.find(OPEN) {
            let j = rest[i..].find(CLOSE).map_or(rest.len(), |j| i + j + CLOSE.len_utf8());
            if i > 0 {
                out.push_str(&f(self, &rest[..i]));
            }
            out.push_str(&rest[i..j]);
            rest = &rest[j..];
        }
        if !rest.is_empty() {
            out.push_str(&f(self, rest));
        }
        out
    }

    /// What stands in a name's place: a path in a drive or on the disk.
    fn place(&mut self, s: &str) -> String {
        let was = self.was(s);
        if self.disk.find(&was).is_some_and(|m| m.start() == 0) {
            return self.on_disk(&was);
        }
        let shown = self.path(&was);
        self.hide(&was, shown)
    }

    /// `sign-in:folder/in/the/cloud`.
    fn remote_place(&mut self, s: &str) -> String {
        match s.split_once(':') {
            // Only a sign-in Arborclone knows: "Trip: day 2" is a name.
            Some((r, p)) if self.sign_ins.iter().any(|x| x == r) => format!("{r}:{}", self.place(p)),
            _ => self.place(s),
        }
    }

    // ------------------------------------------------ Arborclone's lines

    fn message(&mut self, s: &str) -> String {
        let Some(i) = self.own_set.matches(s).iter().next() else {
            return self.text(s);
        };
        let (re, kinds) = &self.own[i];
        let Some(c) = re.captures(s) else {
            return self.text(s);
        };
        let kinds = kinds.clone();
        let spans: Vec<(usize, usize)> = (1..=kinds.len())
            .map(|n| c.get(n).map_or((0, 0), |m| (m.start(), m.end())))
            .collect();
        let mut out = String::with_capacity(s.len());
        let mut from = 0;
        for (kind, (a, b)) in kinds.into_iter().zip(spans) {
            out.push_str(&s[from..a]);
            let v = &s[a..b];
            out.push_str(&match kind {
                'p' => self.place(v),
                'a' => self.on_disk(v),
                'r' => self.remote_place(v),
                'w' => self.account(v),
                'q' => self.waiting(v),
                'e' => self.text(v),
                _ => v.to_string(),
            });
            from = b;
        }
        out.push_str(&s[from..]);
        out
    }

    /// Who is signed in: an address, or the name the service has for them.
    fn account(&mut self, s: &str) -> String {
        let masked = self.addresses(s);
        if masked != s {
            return masked;
        }
        let shown = format!("<account {}>", self.name(s));
        self.hide(s, shown)
    }

    /// `["70 a/b.txt pending 0"]`.
    fn waiting(&mut self, s: &str) -> String {
        let found: Vec<[String; 5]> = self
            .p
            .quoted_step
            .captures_iter(s)
            .map(|c| [0, 1, 2, 3, 4].map(|i| c[i].to_string()))
            .collect();
        let mut s = s.to_string();
        for [whole, id, path, state, tries] in found {
            let path = self.place(&path);
            s = s.replacen(&whole, &format!("\"{id} {path} {state} {tries}\""), 1);
        }
        self.text(&s)
    }

    // -------------------------------------------------- rclone's lines

    /// `object: message`: what stands first is a name, unless it is one of
    /// rclone's own words.
    fn rclone(&mut self, s: &str) -> String {
        if let Some(c) = self.p.rclone_rc.captures(s) {
            let (what, said) = (c[1].to_string(), c.get(2).map_or("", |m| m.as_str()).to_string());
            let what = if is_rc_method(&what) { what } else { self.place(&what) };
            // What was asked and what the answer held, with detailed
            // logging: a list of names, written as Go prints its own values.
            for word in [": with parameters ", ": reply "] {
                if said.starts_with(word) {
                    return format!("rc: \"{what}\"{word}{REMOVED}");
                }
            }
            let said = self.text(&said);
            return format!("rc: \"{what}\"{said}");
        }
        if let Some(c) = self.p.rclone_root.captures(s) {
            let (kind, p, said) = (
                c[1].to_string(),
                c[2].to_string(),
                c.get(3).map_or("", |m| m.as_str()).to_string(),
            );
            let p = self.place(&p);
            return format!("{kind} '{p}'{}", self.text(&said));
        }
        let at = self.p.rclone_said.find(s).map(|m| m.start()).or_else(|| s.find(": "));
        let Some((what, said)) = at.map(|i| (&s[..i], &s[i + 2..])) else {
            return self.text(s);
        };
        // A message of rclone's own that holds a ": " later on.
        if RCLONE_WORDS.contains(&what) || what.contains(['"', '<']) {
            return self.text(s);
        }
        let what = match what.strip_prefix("Local file system at ") {
            Some(p) => format!("Local file system at {}", self.on_disk(p)),
            None => self.place(what),
        };
        if let Some(c) = self.p.rclone_to.captures(said) {
            let (how, to) = (c[1].to_string(), c[2].to_string());
            return format!("{what}: {how}{}", self.place(&to));
        }
        format!("{what}: {}", self.text(said))
    }

    // ------------------------------------------------------- any text

    fn text(&mut self, s: &str) -> String {
        let mut s = self.outside(s, Self::urls);
        s = self.outside(&s, Self::addresses);
        s = self.outside(&s, Self::json_fields);
        // "src(Google drive root 'a') …", "root 'a/b'".
        s = self.outside(&s, Self::rclone_places);
        s = self.outside(&s, Self::disk_paths);
        s = self.outside(&s, Self::remote_paths);
        s = self.outside(&s, Self::doings);
        // Whole, so that each quote is paired with its own.
        s = self.quotes(&s);
        // Names known whole before single words are looked at.
        if !self.learning {
            s = self.known(&s);
        }
        self.outside(&s, Self::words)
    }

    /// Replace each match of `re` by what `f` makes of it.
    fn each(&mut self, re: Regex, s: &str, mut f: impl FnMut(&mut Self, &Captures) -> String) -> String {
        let mut out = String::with_capacity(s.len());
        let mut from = 0;
        for c in re.captures_iter(s) {
            let m = c.get(0).expect("a match");
            out.push_str(&s[from..m.start()]);
            out.push_str(&f(self, &c));
            from = m.end();
        }
        out.push_str(&s[from..]);
        out
    }

    /// `https://server/way/to?with=values`: the service and what was asked
    /// of it are kept; IDs, names and values are not.
    fn urls(&mut self, s: &str) -> String {
        self.each(self.p.url.clone(), s, |r, c| {
            let whole = &c[0];
            // What only follows the address in the sentence.
            let tail = whole.len() - whole.trim_end_matches([':', ',', ';', ')', ']', '}', '.', '\\']).len();
            let rest = &c[3][..c[3].len().saturating_sub(tail)];
            if c[1].eq_ignore_ascii_case("file") {
                let was = &whole[..whole.len() - tail];
                let shown = r.path(rest);
                return r.hide(was, format!("file://{shown}")) + &whole[whole.len() - tail..];
            }
            let mut server = c[2].rsplit('@').next().unwrap_or("").to_string();
            if rest.is_empty() && c[3].is_empty() {
                server.truncate(server.trim_end_matches([':', ',', ';', ')', ']', '}', '.', '\\']).len());
            }
            let host = server.split(':').next().unwrap_or("").to_lowercase();
            if !KNOWN_SERVERS
                .iter()
                .any(|k| host == *k || host.ends_with(&format!(".{k}")))
            {
                server = "<server>".into();
            }
            let (way, asked) = match rest.split_once('?') {
                Some((w, a)) => (w, Some(a)),
                None => (rest, None),
            };
            let ours = host == "github.com" || host == "api.github.com";
            let way: Vec<String> = way
                .split('/')
                .map(|seg| {
                    let bare = seg.trim_end_matches(':');
                    if ours || ADDRESS_WORDS.contains(&bare) {
                        seg.to_string()
                    } else {
                        let name = r.plain(bare);
                        r.name(&name) + &seg[bare.len()..]
                    }
                })
                .collect();
            let mut shown = format!("{}://{server}{}", &c[1], way.join("/"));
            if let Some(asked) = asked {
                let values: Vec<String> = asked
                    .split('&')
                    .map(|kv| match kv.split_once('=') {
                        Some((k, v)) if v.len() <= 5 && v.chars().all(|c| c.is_ascii_digit()) => format!("{k}={v}"),
                        Some((k, _)) => format!("{k}={REMOVED}"),
                        None => REMOVED.into(),
                    })
                    .collect();
                shown = format!("{shown}?{}", values.join("&"));
            }
            let was = whole[..whole.len() - tail].to_string();
            r.hide(&was, shown) + &whole[whole.len() - tail..]
        })
    }

    fn addresses(&mut self, s: &str) -> String {
        let mut s = s.to_string();
        for i in 0..self.accounts.len() {
            let a = self.accounts[i].clone();
            if s.contains(&a) {
                let mark = self.hide(&a, format!("<account {}>", i + 1));
                s = s.replace(&a, &mark);
            }
        }
        self.each(self.p.email.clone(), &s, |r, c| {
            let a = c[0].to_lowercase();
            let n = match r.addresses.iter().position(|x| *x == a) {
                Some(n) => n,
                None => {
                    r.addresses.push(a);
                    r.addresses.len() - 1
                }
            };
            r.hide(&c[0], format!("<address {}>", n + 1))
        })
    }

    /// `"path": "a/b.txt"`.
    fn json_fields(&mut self, s: &str) -> String {
        self.each(self.p.json_field.clone(), s, |r, c| {
            let v = &c[3];
            // The quote after it can be written with the same backslashes.
            let end = v.trim_end_matches('\\').len();
            if v.is_empty() || is_rc_method(v) {
                return c[0].to_string();
            }
            format!("{}{}\"{}{}", &c[1], &c[2], r.place(&v[..end]), &v[end..])
        })
    }

    fn rclone_places(&mut self, s: &str) -> String {
        let s = self.each(self.p.rclone_fs.clone(), s, |r, c| {
            let inner = c[2].to_string();
            let inner = match inner.strip_prefix("Local file system at ") {
                Some(p) => format!("Local file system at {}", r.on_disk(p)),
                None => match inner.split_once(" root '") {
                    Some((kind, p)) => {
                        let p = r.place(p.trim_end_matches('\''));
                        format!("{kind} root '{p}'")
                    }
                    None => r.place(&inner),
                },
            };
            format!("{}({inner}) \"", &c[1])
        });
        let s = self.outside(&s, |r, t| {
            r.each(r.p.named_quoted.clone(), t, |r, c| {
                format!("{}\"{}\"", &c[1], r.remote_place(&c[2]))
            })
        });
        self.outside(&s, |r, t| {
            r.each(r.p.quoted_root.clone(), t, |r, c| {
                format!("{} '{}'{}", &c[1], r.place(&c[2]), &c[3])
            })
        })
    }

    fn disk_paths(&mut self, s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        let mut from = 0;
        while let Some(m) = self.disk.find_at(s, from) {
            let before = s[..m.start()].chars().next_back();
            // "https:/", "a/Users/": inside a longer word.
            if s[m.start()..].starts_with('/')
                && !s[m.start()..].starts_with("//")
                && before.is_some_and(|c| c.is_alphanumeric() || c == '/' || c == '.')
            {
                out.push_str(&s[from..m.end()]);
                from = m.end();
                continue;
            }
            let end = m.end() + self.path_end(&s[m.end()..], before);
            out.push_str(&s[from..m.start()]);
            let hidden = self.on_disk(&s[m.start()..end]);
            out.push_str(&hidden);
            from = end;
        }
        out.push_str(&s[from..]);
        out
    }

    /// Where a path in the middle of a text ends. Names hold spaces, commas
    /// and brackets, so none of those ends it: what follows it is then
    /// hidden with it. A quote or bracket opened before it closes it.
    fn path_end(&self, s: &str, before: Option<char>) -> usize {
        let mut open = 0i32;
        for (i, c) in s.char_indices() {
            match c {
                '"' if s[..i].ends_with('\\') => return s[..i].trim_end_matches('\\').len(),
                ':' | '"' | '*' | '<' | '>' | '|' | '\t' | '\r' | '\n' | '`' | OPEN => return i,
                '\'' if before == Some('\'') && !s[i + 1..].starts_with(char::is_alphanumeric) => return i,
                '(' | '[' | '{' => open += 1,
                ')' | ']' | '}' => {
                    open -= 1;
                    if open < 0 {
                        return i;
                    }
                }
                _ => {}
            }
            let rest = &s[i..];
            if c == ' ' || c == ';' {
                let last = s[..i].rsplit(['\\', '/']).next().unwrap_or("");
                if is_kept_file(last) || self.p.after_path.is_match(rest) {
                    return i;
                }
            } else if (c == ',' || c == '?') && is_kept_file(s[..i].rsplit(['\\', '/']).next().unwrap_or("")) {
                return i;
            }
        }
        s.len()
    }

    /// A path on the disk: the two folders by their names, Windows' own
    /// folders as they are, everything else coded.
    fn on_disk(&mut self, s: &str) -> String {
        let was = self.was(s);
        // Its names, and what stands between them, as written.
        let mut names: Vec<(String, String)> = Vec::new();
        let mut gap = String::new();
        let mut from = 0;
        let cuts: Vec<(usize, usize)> = self
            .p
            .separators
            .find_iter(&was)
            .map(|m| (m.start(), m.end()))
            .collect();
        for (a, b) in cuts.into_iter().chain([(was.len(), was.len())]) {
            if a > from {
                names.push((std::mem::take(&mut gap), self.plain(&was[from..a])));
            }
            gap.push_str(&was[a..b]);
            from = b;
        }
        // `\\?\C:\…` and `\\.\pipe\…`.
        let start = names.iter().take_while(|(_, n)| n == "?" || n == ".").count();
        let same = |folder: &[String]| {
            !folder.is_empty()
                && names.len() >= start + folder.len()
                && names[start..]
                    .iter()
                    .zip(folder)
                    .all(|((_, n), f)| n.to_lowercase() == f.to_lowercase())
        };
        let (root, home) = (same(&self.root), same(&self.home));
        let lead: String = names[..start].iter().map(|(g, n)| format!("{g}{n}")).collect();
        let mut shown = lead;
        let mut under_home = false;
        let mut i = start;
        if start > 0 {
            if let Some((g, _)) = names.get(start) {
                shown.push_str(g);
            }
        }
        if root {
            shown.push_str(&format!("<{APP_NAME} folder>"));
            i += self.root.len();
        } else if home {
            shown.push_str(HOME);
            under_home = true;
            i += self.home.len();
        }
        let first = i;
        for n in first..names.len() {
            let (g, name) = names[n].clone();
            if !(n == start && start > 0) {
                shown.push_str(&g);
            }
            let is = |list: &[&str]| list.iter().any(|k| k.eq_ignore_ascii_case(&name));
            // Another person's folder, or this one's short name (TALLER~1).
            let person = !root
                && !home
                && n > start
                && ["users", "home", "documents and settings"].contains(&names[n - 1].1.to_lowercase().as_str())
                && !["public", "default", "all users"].contains(&name.to_lowercase().as_str());
            if person {
                shown.push_str("<user>");
                under_home = true;
                continue;
            }
            let ours = [APP_NAME, APP_ID, PREVIOUS_APP_NAME]
                .iter()
                .any(|k| k.eq_ignore_ascii_case(&name) || name.eq_ignore_ascii_case(&format!("{k}.exe")));
            let kept = (n == start && name.len() == 2 && name.ends_with(':'))
                || (!root && (is(KEPT_ON_DISK) || is_kept_file(&name) || ours))
                || (under_home && is(KEPT_UNDER_HOME))
                || is_log_file(&name);
            if kept {
                shown.push_str(&name);
            } else {
                if self.learning {
                    self.learn_name(&name);
                }
                shown.push_str(&self.name(&name));
            }
        }
        shown.push_str(&gap);
        self.hide(&was, shown)
    }

    /// `sign-in:path` for the drives' sign-ins.
    fn remote_paths(&mut self, s: &str) -> String {
        let Some(re) = self.remotes.clone() else {
            return s.to_string();
        };
        let mut out = String::with_capacity(s.len());
        let mut from = 0;
        while let Some(c) = re.captures_at(s, from) {
            let at = c.get(3).expect("a character").start();
            let before = c[1].chars().next();
            let rest = &s[at..];
            let end = match before {
                Some('"') => rest
                    .find('"')
                    .map_or(rest.len(), |i| rest[..i].trim_end_matches('\\').len()),
                _ => {
                    let stop = self.path_end(rest, before);
                    [": ", "; ", " (", " -> "]
                        .iter()
                        .filter_map(|e| rest.find(e))
                        .chain([stop])
                        .min()
                        .unwrap_or(stop)
                }
            };
            out.push_str(&s[from..at]);
            if end == 0 {
                let one = rest.chars().next().map_or(1, char::len_utf8);
                out.push_str(&rest[..one]);
                from = at + one;
                continue;
            }
            out.push_str(&self.place(&rest[..end]));
            from = at + end;
        }
        out.push_str(&s[from..]);
        out
    }

    /// "uploading a/b.txt: …", "a/b.txt is not in the cloud".
    fn doings(&mut self, s: &str) -> String {
        let plain = |p: &str| {
            let first = p.split(' ').next().unwrap_or("");
            // The message's own words: "reading the database: …".
            [
                "the",
                "a",
                "an",
                "its",
                "this",
                "it",
                "object",
                "directory",
                "file",
                "data",
                "source",
                "destination",
            ]
            .contains(&first)
                && !p.contains(['/', '\\', '.'])
        };
        let s = self.each(self.p.doing.clone(), s, |r, c| {
            if plain(&c["p"]) {
                return c[0].to_string();
            }
            let p = r.place(&c["p"]);
            format!("{}{p}{}", &c["verb"], &c["then"])
        });
        self.outside(&s, |r, t| {
            r.each(r.p.about.clone(), t, |r, c| {
                if plain(&c["p"]) {
                    return c[0].to_string();
                }
                let p = r.place(&c["p"]);
                format!("{}{p}{}", &c["before"], &c["then"])
            })
        })
    }

    /// A name in quotes: “…” in Arborclone's own texts, and "…" around
    /// something that is a path.
    fn quotes(&mut self, s: &str) -> String {
        let s = self.each(self.p.curly.clone(), s, |r, c| {
            // A button's words.
            if &c[1] == "I emptied it" {
                return c[0].to_string();
            }
            format!("\u{201c}{}\u{201d}", r.place(&c[1]))
        });
        self.each(self.p.double_quoted.clone(), &s, |r, c| {
            let v = &c[2];
            let left = r.p.mark.replace_all(v, "").into_owned();
            // `backend "drime:a b"`, also for a sign-in removed since.
            let remote = left.split_once(':').is_some_and(|(k, p)| {
                !k.is_empty()
                    && !p.starts_with(' ')
                    && v.starts_with(k)
                    && k.chars().all(|c| c.is_alphanumeric() || "-_.".contains(c))
            });
            let v = if left.is_empty() || is_rc_method(&left) {
                return c[0].to_string();
            } else if remote {
                r.remote_place(v)
            } else if left.contains('/') {
                r.place(v)
            } else {
                return c[0].to_string();
            };
            format!("{}\"{v}{}\"", &c[1], &c[3])
        })
    }

    /// Words that are paths (with a slash). A path's last name may hold
    /// spaces: a path word takes the next words with it up to one that ends
    /// in a file's ending or a ":" (where a message goes on), and if there
    /// is none, up to a word that messages go on with. A word that is a
    /// file's name by its ending is hidden too.
    fn words(&mut self, s: &str) -> String {
        const GOES_ON: &[&str] = &[
            "is", "was", "are", "were", "to", "in", "on", "at", "has", "had", "and", "for", "from", "with", "went",
            "goes", "will", "failed", "not", "changed", "because", "again", "synced", "sent", "of", "by",
        ];
        // Words with the spaces before them.
        let mut parts: Vec<(String, String)> = Vec::new();
        let mut gap = String::new();
        let mut word = String::new();
        for ch in s.chars() {
            if ch.is_whitespace() {
                if !word.is_empty() {
                    parts.push((std::mem::take(&mut gap), std::mem::take(&mut word)));
                }
                gap.push(ch);
            } else {
                word.push(ch);
            }
        }
        let tail = if word.is_empty() {
            std::mem::take(&mut gap)
        } else {
            String::new()
        };
        if !word.is_empty() {
            parts.push((gap, word));
        }
        let mut out = String::with_capacity(s.len());
        let mut i = 0;
        while i < parts.len() {
            let (pre, core, post) = split_punct(&parts[i].1);
            let mut last = i;
            let is_path = pathy(&core);
            if is_path && post.is_empty() {
                let mut stop = i;
                let mut stopped = has_ending(&core);
                for (j, (_, w)) in parts.iter().enumerate().skip(i + 1) {
                    let (_, c, p) = split_punct(w);
                    if c.starts_with('<') || c.contains('/') || c.contains('\\') {
                        break;
                    }
                    if has_ending(&c) || p.starts_with(':') {
                        last = j;
                        break;
                    }
                    stopped |= GOES_ON.contains(&c.as_str());
                    if !stopped {
                        stop = j;
                    }
                }
                if last == i {
                    last = stop;
                }
            }
            out.push_str(&parts[i].0);
            if last > i {
                let mut whole = core.clone();
                for (g, w) in &parts[i + 1..=last] {
                    whole.push_str(g);
                    whole.push_str(w);
                }
                let (_, _, end) = split_punct(&parts[last].1);
                whole.truncate(whole.len() - end.len());
                out.push_str(&pre);
                out.push_str(&self.place(&whole));
                out.push_str(&end);
                i = last + 1;
                continue;
            }
            out.push_str(&pre);
            if is_path || (has_ending(&core) && !is_kept_file(&core) && !is_log_file(&core)) {
                out.push_str(&self.place(&core));
            } else {
                out.push_str(&core);
            }
            out.push_str(&post);
            i += 1;
        }
        out + &tail
    }

    // -------------------------------------------- names by themselves

    fn known(&mut self, s: &str) -> String {
        if self.known.is_none() {
            self.known = Some(Known::new(&self.names));
        }
        self.outside(s, |r, t| {
            let found = r.known.as_ref().map(|k| k.find(t)).unwrap_or_default();
            let mut out = String::with_capacity(t.len());
            let mut from = 0;
            for (a, b, name) in found {
                out.push_str(&t[from..a]);
                let shown = r.path(&name);
                out.push_str(&r.hide(&name, shown));
                from = b;
            }
            out.push_str(&t[from..]);
            out
        })
    }

    fn people(&mut self, s: &str) -> String {
        let mut s = s.to_string();
        for i in 0..self.people.len() {
            let (re, shown) = self.people[i].clone();
            // Twice: two names with one space between share it.
            for _ in 0..2 {
                s = self.outside(&s, |_, t| {
                    re.replace_all(t, |c: &Captures| format!("{}{shown}{}", &c[1], &c[2]))
                        .into_owned()
                });
            }
        }
        s
    }
}

impl Known {
    fn new(names: &HashSet<String>) -> Self {
        let mut all: Vec<String> = names.iter().cloned().collect();
        all.sort();
        let mut forms = Vec::new();
        let mut seen = HashSet::new();
        for (i, n) in all.iter().enumerate() {
            // A single word can be a word of a message too: only as it is
            // written. Anything else is a name in capitals or not.
            let as_written = n.chars().all(char::is_alphabetic);
            for f in forms_of(n) {
                if seen.insert(f.to_lowercase()) || as_written {
                    forms.push((f, i, as_written));
                }
            }
        }
        let search = AhoCorasick::builder()
            .ascii_case_insensitive(true)
            .build(forms.iter().map(|(f, _, _)| f))
            .expect("names to look for");
        Self {
            search,
            forms,
            names: all,
        }
    }

    /// Where a known name stands in `t`, the longest first where several do.
    fn find(&self, t: &str) -> Vec<(usize, usize, String)> {
        let mut found: Vec<(usize, usize, usize)> = Vec::new();
        for m in self.search.find_overlapping_iter(t) {
            let (a, b) = (m.start(), m.end());
            let (form, name, as_written) = &self.forms[m.pattern().as_usize()];
            if *as_written && &t[a..b] != form {
                continue;
            }
            // Only whole words: not "art" in "start".
            let joined = |x: Option<char>, y: Option<char>| matches!((x, y), (Some(x), Some(y)) if x.is_ascii_alphanumeric() && y.is_ascii_alphanumeric());
            if joined(t[..a].chars().next_back(), t[a..].chars().next())
                || joined(t[..b].chars().next_back(), t[b..].chars().next())
            {
                continue;
            }
            found.push((a, b, *name));
        }
        found.sort_by_key(|(a, b, _)| (*a, std::cmp::Reverse(*b)));
        let mut out: Vec<(usize, usize, String)> = Vec::new();
        for (a, b, n) in found {
            match out.last_mut() {
                // Names that overlap: both go.
                Some(last) if a < last.1 => {
                    if b > last.1 {
                        last.1 = b;
                    }
                }
                _ => out.push((a, b, self.names[n].clone())),
            }
        }
        out
    }
}

/// The names in `path`, the path whole when it holds a space, and a file's
/// name without its ending when that is not one plain word.
fn add_names(names: &mut HashSet<String>, path: &str) {
    let mut add = |n: &str| {
        let count = n.chars().count();
        if count >= 3 && !(count == 3 && n.chars().all(|c| c.is_ascii_digit())) {
            names.insert(n.to_string());
        }
    };
    for seg in path.split(['/', '\\']) {
        add(seg);
        if let Some((stem, _)) = seg.rsplit_once('.') {
            if !stem.chars().all(char::is_alphabetic) {
                add(stem);
            }
        }
    }
    if path.contains(' ') {
        add(path.trim_matches(['/', '\\']));
    }
}

/// The ways `n` can stand in a log.
fn forms_of(n: &str) -> Vec<String> {
    let mut out = vec![n.to_string()];
    let mut add = |s: String| {
        if !out.contains(&s) {
            out.push(s);
        }
    };
    let inner = |s: String| s[1..s.len() - 1].to_string();
    let hex = |keep: &str| -> String {
        n.bytes()
            .map(|b| {
                if b.is_ascii_alphanumeric() || keep.contains(b as char) {
                    (b as char).to_string()
                } else {
                    format!("%{b:02X}")
                }
            })
            .collect()
    };
    let plain = n.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    if !plain {
        // As part of an address: rclone's escaping, JavaScript's, a form's.
        add(hex("-_.~/"));
        add(hex("-_.~/$&+=:@"));
        add(hex("-_.~/!'()*"));
        add(hex("-_.~/").replace("%20", "+"));
        // As Rust, JSON and Go quote it.
        add(inner(format!("{n:?}")));
        add(inner(serde_json::Value::from(n).to_string()));
        let ascii = |rust: bool, html: bool| -> String {
            n.chars()
                .map(|c| match c {
                    c if c.is_ascii() && !(html && "&<>".contains(c)) => c.to_string(),
                    c if rust => format!("\\u{{{:x}}}", c as u32),
                    c => {
                        let mut b = [0; 2];
                        c.encode_utf16(&mut b).iter().map(|u| format!("\\u{u:04x}")).collect()
                    }
                })
                .collect()
        };
        add(ascii(true, false));
        add(ascii(false, false));
        add(ascii(false, true));
        // A character Windows does not allow, as rclone stores it there.
        add(n
            .chars()
            .map(|c| match c {
                ':' | '*' | '?' | '"' | '<' | '>' | '|' => char::from_u32(c as u32 + 0xFEE0).unwrap_or(c),
                c => c,
            })
            .collect());
    }
    out
}

/// A pattern for `s` as it is or written for an address.
fn written(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                return c.to_string();
            }
            let mut b = [0; 4];
            let hex: String = c.encode_utf8(&mut b).bytes().map(|b| format!("%{b:02X}")).collect();
            format!("(?:{}|(?i:{hex}))", regex::escape(&c.to_string()))
        })
        .collect()
}

/// One of [`OWN`] as a pattern, and what each of its groups holds.
fn shape(s: &str) -> (String, Vec<char>) {
    let mut out = String::from("(?s)^");
    let mut kinds = Vec::new();
    let mut rest = s;
    while let Some(i) = rest.find('{') {
        out.push_str(&regex::escape(&rest[..i]));
        let j = i + rest[i..].find('}').expect("a closed slot");
        let slot = &rest[i + 1..j];
        if slot == "app" {
            out.push_str(&format!("(?:{APP_NAME}|{PREVIOUS_APP_NAME})"));
        } else {
            let kind = slot.chars().next().expect("a slot's kind");
            kinds.push(kind);
            out.push_str(&match kind {
                'n' => r"(\d[^/\\:,]*?)".to_string(),
                'o' => format!("({STEPS})"),
                'a' => r"([A-Za-z]:[\\/].*?|[\\/].*?)".into(),
                'e' => "(.*?)".into(),
                _ => "(.+?)".into(),
            });
        }
        rest = &rest[j + 1..];
    }
    out.push_str(&regex::escape(rest));
    out.push('$');
    (out, kinds)
}

fn percent_decoded(s: &str) -> Option<String> {
    if !s.contains('%') {
        return None;
    }
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%')
            .then(|| s.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(v) => {
                out.push(v);
                i += 3;
            }
            None => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

/// A word that is a path inside a drive.
fn pathy(core: &str) -> bool {
    !(core.is_empty() || core.starts_with(['<', '%']) || core.contains("://") || is_rc_method(core))
        && core.contains('/')
        && !core
            .chars()
            .all(|c| c == '/' || c.is_ascii_digit() || c == ':' || c == '.')
        && !core.split('/').all(|seg| seg.is_empty() || is_code(seg))
}

/// A word's punctuation before and after it, and what is between.
fn split_punct(w: &str) -> (String, String, String) {
    const LEAD: &str = "([{\"'";
    const TRAIL: &str = ")]},;:\"'";
    let rest = w.trim_start_matches(|c| LEAD.contains(c));
    let core = rest.trim_end_matches(|c| TRAIL.contains(c));
    (
        w[..w.len() - rest.len()].to_string(),
        core.to_string(),
        rest[core.len()..].to_string(),
    )
}

/// "report.pdf", "(2).txt": a name with a file's ending.
fn has_ending(w: &str) -> bool {
    w.rsplit_once('.')
        .is_some_and(|(stem, ext)| !stem.is_empty() && KEPT_ENDINGS.contains(&ext.to_ascii_lowercase().as_str()))
}

fn is_kept_file(n: &str) -> bool {
    KEPT_FILES.iter().any(|k| k.eq_ignore_ascii_case(n)) || n.eq_ignore_ascii_case(&format!("{APP_NAME}.exe"))
}

/// The service's own log files ("daemon-2026-12-21.log").
fn is_log_file(n: &str) -> bool {
    n.strip_suffix(".log").is_some_and(|b| {
        crate::logfiles::STEMS.iter().any(|s| {
            b.strip_prefix(s)
                .is_some_and(|d| d.chars().all(|c| c == '-' || c.is_ascii_digit()))
        })
    })
}

/// An rclone rc method ("operations/list", "config/get"): kept, it says
/// what was asked.
fn is_rc_method(s: &str) -> bool {
    const GROUPS: &[&str] = &[
        "operations",
        "config",
        "core",
        "options",
        "vfs",
        "job",
        "sync",
        "rc",
        "mount",
        "backend",
        "cache",
        "fscache",
        "debug",
        "pluginsjob",
        "drime",
    ];
    // The parts of a method's name, so that a folder "sync/holiday" is not one.
    const METHODS: &[&str] = &[
        "list",
        "stat",
        "mkdir",
        "copyfile",
        "movefile",
        "deletefile",
        "purge",
        "rmdir",
        "rmdirs",
        "delete",
        "about",
        "fsinfo",
        "publiclink",
        "uploadfile",
        "copyurl",
        "hashsum",
        "hashsumfile",
        "size",
        "cleanup",
        "check",
        "settier",
        "settierfile",
        "get",
        "create",
        "update",
        "dump",
        "listremotes",
        "providers",
        "paths",
        "password",
        "setpath",
        "unlock",
        "version",
        "stats",
        "bwlimit",
        "pid",
        "memstats",
        "gc",
        "quit",
        "command",
        "group-list",
        "transferred",
        "obscure",
        "disks",
        "set",
        "blocks",
        "info",
        "local",
        "status",
        "stop",
        "stopgroup",
        "batch",
        "copy",
        "move",
        "sync",
        "bisync",
        "noop",
        "noopauth",
        "error",
        "fatal",
        "panic",
        "clear",
        "entries",
        "expire",
        "fetch",
        "forget",
        "refresh",
        "poll-interval",
        "queue",
        "queue-set-expiry",
        "file-entry",
        "stats-delete",
        "stats-reset",
        "set-block-profile-rate",
        "set-gc-percent",
        "set-mutex-profile-fraction",
        "set-soft-memory-limit",
    ];
    s.trim_matches('"')
        .split_once('/')
        .is_some_and(|(g, m)| GROUPS.contains(&g) && METHODS.contains(&m))
}

fn is_code(s: &str) -> bool {
    let base = s.split('.').next().unwrap_or("");
    base.len() == 8 && base.starts_with("f-") && base[2..].chars().all(|c| c.is_ascii_hexdigit())
}

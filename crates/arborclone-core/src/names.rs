//! Which remote names can exist locally (PLAN.md §4.7), and the name a
//! cloud item has on this computer (D-071).
//!
//! On Windows, a cloud name holding a character Windows does not allow
//! (`<>:"\|?*`, control characters, a trailing space or dot) is shown with
//! the look-alike rclone's own local backend uses on Windows: `?` as `？`,
//! `*` as `＊`, a trailing dot as `．`, and so on. The cloud name never
//! changes: the database, the engine and every call to the cloud keep it,
//! and only the provider, at the edge of the disk, maps it ([`to_local`])
//! and maps names on disk back ([`cloud_name`]). Two cloud names that would
//! have the same name here stay on the "can't sync" list.

use std::borrow::Cow;
use std::collections::HashMap;

use crate::provider::NameRules;
use crate::types::RelPath;

/// Characters Windows refuses in names, with the look-alikes rclone's local
/// backend shows them as (its `Encoding` for Windows).
const LOOK_ALIKES: &[(char, char)] = &[
    ('"', '\u{FF02}'),
    ('*', '\u{FF0A}'),
    (':', '\u{FF1A}'),
    ('<', '\u{FF1C}'),
    ('>', '\u{FF1E}'),
    ('?', '\u{FF1F}'),
    ('\\', '\u{FF3C}'),
    ('|', '\u{FF5C}'),
];
/// A trailing space and a trailing dot (rclone's RightSpace, RightPeriod).
const TRAILING_SPACE: char = '\u{2420}';
const TRAILING_DOT: char = '\u{FF0E}';
/// Control characters 1..=31 are shown as U+2401..=U+241F.
const CONTROL_PICTURES: u32 = 0x2400;

/// The name `cloud` has on this computer: itself, except on Windows where
/// what Windows refuses is shown as its look-alike.
pub fn to_local(cloud: &str, rules: NameRules) -> Cow<'_, str> {
    if !rules.windows || !cloud.chars().any(refused) && !cloud.ends_with([' ', '.']) {
        return Cow::Borrowed(cloud);
    }
    let mut out: String = cloud
        .chars()
        .map(|c| match LOOK_ALIKES.iter().find(|(a, _)| *a == c) {
            Some((_, b)) => *b,
            None if (1..32).contains(&(c as u32)) => char::from_u32(CONTROL_PICTURES + c as u32).unwrap_or(c),
            None => c,
        })
        .collect();
    match out.pop() {
        Some(' ') => out.push(TRAILING_SPACE),
        Some('.') => out.push(TRAILING_DOT),
        Some(c) => out.push(c),
        None => {}
    }
    Cow::Owned(out)
}

/// The cloud name for a name on this computer that no cloud item has yet
/// (a file made here): each look-alike becomes the character it stands for,
/// as rclone's local backend reads it.
pub fn from_local(local: &str, rules: NameRules) -> Cow<'_, str> {
    if !rules.windows || !may_be_mapped(local) {
        return Cow::Borrowed(local);
    }
    let mut out: String = local
        .chars()
        .map(|c| match LOOK_ALIKES.iter().find(|(_, b)| *b == c) {
            Some((a, _)) => *a,
            None if (CONTROL_PICTURES + 1..CONTROL_PICTURES + 32).contains(&(c as u32)) => {
                char::from_u32(c as u32 - CONTROL_PICTURES).unwrap_or(c)
            }
            None => c,
        })
        .collect();
    match out.pop() {
        Some(TRAILING_SPACE) => out.push(' '),
        Some(TRAILING_DOT) => out.push('.'),
        Some(c) => out.push(c),
        None => {}
    }
    Cow::Owned(out)
}

/// Whether a name on this computer may stand for another cloud name.
/// Names without any look-alike are their own cloud name.
pub fn may_be_mapped(local: &str) -> bool {
    local.chars().any(|c| {
        LOOK_ALIKES.iter().any(|(_, b)| *b == c)
            || (CONTROL_PICTURES + 1..CONTROL_PICTURES + 32).contains(&(c as u32))
            || c == TRAILING_SPACE
            || c == TRAILING_DOT
    })
}

/// What rclone's local backend calls the file or folder at `path` on disk,
/// to hand it a local path (D-071). On Windows it reads every name through
/// its encoding: a look-alike stands for the character (`a？` is rclone's
/// `a?`, which it stores as `a？` again), and `‛` before a look-alike keeps
/// the look-alike itself. Elsewhere names are taken as they are.
pub fn rclone_local_path(path: &str) -> String {
    if !cfg!(windows) {
        return path.to_string();
    }
    // The volume (`C:`, `\\?\C:`, `\\server\share`) is not a name.
    let (vol, rest) = split_volume(path);
    let names: Vec<String> = rest.split(['\\', '/']).map(rclone_local_name).collect();
    format!("{vol}{}", names.join("\\"))
}

fn split_volume(p: &str) -> (&str, &str) {
    let bytes = p.as_bytes();
    let unc_long = p.strip_prefix(r"\\?\").map(|r| (r"\\?\".len(), r));
    if let Some((n, r)) = unc_long {
        let rb = r.as_bytes();
        if rb.len() >= 2 && rb[1] == b':' {
            return p.split_at(n + 2);
        }
        return p.split_at(n);
    }
    if bytes.len() >= 2 && bytes[1] == b':' {
        return p.split_at(2);
    }
    ("", p)
}

fn rclone_local_name(name: &str) -> String {
    if name == "\u{FF0E}" {
        return ".".into();
    }
    if name == "\u{FF0E}\u{FF0E}" {
        return "..".into();
    }
    let chars: Vec<char> = name.chars().collect();
    let mut out = String::with_capacity(name.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let last = i + 1 == chars.len();
        let encoded = |c: char| {
            LOOK_ALIKES.iter().any(|(_, b)| *b == c)
                || c == '\u{FF0F}'
                || (CONTROL_PICTURES..CONTROL_PICTURES + 32).contains(&(c as u32))
                || c == TRAILING_SPACE
                || c == TRAILING_DOT
                || c == '\u{201B}'
        };
        if c == '\u{201B}' && i + 1 < chars.len() && encoded(chars[i + 1]) {
            out.push(chars[i + 1]);
            i += 2;
            continue;
        }
        out.push(match c {
            '\u{FF0F}' => '/',
            TRAILING_SPACE if last => ' ',
            TRAILING_DOT if last => '.',
            c if (CONTROL_PICTURES..CONTROL_PICTURES + 32).contains(&(c as u32)) => {
                char::from_u32(c as u32 - CONTROL_PICTURES).unwrap_or(c)
            }
            c => LOOK_ALIKES.iter().find(|(_, b)| *b == c).map(|(a, _)| *a).unwrap_or(c),
        });
        i += 1;
    }
    out
}

fn refused(c: char) -> bool {
    LOOK_ALIKES.iter().any(|(a, _)| *a == c) || (1..32).contains(&(c as u32))
}

/// The path `cloud` has on this computer, one name at a time.
pub fn local_path(cloud: &RelPath, rules: NameRules) -> RelPath {
    if !rules.windows || !cloud.as_str().split('/').any(|n| to_local(n, rules) != n) {
        return cloud.clone();
    }
    let names: Vec<String> = cloud
        .as_str()
        .split('/')
        .map(|n| to_local(n, rules).into_owned())
        .collect();
    RelPath::from_normalized(names.join("/"))
}

/// The cloud name of `local`, a name on this computer inside the cloud
/// folder whose items are `siblings` (their cloud names): the sibling shown
/// under that name (the same letters first, then ignoring case, as Windows
/// does), or, for a name no cloud item has, [`from_local`].
pub fn cloud_name(local: &str, rules: NameRules, siblings: &[String]) -> String {
    if !rules.windows || !may_be_mapped(local) {
        return local.to_string();
    }
    let shown = |s: &&String| to_local(s, rules) == local;
    if let Some(s) = siblings.iter().find(shown) {
        return s.clone();
    }
    let lower = local.to_lowercase();
    if let Some(s) = siblings.iter().find(|s| to_local(s, rules).to_lowercase() == lower) {
        return s.clone();
    }
    from_local(local, rules).into_owned()
}

/// The cloud path of `local`, a path on this computer; `siblings(parent)`
/// gives the cloud names of the items in the cloud folder `parent`. Asked
/// only for names that hold a look-alike.
pub fn cloud_path(local: &RelPath, rules: NameRules, mut siblings: impl FnMut(&RelPath) -> Vec<String>) -> RelPath {
    if !rules.windows || !may_be_mapped(local.as_str()) {
        return local.clone();
    }
    let mut out = RelPath::root();
    for n in local.as_str().split('/').filter(|n| !n.is_empty()) {
        let name = if may_be_mapped(n) {
            cloud_name(n, rules, &siblings(&out))
        } else {
            n.to_string()
        };
        out = RelPath::from_normalized(if out.is_root() {
            name
        } else {
            format!("{}/{name}", out.as_str())
        });
    }
    out
}

const RESERVED: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM0", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "COM¹",
    "COM²", "COM³", "LPT0", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9", "LPT¹", "LPT²",
    "LPT³",
];

/// Whether `name` is the temporary name rclone's Drime backend gives an
/// item it moves to another folder under the new name `new_name`:
/// `<new name>.<8 letters or digits>` (`random.String(8)` in its
/// `moveTo`; seen as `a.txt.yorebic6` in the round of 13 Dec, D-080).
pub fn is_drime_temporary_name(name: &str, new_name: &str) -> bool {
    name.strip_prefix(new_name)
        .and_then(|rest| rest.strip_prefix('.'))
        .is_some_and(|tail| tail.len() == 8 && tail.bytes().all(|b| b.is_ascii_alphanumeric()))
}

/// Why `name` cannot exist locally, or `None` if it can.
pub fn unsyncable_reason(name: &str, rules: NameRules) -> Option<String> {
    if name.is_empty() || name == "." || name == ".." {
        return Some("empty or reserved name".into());
    }
    if name.contains('/') || name.contains('\0') {
        return Some("name contains a path separator".into());
    }
    if name.len() > 255 {
        return Some("name is longer than 255 bytes".into());
    }
    if rules.windows {
        // What Windows refuses is shown as a look-alike (D-071): judge the
        // name it has here.
        let name = &*to_local(name, rules);
        if let Some(c) = name
            .chars()
            .find(|c| matches!(c, '<' | '>' | ':' | '"' | '\\' | '|' | '?' | '*') || (*c as u32) < 32)
        {
            return Some(format!("Windows does not allow the character {c:?} in names"));
        }
        if name.ends_with('.') || name.ends_with(' ') {
            return Some("Windows does not allow names ending in a dot or space".into());
        }
        let stem = name.split('.').next().unwrap_or("").trim_end().to_uppercase();
        if RESERVED.contains(&stem.as_str()) {
            return Some(format!("\"{stem}\" is a reserved name on Windows"));
        }
    }
    None
}

/// Names among `names` that collide case-insensitively with another one.
pub fn case_collisions<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut groups: HashMap<String, Vec<&str>> = HashMap::new();
    for n in names {
        groups.entry(n.to_lowercase()).or_default().push(n);
    }
    collided(groups)
}

/// Names among `names` that would have the same name as another one on
/// this computer: once shown with look-alikes (D-071), and, where the disk
/// ignores case, ignoring case. Each with why.
pub fn local_collisions<'a>(names: impl IntoIterator<Item = &'a str>, rules: NameRules) -> HashMap<String, String> {
    if !rules.windows && !rules.case_insensitive {
        return HashMap::new();
    }
    let mut groups: HashMap<String, Vec<&str>> = HashMap::new();
    for n in names {
        let local = to_local(n, rules);
        let key = if rules.case_insensitive {
            local.to_lowercase()
        } else {
            local.into_owned()
        };
        groups.entry(key).or_default().push(n);
    }
    let mut out = HashMap::new();
    for g in groups.into_values().filter(|g| g.len() > 1) {
        for n in &g {
            let other = g.iter().find(|o| *o != n).copied().unwrap_or_default();
            let why = if g.iter().all(|o| o.to_lowercase() == n.to_lowercase()) {
                "another item differs from this name only in letter case".to_string()
            } else {
                format!("\u{201c}{other}\u{201d} would have the same name on this computer")
            };
            out.insert(n.to_string(), why);
        }
    }
    out
}

fn collided(groups: HashMap<String, Vec<&str>>) -> Vec<String> {
    let mut out: Vec<String> = groups
        .into_values()
        .filter(|g| g.len() > 1)
        .flatten()
        .map(str::to_string)
        .collect();
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_rules() {
        let w = NameRules::WINDOWS;
        // Shown with look-alikes since D-071, so not refused.
        assert!(unsyncable_reason("a:b", w).is_none());
        assert!(unsyncable_reason("what?", w).is_none());
        assert!(unsyncable_reason("trailing.", w).is_none());
        assert!(unsyncable_reason("CON", w).is_some());
        assert!(unsyncable_reason("nul.txt", w).is_some());
        assert!(unsyncable_reason("console.txt", w).is_none());
        assert!(unsyncable_reason("ok name.txt", w).is_none());
        assert!(unsyncable_reason("a:b", NameRules::POSIX).is_none());
    }

    #[test]
    fn look_alikes_as_rclone_shows_them_on_windows() {
        let w = NameRules::WINDOWS;
        assert_eq!(to_local("what?.txt", w), "what\u{ff1f}.txt");
        assert_eq!(
            to_local("a<b>c:d\"e|f*g\\h", w),
            "a\u{ff1c}b\u{ff1e}c\u{ff1a}d\u{ff02}e\u{ff5c}f\u{ff0a}g\u{ff3c}h"
        );
        assert_eq!(to_local("bell\u{7}", w), "bell\u{2407}");
        assert_eq!(to_local("trailing. ", w), "trailing.\u{2420}");
        assert_eq!(to_local("dots..", w), "dots.\u{ff0e}");
        assert_eq!(to_local("plain.txt", w), "plain.txt");
        assert!(matches!(to_local("plain.txt", w), Cow::Borrowed(_)));
        assert_eq!(to_local("what?.txt", NameRules::POSIX), "what?.txt");
        for n in ["what?.txt", "a<b>c:d\"e|f*g", "bell\u{7}", "trailing. ", "dots.."] {
            assert_eq!(from_local(&to_local(n, w), w), n);
        }
        // Judged by the name it has here.
        assert_eq!(unsyncable_reason("what?.txt", w), None);
        assert_eq!(unsyncable_reason("trailing.", w), None);
        assert!(unsyncable_reason("CON", w).is_some());
    }

    #[test]
    fn a_name_here_is_the_cloud_item_shown_under_it() {
        let w = NameRules::WINDOWS;
        let sib = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // A real `？` in the cloud (Google allows it) stays `？`.
        assert_eq!(
            cloud_name("b\u{ff1f}.txt", w, &sib(&["b\u{ff1f}.txt"])),
            "b\u{ff1f}.txt"
        );
        assert_eq!(cloud_name("b\u{ff1f}.txt", w, &sib(&["b?.txt"])), "b?.txt");
        // Windows ignores case.
        assert_eq!(cloud_name("B\u{ff1f}.TXT", w, &sib(&["b?.txt"])), "b?.txt");
        // Not in the cloud yet: the real character.
        assert_eq!(cloud_name("new\u{ff5c}.txt", w, &[]), "new|.txt");
        assert_eq!(cloud_name("plain.txt", w, &sib(&["other"])), "plain.txt");
        let p = cloud_path(&RelPath::new("d\u{ff0a}/f\u{ff1f}").unwrap(), w, |parent| {
            if parent.is_root() {
                sib(&["d*"])
            } else {
                sib(&["f?"])
            }
        });
        assert_eq!(p.as_str(), "d*/f?");
        assert_eq!(
            local_path(&RelPath::new("d*/f?").unwrap(), w).as_str(),
            "d\u{ff0a}/f\u{ff1f}"
        );
    }

    #[test]
    fn names_that_would_be_one_name_here() {
        let w = NameRules::WINDOWS;
        let c = local_collisions(["a?.txt", "a\u{ff1f}.txt", "b.txt", "B.TXT", "c?"], w);
        assert_eq!(c.len(), 4);
        assert_eq!(
            c["a?.txt"],
            "\u{201c}a\u{ff1f}.txt\u{201d} would have the same name on this computer"
        );
        assert_eq!(c["B.TXT"], "another item differs from this name only in letter case");
        assert!(local_collisions(["a?", "a\u{ff1f}"], NameRules::POSIX).is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn rclone_reads_names_on_disk_through_its_encoding() {
        assert_eq!(
            rclone_local_path("C:\\Arborclone\\Drive\\d\u{ff0a}\\what\u{ff1f}.txt"),
            "C:\\Arborclone\\Drive\\d*\\what?.txt"
        );
        assert_eq!(rclone_local_path("b\u{201b}\u{ff1f}.txt"), "b\u{ff1f}.txt");
        assert_eq!(rclone_local_path("\\\\?\\C:\\x\u{ff0e}"), "\\\\?\\C:\\x.");
        assert_eq!(rclone_local_path(r"C:\plain\name.txt"), r"C:\plain\name.txt");
    }

    #[test]
    fn finds_case_collisions() {
        assert_eq!(case_collisions(["A.txt", "a.txt", "b"]), vec!["A.txt", "a.txt"]);
        assert!(case_collisions(["a", "b"]).is_empty());
    }

    #[test]
    fn knows_drimes_temporary_names() {
        assert!(is_drime_temporary_name("a.txt.yorebic6", "a.txt"));
        assert!(is_drime_temporary_name("out.AB12cd34", "out"));
        assert!(!is_drime_temporary_name("a.txt.yorebic", "a.txt"));
        assert!(!is_drime_temporary_name("a.txt.yorebic6x", "a.txt"));
        assert!(!is_drime_temporary_name("a.txt", "a.txt"));
        assert!(!is_drime_temporary_name("b.txt.yorebic6", "a.txt"));
        assert!(!is_drime_temporary_name("a.txt.yore-ic6", "a.txt"));
    }
}

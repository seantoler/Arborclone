//! Save a report for troubleshooting (SERVICE-BATCH.md 1.7; CLAUDE.md rule
//! 9). One zip, written where the person chooses and sent nowhere: the
//! last 3 days of logs, a summary of the database and the versions of
//! Windows, Arborclone and rclone. Never the rclone settings file, a token,
//! a key or a password.
//!
//! Redaction: the person's folder becomes `%USERPROFILE%` and the
//! Arborclone folder `<Arborclone folder>`; every file and folder name in a
//! drive becomes a short code, the same name the same code throughout the
//! report (a code is a hash of the name with a key made for this report,
//! so it cannot be looked up from outside); account names and e-mail
//! addresses become `<account N>` and `<address N>`; anything shaped like
//! a token is removed.

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use regex::Regex;
use sha2::{Digest, Sha256};

/// What a removed secret becomes.
pub const REMOVED: &str = "<removed>";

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
    "Arborclone",
    "rclone",
    "logs",
    "Desktop",
    "Documents",
    "Downloads",
    "Pictures",
    "Music",
    "Videos",
    "OneDrive",
    "rclone.conf",
    "state.db",
    "Arborclone.exe",
    "rclone.exe",
];

/// rclone's own words in the place of an object's path in its log lines
/// (`2026/12/21 10:00:00 DEBUG : rc: ...`).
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
];

pub struct Redactor {
    key: [u8; 16],
    /// The Arborclone folder and the person's folder, as written, longest
    /// first, each with its other separator.
    roots: Vec<(String, &'static str)>,
    remotes: Vec<String>,
    /// Names known to be in a drive, with a space in them (found by
    /// themselves), and every known name (found as a word).
    spaced: Vec<String>,
    segments: HashSet<String>,
    accounts: Vec<String>,
    named: HashMap<String, String>,
    tokens: Vec<(Regex, &'static str)>,
    /// Long opaque strings, removed once the paths are coded.
    opaque: Regex,
    email: Regex,
    rclone_line: Regex,
    quoted_root: Regex,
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
        let mut roots = Vec::new();
        for (p, as_) in [(Some(root), "<Arborclone folder>"), (home, "%USERPROFILE%")] {
            let Some(p) = p else { continue };
            let s = p.display().to_string();
            let s = s.trim_end_matches(['\\', '/']).to_string();
            if s.len() < 3 {
                continue;
            }
            roots.push((s.replace('/', "\\"), as_));
            roots.push((s.replace('\\', "/"), as_));
        }
        roots.sort_by_key(|(s, _)| std::cmp::Reverse(s.len()));
        let mut segments = HashSet::new();
        let mut spaced = HashSet::new();
        for p in known_paths {
            for seg in p.split(['/', '\\']).filter(|s| !s.is_empty()) {
                if seg.contains(' ') {
                    spaced.insert(seg.to_string());
                }
                segments.insert(seg.to_string());
            }
            if p.contains(' ') {
                spaced.insert(p.trim_matches('/').to_string());
            }
        }
        let mut spaced: Vec<String> = spaced.into_iter().collect();
        spaced.sort_by_key(|s| std::cmp::Reverse(s.len()));
        let mut accounts: Vec<String> = accounts.iter().filter(|a| a.len() >= 3).cloned().collect();
        accounts.sort_by_key(|s| std::cmp::Reverse(s.len()));
        let mut remotes: Vec<String> = remotes.to_vec();
        remotes.sort_by_key(|s| std::cmp::Reverse(s.len()));
        let r = |s: &str| Regex::new(s).expect("a fixed pattern");
        Self {
            key,
            roots,
            remotes,
            spaced,
            segments,
            accounts,
            named: HashMap::new(),
            tokens: vec![
                (r(r"(?i)\b(Bearer|Basic)\s+[A-Za-z0-9._~+/=|-]+"), "$1 <removed>"),
                // "access_token":"…", refresh_token=…, password = …
                (
                    r(
                        r#"(?i)((?:access|refresh|id)_token|token|client_secret|password|pass|api_?key|secret|authorization)(\\?"?\s*[:=]\s*\\?"?)([^"\\\s,}&<]+)"#,
                    ),
                    "$1$2<removed>",
                ),
                (
                    r(r"(?i)(--rc-pass|--rc-user|RCLONE_RC_PASS|RCLONE_RC_USER)([= ])\S+"),
                    "$1$2<removed>",
                ),
            ],
            // Anything long and opaque (Drime's tokens, keys, signatures).
            opaque: r(r"[A-Za-z0-9_\-+/=|.]{40,}"),
            email: r(r"[A-Za-z0-9._%+\-]+@[A-Za-z0-9\-]+(?:\.[A-Za-z0-9\-]+)+"),
            rclone_line: r(
                r"^(\d{4}/\d\d/\d\d \d\d:\d\d:\d\d (?:DEBUG|INFO|NOTICE|ERROR|WARNING|CRITICAL|ALERT|EMERGENCY)\s*:\s)(.+?)(: .*)$",
            ),
            quoted_root: r(r"(root|directory|folder|object|file) '([^']+)'"),
        }
    }

    /// One name inside a drive: a code, with its extension when it has a
    /// short one (what kind of file it was often matters).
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
            if !stem.is_empty() && (1..=5).contains(&ext.len()) && ext.chars().all(|c| c.is_ascii_alphanumeric()) {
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
        let mut seg = String::new();
        for ch in p.chars() {
            if ch == '/' || ch == '\\' {
                out.push_str(&self.name(&seg));
                seg.clear();
                out.push(ch);
            } else {
                seg.push(ch);
            }
        }
        out.push_str(&self.name(&seg));
        out
    }

    /// One line of a log, or any other text in the report.
    pub fn line(&mut self, l: &str) -> String {
        let mut s = l.to_string();
        for (re, with) in &self.tokens {
            s = re.replace_all(&s, *with).into_owned();
        }
        s = self.addresses(&s);
        // Known names with spaces first, whole, wherever they are: a path
        // rule could otherwise end inside one.
        for name in self.spaced.clone() {
            if s.contains(&name) {
                let coded = self.path(&name);
                s = s.replace(&name, &coded);
            }
        }
        s = self.under_roots(&s);
        s = self.remote_paths(&s);
        s = self.quoted(&s);
        if let Some(c) = self.rclone_line.captures(&s) {
            let what = c[2].to_string();
            let said = what.contains(['\'', '"', '<']) || RCLONE_WORDS.contains(&what.as_str());
            if !said && (!what.contains(' ') || what.contains('/')) {
                s = format!("{}{}{}", &c[1], self.path(&what), &c[3]);
            }
        }
        let s = self.opaque.replace_all(&s, REMOVED).into_owned();
        self.words(&s)
    }

    fn addresses(&mut self, s: &str) -> String {
        let mut s = s.to_string();
        for (i, a) in self.accounts.iter().enumerate() {
            if s.contains(a.as_str()) {
                s = s.replace(a.as_str(), &format!("<account {}>", i + 1));
            }
        }
        let mut seen: Vec<String> = Vec::new();
        self.email
            .replace_all(&s, |c: &regex::Captures| {
                let a = c[0].to_lowercase();
                let n = match seen.iter().position(|x| *x == a) {
                    Some(n) => n,
                    None => {
                        seen.push(a);
                        seen.len() - 1
                    }
                };
                format!("<address {}>", n + 1)
            })
            .into_owned()
    }

    /// The Arborclone folder and the person's folder, and the path after
    /// them up to where a path ends in a log line.
    fn under_roots(&mut self, s: &str) -> String {
        let mut s = s.to_string();
        for (root, as_) in self.roots.clone() {
            let mut from = 0;
            while let Some(i) = find_ci(&s[from..], &root).map(|i| i + from) {
                let after = i + root.len();
                // Only the folder itself, not one whose name starts with it.
                if s[after..]
                    .chars()
                    .next()
                    .is_some_and(|c| c != '\\' && c != '/' && !ends_path(c))
                {
                    from = after;
                    continue;
                }
                let end = after + path_end(&s[after..]);
                let rest = s[after..end].to_string();
                let coded = if as_ == "%USERPROFILE%" {
                    self.home_rest(&rest)
                } else {
                    self.path(&rest)
                };
                s.replace_range(i..end, &format!("{as_}{coded}"));
                from = i + as_.len() + coded.len();
            }
        }
        s
    }

    fn home_rest(&mut self, rest: &str) -> String {
        let mut out = String::new();
        for (n, seg) in rest.split(['\\', '/']).enumerate() {
            if n > 0 {
                out.push(if rest.contains('/') { '/' } else { '\\' });
            }
            if KEPT_UNDER_HOME.iter().any(|k| k.eq_ignore_ascii_case(seg)) || is_code(seg) {
                out.push_str(seg);
            } else if !seg.is_empty() && !seg.starts_with('<') && !seg.starts_with('%') {
                out.push_str(&self.name(seg));
            }
        }
        out
    }

    /// `remote:path` for the drives' sign-ins.
    fn remote_paths(&mut self, s: &str) -> String {
        let mut s = s.to_string();
        for r in self.remotes.clone() {
            let pat = format!("{r}:");
            let mut from = 0;
            while let Some(i) = s[from..].find(&pat).map(|i| i + from) {
                let before_ok = i == 0
                    || s[..i]
                        .chars()
                        .last()
                        .is_some_and(|c| !c.is_alphanumeric() && c != '-' && c != '_');
                let after = i + pat.len();
                if !before_ok {
                    from = after;
                    continue;
                }
                let end = after + path_end(&s[after..]);
                let rest = s[after..end].to_string();
                let coded = self.path(&rest);
                s.replace_range(after..end, &coded);
                from = after + coded.len();
            }
        }
        s
    }

    /// rclone's "root 'a/b'", "object 'c'".
    fn quoted(&mut self, s: &str) -> String {
        let caps: Vec<(String, String)> = self
            .quoted_root
            .captures_iter(s)
            .map(|c| (c[0].to_string(), format!("{} '{}'", &c[1], &c[2])))
            .collect();
        let mut s = s.to_string();
        for (whole, _) in caps {
            if let Some(c) = self.quoted_root.captures(&whole) {
                let (kind, p) = (c[1].to_string(), c[2].to_string());
                let coded = format!("{kind} '{}'", self.path(&p));
                s = s.replace(&whole, &coded);
            }
        }
        s
    }

    /// Words that are paths (with a slash) or known names. A path's last
    /// name may hold spaces: a path word takes the next words with it when
    /// one of the next few ends in a file extension or a ":" (where a
    /// message goes on), so "a/notes to self (2).txt" is coded whole.
    fn words(&mut self, s: &str) -> String {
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
        if !word.is_empty() {
            parts.push((std::mem::take(&mut gap), word));
        }
        let mut out = String::with_capacity(s.len());
        let mut i = 0;
        while i < parts.len() {
            let (pre, core, post) = split_punct(&parts[i].1);
            let pathy = self.pathy(&core);
            let mut last = i;
            if pathy && post.is_empty() {
                for (j, (_, w)) in parts.iter().enumerate().take((i + 7).min(parts.len())).skip(i + 1) {
                    let (_, c, p) = split_punct(w);
                    if c.starts_with('<') || c.contains('/') || c.contains('\\') {
                        break;
                    }
                    if has_extension(&c) || p.starts_with(':') {
                        last = j;
                        break;
                    }
                }
            }
            out.push_str(&parts[i].0);
            if last > i {
                let mut whole = core.clone();
                for (g, w) in &parts[i + 1..=last] {
                    whole.push_str(g);
                    whole.push_str(w);
                }
                let (_, _, tail) = split_punct(&parts[last].1);
                let whole = whole[..whole.len() - tail.len()].to_string();
                out.push_str(&pre);
                out.push_str(&self.path(&whole));
                out.push_str(&tail);
                i = last + 1;
                continue;
            }
            out.push_str(&pre);
            out.push_str(
                &if pathy || (core.chars().count() >= 3 && self.segments.contains(&core) && !is_code(&core)) {
                    self.path(&core)
                } else {
                    core.clone()
                },
            );
            out.push_str(&post);
            i += 1;
        }
        out
    }

    /// A word that is a path inside a drive.
    fn pathy(&self, core: &str) -> bool {
        !(core.is_empty()
            || core.starts_with('<')
            || core.starts_with('%')
            || core.contains("://")
            || is_rc_method(core))
            && core.contains('/')
            && !core
                .chars()
                .all(|c| c == '/' || c.is_ascii_digit() || c == ':' || c == '.')
            && !core.split('/').all(|seg| seg.is_empty() || is_code(seg))
    }
}

/// A word's punctuation before and after it, and what is between.
fn split_punct(w: &str) -> (String, String, String) {
    const LEAD: &str = "([{\"'";
    const TRAIL: &str = ")]},;:\"'";
    let lead = w
        .chars()
        .take_while(|c| LEAD.contains(*c))
        .map(char::len_utf8)
        .sum::<usize>();
    let rest = &w[lead..];
    let trail = rest
        .chars()
        .rev()
        .take_while(|c| TRAIL.contains(*c))
        .map(char::len_utf8)
        .sum::<usize>();
    let core = &rest[..rest.len() - trail];
    (
        w[..lead].to_string(),
        core.to_string(),
        rest[rest.len() - trail..].to_string(),
    )
}

/// "report.pdf", "(2).txt": a name that ends in a file extension.
fn has_extension(w: &str) -> bool {
    w.rsplit_once('.').is_some_and(|(stem, ext)| {
        !stem.is_empty() && (1..=5).contains(&ext.len()) && ext.chars().all(|c| c.is_ascii_alphanumeric())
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
    ];
    let s = s.trim_matches('"');
    s.split_once('/').is_some_and(|(g, m)| {
        GROUPS.contains(&g) && !m.is_empty() && m.chars().all(|c| c.is_ascii_lowercase() || c == '/' || c == '_')
    })
}

fn is_code(s: &str) -> bool {
    let base = s.split('.').next().unwrap_or("");
    base.len() == 8 && base.starts_with("f-") && base[2..].chars().all(|c| c.is_ascii_hexdigit())
}

/// Characters that end a path in a log line.
fn ends_path(c: char) -> bool {
    matches!(
        c,
        '"' | '\'' | ']' | '}' | ')' | ',' | '\t' | '\r' | '\n' | '>' | '|' | '`'
    )
}

/// Where a path that starts `s` ends: at a character above, at ": ",
/// "; ", " (" or " -> ", or at the end of the line. Names may hold spaces, so a
/// space alone does not end it; what follows in the line may then be
/// coded with it, which hides more, never less.
fn path_end(s: &str) -> usize {
    for (i, c) in s.char_indices() {
        if ends_path(c) {
            return i;
        }
        let rest = &s[i..];
        if rest.starts_with(": ") || rest.starts_with("; ") || rest.starts_with(" (") || rest.starts_with(" -> ") {
            return i;
        }
    }
    s.len()
}

fn find_ci(hay: &str, needle: &str) -> Option<usize> {
    if needle.is_empty() || hay.len() < needle.len() {
        return None;
    }
    let n = needle.to_lowercase();
    let h = hay.to_lowercase();
    // Lower-casing keeps byte offsets for the ASCII paths this matches; if
    // it changed a length, look for it as written.
    if h.len() == hay.len() && n.len() == needle.len() {
        h.find(&n)
    } else {
        hay.find(needle)
    }
}

// ------------------------------------------------------------------ zip

/// A zip file of deflated entries, each written whole (no zip64: a report
/// stays far below 4 GB).
pub struct Zip<W: Write> {
    out: W,
    at: u64,
    central: Vec<u8>,
    count: u16,
    time: (u16, u16),
}

impl<W: Write> Zip<W> {
    pub fn new(out: W) -> Self {
        use chrono::{Datelike, Timelike};
        let n = chrono::Local::now();
        let time = (
            ((n.hour() << 11) | (n.minute() << 5) | (n.second() / 2)) as u16,
            ((((n.year() - 1980).max(0) as u32) << 9) | (n.month() << 5) | n.day()) as u16,
        );
        Self {
            out,
            at: 0,
            central: Vec::new(),
            count: 0,
            time,
        }
    }

    /// Add `name` from lines that `fill` writes into the given writer.
    pub fn add(&mut self, name: &str, fill: impl FnOnce(&mut dyn Write) -> std::io::Result<()>) -> std::io::Result<()> {
        let mut crc = flate2::Crc::new();
        let mut size = 0u64;
        let mut enc = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
        {
            let mut w = Counting {
                inner: &mut enc,
                crc: &mut crc,
                size: &mut size,
            };
            fill(&mut w)?;
        }
        let data = enc.finish()?;
        let (time, date) = self.time;
        let name_b = name.as_bytes();
        let mut h = Vec::new();
        put32(&mut h, 0x0403_4b50);
        put16(&mut h, 20);
        put16(&mut h, 0x0800);
        put16(&mut h, 8);
        put16(&mut h, time);
        put16(&mut h, date);
        put32(&mut h, crc.sum());
        put32(&mut h, data.len() as u32);
        put32(&mut h, size as u32);
        put16(&mut h, name_b.len() as u16);
        put16(&mut h, 0);
        h.extend_from_slice(name_b);
        let c = &mut self.central;
        put32(c, 0x0201_4b50);
        put16(c, 20);
        put16(c, 20);
        put16(c, 0x0800);
        put16(c, 8);
        put16(c, time);
        put16(c, date);
        put32(c, crc.sum());
        put32(c, data.len() as u32);
        put32(c, size as u32);
        put16(c, name_b.len() as u16);
        put16(c, 0);
        put16(c, 0);
        put16(c, 0);
        put16(c, 0);
        put32(c, 0);
        put32(c, self.at as u32);
        c.extend_from_slice(name_b);
        self.out.write_all(&h)?;
        self.out.write_all(&data)?;
        self.at += (h.len() + data.len()) as u64;
        self.count += 1;
        Ok(())
    }

    pub fn finish(mut self) -> std::io::Result<W> {
        let mut e = Vec::new();
        put32(&mut e, 0x0605_4b50);
        put16(&mut e, 0);
        put16(&mut e, 0);
        put16(&mut e, self.count);
        put16(&mut e, self.count);
        put32(&mut e, self.central.len() as u32);
        put32(&mut e, self.at as u32);
        put16(&mut e, 0);
        self.out.write_all(&self.central)?;
        self.out.write_all(&e)?;
        self.out.flush()?;
        Ok(self.out)
    }
}

struct Counting<'a, W: Write> {
    inner: &'a mut W,
    crc: &'a mut flate2::Crc,
    size: &'a mut u64,
}

impl<W: Write> Write for Counting<'_, W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.crc.update(&buf[..n]);
        *self.size += n as u64;
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

fn put16(v: &mut Vec<u8>, x: u16) {
    v.extend_from_slice(&x.to_le_bytes());
}
fn put32(v: &mut Vec<u8>, x: u32) {
    v.extend_from_slice(&x.to_le_bytes());
}

// --------------------------------------------------------------- report

/// The log files of the last `days` days (by the date in their names, or
/// when last written for the single files of earlier versions).
pub fn recent_logs(logs: &Path, today: chrono::NaiveDate, days: i64) -> Vec<PathBuf> {
    let first = today - chrono::Duration::days(days - 1);
    let since = std::time::SystemTime::now() - std::time::Duration::from_secs(days as u64 * 24 * 60 * 60);
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(logs) else {
        return out;
    };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Some(base) = name.strip_suffix(".log") else {
            continue;
        };
        let dated = crate::logfiles::STEMS.iter().find_map(|stem| {
            let d = base.strip_prefix(stem)?.strip_prefix('-')?;
            chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()
        });
        let keep = match dated {
            Some(d) => d >= first && d <= today,
            None => {
                crate::logfiles::STEMS.contains(&base)
                    && e.metadata().and_then(|m| m.modified()).is_ok_and(|m| m >= since)
            }
        };
        if keep {
            out.push(e.path());
        }
    }
    out.sort();
    out
}

/// Copy a log through the redactor, line by line.
pub fn redact_file(r: &mut Redactor, from: &Path, to: &mut dyn Write) -> std::io::Result<()> {
    let f = std::fs::File::open(from)?;
    let mut rd = std::io::BufReader::new(f);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        if rd.read_until(b'\n', &mut buf)? == 0 {
            break;
        }
        let line = String::from_utf8_lossy(&buf);
        let line = line.trim_end_matches(['\r', '\n']);
        to.write_all(r.line(line).as_bytes())?;
        to.write_all(b"\r\n")?;
    }
    Ok(())
}

/// The Windows version, as `ver` gives it.
pub fn windows_version() -> String {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        if let Ok(o) = std::process::Command::new("cmd")
            .args(["/d", "/c", "ver"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
            if !s.is_empty() {
                return s;
            }
        }
        "Windows".into()
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("uname")
            .arg("-sr")
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_else(|_| std::env::consts::OS.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: [u8; 16] = [7; 16];

    fn redactor() -> Redactor {
        Redactor::new(
            Some(Path::new(r"C:\Users\sean.tester")),
            Path::new(r"C:\Users\sean.tester\Arborclone"),
            &["google-drive2".into(), "drime2".into()],
            &[
                "_synclone-test/run-20261221-101500".into(),
                "_synclone-test/run-20261221-101500/c6/holiday photos/picture renamed.bin".into(),
                "Taxes 2025/return.pdf".into(),
                "c6/notes to self.txt".into(),
                "Secret".into(),
            ],
            &["Sean Tester".into()],
            KEY,
        )
    }

    /// Lines in the shapes the rounds' logs have (the service's own, and
    /// rclone's), with names, paths, an address and tokens planted in them.
    const FIXTURE: &[&str] = &[
        r#"2026-12-21T10:15:02.123456Z  INFO arborclone_core::engine::ops: uploaded C:\Users\sean.tester\Arborclone\Google upgrade-check\c6\holiday photos\picture renamed.bin (12 bytes)"#,
        r#"2026-12-21T10:15:03.000001Z  INFO arborclone_core::engine::index: renamed c6/holiday photos/picture.bin to c6/holiday photos/picture renamed.bin in Google upgrade-check"#,
        r#"2026-12-21T10:15:04.000001Z  WARN arborclone_core::engine::ops: google-drive2:_synclone-test/run-20261221-101500/c6/holiday photos: the cloud answered with an error"#,
        r#"2026-12-21T10:15:05.000001Z  INFO arborclone_core::engine::account: Google upgrade-check is signed in to sean.tester@gmail.com"#,
        r#"2026-12-21T10:15:06.000001Z  INFO arborclone_core::engine::account: OneDrive is signed in to Sean Tester"#,
        r#"2026/12/21 10:15:07 INFO  : Taxes 2025/return.pdf: Copied (new)"#,
        r#"2026/12/21 10:15:08 DEBUG : Google drive root '_synclone-test/run-20261221-101500': Waiting for checks to finish"#,
        r#"2026/12/21 10:15:09 DEBUG : rc: "config/get": reply map[token:{"access_token":"ya29.a0AfH6SMBplanted","token_type":"Bearer","refresh_token":"1//0gplantedrefresh","expiry":"2026-12-21T11:15:09Z"}]"#,
        r#"2026-12-21T10:15:10.000001Z DEBUG arborclone_rclone::client: Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.planted.sig sent"#,
        r#"2026-12-21T10:15:11.000001Z DEBUG arborclone_rclone::daemon: starting rclone rcd --rc-pass s3cr3tpl4nted --rc-addr 127.0.0.1:5572"#,
        r#"2026-12-21T10:15:12.000001Z  INFO drime: token = 1234|aBcDeFgHiJkLmNoPqRsTuVwXyZ0123456789plantedDrime"#,
        r#"2026-12-21T10:15:13.000001Z  INFO arborclone_daemon: rclone settings in C:\Users\sean.tester\AppData\Local\Arborclone\rclone.conf; Secret folder synced"#,
        r#"2026-12-21T10:15:14.000001Z  INFO arborclone_core: password = hunter2planted"#,
        r#"2026-12-21T10:15:15.000001Z  INFO arborclone_core::engine::ops: renamed c6/notes to self.txt to c6/notes to self (2).txt in Google upgrade-check"#,
        r#"2026-12-21T10:15:16.000001Z  INFO arborclone_core::engine::ops: uploaded C:\Users\sean.tester\Arborclone\Google upgrade-check\Weekend in Porto\menu card.pdf (3 bytes)"#,
    ];

    const PLANTED: &[&str] = &[
        "sean.tester",
        "Sean Tester",
        "holiday photos",
        "picture renamed",
        "picture.bin",
        "run-20261221-101500",
        "_synclone-test",
        "Taxes 2025",
        "return",
        "Secret",
        "gmail",
        "ya29",
        "1//0g",
        "plantedrefresh",
        "eyJhbGci",
        "s3cr3t",
        "plantedDrime",
        "hunter2",
        "notes",
        "self",
        "Weekend",
        "Porto",
        "menu",
        "holiday",
        "photos",
        "picture",
        "Taxes",
    ];

    #[test]
    fn nothing_planted_survives() {
        let mut r = redactor();
        let out: Vec<String> = FIXTURE.iter().map(|l| r.line(l)).collect();
        let all = out.join("\n");
        for p in PLANTED {
            assert!(!all.contains(p), "{p} survived:\n{all}");
        }
        // What helps a reader is still there.
        assert!(all.contains("<Arborclone folder>\\"), "{all}");
        assert!(
            all.contains(r"%USERPROFILE%\AppData\Local\Arborclone\rclone.conf"),
            "{all}"
        );
        assert!(all.contains("Copied (new)"), "{all}");
        assert!(all.contains("<address 1>"), "{all}");
        assert!(all.contains("<account 1>"), "{all}");
        assert!(all.contains("the cloud answered with an error"), "{all}");
        assert!(all.contains("arborclone_core::engine::ops"), "{all}");
        assert!(all.contains(r#"rc: "config/get": reply"#), "{all}");
        assert!(all.contains("DEBUG : Google drive root 'f-"), "{all}");
    }

    #[test]
    fn the_same_name_gives_the_same_code_and_keeps_its_extension() {
        let mut r = redactor();
        let a = r.line(FIXTURE[0]);
        let b = r.line(FIXTURE[1]);
        let code = r.name("picture renamed.bin");
        assert!(code.starts_with("f-") && code.ends_with(".bin"), "{code}");
        assert!(a.contains(&code), "{a}");
        assert!(b.contains(&code), "{b}");
        assert_eq!(r.name("holiday photos"), r.name("holiday photos"));
        assert_ne!(r.name("holiday photos"), r.name("picture.bin"));
        // Another report's key gives other codes.
        let mut other = Redactor::new(None, Path::new(r"C:\X"), &[], &[], &[], [9; 16]);
        assert_ne!(other.name("picture renamed.bin"), code);
    }

    #[test]
    fn the_zip_reads_back() {
        let mut z = Zip::new(Vec::new());
        z.add("a.txt", |w| w.write_all(b"hello\r\n")).unwrap();
        z.add("logs/b.log", |w| w.write_all(&b"x".repeat(100_000))).unwrap();
        let bytes = z.finish().unwrap();
        let files = read_zip(&bytes);
        assert_eq!(files["a.txt"], b"hello\r\n");
        assert_eq!(files["logs/b.log"].len(), 100_000);
        assert!(bytes.len() < 2_000, "deflated: {}", bytes.len());
    }

    /// A reader for the tests: the central directory, then each entry.
    pub fn read_zip(b: &[u8]) -> HashMap<String, Vec<u8>> {
        use std::io::Read;
        let u16_at = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]) as usize;
        let u32_at = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as usize;
        let eocd = b.len() - 22;
        assert_eq!(u32_at(eocd), 0x0605_4b50);
        let (n, mut at) = (u16_at(eocd + 10), u32_at(eocd + 16));
        let mut out = HashMap::new();
        for _ in 0..n {
            assert_eq!(u32_at(at), 0x0201_4b50);
            let (crc, csize, size, nlen, off) = (
                u32_at(at + 16),
                u32_at(at + 20),
                u32_at(at + 24),
                u16_at(at + 28),
                u32_at(at + 42),
            );
            let name = String::from_utf8(b[at + 46..at + 46 + nlen].to_vec()).unwrap();
            let data_at = off + 30 + u16_at(off + 26) + u16_at(off + 28);
            let mut data = Vec::new();
            flate2::read::DeflateDecoder::new(&b[data_at..data_at + csize])
                .read_to_end(&mut data)
                .unwrap();
            assert_eq!(data.len(), size);
            let mut c = flate2::Crc::new();
            c.update(&data);
            assert_eq!(c.sum() as usize, crc, "{name}");
            out.insert(name, data);
            at += 46 + nlen;
        }
        out
    }
}

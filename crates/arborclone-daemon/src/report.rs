//! Save a report for troubleshooting (SERVICE-BATCH.md 1.7; CLAUDE.md rule
//! 9). One zip, written where the person chooses and sent nowhere: the
//! last 3 days of logs, a summary of the database and the versions of
//! Windows, Arborclone and rclone. Never the rclone settings file, a token,
//! a key or a password.
//!
//! Redaction (how: `redact`): the person's folder becomes `%USERPROFILE%` and the
//! Arborclone folder `<Arborclone folder>`; every file and folder name in a
//! drive becomes a short code, the same name the same code throughout the
//! report (a code is a hash of the name with a key made for this report,
//! so it cannot be looked up from outside); account names and e-mail
//! addresses become `<account N>` and `<address N>`, the user name and the
//! computer's name `<user>` and `<computer>`; anything shaped like a token
//! is removed.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

pub use crate::redact::{Redactor, REMOVED};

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
    each_line(from, |line| {
        to.write_all(r.line(line).as_bytes())?;
        to.write_all(b"\r\n")
    })
}

/// Read a log for the names in it, before anything is written.
pub fn learn_file(r: &mut Redactor, from: &Path) -> std::io::Result<()> {
    each_line(from, |line| {
        r.learn(line);
        Ok(())
    })
}

fn each_line(from: &Path, mut f: impl FnMut(&str) -> std::io::Result<()>) -> std::io::Result<()> {
    let mut rd = std::io::BufReader::new(std::fs::File::open(from)?);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        if rd.read_until(b'\n', &mut buf)? == 0 {
            break;
        }
        let line = String::from_utf8_lossy(&buf);
        let line = line.trim_end_matches(['\r', '\n']);
        f(line)?;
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
    use std::collections::HashMap;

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
        // A move of the folder (D-101): names no database or path shows.
        r#"2026-12-24T10:15:01.000001Z  INFO arborclone_daemon::mover: moving the Arborclone folder from C:\Users\sean.tester\Arborclone to E:\Sailing club\Arborclone"#,
        r#"2026-12-24T10:15:02.000001Z  WARN arborclone_daemon::mover: moving the Arborclone folder: E:\Sailing club\my last will.docx is open in another program. Close it, then try again."#,
        r#"2026-12-24T10:15:03.000001Z  WARN arborclone_daemon::mover: the Arborclone folder was not moved: Google upgrade-check/Letters home/dear aunt.txt was renamed or moved here, and the cloud doesn't have that yet. Let syncing finish first."#,
        r#"2026-12-24T10:15:04.000001Z  INFO arborclone_daemon::mover: the Arborclone folder was moved to E:\Sailing club\Arborclone; 2 file(s) stayed in the old one"#,
        r#"2026-12-24T10:15:05.000001Z  WARN arborclone_daemon::mover: E:\Sailing club\Arborclone holds something new and stays"#,
        r#"2026-12-24T10:15:06.000001Z  WARN arborclone_core::moving: E:\Sailing club\Letters home\dear aunt.txt is missing in the new folder; copied again"#,
        r#"2026-12-24T10:15:07.000001Z  WARN arborclone_core::engine::move_hold: 3 cloud-only item(s) of Letters home/dear aunt are not back yet: the disk is full"#,
        r#"2026-12-24T10:15:08.000001Z  WARN arborclone_core::engine::move_hold: Letters home/dear aunt.txt could not be put back as a cloud-only item; the next look at the cloud brings it"#,
        r#"2026-12-24T10:15:09.000001Z  WARN arborclone_core::moving: the Recycle Bin did not take a file of the old folder: E:\Sailing club\my last will.docx is still there"#,
        r#"2026-12-24T10:15:10.000001Z  WARN arborclone_daemon::mover: finishing the move of the Arborclone folder: reading E:\Sailing club\my last will.docx: Access is denied. (os error 5); trying again"#,
        r#"2026-12-24T10:15:11.000001Z  WARN arborclone_daemon::mover: moving the Arborclone folder: the copy of E:\Sailing club\my last will.docx is not the same as the file"#,
        r#"2026-12-24T10:15:11.500001Z  WARN arborclone_daemon::mover: the Arborclone folder was not moved: E:\Sailing club\what is a will.docx is open in another program. Close it, then try again."#,
        r#"2026-12-24T10:15:12.000001Z  WARN arborclone_daemon::mover: moving the Arborclone folder: E:\Sailing club\my last will.docx changed while it was copied"#,
        r#"2026-12-24T10:15:13.000001Z  WARN arborclone_daemon::mover: moving the Arborclone folder: E:\Sailing club\my last will.docx is a link to another place. Take it out of the folder first."#,
        r#"2026-12-24T10:15:14.000001Z  WARN arborclone_daemon::mover: the Arborclone folder was not moved: There is already something at E:\Sailing club\Arborclone."#,
        r#"2026-12-24T10:15:15.000001Z  WARN arborclone_daemon::mover: making E:\Sailing club\Arborclone private: Access is denied. (os error 5)"#,
        r#"2026-12-24T10:15:16.000001Z DEBUG arborclone_core::engine::move_hold: the mark of Letters home/dear aunt.txt: busy"#,
        r#"2026-12-24T10:15:17.000001Z  WARN arborclone_daemon::mover: looking through Letters home: busy"#,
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
        "Sailing",
        "club",
        "last will",
        "a will",
        "will.docx",
        "Letters",
        "aunt",
    ];

    #[test]
    fn nothing_planted_survives() {
        let mut r = redactor();
        let out: Vec<String> = FIXTURE.iter().map(|l| r.line(l)).collect();
        let all = out.join("\n");
        for p in PLANTED {
            assert!(!all.contains(p), "{p} survived:\n{all}");
        }
        // Each alone, too: a log may hold only the one.
        for l in FIXTURE.iter().filter(|l| l.contains("mov")) {
            let one = redactor().line(l);
            for p in PLANTED {
                assert!(!one.contains(p), "{p} survived:\n{one}");
            }
        }
        assert!(all.contains("is open in another program"), "{all}");
        assert!(all.contains("the cloud doesn't have that yet"), "{all}");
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

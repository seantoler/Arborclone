//! An rclone settings file read as text, byte for byte (the service batch's
//! sign-ins move, D-090). Arborclone reads the person's own rclone file
//! itself rather than through rclone, so that nothing it does can make
//! rclone write to that file.
//!
//! The format is rclone's INI: lines before the first `[name]` header, then
//! one section per header, each running to the line before the next header.
//! A section keeps its exact bytes, line endings and blank lines included,
//! so taking some sections out leaves every other byte of the file as it
//! was.

use anyhow::{bail, Result};

/// The first line rclone writes in an encrypted settings file.
const ENCRYPTED_MARK: &str = "RCLONE_ENCRYPT_V0:";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub name: String,
    /// The header line and every line up to the next header, as in the file.
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RcloneFile {
    /// What comes before the first header (comments, blank lines).
    pub preamble: String,
    pub sections: Vec<Section>,
}

impl RcloneFile {
    /// Parse a settings file. An empty file is a file with no sections.
    /// Not UTF-8, or encrypted: an error, and nothing is read from it.
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let text = match std::str::from_utf8(bytes) {
            Ok(t) => t,
            Err(_) => bail!("the rclone settings file is not text rclone writes (not UTF-8)"),
        };
        if is_encrypted_text(text) {
            bail!("the rclone settings file is encrypted");
        }
        let mut f = RcloneFile::default();
        for line in text.split_inclusive('\n') {
            match header_name(line) {
                Some(name) => f.sections.push(Section {
                    name,
                    text: line.to_string(),
                }),
                None => match f.sections.last_mut() {
                    Some(s) => s.text.push_str(line),
                    None => f.preamble.push_str(line),
                },
            }
        }
        Ok(f)
    }

    /// The file's bytes again: parse then render gives back the same bytes.
    pub fn render(&self) -> String {
        let mut out = self.preamble.clone();
        for s in &self.sections {
            out.push_str(&s.text);
        }
        out
    }

    pub fn section(&self, name: &str) -> Option<&Section> {
        self.sections.iter().find(|s| s.name == name)
    }

    pub fn names(&self) -> Vec<String> {
        self.sections.iter().map(|s| s.name.clone()).collect()
    }

    /// The value of `key` in section `name` (the first one, trimmed).
    pub fn value(&self, name: &str, key: &str) -> Option<String> {
        self.section(name).and_then(|s| section_value(&s.text, key))
    }

    /// The section's rclone type (`drive`, `alias`, …).
    pub fn type_of(&self, name: &str) -> Option<String> {
        self.value(name, "type")
    }

    /// Other sections of this file that section `name` points at: the
    /// `remote` of an alias, crypt, chunker, hasher or compress, and the
    /// `upstreams` of a union or combine. Only names that are sections here
    /// count, so a Windows path such as `C:\x` is not taken for a remote.
    pub fn refs(&self, name: &str) -> Vec<String> {
        let Some(s) = self.section(name) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for key in ["remote", "upstreams"] {
            let Some(v) = section_value(&s.text, key) else {
                continue;
            };
            for tok in v.split_whitespace() {
                // combine: `dir=remote:path`; union: `remote:path:ro`.
                let tok = tok.trim_matches(|c| c == '"' || c == '\'');
                let tok = tok.split_once('=').map(|(_, r)| r).unwrap_or(tok);
                if let Some((r, _)) = tok.split_once(':') {
                    if r != name && self.section(r).is_some() && !out.iter().any(|o| o == r) {
                        out.push(r.to_string());
                    }
                }
            }
        }
        out
    }

    /// `names` and everything they point at, directly or not, in file order.
    pub fn closure(&self, names: &[String]) -> Vec<String> {
        let mut seen: Vec<String> = Vec::new();
        let mut todo: Vec<String> = names.to_vec();
        while let Some(n) = todo.pop() {
            if seen.contains(&n) || self.section(&n).is_none() {
                continue;
            }
            todo.extend(self.refs(&n));
            seen.push(n);
        }
        self.sections
            .iter()
            .filter(|s| seen.contains(&s.name))
            .map(|s| s.name.clone())
            .collect()
    }

    /// The types of `name` and of everything it points at.
    pub fn types_in_chain(&self, name: &str) -> Vec<String> {
        self.closure(&[name.to_string()])
            .iter()
            .filter_map(|n| self.type_of(n))
            .collect()
    }

    /// This file with sections `names` taken out, every other byte kept.
    pub fn without(&self, names: &[String]) -> RcloneFile {
        RcloneFile {
            preamble: self.preamble.clone(),
            sections: self
                .sections
                .iter()
                .filter(|s| !names.contains(&s.name))
                .cloned()
                .collect(),
        }
    }

    /// This file with `sections` added at the end (a blank line before each
    /// when needed); a section of the same name already here is kept as it
    /// is and the new one is left out.
    pub fn with_added(&self, sections: &[Section]) -> RcloneFile {
        let mut f = self.clone();
        for s in sections {
            if f.section(&s.name).is_some() {
                continue;
            }
            let end = f.render();
            let mut text = String::new();
            if !end.is_empty() && !end.ends_with('\n') {
                text.push('\n');
            }
            if !end.is_empty() && !end.ends_with("\n\n") {
                text.push('\n');
            }
            text.push_str(&s.text);
            if !text.ends_with('\n') {
                text.push('\n');
            }
            match f.sections.last_mut() {
                // The separator belongs to the section before, as the
                // parser would read it back.
                Some(last) => {
                    let split = text.find('[').unwrap_or(0);
                    last.text.push_str(&text[..split]);
                    f.sections.push(Section {
                        name: s.name.clone(),
                        text: text[split..].to_string(),
                    });
                }
                None => {
                    let split = text.find('[').unwrap_or(0);
                    f.preamble.push_str(&text[..split]);
                    f.sections.push(Section {
                        name: s.name.clone(),
                        text: text[split..].to_string(),
                    });
                }
            }
        }
        f
    }

    /// The section's settings without its header and blank lines, for
    /// comparing two copies of a sign-in and for rclone's `config/create`.
    pub fn pairs(&self, name: &str) -> Vec<(String, String)> {
        self.section(name)
            .map(|s| {
                s.text
                    .lines()
                    .skip(1)
                    .filter_map(|l| {
                        let l = l.trim();
                        if l.is_empty() || l.starts_with('#') || l.starts_with(';') {
                            return None;
                        }
                        let (k, v) = l.split_once('=')?;
                        Some((k.trim().to_string(), v.trim().to_string()))
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// Whether these bytes are an encrypted rclone settings file.
pub fn is_encrypted(bytes: &[u8]) -> bool {
    std::str::from_utf8(bytes).map(is_encrypted_text).unwrap_or(false)
}

fn is_encrypted_text(text: &str) -> bool {
    text.lines().any(|l| l.trim_start().starts_with(ENCRYPTED_MARK))
}

fn header_name(line: &str) -> Option<String> {
    let t = line.trim();
    if t.len() >= 2 && t.starts_with('[') && t.ends_with(']') {
        Some(t[1..t.len() - 1].trim().to_string())
    } else {
        None
    }
}

fn section_value(text: &str, key: &str) -> Option<String> {
    text.lines().skip(1).find_map(|l| {
        let (k, v) = l.split_once('=')?;
        (k.trim() == key).then(|| v.trim().to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "# a comment\r\n\r\n[gdrive]\r\ntype = drive\r\ntoken = {\"a\":\"b=c\"}\r\n\r\n[mine]\ntype = alias\nremote = gdrive:Work\n\n[local]\ntype = alias\nremote = C:\\x\n[u]\ntype = union\nupstreams = mine:ro other:  gdrive:a/b:nc\n[c]\ntype = combine\nupstreams = \"A=mine:\" B=local:x\n[other]\ntype = box";

    #[test]
    fn parse_then_render_gives_back_every_byte() {
        let f = RcloneFile::parse(SAMPLE.as_bytes()).unwrap();
        assert_eq!(f.render(), SAMPLE);
        assert_eq!(f.names(), ["gdrive", "mine", "local", "u", "c", "other"]);
        assert_eq!(f.preamble, "# a comment\r\n\r\n");
        assert_eq!(f.type_of("gdrive").as_deref(), Some("drive"));
        assert_eq!(f.value("gdrive", "token").as_deref(), Some("{\"a\":\"b=c\"}"));
        assert_eq!(RcloneFile::parse(b"").unwrap().render(), "");
    }

    #[test]
    fn what_each_section_points_at() {
        let f = RcloneFile::parse(SAMPLE.as_bytes()).unwrap();
        assert_eq!(f.refs("mine"), ["gdrive"]);
        // A Windows path is not a remote.
        assert!(f.refs("local").is_empty());
        assert_eq!(f.refs("u"), ["mine", "other", "gdrive"]);
        assert_eq!(f.refs("c"), ["mine", "local"], "a quoted upstream counts too");
        assert_eq!(f.closure(&["u".into()]), ["gdrive", "mine", "u", "other"]);
        assert_eq!(f.types_in_chain("u"), ["drive", "alias", "union", "box"]);
    }

    #[test]
    fn taking_sections_out_keeps_every_other_byte() {
        let f = RcloneFile::parse(SAMPLE.as_bytes()).unwrap();
        let out = f.without(&["mine".into(), "other".into()]).render();
        let want = SAMPLE
            .replace("[mine]\ntype = alias\nremote = gdrive:Work\n\n", "")
            .replace("[other]\ntype = box", "");
        assert_eq!(out, want);
    }

    #[test]
    fn added_sections_read_back_the_same() {
        let f = RcloneFile::parse(b"[a]\ntype = alias\nremote = C:\\a").unwrap();
        let src = RcloneFile::parse(SAMPLE.as_bytes()).unwrap();
        let add: Vec<Section> = ["gdrive", "a", "mine"]
            .iter()
            .map(|n| {
                src.section(n).cloned().unwrap_or(Section {
                    name: n.to_string(),
                    text: "[a]\ntype = drive\n".into(),
                })
            })
            .collect();
        let g = f.with_added(&add);
        let back = RcloneFile::parse(g.render().as_bytes()).unwrap();
        assert_eq!(back, g, "what is written reads back as the same sections");
        assert_eq!(back.names(), ["a", "gdrive", "mine"]);
        assert_eq!(back.type_of("a").as_deref(), Some("alias"), "the one here is kept");
        assert_eq!(back.pairs("gdrive"), src.pairs("gdrive"));
        assert_eq!(back.pairs("mine"), src.pairs("mine"));
        let empty = RcloneFile::default().with_added(&add[..1]);
        assert_eq!(
            RcloneFile::parse(empty.render().as_bytes()).unwrap().pairs("gdrive"),
            src.pairs("gdrive")
        );
    }

    #[test]
    fn an_encrypted_or_binary_file_is_not_read() {
        let enc = b"# Encrypted rclone configuration File\n\nRCLONE_ENCRYPT_V0:\nabcdef\n";
        assert!(is_encrypted(enc));
        assert!(RcloneFile::parse(enc).is_err());
        assert!(RcloneFile::parse(&[0xff, 0xfe, 0x00]).is_err());
    }
}

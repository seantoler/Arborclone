//! Cloud drives from the person's own rclone setup (Settings > Advanced,
//! D-090). The person's file is only read, by Arborclone itself, never by
//! rclone: a chosen sign-in is copied into Arborclone's own file through
//! rclone's `config/create`, with whatever it wraps, and becomes a drive.

use std::path::Path;

use anyhow::{Context, Result};
use serde::Serialize;
use serde_json::{Map, Value};

use super::drives::service_name;
use super::Engine;
use crate::rclone_file::{is_encrypted, RcloneFile};
use crate::signins::ONE_COPY_ONLY;
use crate::types::Drive;

/// A sign-in in the person's own rclone file that is not a drive yet.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Candidate {
    pub name: String,
    /// rclone's type.
    #[serde(rename = "type")]
    pub kind: String,
    pub service: String,
    /// A service where one copy of a sign-in cancels the other: never
    /// copied; the person signs in to it in Arborclone instead.
    pub one_copy: bool,
}

/// What [`Engine::bring_in_candidates`] found.
#[derive(Debug, Clone, Serialize, PartialEq, Eq, Default)]
pub struct Candidates {
    /// The file read, for the dialog's small print.
    pub file: Option<String>,
    /// Why nothing can be listed (no file, encrypted, unreadable).
    pub unreadable: Option<String>,
    pub items: Vec<Candidate>,
}

/// One chosen sign-in, brought in or not.
#[derive(Debug, Clone, Serialize)]
pub struct Brought {
    pub name: String,
    pub drive: Option<Drive>,
    /// Why not, in plain words.
    pub error: Option<String>,
}

/// Plain words for a service where one copy cancels the other.
/// What a sign-in is, in the person's words: the service's name, or for
/// one made from another sign-in, what it points to. No rclone type name
/// ("alias", "crypt") is shown (DESIGN.md).
fn describe(p: &RcloneFile, name: &str, kind: &str) -> String {
    if let Some(t) = p
        .types_in_chain(name)
        .into_iter()
        .find(|t| ONE_COPY_ONLY.contains(&t.as_str()))
    {
        return service_name(&t).to_string();
    }
    let target = || {
        let v = p.value(name, "remote").unwrap_or_default();
        let v = v.trim().trim_matches('"').to_string();
        match v.split_once(':') {
            Some((t, path)) if p.section(t).is_some() => Some((t.to_string(), path.trim_matches('/').to_string())),
            _ => None,
        }
    };
    match kind {
        "alias" => match target() {
            Some((t, path)) if path.is_empty() => format!("The same as \u{201c}{t}\u{201d}"),
            Some((t, path)) => format!("\u{201c}{path}\u{201d} in \u{201c}{t}\u{201d}"),
            None => "A folder on this computer".into(),
        },
        "crypt" => match target() {
            Some((t, _)) => format!("Encrypted, in \u{201c}{t}\u{201d}"),
            None => "Encrypted, on this computer".into(),
        },
        "union" | "combine" | "chunker" | "hasher" | "compress" => "Made from other sign-ins".into(),
        _ => service_name(kind).to_string(),
    }
}

pub fn one_copy_text(service: &str) -> String {
    format!(
        "{service} lets each sign-in be used by one program at a time. To keep your own rclone working, \
         Arborclone does not take a copy of it: sign in to {service} in Arborclone instead."
    )
}

fn read(person: &Path) -> std::result::Result<RcloneFile, String> {
    let bytes = match std::fs::read(person) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err("There is no rclone settings file on this computer.".into())
        }
        Err(e) => return Err(format!("The rclone settings file could not be read: {e}.")),
    };
    if is_encrypted(&bytes) {
        return Err("Your rclone settings file is encrypted, so Arborclone cannot read it.".into());
    }
    RcloneFile::parse(&bytes).map_err(|e| format!("The rclone settings file could not be read: {e}."))
}

fn one_copy(p: &RcloneFile, name: &str) -> bool {
    p.types_in_chain(name)
        .iter()
        .any(|t| ONE_COPY_ONLY.contains(&t.as_str()))
}

impl Engine {
    /// The sign-ins in the person's own rclone file (`person`) that are not
    /// drives yet. Reads the file; writes nothing anywhere.
    pub async fn bring_in_candidates(&self, person: Option<&Path>, hidden_types: &[&str]) -> Result<Candidates> {
        let Some(person) = person else {
            return Ok(Candidates {
                unreadable: Some("There is no rclone settings file on this computer.".into()),
                ..Default::default()
            });
        };
        let mut out = Candidates {
            file: Some(person.display().to_string()),
            ..Default::default()
        };
        let p = match read(person) {
            Ok(p) => p,
            Err(why) => {
                out.unreadable = Some(why);
                return Ok(out);
            }
        };
        for name in p.names() {
            if self.db.drive_by_remote(&name)?.is_some() {
                continue;
            }
            let kind = p.type_of(&name).unwrap_or_default();
            if kind.is_empty() || hidden_types.contains(&kind.as_str()) {
                continue;
            }
            out.items.push(Candidate {
                service: describe(&p, &name, &kind),
                one_copy: one_copy(&p, &name),
                name,
                kind,
            });
        }
        Ok(out)
    }

    /// Copy the chosen sign-ins from the person's file into Arborclone's
    /// (through rclone, which saves them in its own file) and make each a
    /// drive. A sign-in of a service where one copy cancels the other is
    /// never copied.
    pub async fn bring_in(&self, person: &Path, names: &[String]) -> Result<Vec<Brought>> {
        let p = read(person).map_err(anyhow::Error::msg)?;
        let mut out = Vec::new();
        for name in names {
            let r = self.bring_in_one(&p, name).await;
            out.push(match r {
                Ok(drive) => Brought {
                    name: name.clone(),
                    drive,
                    error: None,
                },
                Err(e) => Brought {
                    name: name.clone(),
                    drive: None,
                    error: Some(format!("{e:#}")),
                },
            });
        }
        Ok(out)
    }

    async fn bring_in_one(&self, p: &RcloneFile, name: &str) -> Result<Option<Drive>> {
        let kind = p
            .type_of(name)
            .with_context(|| format!("There is no \u{201c}{name}\u{201d} in your rclone settings file."))?;
        if self.db.drive_by_remote(name)?.is_some() {
            anyhow::bail!("\u{201c}{name}\u{201d} is already a cloud drive.");
        }
        if one_copy(p, name) {
            anyhow::bail!(one_copy_text(service_name(&kind)));
        }
        let have = self.api.list_remotes().await?;
        for n in p.closure(&[name.to_string()]) {
            let mut params = Map::new();
            let mut t = String::new();
            for (k, v) in p.pairs(&n) {
                if k == "type" {
                    t = v;
                } else {
                    params.insert(k, Value::String(v));
                }
            }
            if have.contains(&n) {
                // The same name in Arborclone's file: only the very same
                // sign-in may stand for it.
                let ours = self.api.config_get(&n).await.unwrap_or_default();
                let same = ours.get("type").and_then(Value::as_str) == Some(t.as_str())
                    && params.iter().all(|(k, v)| k == "token" || ours.get(k) == Some(v));
                if !same {
                    anyhow::bail!(
                        "Arborclone already has a different sign-in named \u{201c}{n}\u{201d}. Rename one of them in rclone first."
                    );
                }
                continue;
            }
            let opts = arborclone_rclone::ConfigOpts {
                non_interactive: true,
                no_obscure: true,
                ..Default::default()
            };
            // rclone saves the settings before it asks anything; its
            // questions (replace the token? the shared client?) are left
            // unanswered, as no change is wanted.
            self.api
                .config_create(&n, &t, params.clone(), &opts)
                .await
                .with_context(|| format!("copying \u{201c}{n}\u{201d}"))?;
            let back = self.api.config_get(&n).await?;
            let kept = params.iter().all(|(k, v)| back.get(k) == Some(v));
            if !kept {
                let _ = self.api.config_delete(&n).await;
                anyhow::bail!("\u{201c}{n}\u{201d} did not copy as it is; nothing was added.");
            }
            // A copy of the person's: Remove may take it out again.
            crate::signins::note_copied(&self.db, std::slice::from_ref(&n))?;
            self.sign_ins_changed();
        }
        // Chosen by the person: no longer left out.
        let hidden: Vec<String> = self
            .db
            .setting("hidden_remotes")?
            .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
            .unwrap_or_default()
            .into_iter()
            .filter(|h| h != name)
            .collect();
        self.db
            .set_setting("hidden_remotes", &serde_json::to_string(&hidden)?)?;
        let cfg = self.api.config_get(name).await?;
        self.import_one(name, &cfg).await
    }
}

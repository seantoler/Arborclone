//! The new-version notice (SERVICE-BATCH 3.4). Once a week, and at the
//! first start after an install, if the switch is on (on by default): one
//! HTTPS GET to GitHub's list of releases, with three headers and nothing
//! else (no cookie, no account, no ID, no version of this install). The
//! answer is compared with this build's version; a newer one becomes one
//! notice. With the switch off there is no request at all. Nothing is
//! downloaded or installed without a click on Update now; what happens
//! then is in `flow` (docs/plans/updater.md).

mod flow;
pub mod job;
#[cfg(windows)]
pub mod windows;

use std::cmp::Ordering;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use arborclone_core::db::Db;
use serde::{Deserialize, Serialize};

/// Where updates come from and whose signature they must have. Constants:
/// no setting, switch or environment variable of a finished build changes
/// them, and there is none that leaves a check out.
#[cfg(not(feature = "update-stand-in"))]
pub(crate) mod expected {
    /// The list of releases, pre-releases included (`/releases/latest`
    /// leaves them out).
    pub const LIST: &str = "https://api.github.com/repos/seantoler/Arborclone/releases?per_page=10";
    /// Every file of a release is below this, by the release's tag.
    pub const FILES: &str = "https://github.com/seantoler/Arborclone/releases/download/";
    /// Microsoft Artifact Signing's number for our verified publisher. The
    /// certificates last days; the number is in each of them.
    #[cfg(windows)]
    pub const IDENTITY: &str = "1.3.6.1.4.1.311.97.852484196.749645911.453060017.867961599";
    /// SHA-256 of "Microsoft Identity Verification Root Certificate
    /// Authority 2020".
    #[cfg(windows)]
    pub const ROOT: &str = "5367f20c7ade0e2bca790915056d086b720c33c1fa2a2661acf787e3292e1270";
}

/// A build for the test machine (docs/plans/updater.md): the same checks,
/// against a stand-in for GitHub on that computer and a throwaway
/// publisher, all three fixed when it is built. No release is built with
/// this feature; the release workflow looks for `MARK` in the program.
#[cfg(feature = "update-stand-in")]
pub(crate) mod expected {
    pub const LIST: &str = env!("ARBORCLONE_STAND_IN_LIST");
    pub const FILES: &str = env!("ARBORCLONE_STAND_IN_FILES");
    #[cfg(windows)]
    pub const IDENTITY: &str = env!("ARBORCLONE_STAND_IN_IDENTITY");
    #[cfg(windows)]
    pub const ROOT: &str = env!("ARBORCLONE_STAND_IN_ROOT");
    pub const MARK: &str = "arborclone-update-stand-in: not a build for users";
}

/// GitHub's list of releases.
pub const RELEASES_URL: &str = expected::LIST;
/// The program's own argument for the update's helper.
pub const HELPER_ARG: &str = "--finish-update";
/// GitHub's API version the request names.
pub const API_VERSION: &str = "2022-11-28";
/// A week between automatic checks.
pub const WEEK_MS: i64 = 7 * 24 * 60 * 60 * 1000;

const KEY_OFF: &str = "update_check_off";
const KEY_CHECKED: &str = "update_checked_at";
const KEY_FOUND: &str = "update_found";
const KEY_NOTED: &str = "update_noted";

/// A version as GitHub's tags name them: `v0.1.0-alpha.4` or `0.1.0`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    core: [u64; 3],
    pre: Vec<String>,
}

impl Version {
    pub fn parse(s: &str) -> Option<Version> {
        let s = s.trim().trim_start_matches(['v', 'V']);
        let s = s.split('+').next()?;
        let (core, pre) = match s.split_once('-') {
            Some((c, p)) => (c, p.split('.').map(str::to_string).collect()),
            None => (s, Vec::new()),
        };
        let mut n = core.split('.').map(|x| x.parse::<u64>().ok());
        let v = [n.next()??, n.next()??, n.next()??];
        if n.next().is_some() {
            return None;
        }
        Some(Version { core: v, pre })
    }

    pub fn is_pre(&self) -> bool {
        !self.pre.is_empty()
    }
}

impl Ord for Version {
    /// Semantic versioning's order: a release after its pre-releases;
    /// numeric parts by number, before words; a longer list after a
    /// shorter one it begins with.
    fn cmp(&self, o: &Self) -> Ordering {
        self.core
            .cmp(&o.core)
            .then_with(|| match (self.pre.is_empty(), o.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => {
                    for (a, b) in self.pre.iter().zip(&o.pre) {
                        let c = match (a.parse::<u64>(), b.parse::<u64>()) {
                            (Ok(x), Ok(y)) => x.cmp(&y),
                            (Ok(_), Err(_)) => Ordering::Less,
                            (Err(_), Ok(_)) => Ordering::Greater,
                            (Err(_), Err(_)) => a.cmp(b),
                        };
                        if c != Ordering::Equal {
                            return c;
                        }
                    }
                    self.pre.len().cmp(&o.pre.len())
                }
            })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

/// One release as GitHub's list gives it (only what is read).
#[derive(Debug, Clone, Deserialize)]
pub struct Release {
    pub tag_name: String,
    pub html_url: String,
    #[serde(default)]
    pub prerelease: bool,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub assets: Vec<Asset>,
}

/// A file of a release.
#[derive(Debug, Clone, Deserialize)]
pub struct Asset {
    pub name: String,
    pub browser_download_url: String,
    #[serde(default)]
    pub size: u64,
    /// GitHub's own checksum, "sha256:…".
    #[serde(default)]
    pub digest: Option<String>,
}

/// A newer version found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Found {
    /// Without the "v": `0.1.0-alpha.4`.
    pub version: String,
    /// Its release page.
    pub url: String,
}

/// The newest release newer than `current`, if any. A pre-release counts
/// only for a pre-release build; drafts never.
pub fn newer(current: &str, releases: &[Release]) -> Option<Found> {
    let me = Version::parse(current)?;
    releases
        .iter()
        .filter(|r| !r.draft && (me.is_pre() || !r.prerelease))
        .filter(|r| r.html_url.starts_with("https://github.com/"))
        .filter_map(|r| Version::parse(&r.tag_name).map(|v| (v, r)))
        .filter(|(v, _)| (me.is_pre() || !v.is_pre()) && *v > me)
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, r)| Found {
            version: r.tag_name.trim().trim_start_matches(['v', 'V']).to_string(),
            url: r.html_url.clone(),
        })
}

/// What a check found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Outcome {
    /// None: this is the latest version.
    pub found: Option<Found>,
}

/// The weekly check, and Check for updates.
pub struct Updates {
    url: String,
    /// Where the files of the releases are.
    files: String,
    current: String,
    /// The service's data folder; an update's own folder is in it.
    state: PathBuf,
    /// The computer it would install on; none: it only tells.
    machine: Option<Arc<dyn job::Machine>>,
    /// How long GitHub may be silent in the middle of a download.
    silence: Duration,
    flow: flow::Flow,
}

/// Never an older version, nor the same one again.
pub(crate) fn must_be_newer(version: &str, current: &str) -> Result<()> {
    match (Version::parse(version), Version::parse(current)) {
        (Some(v), Some(c)) if v > c => Ok(()),
        _ => bail!("{version} is not newer than {current}"),
    }
}

impl Updates {
    /// `url`: GitHub's list ([`RELEASES_URL`]), or a test's stand-in;
    /// `current`: this build's version.
    pub fn new(url: impl Into<String>, current: impl Into<String>) -> Self {
        let url = url.into();
        let files = if url == RELEASES_URL {
            expected::FILES.to_string()
        } else {
            // A test's stand-in has its files beside its list.
            url.split_once("/repos/")
                .map(|(at, _)| format!("{at}/files/"))
                .unwrap_or_default()
        };
        Updates {
            url,
            files,
            current: current.into(),
            state: PathBuf::new(),
            machine: None,
            silence: Duration::from_secs(60),
            flow: Default::default(),
        }
    }

    /// It can install as well: `state` is the service's data folder.
    pub fn on(mut self, machine: Option<Arc<dyn job::Machine>>, state: PathBuf) -> Self {
        self.machine = machine;
        self.state = state;
        self
    }

    /// Tests: a silent server is given up after `d`.
    pub fn silence(mut self, d: Duration) -> Self {
        self.silence = d;
        self
    }

    /// Asks a stand-in on this same computer instead of GitHub: plain HTTP
    /// is accepted from there only.
    fn stand_in(&self) -> bool {
        self.files.starts_with("http://127.0.0.1:")
    }

    /// The switch in Settings > Notifications, on by default.
    pub fn is_on(db: &Db) -> Result<bool> {
        Ok(db.setting(KEY_OFF)?.as_deref() != Some("1"))
    }

    pub fn set_on(db: &Db, on: bool) -> Result<()> {
        if on {
            db.delete_setting(KEY_OFF)?;
        } else {
            db.set_setting(KEY_OFF, "1")?;
        }
        Ok(())
    }

    /// When the last check was made (failed ones included).
    pub fn checked_at(db: &Db) -> Result<Option<i64>> {
        Ok(db.setting(KEY_CHECKED)?.and_then(|v| v.parse().ok()))
    }

    /// The weekly turn: with the switch on, a check when none was ever
    /// made (the first start after an install) or the last was a week ago
    /// or more. `None` when nothing was asked.
    pub async fn tick(&self, db: &Db, now_ms: i64) -> Option<Result<Outcome>> {
        if !Self::is_on(db).unwrap_or(false) {
            return None;
        }
        match Self::checked_at(db) {
            Ok(Some(t)) if now_ms - t < WEEK_MS => return None,
            Err(e) => return Some(Err(e)),
            _ => {}
        }
        Some(self.check(db, now_ms).await)
    }

    /// One check now (the weekly turn, or Check for updates). Its time is
    /// kept whatever happens, so a failed one waits for the next week's
    /// turn; it is never an attention item.
    pub async fn check(&self, db: &Db, now_ms: i64) -> Result<Outcome> {
        db.set_setting(KEY_CHECKED, &now_ms.to_string())?;
        let releases = self.fetch().await?;
        let found = newer(&self.current, &releases);
        match &found {
            Some(f) => db.set_setting(KEY_FOUND, &serde_json::to_string(f)?)?,
            None => db.delete_setting(KEY_FOUND)?,
        }
        Ok(Outcome { found })
    }

    /// The request: the address, `User-Agent`, `Accept` and
    /// `X-GitHub-Api-Version`; nothing else.
    async fn fetch(&self) -> Result<Vec<Release>> {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()?;
        let r = client
            .get(&self.url)
            .header(reqwest::header::USER_AGENT, arborclone_core::APP_NAME)
            .header(reqwest::header::ACCEPT, "application/vnd.github+json")
            .header("X-GitHub-Api-Version", API_VERSION)
            .send()
            .await
            .context("asking GitHub for the latest version")?;
        if !r.status().is_success() {
            bail!("GitHub answered {}", r.status());
        }
        r.json::<Vec<Release>>()
            .await
            .context("reading GitHub's list of releases")
    }

    /// The newer version the last check found, if this build is still
    /// older (an update installed meanwhile is no longer news). About shows
    /// it.
    pub fn found(&self, db: &Db) -> Result<Option<Found>> {
        let Some(f) = db
            .setting(KEY_FOUND)?
            .and_then(|v| serde_json::from_str::<Found>(&v).ok())
        else {
            return Ok(None);
        };
        let (Some(fv), Some(me)) = (Version::parse(&f.version), Version::parse(&self.current)) else {
            return Ok(None);
        };
        Ok((fv > me).then_some(f))
    }

    /// The notice to give: a version found and not noticed yet, with the
    /// switch on.
    pub fn notice(&self, db: &Db) -> Result<Option<Found>> {
        if !Self::is_on(db)? {
            return Ok(None);
        }
        Ok(self
            .found(db)?
            .filter(|f| db.setting(KEY_NOTED).ok().flatten().as_deref() != Some(f.version.as_str())))
    }

    /// The notice for `version` was given: never again for it.
    pub fn noted(db: &Db, version: &str) -> Result<()> {
        db.set_setting(KEY_NOTED, version)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Version {
        Version::parse(s).unwrap_or_else(|| panic!("{s}"))
    }

    #[test]
    fn versions_in_semantic_versioning_order() {
        let order = [
            "0.1.0-alpha.1",
            "0.1.0-alpha.2",
            "v0.1.0-alpha.10",
            "0.1.0-alpha.beta",
            "0.1.0-beta",
            "0.1.0-beta.2",
            "0.1.0-beta.11",
            "0.1.0-rc.1",
            "0.1.0",
            "0.1.1",
            "0.2.0",
            "1.0.0-alpha",
            "1.0.0",
            "10.0.0",
        ];
        for w in order.windows(2) {
            assert!(v(w[0]) < v(w[1]), "{} < {}", w[0], w[1]);
        }
        assert_eq!(v("v0.1.0-alpha.3"), v("0.1.0-alpha.3"));
        assert_eq!(v("0.1.0+build.5"), v("0.1.0"));
        for bad in ["", "1", "1.2", "1.2.x", "1.2.3.4", "latest"] {
            assert!(Version::parse(bad).is_none(), "{bad}");
        }
    }

    fn rel(tag: &str, pre: bool) -> Release {
        Release {
            tag_name: tag.into(),
            html_url: format!("https://github.com/seantoler/Arborclone/releases/tag/{tag}"),
            prerelease: pre,
            draft: false,
            assets: Vec::new(),
        }
    }

    #[test]
    fn a_pre_release_counts_only_for_a_pre_release_build() {
        let list = [
            rel("v0.1.0-alpha.4", true),
            rel("v0.1.0-alpha.3", true),
            rel("v0.0.9", false),
        ];
        assert_eq!(newer("0.1.0-alpha.3", &list).unwrap().version, "0.1.0-alpha.4");
        assert_eq!(
            newer("0.1.0-alpha.3", &list).unwrap().url,
            "https://github.com/seantoler/Arborclone/releases/tag/v0.1.0-alpha.4"
        );
        assert_eq!(newer("0.1.0-alpha.4", &list), None, "the latest already");
        // A release build is told only of releases.
        assert_eq!(newer("0.0.9", &list), None);
        let list = [rel("v0.2.0-beta.1", true), rel("v0.1.1", false)];
        assert_eq!(newer("0.1.0", &list).unwrap().version, "0.1.1");
        // A pre-release build is told of a release too.
        assert_eq!(newer("0.1.0-alpha.3", &list).unwrap().version, "0.2.0-beta.1");
        // Drafts, odd tags and pages not on GitHub are left out.
        let mut draft = rel("v9.0.0", false);
        draft.draft = true;
        let mut away = rel("v8.0.0", false);
        away.html_url = "https://example.com/v8".into();
        assert_eq!(newer("0.1.0", &[draft, away, rel("nightly", false)]), None);
    }
}

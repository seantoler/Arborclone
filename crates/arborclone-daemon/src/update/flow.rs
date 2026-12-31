//! "Update now", step by step (docs/plans/updater.md): what is under way
//! finishes, the installer comes from our own release and is checked, the
//! helper takes over, and how it ended is kept for the panel's card.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use arborclone_core::db::Db;
use arborclone_core::engine::progress::{Direction, TransferState};
use arborclone_core::APP_NAME;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::job::{self, Ended, How, Installed, Job, Machine, Ran};
use super::{Asset, Updates, Version, WEEK_MS};
use crate::Daemon;

const KEY_ENDED: &str = "update_ended";
const KEY_LATER: &str = "update_later";

/// Free space wanted beside the installer itself, for what it unpacks.
const ROOM: u64 = 300 << 20;
/// The largest installer that is taken; ours has about 30 MB.
const LARGEST: u64 = 500 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// Uploads and downloads finish first; it can be cancelled.
    Waiting,
    Downloading(u8),
    /// The helper is at work, or Windows asks for permission.
    Installing,
}

/// The update under way, if one is.
#[derive(Debug, Default)]
pub struct Flow {
    on: Mutex<Option<(String, Stage)>>,
    cancel: AtomicBool,
}

impl Flow {
    fn begin(&self, version: &str) -> bool {
        let mut on = self.on.lock().unwrap();
        if on.is_some() {
            return false;
        }
        self.cancel.store(false, SeqCst);
        *on = Some((version.into(), Stage::Waiting));
        true
    }
    fn at(&self, stage: Stage) {
        if let Some(on) = self.on.lock().unwrap().as_mut() {
            on.1 = stage;
        }
    }
    fn over(&self) {
        *self.on.lock().unwrap() = None;
    }
    pub(crate) fn is_on(&self) -> bool {
        self.on.lock().unwrap().is_some()
    }
}

/// × on "Update ready": until a week has passed, or a newer version is out.
#[derive(Serialize, Deserialize)]
struct Later {
    version: String,
    at: i64,
}

/// Why the steps came to an end before the helper took over.
enum Stopped {
    /// Cancel, while that was possible.
    Cancelled,
    /// The service ends.
    ServiceEnds,
    Failed(anyhow::Error),
}

impl From<anyhow::Error> for Stopped {
    fn from(e: anyhow::Error) -> Self {
        Stopped::Failed(e)
    }
}

fn read<T: serde::de::DeserializeOwned>(db: &Db, key: &str) -> Result<Option<T>> {
    Ok(db.setting(key)?.and_then(|v| serde_json::from_str(&v).ok()))
}

impl Updates {
    /// How this copy is installed, when it can update itself.
    fn installed(&self) -> Option<(Arc<dyn Machine>, Installed)> {
        let m = self.machine.clone()?;
        let i = m.installed()?;
        Some((m, i))
    }

    pub fn can_install(&self) -> bool {
        self.installed().is_some()
    }

    /// The card on the panel's home page, or null.
    pub fn card(&self, db: &Db, now_ms: i64, uploads: usize, downloads: usize) -> Result<Value> {
        if let Some((version, stage)) = self.flow.on.lock().unwrap().clone() {
            return Ok(match stage {
                Stage::Waiting => {
                    json!({"state": "waiting", "version": version, "uploads": uploads, "downloads": downloads})
                }
                Stage::Downloading(p) => json!({"state": "downloading", "version": version, "percent": p}),
                Stage::Installing => json!({"state": "installing", "version": version}),
            });
        }
        if let Some(e) = read::<Ended>(db, KEY_ENDED)? {
            return Ok(match e.how {
                How::Done => json!({"state": "done", "version": e.version, "url": e.url}),
                how => json!({
                    "state": "failed", "version": e.version,
                    "unchanged": how == How::FailedUnchanged, "current": self.current,
                }),
            });
        }
        let Some(f) = self.found(db)?.filter(|_| Self::is_on(db).unwrap_or(false)) else {
            return Ok(Value::Null);
        };
        let put_off = read::<Later>(db, KEY_LATER)?.is_some_and(|l| {
            now_ms - l.at < WEEK_MS && Version::parse(&f.version) <= Version::parse(&l.version)
        });
        if put_off || !self.can_install() {
            return Ok(Value::Null);
        }
        Ok(json!({"state": "ready", "version": f.version, "url": f.url}))
    }

    /// × on the card.
    pub fn later(&self, db: &Db, version: &str, now_ms: i64) -> Result<()> {
        let ended = read::<Ended>(db, KEY_ENDED)?;
        db.delete_setting(KEY_ENDED)?;
        if ended.is_some_and(|e| e.how == How::Done) {
            return Ok(());
        }
        let l = Later {
            version: version.into(),
            at: now_ms,
        };
        db.set_setting(KEY_LATER, &serde_json::to_string(&l)?)?;
        Ok(())
    }

    /// Cancel, while uploads finish. `false`: too late.
    pub fn cancel(&self) -> bool {
        let on = self.flow.on.lock().unwrap();
        let can = matches!(&*on, Some((_, Stage::Waiting)));
        if can {
            self.flow.cancel.store(true, SeqCst);
        }
        can
    }

    fn keep(&self, db: &Db, e: &Ended) {
        // A no to Windows' question changes nothing: the card is as before.
        if e.how == How::Refused {
            return;
        }
        let kept = serde_json::to_string(e)
            .map_err(anyhow::Error::from)
            .and_then(|v| Ok(db.set_setting(KEY_ENDED, &v)?));
        if let Err(e) = kept {
            tracing::warn!("how the update ended is not written down: {e:#}");
        }
    }

    fn folder(&self) -> PathBuf {
        job::folder(&self.state)
    }

    /// At the service's start: how an update that closed the last one ended.
    pub(crate) fn settle_at_start(&self, db: &Db) {
        #[cfg(feature = "update-stand-in")]
        tracing::warn!("{}", super::expected::MARK);
        let folder = self.folder();
        if !folder.exists() {
            return;
        }
        match job::ended(&folder, &self.current) {
            Ok(Some(e)) => {
                tracing::info!("the update to {} ended: {:?}", e.version, e.how);
                self.keep(db, &e);
                self.tidy(&folder);
            }
            // Its helper is still at work: [`Daemon::update_goes_on`].
            Ok(None) => {
                if let Ok(Some(j)) = Job::read(&folder) {
                    self.flow.begin(&j.version);
                    self.flow.at(Stage::Installing);
                }
            }
            Err(e) => tracing::warn!("looking at the last update: {e:#}"),
        }
    }

    /// The answer was taken: it must not be taken again at the next start,
    /// even while the helper's own file can't be deleted yet.
    fn tidy(&self, folder: &Path) {
        for f in ["job.json", "ended.json"] {
            let _ = std::fs::remove_file(folder.join(f));
        }
        job::clear(folder);
    }

    /// What a finished update could not delete at once.
    pub(crate) fn clean_up(&self) {
        if !self.flow.is_on() {
            job::clear(&self.folder());
        }
    }

    /// The installer of `version` in our own release: its place, its size
    /// and the checksums that are published for it.
    async fn installer_of(&self, version: &str) -> Result<(Asset, Vec<String>, String)> {
        let want = Version::parse(version).ok_or_else(|| anyhow!("{version} is no version"))?;
        let list = self.fetch().await?;
        let r = list
            .iter()
            .find(|r| !r.draft && Version::parse(&r.tag_name).as_ref() == Some(&want))
            .ok_or_else(|| anyhow!("GitHub has no release {version}"))?;
        let name = format!("{APP_NAME}-{version}-windows-x64-setup.exe");
        let place = format!("{}{}/", self.files, r.tag_name);
        let asset = |n: &str| -> Result<Asset> {
            let a = r
                .assets
                .iter()
                .find(|a| a.name == n)
                .ok_or_else(|| anyhow!("release {version} has no {n}"))?;
            if a.browser_download_url != format!("{place}{n}") {
                bail!("{n} is not in our own release but at {}", a.browser_download_url);
            }
            Ok(a.clone())
        };
        let setup = asset(&name)?;
        let sum_name = format!("{name}.sha256");
        let mut text = Vec::new();
        self.get(&asset(&sum_name)?.browser_download_url, 1024, &mut |b, _| {
            text.extend_from_slice(b);
            Ok(())
        })
        .await?;
        let text = String::from_utf8(text).context("reading the published checksum")?;
        let mut words = text.split_whitespace();
        let (Some(sum), Some(of), None) = (words.next(), words.next(), words.next()) else {
            bail!("the published checksum can't be read");
        };
        if of.trim_start_matches('*') != name || sum.len() != 64 {
            bail!("the published checksum is of another file");
        }
        let mut sums = vec![sum.to_ascii_lowercase()];
        if let Some(d) = &setup.digest {
            let d = d
                .strip_prefix("sha256:")
                .ok_or_else(|| anyhow!("GitHub's own checksum is of an unknown kind"))?;
            sums.push(d.to_ascii_lowercase());
        }
        Ok((setup, sums, r.html_url.clone()))
    }

    /// One file of a release, never more than `most` bytes, only from
    /// GitHub (or, in a test, from its stand-in).
    async fn get(&self, url: &str, most: u64, take: &mut (dyn FnMut(&[u8], u64) -> Result<()> + Send)) -> Result<()> {
        let stand_in = self.stand_in();
        let own = reqwest::Url::parse(&self.files)?;
        let policy = reqwest::redirect::Policy::custom(move |a| {
            let u = a.url();
            let fine = if stand_in {
                u.origin() == own.origin()
            } else {
                u.scheme() == "https" && u.host_str().is_some_and(|h| h.ends_with(".githubusercontent.com"))
            };
            if !fine {
                return a.error("the download leads away from GitHub");
            }
            if a.previous().len() > 5 {
                return a.error("the download leads on and on");
            }
            a.follow()
        });
        let client = reqwest::Client::builder()
            .https_only(!stand_in)
            .redirect(policy)
            .connect_timeout(Duration::from_secs(30))
            .read_timeout(self.silence)
            .build()?;
        let mut r = client
            .get(url)
            .header(reqwest::header::USER_AGENT, APP_NAME)
            .send()
            .await
            .context("asking GitHub for the update")?;
        if !r.status().is_success() {
            bail!("GitHub answered {} for the update", r.status());
        }
        let mut done = 0u64;
        while let Some(b) = r.chunk().await.context("downloading the update")? {
            done += b.len() as u64;
            if done > most {
                bail!("the download is longer than GitHub said");
            }
            take(&b, done)?;
        }
        Ok(())
    }

    /// The installer in a new folder that holds nothing else, its size and
    /// checksums compared.
    async fn download(&self, m: &dyn Machine, dir: &Path, version: &str) -> Result<(PathBuf, String)> {
        let (a, sums, url) = self.installer_of(version).await?;
        if a.size == 0 || a.size > LARGEST {
            bail!("an installer of {} bytes is not ours", a.size);
        }
        let folder = self.folder();
        for place in [folder.as_path(), dir] {
            if m.free_bytes(place).is_some_and(|f| f < 2 * a.size + ROOM) {
                bail!("there is not enough room for the update at {}", place.display());
            }
        }
        let own = folder.join(format!("{:016x}", rand::random::<u64>()));
        std::fs::create_dir(&own)?;
        let p = own.join(&a.name);
        let mut f = std::fs::File::create_new(&p)?;
        let mut h = Sha256::new();
        let mut had = 0;
        self.get(&a.browser_download_url, a.size, &mut |b, done| {
            f.write_all(b)?;
            h.update(b);
            had = done;
            self.flow.at(Stage::Downloading((done * 100 / a.size) as u8));
            Ok(())
        })
        .await?;
        f.sync_all()?;
        if had != a.size {
            bail!("the download stopped at {had} of {} bytes", a.size);
        }
        let sum = job::hex(&h.finalize());
        if sums.iter().any(|s| *s != sum) {
            bail!("the installer's checksum is {sum}, not the published one");
        }
        Ok((p, url))
    }
}

impl Daemon {
    /// Uploads and downloads that are running, for the card.
    pub(crate) fn running_transfers(&self) -> (usize, usize) {
        let list = self.engine.transfers.list();
        let count = |d| {
            list.iter()
                .filter(|t| t.state == TransferState::Running && t.direction == d)
                .count()
        };
        (count(Direction::Upload), count(Direction::Download))
    }

    pub(crate) fn updating(&self) -> bool {
        self.updates.as_ref().is_some_and(|u| u.flow.is_on())
    }

    /// "Update now". Answers at once; the card says how far it is.
    pub(crate) fn begin_update(self: &Arc<Self>, version: &str) -> Result<()> {
        let u = self
            .updates
            .as_ref()
            .ok_or_else(|| anyhow!("updating is not part of this build"))?;
        let Some((machine, installed)) = u.installed() else {
            bail!("This copy of {APP_NAME} can't update itself. Get the installer from the website.");
        };
        super::must_be_newer(version, &u.current)?;
        if self.mid_move() {
            bail!("The {APP_NAME} folder is being moved. Update when that is done.");
        }
        if !u.flow.begin(version) {
            return Ok(());
        }
        let begun = (|| -> Result<()> {
            self.engine.db.delete_setting(KEY_ENDED)?;
            self.engine.db.delete_setting(KEY_LATER)?;
            u.tidy(&u.folder());
            Ok(std::fs::create_dir_all(u.folder())?)
        })();
        if let Err(e) = begun {
            u.flow.over();
            return Err(e);
        }
        tracing::info!("updating to {version}");
        let (me, version) = (self.clone(), version.to_string());
        tokio::spawn(async move { me.update(machine, installed, version).await });
        Ok(())
    }

    async fn update(self: Arc<Self>, m: Arc<dyn Machine>, i: Installed, version: String) {
        let Some(u) = &self.updates else { return };
        let ended = match self.update_steps(u, &m, &i, &version).await {
            Ok(e) => Some(e),
            Err(Stopped::ServiceEnds) => return,
            Err(Stopped::Cancelled) => {
                tracing::info!("the update to {version} was cancelled");
                None
            }
            Err(Stopped::Failed(e)) => {
                tracing::warn!("the update to {version} failed: {e:#}");
                // No installer ran: the program is as it was.
                Some(Ended {
                    version,
                    url: String::new(),
                    how: How::FailedUnchanged,
                })
            }
        };
        self.update_over(u, ended.as_ref());
    }

    fn update_over(&self, u: &Updates, ended: Option<&Ended>) {
        if let Some(e) = ended {
            u.keep(&self.engine.db, e);
        }
        u.tidy(&u.folder());
        self.engine.end_move_hold();
        u.flow.over();
        self.look_at_everything();
    }

    /// Nothing new begins; wait for what has begun.
    async fn let_transfers_finish(&self, u: &Updates) -> std::result::Result<(), Stopped> {
        self.engine.hold_for_move();
        while !self.engine.at_rest() {
            u.flow.at(Stage::Waiting);
            self.update_pause(u).await?;
        }
        // Cancel in the last moment still counts.
        if u.flow.cancel.load(SeqCst) {
            return Err(Stopped::Cancelled);
        }
        Ok(())
    }

    async fn update_pause(&self, u: &Updates) -> std::result::Result<(), Stopped> {
        let mut stop = self.stop.subscribe();
        if *stop.borrow_and_update() {
            return Err(Stopped::ServiceEnds);
        }
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_millis(100)) => {}
            _ = stop.changed() => return Err(Stopped::ServiceEnds),
        }
        if u.flow.cancel.load(SeqCst) {
            return Err(Stopped::Cancelled);
        }
        Ok(())
    }

    async fn update_steps(
        &self,
        u: &Updates,
        m: &Arc<dyn Machine>,
        i: &Installed,
        version: &str,
    ) -> std::result::Result<Ended, Stopped> {
        self.let_transfers_finish(u).await?;
        // The download can take a while: everything goes on meanwhile.
        u.flow.at(Stage::Downloading(0));
        self.engine.end_move_hold();
        self.wake.notify_one();
        let mut stop = self.stop.subscribe();
        let (setup, url) = tokio::select! {
            r = u.download(&**m, &i.dir, version) => r?,
            _ = stop.changed() => return Err(Stopped::ServiceEnds),
        };
        // Said here already, while nothing is closed. The helper checks
        // again, right before it starts the installer.
        let job = {
            let (m, i, version, from) = (m.clone(), i.clone(), version.to_string(), u.current.clone());
            tokio::task::spawn_blocking(move || -> Result<Job> {
                m.checked(&setup, &version, &mut || Ok(Ran::Exited(0)))?;
                Ok(Job {
                    from,
                    version,
                    url,
                    before: job::program_files(&i.dir)?,
                    dir: i.dir,
                    everyone: i.everyone,
                    setup,
                })
            })
            .await
            .map_err(anyhow::Error::from)??
        };
        self.let_transfers_finish(u).await?;
        u.flow.at(Stage::Installing);
        let folder = u.folder();
        job.write(&folder)?;
        let mut at_work = m.start_helper(&folder)?;
        // Usually the installer closes this service now.
        loop {
            let answer = if at_work() {
                Ended::read(&folder)
            } else {
                job::ended(&folder, &u.current)
                    .and_then(|e| e.map(Some).ok_or_else(|| anyhow!("the update's helper gave no answer")))
            };
            match answer {
                Ok(Some(e)) => return Ok(e),
                Ok(None) => {}
                // An installer may have run: what is there now decides
                // what the card may say.
                Err(e) => {
                    tracing::warn!("the update's answer: {e:#}");
                    return Ok(Ended {
                        version: version.into(),
                        url: job.url.clone(),
                        how: job::look(&job, Some(&u.current)),
                    });
                }
            }
            self.update_pause(u).await?;
        }
    }

    /// The service was started again while the helper is still at work (the
    /// installer gave up and started the old version): wait for its answer.
    pub(crate) async fn update_goes_on(self: Arc<Self>) {
        let Some(u) = &self.updates else { return };
        if !u.flow.is_on() {
            return;
        }
        loop {
            match job::ended(&u.folder(), &u.current) {
                Ok(Some(e)) => return self.update_over(u, Some(&e)),
                Ok(None) => {}
                Err(e) => tracing::debug!("the update's answer: {e:#}"),
            }
            if self.update_pause(u).await.is_err() {
                return;
            }
        }
    }
}

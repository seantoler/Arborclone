//! The sync engine. Split by concern:
//! - `drives`: adding, importing, disconnecting cloud drives;
//! - `index`: the remote crawler and polling differ (Phase 2);
//! - `sync`: reconciliation per PLAN.md §5, transfers, pin/free (Phase 3);
//! - `trash`: the delete queue (§4.6);
//! - `ops`: the durable op journal runner.

pub mod account;
pub mod apart;
pub mod auto_empty;
pub mod awake;
pub mod bring_in;
pub mod cloud;
mod conflicts;
pub mod drives;
pub mod hold;
pub mod hot;
pub mod index;
pub mod interval;
pub mod lanes;
pub mod logging;
pub mod mass_delete;
pub mod move_hold;
pub mod moves;
pub mod now_at;
pub mod on_demand;
pub mod ops;
pub mod progress;
pub mod put_back;
pub mod remove;
pub mod search;
mod seen_here;
pub mod service;
pub mod status;
pub mod storage;
pub mod sync;
pub mod trash;
pub mod web;

use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;

use arborclone_rclone::RcloneApi;

use crate::db::Db;
use crate::ignore::IgnoreList;
use crate::provider::Provider;

/// Milliseconds since the epoch. Injected so tests control debounce and backoff.
pub trait Clock: Send + Sync {
    fn now_ms(&self) -> i64;
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn now_ms(&self) -> i64 {
        crate::db::now_ms()
    }
}

/// A clock tests move by hand.
#[derive(Default)]
pub struct TestClock(AtomicI64);

impl TestClock {
    pub fn new(start: i64) -> Self {
        Self(AtomicI64::new(start))
    }
    pub fn advance(&self, ms: i64) {
        self.0.fetch_add(ms, Ordering::SeqCst);
    }
    pub fn set(&self, ms: i64) {
        self.0.store(ms, Ordering::SeqCst);
    }
}

impl Clock for TestClock {
    fn now_ms(&self) -> i64 {
        self.0.load(Ordering::SeqCst)
    }
}

#[derive(Debug, Clone)]
pub struct EngineSettings {
    /// Quiet time before a local change is uploaded (§4.4).
    pub debounce_ms: i64,
    /// Retry delay for a file that is open (§5 rule 3, §4.4).
    pub open_retry_ms: i64,
    /// Concurrent transfers (§4.5).
    pub concurrency: usize,
    /// Backoff after failures: base, doubling, capped.
    pub backoff_base_ms: i64,
    pub backoff_max_ms: i64,
    /// Give up (mark failed, keep in journal, report) after this many attempts.
    pub max_attempts: i64,
    /// Default poll interval for new drives (§4.3).
    pub default_poll_secs: i64,
    /// Re-list a folder on open if its listing is older than this (§4.3).
    pub relist_on_open_ms: i64,
    pub extra_ignore: Vec<String>,
    /// The Google client new Drive remotes use; the built-in one by
    /// default (D-030). `None`: rclone's shared client.
    pub google_client: Option<crate::oauth::OAuthClient>,
    /// Without `google_client`, refuse new Google Drive sign-ins that would
    /// fall back to rclone's shared client (it is being retired, D-007).
    /// On in distribution builds (D-036).
    pub google_needs_own_client: bool,
    /// Import only these rclone remotes as drives (`ARBORCLONE_ONLY_REMOTES`);
    /// `None` imports every remote (PLAN.md §1.1).
    pub only_remotes: Option<Vec<String>>,
    /// Arborclone's own rclone file, when rclone runs on it and it is not
    /// the person's (D-090): only then may Remove delete a copy of the
    /// person's sign-in from it. `None` deletes no such copy.
    pub own_rclone_file: Option<std::path::PathBuf>,
    /// Hot folders (D-031): seconds between listings of open or recently
    /// used folders. `None`: the service's default (20 s for Google Drive
    /// and OneDrive, 30 s otherwise); `Some(0)` turns it off.
    pub hot_poll_secs: Option<i64>,
    /// How many hot folders per drive; `None`: the service's default.
    pub hot_max_folders: Option<usize>,
    /// A folder stays hot this long after it was last browsed or used.
    pub hot_ttl_secs: i64,
    /// The longest the hot interval grows to while rate-limited.
    pub hot_max_backoff_secs: i64,
}

impl Default for EngineSettings {
    fn default() -> Self {
        Self {
            debounce_ms: 3_000,
            open_retry_ms: 5_000,
            concurrency: 4,
            backoff_base_ms: 2_000,
            backoff_max_ms: 15 * 60_000,
            max_attempts: 50,
            default_poll_secs: 300,
            relist_on_open_ms: 30_000,
            extra_ignore: Vec::new(),
            google_client: crate::oauth::built_in_google(),
            google_needs_own_client: crate::DISTRIBUTION,
            only_remotes: None,
            own_rclone_file: None,
            hot_poll_secs: None,
            hot_max_folders: None,
            hot_ttl_secs: 600,
            hot_max_backoff_secs: 600,
        }
    }
}

/// Folders the cloud would not list, by drive and path: what the cloud
/// reported of each (size, time in ms) and when that was (D-066).
pub(crate) type ClosedFolders = std::collections::HashMap<(crate::types::DriveId, String), ((i64, Option<i64>), i64)>;

/// Everything the engine needs, shared by the daemon's tasks.
pub struct Engine {
    pub db: Arc<Db>,
    pub api: Arc<dyn RcloneApi>,
    pub provider: Arc<dyn Provider>,
    pub clock: Arc<dyn Clock>,
    pub settings: EngineSettings,
    pub ignore: IgnoreList,
    /// Where downloads land before they are handed to the provider.
    pub staging_dir: PathBuf,
    /// Where files from a disconnected drive with unsynced edits are kept.
    pub recovered_dir: PathBuf,
    /// Device name for conflict copies.
    pub device: String,
    /// Paths with an op in flight (no two ops on one path at once).
    pub(crate) busy: std::sync::Mutex<std::collections::HashSet<(crate::types::DriveId, String)>>,
    /// The steps taken up now, by lane (D-131).
    pub(crate) batches: std::sync::Mutex<lanes::Batches>,
    /// Hot folders per drive (D-031).
    pub(crate) hot: std::sync::Mutex<std::collections::HashMap<crate::types::DriveId, hot::HotState>>,
    /// Per drive, how asking the service about content went last (D-048):
    /// `None` in the value means it answered; a time means it did not, and
    /// is not asked again before then. In memory only.
    pub(crate) tags: std::sync::Mutex<std::collections::HashMap<crate::types::DriveId, Option<i64>>>,
    /// Sign-ins whose account question failed: how many times in a row,
    /// and when to ask again (D-074).
    pub(crate) account_retry: std::sync::Mutex<std::collections::HashMap<String, account::Retry>>,
    /// A background account check is running.
    pub(crate) accounts_busy: std::sync::atomic::AtomicBool,
    /// What is behind each wrapping sign-in (see `service`).
    pub(crate) behind: std::sync::Mutex<std::collections::HashMap<String, service::Behind>>,
    /// Held by the background look that finds it out.
    pub(crate) behind_busy: tokio::sync::Mutex<()>,
    /// Drives whose service refuses the account as a whole for now
    /// (D-055). In memory only: after a restart the first answer says it
    /// again.
    pub(crate) refused: std::sync::Mutex<std::collections::HashMap<crate::types::DriveId, cloud::Refusal>>,
    /// Files and folders that came into a drive from another drive and
    /// are still at that name: never the new name of a rename (D-056).
    pub(crate) came_in: std::sync::Mutex<std::collections::HashSet<(crate::types::DriveId, String)>>,
    /// Deletes the system reported whose step still waits (D-127).
    pub(crate) said_deleted: std::sync::Mutex<std::collections::HashSet<(crate::types::DriveId, String)>>,
    /// Renames made here whose call to the cloud is under way now, by
    /// their old path: the cloud may show the item at neither name, or,
    /// on Drime, at a temporary one (D-080).
    pub(crate) renaming: std::sync::Mutex<std::collections::HashSet<(crate::types::DriveId, String)>>,
    /// Each drive's storage figures and when they were asked (1.4).
    /// The service's own log level, switched with detailed logging.
    pub(crate) log_hook: std::sync::Mutex<Option<logging::LogHook>>,
    pub(crate) about:
        std::sync::Mutex<std::collections::HashMap<crate::types::DriveId, (i64, arborclone_rclone::About)>>,
    /// Folders the cloud would not list (OneDrive's locked Personal
    /// Vault): what the cloud reported of the folder then (size, time),
    /// and when. Not listed again while that holds, for a day at most
    /// (D-066).
    pub(crate) closed: std::sync::Mutex<ClosedFolders>,
    /// Main folders of drives being deleted here now (D-113). In memory
    /// only: after a restart the delete is over.
    pub(crate) main_deletes: std::sync::Mutex<std::collections::HashMap<crate::types::DriveId, put_back::MainDelete>>,
    /// The last main folder that was kept, for the notification (D-117).
    pub(crate) kept: std::sync::Mutex<Option<put_back::Kept>>,
    /// The Arborclone folder was found missing (see `hold`).
    pub(crate) folder_was_missing: Arc<std::sync::atomic::AtomicBool>,
    /// The last look at the Arborclone folder, for showing only (D-095).
    pub(crate) folder_seen: Arc<hold::FolderSeen>,
    /// The Arborclone folder is being moved: nothing new begins (D-101).
    pub(crate) move_hold: move_hold::MoveHold,
    /// Files being uploaded or downloaded now, with their bytes (D-062).
    pub transfers: Arc<progress::Transfers>,
}

impl Engine {
    pub fn new(
        db: Arc<Db>,
        api: Arc<dyn RcloneApi>,
        provider: Arc<dyn Provider>,
        clock: Arc<dyn Clock>,
        settings: EngineSettings,
        state_dir: PathBuf,
    ) -> Arc<Self> {
        let ignore = IgnoreList::new(&settings.extra_ignore);
        let staging_dir = state_dir.join("staging");
        let _ = std::fs::create_dir_all(&staging_dir);
        let transfers = progress::Transfers::new(clock.clone());
        provider.attach_transfers(transfers.clone());
        provider.attach_db(db.clone());
        Arc::new(Self {
            db,
            api,
            provider,
            clock,
            settings,
            ignore,
            staging_dir,
            recovered_dir: state_dir.join("Recovered"),
            device: crate::conflict::device_name(),
            busy: Default::default(),
            batches: Default::default(),
            hot: Default::default(),
            tags: Default::default(),
            account_retry: Default::default(),
            accounts_busy: Default::default(),
            behind: Default::default(),
            behind_busy: Default::default(),
            refused: Default::default(),
            came_in: Default::default(),
            said_deleted: Default::default(),
            renaming: Default::default(),
            about: Default::default(),
            log_hook: Default::default(),
            closed: Default::default(),
            main_deletes: Default::default(),
            kept: Default::default(),
            folder_was_missing: Default::default(),
            folder_seen: Default::default(),
            move_hold: Default::default(),
            transfers,
        })
    }

    pub fn now(&self) -> i64 {
        self.clock.now_ms()
    }
}

//! The Arborclone daemon: supervises rclone, hosts the engine, runs the
//! background loops (ops, polling, local scans) and serves JSON-RPC to the
//! CLI and, later, the tray app (PLAN.md §2.1).

pub mod attention;
pub mod awake;
pub mod folder;
pub mod installed;
pub mod logfiles;
pub mod loops;
pub mod mover;
pub mod redact;
pub mod report;
pub mod rpc;
pub mod take_over;
pub mod update;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use arborclone_core::db::Db;
use arborclone_core::engine::apart::disk_step;
use arborclone_core::engine::drives::service_name;
use arborclone_core::engine::on_demand::DownloadNow;
use arborclone_core::engine::service::shown_name;
use arborclone_core::provider::Provider;
use arborclone_core::*;
use arborclone_provider_stub::moving::StubDisk;
use arborclone_provider_stub::StubProvider;
use arborclone_rclone::config_flow::{Answer, FlowEvent};
use arborclone_rclone::{DaemonConfig, RcloneApi, RcloneDaemon};
use serde_json::{json, Map, Value};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::{mpsc, Notify};

/// Where everything lives. Every field can be overridden by environment
/// variables, which is how tests keep away from the user's real files.
#[derive(Debug, Clone)]
pub struct Config {
    /// `ARBORCLONE_STATE_DIR`: DB, logs, staging.
    pub state_dir: PathBuf,
    /// `ARBORCLONE_ROOT`: the folder holding one subfolder per cloud drive.
    pub sync_root: PathBuf,
    /// The folder was given by `ARBORCLONE_ROOT`: it is not Arborclone's to move.
    pub root_given: bool,
    /// `ARBORCLONE_MOVE_OTHER_DISK`: a folder that counts as another disk
    /// when the Arborclone folder is moved (tests).
    pub other_disk: Option<PathBuf>,
    /// The stub's disk, for a test that tells it what to do.
    pub stub_disk: Option<StubDisk>,
    /// `ARBORCLONE_SOCKET`: socket path (Unix) or pipe name (Windows).
    pub socket: String,
    /// `ARBORCLONE_RCLONE_CONFIG`: Arborclone's own rclone settings file
    /// (D-090). None: `rclone.conf` in the state folder.
    pub rclone_config: Option<PathBuf>,
    /// The person's own rclone settings file, read once to move the
    /// sign-ins Arborclone kept there (D-090) and when the person brings in
    /// drives from it; never written after the move.
    pub person_rclone_config: PersonConfig,
    /// `ARBORCLONE_RCLONE`: rclone binary.
    pub rclone: Option<PathBuf>,
    /// `ARBORCLONE_RCLONE_ARGS`: extra rclone flags (space separated), e.g. `--bwlimit 1M`.
    pub rclone_args: Vec<String>,
    /// `ARBORCLONE_SCAN_SECS`: how often to compare the drive folders with
    /// the DB. The stub has no watcher and relies on it (default 5 s); the
    /// Windows provider gets OS events and scans only as a safety net (60 s).
    pub scan_interval: Duration,
    /// `ARBORCLONE_PROVIDER`: `native` (Windows Cloud Files; the default on
    /// Windows) or `stub` (plain folders; the default elsewhere until the
    /// macOS provider exists, and what the CLI tests use).
    pub provider: ProviderKind,
    /// `ARBORCLONE_SYNC_ROOT_ACCOUNT` (Windows): which sync root registration
    /// to use. Tests and trials register their own and never touch the
    /// user's, [`DEFAULT_SYNC_ROOT_ACCOUNT`].
    pub sync_root_account: String,
    /// No Arborclone folder chosen yet (no `folder.txt`, no `ARBORCLONE_ROOT`):
    /// nothing is registered with the OS and no cloud is connected until
    /// the wizard's folder step answers (finding 2 of the 4 Dec retest).
    /// An install from before `folder.txt` existed, with drives, is not a
    /// first run: [`Daemon::start`] writes the file for it.
    pub first_run: bool,
    pub settings: EngineSettings,
    /// Where the new-version check asks (SERVICE-BATCH 3.4): GitHub's list
    /// of releases in a distribution build; in any other build none (no
    /// test ever asks GitHub) unless `ARBORCLONE_UPDATE_URL` names one.
    pub update_url: Option<String>,
    /// The computer an update is installed on (docs/plans/updater.md). None:
    /// updates are only told of, as in every build that isn't for users.
    pub update_on: Option<Arc<dyn update::job::Machine>>,
    /// Tests: how long GitHub's stand-in may be silent (default a minute).
    pub update_silence: Option<Duration>,
}

/// A call's text argument; `ask` is the error without it.
fn text_arg<'a>(p: &'a Value, name: &str, ask: &str) -> Result<&'a str> {
    p.get(name).and_then(Value::as_str).ok_or_else(|| anyhow!("{ask}"))
}

/// Where the person's own rclone settings file is (D-090).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PersonConfig {
    /// None to read: tests, and any build but a distribution one without
    /// `RCLONE_CONFIG`, so that no test ever reads the real file.
    None,
    /// `RCLONE_CONFIG`, rclone's own setting, honoured in every build.
    Path(PathBuf),
    /// Wherever rclone itself looks by default (`rclone config file`):
    /// distribution builds only.
    RcloneDefault,
}

/// The sync root account of the real app (Windows, D-022).
pub const DEFAULT_SYNC_ROOT_ACCOUNT: &str = "default";

impl Config {
    pub fn from_env() -> Self {
        // Overrides for tests and trials; a distribution build ignores them.
        let env = |k: &str| arborclone_core::dev_env_os(k).map(PathBuf::from);
        let state_dir = env("ARBORCLONE_STATE_DIR")
            .unwrap_or_else(|| dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join(APP_NAME));
        // The folder chosen on first run (retest item 8), else the default.
        let root_given = env("ARBORCLONE_ROOT").is_some();
        let given = env("ARBORCLONE_ROOT").or_else(|| chosen_location(&state_dir));
        let first_run = given.is_none();
        let sync_root = given.unwrap_or_else(default_sync_root);
        let socket = arborclone_core::dev_env("ARBORCLONE_SOCKET").unwrap_or_else(|| default_socket(&state_dir));
        let provider = match arborclone_core::dev_env("ARBORCLONE_PROVIDER").as_deref() {
            Some("stub") => ProviderKind::Stub,
            Some("native") => ProviderKind::Native,
            _ if cfg!(windows) => ProviderKind::Native,
            _ => ProviderKind::Stub,
        };
        let mut settings = EngineSettings::default();
        if let Some(ms) = arborclone_core::dev_env("ARBORCLONE_DEBOUNCE_MS").and_then(|s| s.parse().ok()) {
            settings.debounce_ms = ms;
        }
        // `ARBORCLONE_HOT_POLL_SECS`: seconds between checks of open and
        // recently used folders; 0 turns them off (D-031).
        if let Some(s) = arborclone_core::dev_env("ARBORCLONE_HOT_POLL_SECS").and_then(|s| s.trim().parse().ok()) {
            settings.hot_poll_secs = Some(s);
        }
        // `ARBORCLONE_ONLY_REMOTES`: comma-separated rclone remotes; only these
        // become drives on import (a trial against test aliases, D-030).
        settings.only_remotes = arborclone_core::dev_env("ARBORCLONE_ONLY_REMOTES").and_then(|v| {
            let list: Vec<String> = v
                .split(',')
                .map(|r| r.trim().trim_end_matches(':').to_string())
                .filter(|r| !r.is_empty())
                .collect();
            (!list.is_empty()).then_some(list)
        });
        Self {
            root_given,
            other_disk: env("ARBORCLONE_MOVE_OTHER_DISK"),
            stub_disk: None,
            rclone_config: env("ARBORCLONE_RCLONE_CONFIG"),
            // RCLONE_CONFIG is rclone's own setting: honoured in every build
            // as the place of the person's own file.
            person_rclone_config: match std::env::var_os("RCLONE_CONFIG").filter(|v| !v.is_empty()) {
                Some(p) => PersonConfig::Path(PathBuf::from(p)),
                None if arborclone_core::DISTRIBUTION => PersonConfig::RcloneDefault,
                None => PersonConfig::None,
            },
            rclone: env("ARBORCLONE_RCLONE"),
            rclone_args: arborclone_core::dev_env("ARBORCLONE_RCLONE_ARGS")
                .map(|s| s.split_whitespace().map(str::to_string).collect())
                .unwrap_or_default(),
            scan_interval: Duration::from_secs(
                arborclone_core::dev_env("ARBORCLONE_SCAN_SECS")
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(if provider == ProviderKind::Native { 60 } else { 5 }),
            ),
            provider,
            state_dir,
            sync_root,
            socket,
            sync_root_account: arborclone_core::dev_env("ARBORCLONE_SYNC_ROOT_ACCOUNT")
                .unwrap_or_else(|| DEFAULT_SYNC_ROOT_ACCOUNT.to_string()),
            first_run,
            settings,
            update_url: if arborclone_core::DISTRIBUTION {
                Some(update::RELEASES_URL.to_string())
            } else {
                arborclone_core::dev_env("ARBORCLONE_UPDATE_URL")
            },
            #[cfg(windows)]
            update_on: arborclone_core::DISTRIBUTION.then(|| {
                Arc::new(update::windows::Windows {
                    publisher: update::windows::Publisher::ours(),
                }) as Arc<dyn update::job::Machine>
            }),
            #[cfg(not(windows))]
            update_on: None,
            update_silence: None,
        }
    }
}

/// `%USERPROFILE%\Arborclone` (PLAN.md §3.1). `ARBORCLONE_DEFAULT_ROOT`
/// replaces it in tests, so a first-run test never touches the real one.
pub fn default_sync_root() -> PathBuf {
    if let Some(p) = arborclone_core::dev_env_os("ARBORCLONE_DEFAULT_ROOT") {
        return PathBuf::from(p);
    }
    dirs::home_dir().unwrap_or_else(std::env::temp_dir).join(APP_NAME)
}

/// Where the folder chosen on first run is written down (retest item 8).
pub fn location_file(state_dir: &Path) -> PathBuf {
    state_dir.join("folder.txt")
}

/// Why the folder chosen on first run could not be used (plain words for
/// the wizard); the service went back to the previous folder.
pub fn location_error_file(state_dir: &Path) -> PathBuf {
    state_dir.join("folder-error.txt")
}

/// The reason written by [`location_error_file`], if any.
pub fn location_error(state_dir: &Path) -> Option<String> {
    let s = std::fs::read_to_string(location_error_file(state_dir)).ok()?;
    let s = s.trim().to_string();
    (!s.is_empty()).then_some(s)
}

/// The Arborclone folder chosen on first run, if one was.
pub fn chosen_location(state_dir: &Path) -> Option<PathBuf> {
    let s = std::fs::read_to_string(location_file(state_dir)).ok()?;
    let s = s.trim();
    (!s.is_empty()).then(|| PathBuf::from(s))
}

/// Write the chosen folder down, so that a crash or a full disk leaves
/// either the old text or the new one, never none (D-092).
pub fn write_location(state_dir: &Path, folder: &Path) -> Result<()> {
    arborclone_core::folder::write_safely(&location_file(state_dir), folder.display().to_string().as_bytes())
}

/// How often the service looks whether the Arborclone folder is there.
const FOLDER_LOOK: Duration = Duration::from_secs(2);

pub const FOLDER_MISSING_TITLE: &str = concat!("Can't find the ", app_name!(), " folder");

/// The words under [`FOLDER_MISSING_TITLE`].
pub fn folder_missing_text(path: Option<&str>) -> String {
    match path {
        Some(p) => format!("It should be at {p}. Syncing is paused, and nothing has been deleted."),
        None => {
            format!("{APP_NAME} doesn't know where it is any more. Syncing is paused, and nothing has been deleted.")
        }
    }
}

/// Whether `path` can be the Arborclone folder; the folder to use, or a
/// plain reason why not. `own`: the current folder.
pub fn check_location(path: &Path, own: &Path) -> std::result::Result<PathBuf, String> {
    #[cfg(windows)]
    {
        arborclone_provider_windows::location::check(path, Some(own))
    }
    #[cfg(not(windows))]
    {
        let _ = own;
        if !path.is_absolute() {
            return Err("Type a full folder path.".into());
        }
        if path.is_file() {
            return Err("That is a file, not a folder.".into());
        }
        if path.is_dir() && std::fs::read_dir(path).map(|mut r| r.next().is_some()).unwrap_or(true) {
            return Err("That folder is not empty. Choose an empty folder, or type the name of a new one.".into());
        }
        Ok(path.to_path_buf())
    }
}

/// rclone types that wrap other storage, or the local disk: created only
/// in advanced mode (PLAN.md §6.4), not offered by the default wizard.
pub const ADVANCED_ONLY_SERVICES: &[&str] = &[
    "alias", "cache", "chunker", "combine", "compress", "crypt", "hasher", "local", "memory", "union",
];

/// Where the app's own settings are kept (UI batch 2), as one JSON object.
pub const UI_SETTINGS: &str = "ui";

/// The app's own settings as stored; anything unreadable counts as none.
pub fn ui_settings(stored: Option<&str>) -> Value {
    match stored.and_then(|s| serde_json::from_str::<Value>(s).ok()) {
        Some(v @ Value::Object(_)) => v,
        _ => json!({}),
    }
}

/// Apply `changes` (an object; null takes a key away) to the app's own
/// settings. Names are short plain words; a value is small. Nothing is
/// changed when anything is refused.
pub fn merge_ui_settings(ui: &mut Value, changes: &Value) -> Result<()> {
    let Value::Object(changes) = changes else {
        bail!("the app's settings come as names and values");
    };
    let mut next = ui.clone();
    let obj = next.as_object_mut().expect("an object");
    for (k, v) in changes {
        let plain = !k.is_empty()
            && k.len() <= 40
            && k.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
        if !plain {
            bail!("{k:?} is not a setting name");
        }
        if serde_json::to_string(v)?.len() > 1024 {
            bail!("the value for {k} is too large");
        }
        if v.is_null() {
            obj.remove(k);
        } else {
            obj.insert(k.clone(), v.clone());
        }
    }
    if serde_json::to_string(&next)?.len() > 16 * 1024 {
        bail!("too many settings");
    }
    *ui = next;
    Ok(())
}

/// Services that cannot hold a synced folder: read-only, or not a store of
/// files and folders (D-050's audit). Never offered, in advanced mode
/// either (UI batch 2).
pub const NOT_A_SYNC_FOLDER: &[&str] = &["archive", "doi", "google photos", "http", "internetarchive"];

/// rclone types never offered from the person's own setup: those above,
/// by their type names, and the local disk.
pub const BRING_IN_HIDDEN_TYPES: &[&str] = &["archive", "doi", "googlephotos", "http", "internetarchive", "local"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderKind {
    Stub,
    Native,
}

/// The person's own rclone settings file, if there is one to read.
pub fn person_file(c: &PersonConfig, rclone: &Path) -> Option<PathBuf> {
    match c {
        PersonConfig::None => None,
        PersonConfig::Path(p) => Some(p.clone()),
        PersonConfig::RcloneDefault => {
            let mut cmd = std::process::Command::new(rclone);
            cmd.args(["config", "file", "--ask-password=false"])
                .env_remove("RCLONE_CONFIG")
                .stdin(std::process::Stdio::null())
                .stderr(std::process::Stdio::null());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                const CREATE_NO_WINDOW: u32 = 0x0800_0000;
                cmd.creation_flags(CREATE_NO_WINDOW);
            }
            let out = match cmd.output() {
                Ok(o) => o,
                Err(e) => {
                    tracing::warn!("could not ask rclone where its settings file is: {e}");
                    return None;
                }
            };
            // "Configuration file is stored at:" then the path (or "…
            // doesn't exist, but rclone will use this path:" then it).
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .map(str::trim)
                .rfind(|l| !l.is_empty())
                .map(PathBuf::from)
        }
    }
}

pub fn default_socket(state_dir: &Path) -> String {
    if cfg!(windows) {
        rpc::default_pipe_name()
    } else {
        state_dir.join("daemon.sock").display().to_string()
    }
}

/// How long a Refresh request waits for the work before it answers that
/// the work goes on (`wait_secs` in the request overrides it).
const REFRESH_ANSWER_SECS: u64 = 30;

/// How long Empty Trash and Delete selected wait for their deletions before
/// they answer that some still go on (`wait_secs` overrides it).
const EMPTY_TRASH_ANSWER_SECS: u64 = 120;

pub struct Daemon {
    pub engine: Arc<Engine>,
    pub rclone: Arc<RcloneDaemon>,
    pub config: Config,
    wake: Arc<Notify>,
    stop: tokio::sync::watch::Sender<bool>,
    /// A new Arborclone folder was chosen (first run): `run` returns and
    /// [`run_from_env`] starts again on it, in this same process.
    restart: std::sync::atomic::AtomicBool,
    restart_now: Arc<Notify>,
    /// The Arborclone folder was missing when the service started, and
    /// where it should be, if known (D-092).
    missing_at_start: Option<Option<PathBuf>>,
    /// The restart asked for is on the folder that came back, not on one
    /// newly chosen.
    restart_back: std::sync::atomic::AtomicBool,
    /// What `folder.txt` said before a new folder was chosen, to go back
    /// to if that one cannot be used.
    folder_before: std::sync::Mutex<Option<PathBuf>>,
    /// Connections being served, to end when the service stops listening.
    conns: std::sync::Mutex<Vec<tokio::task::AbortHandle>>,
    /// When this run of the service started (ms), for dismissed items that
    /// come back at the next start (D-072).
    started_ms: i64,
    /// One change to the dismissed items at a time.
    dismissals: std::sync::Mutex<()>,
    /// One change to the app's own settings at a time: each is read,
    /// merged and written whole, and two at once lost one (21 Dec).
    ui_changes: std::sync::Mutex<()>,
    /// Keep this computer awake while syncing (SERVICE-BATCH 1.3), and a
    /// nudge to decide again at once (a pause, the switch).
    awake: awake::KeepAwake,
    awake_now: Arc<Notify>,
    /// The new-version check (SERVICE-BATCH 3.4); none without an address.
    updates: Option<update::Updates>,
    /// The person's own rclone settings file, read for "Cloud drives from
    /// your own rclone setup" (D-090); never written.
    person_rclone: Option<PathBuf>,
    /// The service's and rclone's daily log files (SERVICE-BATCH 1.6).
    logs: PathBuf,
    /// The stand-in provider, for a test that makes its disk slow.
    stub: Option<Arc<StubProvider>>,
    /// Moves the Arborclone folder (D-101).
    pub mover: mover::Mover,
}

impl Daemon {
    /// The new-version check and the updater, for tests.
    pub fn updates(&self) -> Option<&update::Updates> {
        self.updates.as_ref()
    }

    /// Start rclone and the engine (no background loops yet).
    pub async fn start(config: Config) -> Result<Arc<Self>> {
        installed::check_service(&config)?;
        std::fs::create_dir_all(&config.state_dir)?;
        let rclone_bin = config
            .rclone
            .clone()
            .or_else(|| {
                if arborclone_core::DISTRIBUTION {
                    // The installed copy uses only the rclone it ships with.
                    arborclone_rclone::locate::next_to_exe()
                } else {
                    arborclone_rclone::locate::find_rclone()
                }
            })
            .ok_or_else(|| anyhow!("rclone was not found (set ARBORCLONE_RCLONE or run scripts/fetch-rclone)"))?;
        let db = Arc::new(Db::open(&config.state_dir.join("state.db")).context("opening the state database")?);
        // The sign-ins move to Arborclone's own rclone file, once, before
        // rclone starts (D-090).
        let ours = config
            .rclone_config
            .clone()
            .unwrap_or_else(|| config.state_dir.join("rclone.conf"));
        let person = person_file(&config.person_rclone_config, &rclone_bin);
        let (uses, moved) = arborclone_core::signins::move_signins(&db, person.as_deref(), &ours, &|_| {})?;
        if !moved.copied.is_empty() || !moved.not_copied.is_empty() || !moved.removed.is_empty() {
            tracing::info!(
                "sign-ins moved to {}: copied {:?}, not copied {:?}, taken out of {} {:?} (backup {:?})",
                ours.display(),
                moved.copied,
                moved.not_copied,
                person.as_deref().map(|p| p.display().to_string()).unwrap_or_default(),
                moved.removed,
                moved.backup
            );
        }
        if let Some(b) = &moved.backup {
            if !moved.removed.is_empty() {
                db.log_activity(
                    None,
                    None,
                    "drive",
                    &format!(
                        "{APP_NAME} keeps its sign-ins in its own settings now. Your rclone settings file was copied to {} first, and the sign-ins {APP_NAME} had made were taken out of it.",
                        b.display()
                    ),
                    false,
                );
            }
        }
        // Remove may delete Arborclone's copies of the person's sign-ins
        // only from Arborclone's own file, and only while rclone runs on it.
        let own_file = match &uses {
            arborclone_core::signins::Use::Ours
                if !person
                    .as_deref()
                    .is_some_and(|p| arborclone_core::signins::same_path(p, &ours)) =>
            {
                Some(ours.clone())
            }
            _ => None,
        };
        let mut rc = DaemonConfig::new(rclone_bin);
        rc.config_file = Some(match uses {
            arborclone_core::signins::Use::Ours => ours.clone(),
            arborclone_core::signins::Use::Person(p) => p,
        });
        // rclone's log goes into its own daily files, kept for 14 days
        // (SERVICE-BATCH 1.6); older ones go now and once a day.
        let logs = config.state_dir.join("logs");
        for gone in logfiles::prune(&logs, chrono::Local::now().date_naive(), std::time::SystemTime::now()) {
            tracing::info!("removed a log file older than 14 days: {}", gone.display());
        }
        let rclone_log = Arc::new(logfiles::DailyLog::new(&logs, "rclone"));
        rc.log_sink = Some(arborclone_rclone::LogSink::new(move |l: &str| rclone_log.line(l)));
        let rclone_detailed = rc.detailed.clone();
        rc.extra_args = config.rclone_args.clone();
        let rclone = RcloneDaemon::start(rc).await.context("starting rclone")?;
        // Settings saved from the app.
        let mut config = config;
        if let Some(pats) = db
            .setting("extra_ignore")?
            .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
        {
            config.settings.extra_ignore.extend(pats);
        }
        if let Some(secs) = db.setting("poll_interval_secs")?.and_then(|s| s.parse().ok()) {
            config.settings.default_poll_secs = secs;
        }
        config.settings.own_rclone_file = own_file;
        // Before anything touches the folder or Windows: a move that was
        // cut off (D-101), and whether the folder is there (D-092).
        let disk: Arc<dyn arborclone_core::moving::MoveDisk> = match config.provider {
            #[cfg(windows)]
            ProviderKind::Native => Arc::new(arborclone_provider_windows::moving::WindowsDisk),
            _ => Arc::new(
                config
                    .stub_disk
                    .clone()
                    .unwrap_or_else(|| StubDisk::new(config.state_dir.join("recycle"))),
            ),
        };
        let disk = mover::with_another_disk(disk, config.other_disk.clone());
        let mut moved = mover::at_start(&mut config, &db, &*disk)?;
        let found = match &moved.hold {
            Some(p) => folder::Found::Missing(Some(p.clone())),
            None => folder::find(&config, &db)?,
        };
        if config.first_run && !db.drives()?.is_empty() {
            // In use, and its folder is not written down (`folder.txt`
            // missing, empty or unreadable; or an install from before it
            // existed): not a first run. The folder was looked up above.
            if let folder::Found::Use(p) = &found {
                if let Err(e) = write_location(&config.state_dir, p) {
                    tracing::warn!("the {APP_NAME} folder is not written down: {e:#}");
                }
            }
            config.first_run = false;
        }
        let missing = match found {
            folder::Found::Use(p) => {
                config.sync_root = p;
                None
            }
            folder::Found::Missing(p) => {
                tracing::warn!(
                    "the {APP_NAME} folder is missing ({}): everything waits until it is back",
                    p.as_deref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| "place not known".into())
                );
                config.sync_root = p.clone().unwrap_or_default();
                Some(p)
            }
        };
        if config.first_run {
            tracing::info!(
                "first run: waiting for the {APP_NAME} folder to be chosen before connecting anything ({} suggested)",
                config.sync_root.display()
            );
            // A registration an uninstall left behind leaves its folder
            // unusable ("The cloud file provider is not running"): with
            // nothing registered until the folder is chosen, release it now
            // (finding 3 of the 4 Dec retest).
            #[cfg(windows)]
            if config.provider == ProviderKind::Native {
                match arborclone_provider_windows::uninstall::release_own(&config.sync_root_account) {
                    Ok(Some((p, r))) => tracing::info!(
                        "released an {APP_NAME} folder left registered by an earlier install: {} ({} file(s) kept, {} cloud-only placeholder(s) removed)",
                        p.display(),
                        r.kept.len(),
                        r.placeholders_removed
                    ),
                    Ok(None) => {}
                    Err(e) => tracing::warn!("releasing an {APP_NAME} folder left registered by an earlier install: {e:#}"),
                }
            }
        }
        if let Some(rate) = db.setting("bandwidth_limit")? {
            if let Err(e) = rclone.client().bwlimit(&rate).await {
                tracing::warn!("could not apply the bandwidth limit {rate}: {e}");
            }
        }
        mover::may_connect(&moved)?;
        let mut stub = None;
        let provider: Arc<dyn Provider> = match config.provider {
            // The folder is missing: nothing is made, registered or
            // unregistered until it is back.
            _ if missing.is_some() => Arc::new(MissingFolder::new(
                &config.sync_root,
                if cfg!(windows) {
                    NameRules::WINDOWS
                } else {
                    NameRules::POSIX
                },
            )),
            // First run: nothing on disk and nothing registered yet; a stub
            // in the state folder stands in until the folder is chosen
            // (it never has a drive: adding one is refused meanwhile).
            _ if config.first_run => Arc::new(StubProvider::new(
                config.state_dir.join("not-chosen-yet"),
                config.state_dir.join("recycle"),
            )),
            ProviderKind::Stub => {
                let p = Arc::new(StubProvider::new(&config.sync_root, config.state_dir.join("recycle")));
                stub = Some(p.clone());
                p
            }
            #[cfg(windows)]
            ProviderKind::Native => Arc::new(
                arborclone_provider_windows::WindowsProvider::start(
                    {
                        let mut c = arborclone_provider_windows::WindowsProviderConfig::new(&config.sync_root);
                        if config.sync_root_account != DEFAULT_SYNC_ROOT_ACCOUNT {
                            c.display_name = format!("{APP_NAME} ({})", config.sync_root_account);
                            c.account = config.sync_root_account.clone();
                        }
                        // The old folder is still registered: it is let go
                        // of only once the new one is in use (D-101).
                        c.moved = moved.unfinished.is_some();
                        c
                    },
                    db.clone(),
                    rclone.endpoint().clone(),
                )
                .context(mover::NotConnected)?,
            ),
            // macOS arrives in Phase 6.
            #[cfg(not(windows))]
            ProviderKind::Native => {
                bail!("there is no native file provider for this OS yet; set ARBORCLONE_PROVIDER=stub")
            }
        };
        if missing.is_none() && !config.first_run {
            if let Err(e) = arborclone_core::folder::remember_folder(&db, &config.sync_root) {
                tracing::warn!("the {APP_NAME} folder is not remembered: {e:#}");
            }
            // Installed again, with this folder: the uninstaller's note no
            // longer says what is so.
            match arborclone_core::uninstall_note::remove_if_unchanged(&config.sync_root) {
                Ok(true) => tracing::info!("took the uninstaller's note out of the {APP_NAME} folder"),
                Ok(false) => {}
                Err(e) => tracing::warn!("the uninstaller's note stays in the {APP_NAME} folder: {e}"),
            }
        }
        let api: Arc<dyn RcloneApi> = rclone.client();
        let engine = Engine::new(
            db,
            api,
            provider,
            Arc::new(SystemClock),
            config.settings.clone(),
            config.state_dir.clone(),
        );
        // The first look at the folder, before anything is answered; from
        // then on what is shown is the last look's answer (D-095).
        if missing.is_none() && !config.first_run {
            engine.folder_there_noted();
        }
        // Detailed logging: the service's own filter and the level rclone
        // starts at after a crash follow the switch; on at the start if it
        // was on before (until its 24 hours are up).
        engine.set_log_hook(move |on| {
            set_detailed_logging(on);
            rclone_detailed.store(on, std::sync::atomic::Ordering::SeqCst);
        });
        if let Err(e) = engine.start_detailed_logging().await {
            tracing::warn!("setting the log level: {e:#}");
        }
        mover::connected(&config.state_dir, &mut moved)?;
        if moved.unfinished.is_some() {
            engine.hold_for_move();
        }
        let n = engine.recover()?;
        if n > 0 {
            tracing::info!("resuming {n} operation(s) interrupted by a restart");
        }
        let (stop, _) = tokio::sync::watch::channel(false);
        let updates = config
            .update_url
            .clone()
            .map(|u| {
                let u = update::Updates::new(u, env!("CARGO_PKG_VERSION"))
                    .on(config.update_on.clone(), config.state_dir.clone());
                match config.update_silence {
                    Some(d) => u.silence(d),
                    None => u,
                }
            });
        if let Some(u) = &updates {
            u.settle_at_start(&engine.db);
        }
        Ok(Arc::new(Self {
            updates,
            engine,
            rclone,
            config,
            wake: Arc::new(Notify::new()),
            stop,
            restart: Default::default(),
            restart_now: Arc::new(Notify::new()),
            conns: Default::default(),
            started_ms: arborclone_core::db::now_ms(),
            dismissals: Default::default(),
            ui_changes: Default::default(),
            missing_at_start: missing,
            restart_back: Default::default(),
            folder_before: Default::default(),
            awake: awake::KeepAwake::new(),
            awake_now: Arc::new(Notify::new()),
            person_rclone: person,
            logs,
            stub,
            mover: mover::Mover::new(disk, moved),
        }))
    }

    /// The report (SERVICE-BATCH 1.7): the last 3 days of logs, a summary
    /// of the database and the versions, every name coded and every secret
    /// removed (see `report`). Written beside the target, then renamed over
    /// it, so a half-written report is never left under the chosen name.
    async fn save_report(&self, to: &Path) -> Result<Value> {
        let e = &self.engine;
        // The services' names, if rclone answers soon (D-095): the report
        // is asked for by hand, once, and is saved either way.
        let _ = tokio::time::timeout(Duration::from_secs(2), e.look_behind_due()).await;
        let drives = e.drives()?;
        let mut known = e.db.known_paths()?;
        known.extend(drives.iter().map(|d| d.display_name.clone()));
        let accounts: Vec<String> = drives.iter().filter_map(|d| e.account_of(d)).map(|a| a.name).collect();
        let remotes: Vec<String> = drives.iter().map(|d| d.remote_name.clone()).collect();
        // A key for this report only: the codes cannot be looked up from
        // outside it.
        let key: [u8; 16] = rand::random();
        let mut r = report::Redactor::new(
            dirs::home_dir().as_deref(),
            &self.config.sync_root,
            &remotes,
            &known,
            &accounts,
            key,
        )
        .with_people(&user_names(), &arborclone_core::conflict::device_name());
        let logs = report::recent_logs(&self.logs, chrono::Local::now().date_naive(), 3);
        // First every name in the logs, also of files the database no
        // longer knows; a log that cannot be read says so below.
        for l in &logs {
            let _ = report::learn_file(&mut r, l);
        }
        let summary = self.report_summary(&mut r, &drives).await?;
        let part = to.with_file_name(format!(
            "{}.{}-new",
            to.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            APP_ID
        ));
        let mut write = || -> Result<()> {
            let f = std::fs::File::create(&part).with_context(|| format!("writing {}", to.display()))?;
            let mut z = report::Zip::new(std::io::BufWriter::new(f));
            z.add("README.txt", |w| w.write_all(report_readme().as_bytes()))?;
            z.add("summary.json", |w| {
                w.write_all(serde_json::to_string_pretty(&summary).unwrap_or_default().as_bytes())
            })?;
            for l in &logs {
                let name = l
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                z.add(&format!("logs/{name}"), |w| report::redact_file(&mut r, l, w))?;
            }
            let f = z.finish()?.into_inner().map_err(|e| e.into_error())?;
            f.sync_all()?;
            drop(f);
            std::fs::rename(&part, to).with_context(|| format!("writing {}", to.display()))?;
            Ok(())
        };
        if let Err(err) = write() {
            let _ = std::fs::remove_file(&part);
            return Err(err);
        }
        tracing::info!("saved a report for troubleshooting ({} log file(s))", logs.len());
        Ok(json!({ "path": to.display().to_string(), "logs": logs.len() }))
    }

    async fn report_summary(&self, r: &mut report::Redactor, drives: &[Drive]) -> Result<Value> {
        let e = &self.engine;
        let ops = e.db.ops(None)?;
        let mut ds = Vec::new();
        for d in drives {
            let mine = |state: &str| ops.iter().filter(|o| o.drive_id == d.id && o.state == state).count();
            ds.push(json!({
                "id": d.id,
                "name": r.path(&d.display_name),
                "service": e.service_shown(d),
                "mode": if d.root_path.is_empty() { "whole" } else { "folder" },
                "state": d.state,
                "paused": d.paused,
                "items": e.db.count_items(d.id)?,
                "steps_waiting": mine("pending"),
                "steps_failed": mine("failed"),
                "attention": d.attention.as_deref().map(|a| r.line(a)),
                "interval_minutes": d.poll_interval_secs / 60,
            }));
        }
        let steps: Vec<Value> = ops
            .iter()
            .filter(|o| o.state == "pending" || o.state == "failed")
            .take(500)
            .map(|o| {
                json!({
                    "kind": o.kind,
                    "drive_id": o.drive_id,
                    "path": r.path(o.path.as_str()),
                    "state": o.state,
                    "attempts": o.attempts,
                    "error": o.last_error.as_deref().map(|x| r.line(x)),
                })
            })
            .collect();
        let attention: Vec<Value> = self
            .attention_items()?
            .into_iter()
            .map(|(_, v)| redact_json(r, v, None))
            .collect();
        let mut settings = self.settings_json()?;
        if let Some(o) = settings.as_object_mut() {
            let n = o.get("ignore").and_then(Value::as_array).map(|a| a.len()).unwrap_or(0);
            o.insert("ignore".into(), json!(format!("{n} pattern(s) of the person's own")));
        }
        Ok(json!({
            "made_at": chrono::Local::now().to_rfc3339(),
            "arborclone": VERSION,
            "rclone": self.rclone_version(),
            "windows": report::windows_version(),
            "drives": ds,
            "steps": steps,
            "attention": attention,
            "settings": redact_json(r, settings, None),
        }))
    }

    /// rclone's version as it gave it at its last start, without the "v".
    fn rclone_version(&self) -> Option<String> {
        match self.rclone.state() {
            arborclone_rclone::DaemonState::Running { version, .. } => {
                Some(version.trim_start_matches('v').to_string())
            }
            _ => None,
        }
    }

    /// Once a minute: detailed logging off after its 24 hours; once a day,
    /// log files older than 14 days removed (SERVICE-BATCH 1.6).
    /// The weekly new-version check (SERVICE-BATCH 3.4): a minute after
    /// start (at once is the first start after an install, when no check
    /// was ever made), then each hour asks whether a week has passed. A
    /// failure is logged and waits for next week's turn; it is never an
    /// attention item.
    async fn update_loop(self: Arc<Self>) {
        let Some(u) = &self.updates else { return };
        let mut stop = self.stop.subscribe();
        let mut wait = Duration::from_secs(60);
        loop {
            tokio::select! {
                _ = tokio::time::sleep(wait) => {}
                _ = stop.changed() => return,
            }
            wait = Duration::from_secs(60 * 60);
            u.clean_up();
            match u.tick(&self.engine.db, self.engine.now()).await {
                None => {}
                Some(Ok(o)) => match o.found {
                    Some(f) => tracing::info!("a new version is available: {} ({})", f.version, f.url),
                    None => tracing::info!("checked for a new version: this is the latest"),
                },
                Some(Err(e)) => tracing::info!("checking for a new version: {e:#}; next week's turn tries again"),
            }
        }
    }

    async fn housekeeping_loop(self: Arc<Self>) {
        let mut pruned = chrono::Local::now().date_naive();
        let mut emptied_at = std::time::Instant::now();
        loop {
            tokio::time::sleep(Duration::from_secs(60)).await;
            // Empty the Trash by itself, once an hour (SERVICE-BATCH 3.2);
            // with Never, the pass returns at once.
            if emptied_at.elapsed() >= Duration::from_secs(60 * 60) {
                emptied_at = std::time::Instant::now();
                if let Err(e) = self.engine.auto_empty_pass().await {
                    tracing::warn!("emptying the Trash by itself: {e:#}");
                }
            }
            if let Err(e) = self.engine.detailed_logging_due().await {
                tracing::warn!("turning detailed logging off: {e:#}");
            }
            let today = chrono::Local::now().date_naive();
            if today != pruned {
                pruned = today;
                for gone in logfiles::prune(&self.logs, today, std::time::SystemTime::now()) {
                    tracing::info!("removed a log file older than 14 days: {}", gone.display());
                }
            }
        }
    }

    /// Keep this computer awake while there is work (SERVICE-BATCH 1.3):
    /// decided every 2 s, and at once after a pause or the switch.
    async fn awake_loop(self: Arc<Self>) {
        let mut timer = arborclone_core::engine::awake::AwakeTimer::default();
        loop {
            let on = self.engine.keep_awake_on().unwrap_or(false);
            let busy = if self.mid_move() {
                arborclone_core::engine::awake::Busy::Working
            } else if self.engine.folder_there() {
                self.engine.busy().unwrap_or(arborclone_core::engine::awake::Busy::Idle)
            } else {
                arborclone_core::engine::awake::Busy::Idle
            };
            self.awake.set(timer.want(on, busy, self.engine.now()));
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(2)) => {}
                _ = self.awake_now.notified() => {}
            }
        }
    }

    /// The stand-in provider (a test that makes its disk slow).
    #[doc(hidden)]
    pub fn stub(&self) -> Option<&Arc<StubProvider>> {
        self.stub.as_ref()
    }

    /// rclone's process (a test that makes it slow to answer).
    #[doc(hidden)]
    pub async fn rclone_pid(&self) -> Option<u32> {
        self.rclone.pid().await
    }

    /// Windows' record of the service's stay-awake request, and how many
    /// changes have been handled (the layer 3 test).
    pub fn keep_awake_record(&self) -> (u32, u32) {
        (self.awake.record(), self.awake.handled())
    }

    /// Clouds already signed in become drives, and the drives are connected.
    async fn bring_drives_in(&self) -> Result<()> {
        // Once the folder is chosen.
        if !self.config.first_run {
            if let Err(e) = self.engine.import_remotes().await {
                tracing::warn!("could not read the rclone config: {e:#}");
            }
        }
        for d in self.engine.drives()? {
            if d.state == DriveState::Connected {
                if let Err(e) = self.engine.come_in_at_start(&d) {
                    tracing::warn!("{} at the start: {e:#}", d.display_name);
                }
            }
        }
        // Drives an uninstall released, keeping Arborclone's data: connect
        // them again (finding 1 of the 4 Dec retest).
        if !self.config.first_run {
            if let Err(e) = self.engine.resume_after_uninstall().await {
                tracing::warn!("connecting drives again after an uninstall: {e:#}");
            }
        }
        Ok(())
    }

    /// Run until `shutdown`: background loops plus the RPC server.
    pub async fn run(self: Arc<Self>) -> Result<()> {
        // With the Arborclone folder missing, nothing is connected, scanned
        // or registered: all of it waits (D-092).
        let held = self.missing_at_start.is_some();
        let mut tasks = Vec::new();
        // What is behind an alias or another wrapper, for the panel: asked
        // in the background, so nothing waits on rclone (D-095).
        let e = self.engine.clone();
        tasks.push(tokio::spawn(async move { e.look_behind_due().await }));
        if !held && self.mover.unfinished.is_some() {
            // First the move is finished; the drives come in after it.
            tasks.push(tokio::spawn(self.clone().finish_and_go_on()));
        } else if !held {
            self.bring_drives_in().await?;
        }
        // Which account each sign-in is for (D-061): asked in the
        // background, so nothing waits on the services.
        let e = self.engine.clone();
        tasks.push(tokio::spawn(async move { e.refresh_accounts().await }));
        tasks.push(tokio::spawn(loops::steps_loop(self.engine.clone(), self.wake.clone())));
        let polling = loops::Polling::default();
        tasks.push(tokio::spawn(loops::poll_loop(
            self.engine.clone(),
            self.wake.clone(),
            polling.clone(),
        )));
        tasks.push(tokio::spawn(loops::hot_loop(
            self.engine.clone(),
            self.wake.clone(),
            polling,
        )));
        let me = self.clone();
        tasks.push(tokio::spawn(async move { me.scan_loop().await }));
        let me = self.clone();
        tasks.push(tokio::spawn(async move { me.housekeeping_loop().await }));
        let me = self.clone();
        tasks.push(tokio::spawn(async move { me.awake_loop().await }));
        let me = self.clone();
        tasks.push(tokio::spawn(async move { me.update_loop().await }));
        tasks.push(tokio::spawn(self.clone().update_goes_on()));
        if !self.config.first_run {
            let me = self.clone();
            tasks.push(tokio::spawn(async move { me.folder_loop().await }));
        }
        if let Some(rx) = self.engine.provider.take_events() {
            let me = self.clone();
            tasks.push(tokio::spawn(async move { me.event_loop(rx).await }));
        }
        let server = self.clone().serve();
        let mut stop = self.stop.subscribe();
        let result = tokio::select! {
            r = server => r,
            _ = stop.changed() => Ok(()),
            _ = self.restart_now.notified() => Ok(()),
        };
        for t in tasks {
            t.abort();
        }
        self.hang_up().await;
        self.mover.stop().await;
        self.awake.stop();
        // Let go of the Arborclone folder first: a service started next (or
        // this one, on a newly chosen folder) can take it over at once.
        self.release();
        self.rclone.shutdown().await;
        result?;
        #[cfg(unix)]
        let _ = std::fs::remove_file(&self.config.socket);
        Ok(())
    }

    pub fn shutdown(&self) {
        self.stop.send_replace(true);
    }

    /// End the connections still open when the service stops listening.
    /// One being answered gets a moment to finish (the answer to choosing
    /// the folder is on its way just then); the rest are closed. Left
    /// open, a connection kept the pipe's name taken on Windows, and the
    /// service starting again on its new folder ended with "Access is
    /// denied" (the installer check in CI on 9 Dec, D-051).
    async fn hang_up(&self) {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(1);
        loop {
            let open = {
                let mut c = self.conns.lock().unwrap();
                c.retain(|h| !h.is_finished());
                c.len()
            };
            if open == 0 {
                return;
            }
            if std::time::Instant::now() >= until {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        let left: Vec<_> = self.conns.lock().unwrap().drain(..).collect();
        for h in &left {
            h.abort();
        }
        // An aborted task lets go of its connection when it next yields.
        let until = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while left.iter().any(|h| !h.is_finished()) && std::time::Instant::now() < until {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    }

    fn keep_conn(&self, h: tokio::task::AbortHandle) {
        let mut c = self.conns.lock().unwrap();
        c.retain(|h| !h.is_finished());
        c.push(h);
    }

    /// Let go of the Arborclone folder (Windows: disconnect from the sync
    /// root), so another service can connect to it straight away.
    pub fn release(&self) {
        self.engine.provider.disconnect();
    }

    /// Start again once the answer being given is on its way: on the folder
    /// that came back (`back`), or on one newly chosen.
    fn restart_soon(&self, back: bool) {
        self.restart_back.store(back, std::sync::atomic::Ordering::SeqCst);
        self.restart.store(true, std::sync::atomic::Ordering::SeqCst);
        let now = self.restart_now.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(200)).await;
            now.notify_one();
        });
    }

    /// Whether `run` returned to start again on a newly chosen folder.
    pub fn restart_requested(&self) -> bool {
        self.restart.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Whether the Arborclone folder is missing, for showing only: the
    /// last look's answer, at once (D-095).
    fn folder_missing_shown(&self) -> bool {
        !self.mid_move()
            && !self.config.first_run
            && (self.missing_at_start.is_some() || !self.engine.folder_there_shown())
    }

    /// Whether the Arborclone folder is missing: looked at now, for
    /// whatever acts on the answer.
    fn folder_missing(&self) -> bool {
        !self.mid_move()
            && !self.config.first_run
            && (self.missing_at_start.is_some() || !self.engine.folder_there_noted())
    }

    /// What to say about the missing folder, or null: where it should be
    /// (null when not known) and the files that may not be uploaded yet.
    fn folder_missing_json(&self) -> Result<Value> {
        if !self.folder_missing_shown() {
            return Ok(Value::Null);
        }
        let mut unsynced = Vec::new();
        for d in self.engine.drives()? {
            for p in self.engine.unsynced_by_record(d.id)? {
                unsynced.push(json!({ "drive": d.display_name, "path": p }));
            }
        }
        let path = match &self.missing_at_start {
            Some(p) => p.clone(),
            None => Some(self.config.sync_root.clone()),
        };
        Ok(json!({ "path": path, "unsynced": unsynced }))
    }

    /// Whether the missing folder is back, the same one: looked at now.
    fn folder_is_back(&self) -> bool {
        disk_step(|| self.look_whether_back())
    }

    fn look_whether_back(&self) -> bool {
        if self.missing_at_start.is_none() {
            // With no drives there is nothing to wait for: the next start
            // makes a new folder, if its disk is there.
            let unused = self.engine.drives().is_ok_and(|d| d.is_empty())
                && self.config.sync_root.parent().is_some_and(Path::is_dir);
            return unused || self.engine.folder_there();
        }
        if self.mover.unfinished.is_some() {
            return mover::worth_another_start(&self.config.state_dir);
        }
        let mut c = self.config.clone();
        // No place was known: look for one again.
        c.first_run = matches!(self.missing_at_start, Some(None));
        matches!(folder::find(&c, &self.engine.db), Ok(folder::Found::Use(_)))
    }

    /// Start again on the folder that came back: Windows lets go of a
    /// folder whose disk went away, so it is connected anew.
    fn restart_on_folder(&self) {
        self.restart_back.store(true, std::sync::atomic::Ordering::SeqCst);
        self.restart.store(true, std::sync::atomic::Ordering::SeqCst);
        self.restart_now.notify_one();
    }

    /// Watch for the Arborclone folder going away and coming back (D-092).
    async fn folder_loop(&self) {
        let mut missing = false;
        loop {
            tokio::time::sleep(FOLDER_LOOK).await;
            if self.mid_move() {
                if self.mover.unfinished.is_none() {
                    // In the old place still, or on its way to the new one.
                    if !self.engine.folder_there() {
                        self.mover.needs_a_start();
                    }
                    self.engine.take_folder_was_missing();
                    continue;
                }
                // In its new place, which is being put in order.
                if !self.engine.folder_there() {
                    self.mover.folder_went_away();
                }
            }
            // Also when it was gone only between two looks here: a step
            // may have met it, and Windows let go of it.
            let blinked = self.engine.take_folder_was_missing();
            if self.folder_missing() {
                if !missing {
                    missing = true;
                    tracing::warn!(
                        "the {APP_NAME} folder is not at {}: everything waits until it is back",
                        self.config.sync_root.display()
                    );
                }
                if !self.folder_is_back() {
                    continue;
                }
            } else if !missing && !blinked {
                continue;
            }
            tracing::info!("the {APP_NAME} folder is back; carrying on");
            self.restart_on_folder();
            return;
        }
    }

    /// Compare the drive folders with the DB: the stub's only change
    /// detection, and a safety net for missed OS events otherwise.
    async fn scan_loop(&self) {
        loop {
            tokio::time::sleep(self.config.scan_interval).await;
            if let Ok(drives) = self.engine.drives() {
                for d in drives {
                    if d.state == DriveState::Connected {
                        if let Ok(n) = self.engine.scan_drive(d.id) {
                            if n > 0 {
                                self.wake.notify_one();
                            }
                        }
                    }
                }
            }
        }
    }

    async fn event_loop(&self, mut rx: mpsc::UnboundedReceiver<ProviderEvent>) {
        while let Some(ev) = rx.recv().await {
            if let Err(e) = self.engine.handle_event(ev) {
                tracing::warn!("handling a file event: {e:#}");
            }
            self.wake.notify_one();
        }
    }

    async fn serve(self: Arc<Self>) -> Result<()> {
        #[cfg(unix)]
        {
            let path = PathBuf::from(&self.config.socket);
            if path.exists() {
                // A stale socket from a crash, unless another daemon answers.
                if tokio::net::UnixStream::connect(&path).await.is_ok() {
                    bail!("another {APP_NAME} service is already running ({})", path.display());
                }
                std::fs::remove_file(&path)?;
            }
            if let Some(p) = path.parent() {
                std::fs::create_dir_all(p)?;
            }
            let listener = tokio::net::UnixListener::bind(&path)?;
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
            }
            tracing::info!("listening on {}", path.display());
            loop {
                let (s, _) = listener.accept().await?;
                let me = self.clone();
                let t = tokio::spawn(async move { me.handle_conn(s).await });
                self.keep_conn(t.abort_handle());
            }
        }
        #[cfg(windows)]
        {
            use tokio::net::windows::named_pipe::ServerOptions;
            let name = self.config.socket.clone();
            let mut server = ServerOptions::new()
                .first_pipe_instance(true)
                .reject_remote_clients(true)
                .create(&name)?;
            loop {
                server.connect().await?;
                let s = server;
                server = ServerOptions::new().reject_remote_clients(true).create(&name)?;
                let me = self.clone();
                let t = tokio::spawn(async move { me.handle_conn(s).await });
                self.keep_conn(t.abort_handle());
            }
        }
    }

    async fn handle_conn<S: AsyncRead + AsyncWrite + Unpin + Send + 'static>(self: Arc<Self>, s: S) {
        let (r, w) = tokio::io::split(s);
        let w = Arc::new(tokio::sync::Mutex::new(w));
        let mut lines = BufReader::new(r).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            let req: rpc::Request = match serde_json::from_str(&line) {
                Ok(r) => r,
                Err(e) => {
                    let _ = write_line(
                        &w,
                        &json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":e.to_string()}}),
                    )
                    .await;
                    continue;
                }
            };
            let (etx, mut erx) = mpsc::unbounded_channel::<Value>();
            let w2 = w.clone();
            let fwd = tokio::spawn(async move {
                while let Some(ev) = erx.recv().await {
                    let _ = write_line(&w2, &json!({"jsonrpc":"2.0","method":"event","params":ev})).await;
                }
            });
            let result = self.dispatch(&req.method, req.params.clone(), etx).await;
            let _ = fwd.await;
            let resp = match result {
                Ok(v) => json!({"jsonrpc":"2.0","id":req.id,"result":v}),
                Err(e) => json!({"jsonrpc":"2.0","id":req.id,"error":{"code":1,"message":format!("{e:#}")}}),
            };
            if write_line(&w, &resp).await.is_err() {
                return;
            }
            self.wake.notify_one();
        }
    }

    /// "This includes 251 files of Books that were deleted at once.", one
    /// sentence for each unanswered delete that emptying `ids` would touch.
    fn deleted_at_once(&self, ids: &[i64]) -> Result<Vec<String>> {
        let names = self.drive_names()?;
        Ok(self
            .engine
            .unanswered_in(ids)?
            .into_iter()
            .map(|m| {
                let one = m.files == 1;
                format!(
                    "This includes {} file{} of {} that {} deleted at once.",
                    m.files,
                    if one { "" } else { "s" },
                    names.get(&m.drive_id).map(String::as_str).unwrap_or("a drive"),
                    if one { "was" } else { "were" }
                )
            })
            .collect())
    }

    fn drive_names(&self) -> Result<std::collections::HashMap<DriveId, String>> {
        Ok(self
            .engine
            .drives()?
            .into_iter()
            .map(|d| (d.id, d.display_name))
            .collect())
    }

    fn settings_json(&self) -> Result<Value> {
        let db = &self.engine.db;
        let poll = db
            .setting("poll_interval_secs")?
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(self.engine.settings.default_poll_secs);
        let ignore: Vec<String> = db
            .setting("extra_ignore")?
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        Ok(json!({
            "bandwidth_limit": db.setting("bandwidth_limit")?.unwrap_or_else(|| "off".into()),
            "poll_minutes": poll / 60,
            // Detailed logging (SERVICE-BATCH 1.6), off by itself at
            // `detailed_logging_until` (ms).
            "detailed_logging": self.engine.detailed_logging_until()?.is_some(),
            // Network: keep this computer awake while syncing (1.3).
            "keep_awake": self.engine.keep_awake_on()?,
            // Notifications: a new version is available (3.4), on by
            // default; off, nothing is ever asked.
            "update_check": update::Updates::is_on(&self.engine.db)?,
            // General: empty the Trash by itself after 7, 30 or 90 days, or
            // null for Never (3.2).
            "trash_auto_empty_days": self.engine.auto_empty_days()?,
            "detailed_logging_until": self.engine.detailed_logging_until()?,
            "ignore": ignore,
            "builtin_ignore": arborclone_core::ignore::DEFAULT_PATTERNS,
            "sync_root": self.config.sync_root,
            // Chosen on first run only, before any cloud is added (item 8).
            "sync_root_can_change": self.config.first_run || self.engine.drives()?.is_empty(),
            // The wizard starts with the folder step (finding 2).
            "first_run": self.config.first_run,
            // The folder chosen on first run could not be connected (D-039).
            "location_error": location_error(&self.config.state_dir),
            "state_dir": self.config.state_dir,
            // The app's own choices (UI batch 2): appearance, the Empty
            // Trash question, notifications, window sizes.
            "ui": ui_settings(db.setting(UI_SETTINGS)?.as_deref()),
        }))
    }

    /// A drive's folder on disk.
    pub fn folder(&self, d: &Drive) -> PathBuf {
        self.engine.provider.content_path(d, &RelPath::root())
    }

    fn drive_json(&self, d: &Drive) -> Value {
        json!({
            "id": d.id,
            "name": d.display_name,
            "folder": self.folder(d),
            "cloud_folder": d.root_path,
            "location": d.location(),
        })
    }

    fn drive_arg(&self, p: &Value) -> Result<Drive> {
        if let Some(id) = p.get("drive_id").and_then(Value::as_i64) {
            return self.engine.drive(id);
        }
        let name = p
            .get("drive")
            .and_then(Value::as_str)
            .ok_or_else(|| anyhow!("which cloud drive?"))?;
        self.engine.drive_by_name(name)
    }

    fn path_arg(p: &Value) -> Result<RelPath> {
        let s = p.get("path").and_then(Value::as_str).unwrap_or("");
        RelPath::new(s).ok_or_else(|| anyhow!("invalid path {s:?}"))
    }

    /// Every item of "What needs attention", with the record dismissals
    /// keep of it. Each carries `at` (when first seen; a conflict, when it
    /// was found), `drive_id`, `drive` and `service` (SERVICE-BATCH 2.3);
    /// titles leave the drive to the meta line. (Not `async`: `status` asks
    /// for it every few seconds and must not wait for rclone, D-095.)
    fn attention_items(&self) -> Result<Vec<(attention::Shown, Value)>> {
        let e = &self.engine;
        let drives = e.drives()?;
        let mut services: std::collections::HashMap<DriveId, String> = Default::default();
        for d in &drives {
            services.insert(d.id, e.service_shown(d));
        }
        let name = |id: DriveId| {
            drives
                .iter()
                .find(|d| d.id == id)
                .map(|d| d.display_name.clone())
                .unwrap_or_else(|| "a cloud drive".into())
        };
        let mut items = Vec::new();
        // The Arborclone folder itself comes before everything (D-092).
        if self.folder_missing_shown() {
            let f = self.folder_missing_json()?;
            items.push(json!({
                "kind": "folder",
                "title": FOLDER_MISSING_TITLE,
                "text": folder_missing_text(f["path"].as_str()),
            }));
        }
        // A move that waits for the person to close a file.
        if let Some(s) = self.mover.shown().filter(|s| s.stage == "open") {
            items.push(json!({
                "kind": "move_open",
                "files": s.files,
                "title": mover::open_title(&s),
                "text": mover::open_text(&s),
            }));
        }
        // A move of the folder that did not work (D-101).
        if let Some(o) = mover::result(&e.db).filter(|o| !o.ok) {
            items.push(json!({
                "kind": "move",
                "move_id": o.id,
                "to": o.to,
                "title": mover::FAILED_TITLE,
                "text": mover::failed_text(&o),
            }));
        }
        for d in &drives {
            if d.state == DriveState::Connected {
                if let Some(why) = &d.attention {
                    items.push(json!({
                        "kind": "drive",
                        "drive_id": d.id,
                        "title": "Syncing has stopped",
                        "text": why,
                    }));
                }
            }
        }
        // A sign-in that works and sees nothing at all where the
        // drive held files (D-061).
        for d in &drives {
            if let Some(held) = e.shows_nothing(d).ok().flatten() {
                let service = e.service_shown(d);
                let who = e.account_of(d).map(|a| format!(" ({})", a.name)).unwrap_or_default();
                items.push(json!({
                    "kind": "empty",
                    "drive_id": d.id,
                    "title": "Nothing shows in the cloud",
                    "text": format!(
                        "There {}. Nothing was deleted from {service}. If you emptied it yourself, choose \u{201c}I emptied it\u{201d}. If not, you may be signed in to the wrong account{who}: remove {} and add it again.",
                        if held == 1 { "was 1 file".to_string() } else { format!("were {held} files") },
                        d.display_name
                    ),
                }));
            }
        }
        // A sign-in that has to be made again: one item per
        // sign-in, whatever number of folders is connected on it.
        let mut asked: Vec<String> = Vec::new();
        for d in &drives {
            if d.state != DriveState::Connected || asked.contains(&d.remote_name) {
                continue;
            }
            if let Some(text) = e.sign_in_needed(d.id) {
                asked.push(d.remote_name.clone());
                let kind = e.sign_in_type(d.id);
                let service = shown_name(&kind);
                items.push(json!({
                    "kind": "sign_in",
                    "drive_id": d.id,
                    "remote": d.remote_name,
                    "title": format!("Sign in to {service} again"),
                    "text": text,
                }));
            }
        }
        for op in e.failed_steps()? {
            let upload = e.failed_is_upload(&op);
            let what = if upload {
                "upload"
            } else {
                arborclone_core::engine::ops::failed_action(&op.kind)
            };
            let title = if op.path.is_root() {
                format!("Could not {what} this cloud drive")
            } else {
                format!("Could not {what} \u{201c}{}\u{201d}", op.path.name())
            };
            items.push(json!({
                "kind": "failed",
                "id": op.id,
                "drive_id": op.drive_id,
                "path": op.path,
                "title": title,
                "text": if upload {
                    concat!(app_name!(), " tried several times. The file is safe on this computer.")
                } else {
                    concat!(app_name!(), " tried several times. Nothing was deleted.")
                },
                "details": op.last_error,
            }));
        }
        // One item per conflict (SERVICE-BATCH 2.2), with what Show in
        // folder selects: the copy kept beside the file.
        for c in e.open_conflicts()? {
            let copy = drives
                .iter()
                .find(|d| d.id == c.drive_id)
                .map(|d| e.provider.content_path(d, &c.conflict_copy_path));
            items.push(json!({
                "kind": "conflict",
                "conflict_id": c.id,
                "drive_id": c.drive_id,
                "path": c.path,
                "local_path": copy,
                "at": c.detected_at,
                "title": format!("\u{201c}{}\u{201d} changed in two places", c.path.name()),
                "text": concat!(app_name!(), " kept both. Yours is next to it as a conflict copy."),
            }));
        }
        for d in &drives {
            for i in e.db.unsyncable_items(d.id)? {
                items.push(json!({
                    "kind": "unsyncable",
                    "drive_id": d.id,
                    "path": i.path,
                    "local_path": e.provider.content_path(d, &i.path),
                    "title": format!("\u{201c}{}\u{201d} is not synced", i.path.name()),
                    "text": i.unsyncable,
                }));
            }
        }
        // Many files of a drive deleted at once (D-118): put them back, or
        // leave them. Until then nothing empties them by itself.
        for m in e.mass_deletes()? {
            let one = m.files == 1;
            items.push(json!({
                "kind": "deleted",
                "mass_id": m.id,
                "drive_id": m.drive_id,
                "files": m.files,
                "at": m.at,
                "title": format!(
                    "{} file{} of {} {} deleted",
                    m.files,
                    if one { "" } else { "s" },
                    name(m.drive_id),
                    if one { "was" } else { "were" }
                ),
                "text": format!(
                    "{} in {} and still in the cloud.",
                    if one { "It's" } else { "They're" },
                    arborclone_core::trash_name()
                ),
            }));
        }
        let mut out: Vec<(attention::Shown, Value)> = items
            .into_iter()
            .map(|mut v| {
                let kind = v["kind"].as_str().unwrap_or("").to_string();
                let (key, ongoing, upto) = match kind.as_str() {
                    "conflict" => {
                        let id = v["conflict_id"].as_i64().unwrap_or(0);
                        (format!("conflict:{id}"), false, id)
                    }
                    "folder" => ("folder".to_string(), true, 0),
                    "deleted" => (format!("deleted:{}", v["mass_id"]), true, 0),
                    "move_open" => ("move_open".to_string(), true, 0),
                    "move" => {
                        let id = v["move_id"].as_str().unwrap_or("");
                        (format!("move:{id}"), false, id.parse().unwrap_or(0))
                    }
                    "sign_in" => (format!("sign_in:{}", v["remote"].as_str().unwrap_or("")), true, 0),
                    "failed" => (format!("failed:{}", v["id"]), true, 0),
                    "unsyncable" => (
                        format!("unsyncable:{}:{}", v["drive_id"], v["path"].as_str().unwrap_or("")),
                        true,
                        0,
                    ),
                    other => (format!("{other}:{}", v["drive_id"]), true, 0),
                };
                v["key"] = json!(key);
                if let Some(id) = v["drive_id"].as_i64() {
                    v["drive"] = json!(name(id));
                    v["service"] = json!(services.get(&id));
                }
                (attention::Shown { key, ongoing, upto }, v)
            })
            .collect();
        // When each was first seen, kept beside the dismissals.
        let _one = self.dismissals.lock().unwrap();
        let mut seen: attention::FirstSeen =
            e.db.setting(attention::FIRST_SEEN)?
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default();
        let keys: Vec<String> = out
            .iter()
            .filter(|(_, v)| v["at"].is_null())
            .map(|(s, _)| s.key.clone())
            .collect();
        if attention::note_first_seen(&mut seen, &keys, arborclone_core::db::now_ms()) {
            e.db.set_setting(attention::FIRST_SEEN, &serde_json::to_string(&seen)?)?;
        }
        for (s, v) in &mut out {
            if v["at"].is_null() {
                v["at"] = json!(seen.get(&s.key));
            }
        }
        Ok(out)
    }

    /// The items to show, and how many dismissed ones are still going on.
    fn attention_view(&self) -> Result<(Vec<Value>, usize)> {
        let all = self.attention_items()?;
        let e = &self.engine;
        let _one = self.dismissals.lock().unwrap();
        let mut d = attention::parse(e.db.setting(attention::SETTING)?.as_deref());
        let shown: Vec<attention::Shown> = all.iter().map(|(s, _)| s.clone()).collect();
        if attention::update(&mut d, &shown, arborclone_core::db::now_ms(), self.started_ms) {
            e.db.set_setting(attention::SETTING, &serde_json::to_string(&d)?)?;
        }
        let mut out = Vec::new();
        let mut still = 0;
        for (s, v) in all {
            if attention::hidden(&d, &s) {
                still += usize::from(s.ongoing);
            } else {
                out.push(v);
            }
        }
        Ok((out, still))
    }

    /// One RPC method. `events` receives notifications for the caller.
    pub async fn dispatch(
        self: &Arc<Self>,
        method: &str,
        p: Value,
        events: mpsc::UnboundedSender<Value>,
    ) -> Result<Value> {
        let e = &self.engine;
        // Nothing is connected before the Arborclone folder is chosen
        // (finding 2 of the 4 Dec retest).
        if self.config.first_run
            && matches!(
                method,
                "drive.add" | "drive.sign_in" | "drive.connect" | "drive.import" | "drive.bring_in"
            )
        {
            bail!("Choose where your {APP_NAME} folder goes first.");
        }
        // Nothing begins while the folder is being moved, and a move waits
        // for what is under way (D-101).
        let _work = if mover::NOT_DURING_A_MOVE.contains(&method) {
            let work = e.begin_work();
            // With the folder gone for good in the middle of a move, a new
            // one is the only way on: the move is given up with it.
            if work.is_none() && !(method == "folder.start_new" && self.folder_missing()) {
                if self.updating() {
                    bail!("{APP_NAME} is being updated. Try again in a moment.");
                }
                bail!(mover::being_moved());
            }
            work
        } else {
            None
        };
        Ok(match method {
            "status" => {
                let drives = e.drives()?;
                let pending = e.db.ops(Some("pending"))?.len();
                let failed = e.failed_steps()?.len();
                let conflicts = e.open_conflicts()?.len();
                let mut unsyncable = 0;
                for d in &drives {
                    unsyncable += e.db.unsyncable_items(d.id)?.len();
                }
                let all_paused = !drives.is_empty() && drives.iter().all(|d| d.paused);
                let held = drives
                    .iter()
                    .filter(|d| d.state == DriveState::Connected && d.attention.is_some())
                    .count();
                // Services that refuse an account as a whole for now
                // (D-055): said in the headline, and not as something
                // that needs the user.
                let mut waiting: Vec<String> = drives
                    .iter()
                    .filter(|d| d.state == DriveState::Connected && !d.paused && e.waiting_for_service(d.id).is_some())
                    .map(|d| e.service_shown(d))
                    .collect();
                waiting.sort_unstable();
                waiting.dedup();
                // A sign-in the user has to make again (D-056) does need
                // the user.
                let sign_in = drives
                    .iter()
                    .filter(|d| d.state == DriveState::Connected && e.sign_in_needed(d.id).is_some())
                    .count();
                // A drive whose cloud shows nothing any more (D-061).
                let empty = drives
                    .iter()
                    .filter(|d| e.shows_nothing(d).ok().flatten().is_some())
                    .count();
                // A download Windows asked for has no step waiting, and is
                // still work going on (D-062).
                let moving = e
                    .transfers
                    .list()
                    .iter()
                    .filter(|t| t.state == arborclone_core::engine::progress::TransferState::Running)
                    .count();
                // Something needs the user: an item shown in "What needs
                // attention", or a problem still going on, dismissed or not.
                // Conflicts dismissed stay quiet until a new one (D-072).
                let (shown, _) = self.attention_view()?;
                let move_now = self.mover.shown();
                let state = if move_now.is_some() {
                    "Syncing".to_string()
                } else {
                    headline_state(
                        self.config.first_run || drives.is_empty(),
                        !shown.is_empty() || failed > 0 || unsyncable > 0 || held > 0 || sign_in > 0 || empty > 0,
                        all_paused,
                        &waiting,
                        pending + moving,
                    )
                };
                json!({
                    "app": APP_NAME,
                    "version": VERSION,
                    "commit": arborclone_core::BUILD_COMMIT,
                    "state": state,
                    "pending": pending,
                    "failed": failed,
                    "drives": drives.len(),
                    "trash": e.trash_summary()?,
                    // The newest trash entry: the tray tells the user once per
                    // new delete (item 16 of the alpha.1 trial list).
                    "trash_latest": e.trash_list()?.iter().map(|t| t.id).max().unwrap_or(0),
                    // A drive's main folder that was not let go (D-117): the
                    // tray says once how to take it off this computer.
                    "kept": e.last_kept(),
                    "conflicts": conflicts,
                    "unsyncable": unsyncable,
                    "drives_needing_attention": held + sign_in + empty,
                    "waiting_for": waiting,
                    // Files moving now, and one line for the tray (D-062).
                    "transfers": e.transfers.list(),
                    "transfer_line": e.transfers.summary(),
                    "rclone": format!("{:?}", self.rclone.state()),
                    // For Advanced's rclone line (SERVICE-BATCH 1.6): as
                    // rclone gave it when it started, without the "v".
                    "rclone_version": self.rclone_version(),
                    // Windows holds the service's request to stay awake
                    // (SERVICE-BATCH 1.3; read by the kit's check 16).
                    "keep_awake_held": self.awake.record() & 1 != 0,
                    // A new version found and not noticed yet, and the one
                    // found at all, for About (3.4).
                    "update_notice": match &self.updates {
                        Some(u) => json!(u.notice(&e.db)?),
                        None => Value::Null,
                    },
                    "update_found": match &self.updates {
                        Some(u) => json!(u.found(&e.db)?),
                        None => Value::Null,
                    },
                    // The panel's card, and whether About can offer
                    // "Update now" (docs/plans/updater.md).
                    "update": match &self.updates {
                        Some(u) => {
                            let (up, down) = self.running_transfers();
                            u.card(&e.db, e.now(), up, down)?
                        }
                        None => Value::Null,
                    },
                    "update_can": self.updates.as_ref().is_some_and(|u| u.can_install()),
                    "sync_root": self.config.sync_root,
                    // The Arborclone folder is missing (D-092): where it
                    // should be and what may not be uploaded yet, or null.
                    "folder_missing": self.folder_missing_json()?,
                    // The Arborclone folder is being moved (D-101): how far
                    // it is, or null; and how the last move ended, until
                    // that was shown.
                    "move": move_now,
                    "move_result": mover::result(&e.db),
                })
            }
            // "Try again" on the missing folder.
            "folder.retry" => {
                if !self.folder_missing() {
                    return Ok(json!({ "found": true }));
                }
                let found = self.folder_is_back();
                if found {
                    self.restart_soon(true);
                }
                json!({ "found": found })
            }
            // "Start with a new folder..." after the question: every drive
            // is disconnected, nothing is deleted from a cloud.
            "folder.start_new" => {
                if !self.folder_missing() {
                    bail!("The {APP_NAME} folder is there. Nothing was changed.");
                }
                let path = p
                    .get("path")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| anyhow!("which folder?"))?;
                // Judged like the folder of a first run: the missing one
                // counts for nothing here.
                let checked = match disk_step(|| {
                    check_location(Path::new(path), &self.config.state_dir.join("not-chosen-yet"))
                }) {
                    Ok(p) => p,
                    Err(reason) => return Ok(json!({ "ok": false, "reason": reason })),
                };
                if !p.get("confirm").and_then(Value::as_bool).unwrap_or(false) {
                    return Ok(json!({ "ok": true, "path": checked, "changed": false }));
                }
                if self.folder_is_back() {
                    bail!("The {APP_NAME} folder is back. Nothing was changed.");
                }
                std::fs::create_dir_all(&checked).with_context(|| format!("creating {}", checked.display()))?;
                *self.folder_before.lock().unwrap() = chosen_location(&self.config.state_dir);
                let gone = e.give_up_folder()?;
                // The new folder is the one from now on; the next start
                // would hold on an empty folder it does not know.
                arborclone_core::folder::remember_folder(&e.db, &checked)?;
                write_location(&self.config.state_dir, &checked)?;
                let _ = std::fs::remove_file(location_error_file(&self.config.state_dir));
                tracing::info!(
                    "the {APP_NAME} folder was given up; {} drive(s) disconnected, starting with {}",
                    gone.len(),
                    checked.display()
                );
                // A move that waited for the missing folder is given up with it.
                if let Some(r) = &self.mover.unfinished {
                    tracing::warn!(
                        "the move from {} to {} was given up with it; what is at either place stays there",
                        r.from.display(),
                        r.to.display()
                    );
                }
                arborclone_core::moving::Record::done(&self.config.state_dir)?;
                self.restart_soon(false);
                json!({ "ok": true, "path": checked, "changed": true })
            }
            "drive.list" => {
                let mut out = Vec::new();
                // Drives with an item shown in What needs attention: by
                // the item's drive, or for a sign-in, every drive on it.
                let (shown, _) = self.attention_view()?;
                let drives = e.drives()?;
                let needs = |d: &Drive| shown.iter().any(|a| attention::marks_drive(a, d.id, &d.remote_name));
                for d in drives.iter().cloned() {
                    // The service the files are really in, through any
                    // alias or other wrapper (SERVICE-BATCH 2.5).
                    let service_type = e.service_type(&d);
                    // What it is doing, in words (SERVICE-BATCH 2.1).
                    let mut status = e.drive_status(&d, needs(&d), &service_type);
                    if d.state == DriveState::Connected && self.mid_move() {
                        status.key = "paused";
                        status.text = "Paused".into();
                    }
                    out.push(json!({
                        "status": status.key,
                        "status_text": status.text,
                        "id": d.id,
                        "name": d.display_name,
                        "service": shown_name(&service_type),
                        "service_type": service_type,
                        "remote": d.remote_name,
                        "type": d.provider_type,
                        "state": d.state,
                        "paused": d.paused,
                        "imported": d.imported,
                        "folder": self.folder(&d),
                        // The folder of the cloud it shows ("" = all of it).
                        "cloud_folder": d.root_path,
                        // How it tells a changed file from an unchanged
                        // one (D-050): a word for programs, a sentence
                        // for the drive's details.
                        "compared_by": self.engine.compare_method(&d).key(),
                        "compared_by_text": self.engine.compare_method(&d).describe(),
                        "location": d.location(),
                        "attention": d.attention,
                        // The service refuses the account for now: plain
                        // words, or null (D-055).
                        "waiting": e.waiting_for_service(d.id),
                        // The account the sign-in is for, as the service
                        // names it, or null (D-061).
                        "account": e.account_of(&d).map(|a| a.name),
                        "account_kind": e.account_of(&d).map(|a| a.kind),
                        // When the drive was last looked at in full, or
                        // null (SERVICE-BATCH 1.4).
                        "last_checked_at": e.last_checked(d.id)?,
                        // Its own check interval in minutes, or null for
                        // "Same as General" (SERVICE-BATCH 1.5).
                        "interval_minutes": e.drive_interval(d.id)?,
                        // Its page on the web when known without asking the
                        // cloud; drive.web_url finds it (SERVICE-BATCH 1.1).
                        "web_url": e.web_url_known(d.id)?,
                    }));
                }
                Value::Array(out)
            }
            // Storage used (SERVICE-BATCH 1.4): asked at most once every
            // 10 minutes per drive; what the service does not report is null.
            // A drive's own check interval in minutes, or null for "Same as
            // General" (SERVICE-BATCH 1.5).
            "drive.set_interval" => {
                let d = self.drive_arg(&p)?;
                let minutes = p.get("minutes").and_then(Value::as_i64);
                e.set_drive_interval(d.id, minutes)?;
                json!({"minutes": e.drive_interval(d.id)?, "poll_minutes": e.drive(d.id)?.poll_interval_secs / 60})
            }
            // Save a report for troubleshooting (SERVICE-BATCH 1.7): one
            // zip where the person chose, sent nowhere.
            "report.save" => {
                let to = p
                    .get("path")
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
                    .ok_or_else(|| anyhow!("where should the report go?"))?;
                self.save_report(Path::new(to)).await?
            }
            // A drive's page on its service's website, or null (1.1).
            // Check for updates in About (SERVICE-BATCH 3.4): asked by the
            // person, so it asks at once, the switch on or off.
            "update.check" => {
                let Some(u) = &self.updates else {
                    bail!("checking for a new version is not part of this build");
                };
                let o = u.check(&e.db, e.now()).await?;
                json!({
                    "latest": o.found.is_none(),
                    "version": o.found.as_ref().map(|f| f.version.clone()),
                    "url": o.found.as_ref().map(|f| f.url.clone()),
                })
            }
            // Update now, Cancel while uploads finish, and x on the card.
            "update.install" => {
                self.begin_update(text_arg(&p, "version", "which version?")?)?;
                json!({})
            }
            "update.cancel" => json!({ "cancelled": self.updates.as_ref().is_some_and(|u| u.cancel()) }),
            "update.later" => {
                let v = text_arg(&p, "version", "which version?")?;
                if let Some(u) = &self.updates {
                    u.later(&e.db, v, e.now())?;
                }
                json!({})
            }
            // The notice for a new version was given.
            "update.noted" => {
                let v = p
                    .get("version")
                    .and_then(Value::as_str)
                    .ok_or_else(|| anyhow!("which version?"))?;
                update::Updates::noted(&e.db, v)?;
                json!({})
            }
            "drive.web_url" => {
                let d = self.drive_arg(&p)?;
                json!({ "url": e.web_url(d.id).await? })
            }
            // Search of names (SERVICE-BATCH 3.1): the index only, no
            // cloud call. Each result with its drive's name and service.
            "search" => {
                let q = p
                    .get("q")
                    .and_then(Value::as_str)
                    .ok_or_else(|| anyhow!("what to look for?"))?;
                let limit = p.get("limit").and_then(Value::as_u64).unwrap_or(50) as usize;
                let hits = e.search(q, limit)?;
                let mut drives: std::collections::HashMap<i64, (String, String)> = std::collections::HashMap::new();
                let mut out = Vec::with_capacity(hits.len());
                for h in hits {
                    let (drive, service) = match drives.entry(h.drive_id) {
                        std::collections::hash_map::Entry::Occupied(o) => o.into_mut(),
                        std::collections::hash_map::Entry::Vacant(slot) => {
                            let d = e.drive(h.drive_id)?;
                            let service = e.service_shown(&d);
                            slot.insert((d.display_name, service))
                        }
                    };
                    let mut v = serde_json::to_value(&h)?;
                    v["drive"] = json!(drive);
                    v["service"] = json!(service);
                    out.push(v);
                }
                Value::Array(out)
            }
            // Show in folder and Open on a result: the item and the folders
            // on its path as placeholders (nothing downloaded), and where.
            "search.place" => {
                let d = self.drive_arg(&p)?;
                let path = p
                    .get("path")
                    .and_then(Value::as_str)
                    .and_then(RelPath::new)
                    .ok_or_else(|| anyhow!("which item?"))?;
                let e2 = e.clone();
                let local = tokio::task::spawn_blocking(move || e2.place(d.id, &path)).await??;
                json!({ "local_path": local })
            }
            // The menu of one file or folder (D-114): what can be done with
            // it now. Reads only; no cloud is asked.
            "item.actions" => {
                let d = self.drive_arg(&p)?;
                let path = Self::path_arg(&p)?;
                serde_json::to_value(e.item_actions(d.id, &path).await?)?
            }
            // "Download now": once, without a mark. Whether there is room
            // is answered at once; the downloads go on beside this.
            "item.download" => {
                let d = self.drive_arg(&p)?;
                let path = Self::path_arg(&p)?;
                let e2 = e.clone();
                let r = tokio::task::spawn_blocking(move || e2.download_now(d.id, &path)).await??;
                self.wake.notify_one();
                match r {
                    DownloadNow::Started => json!({ "started": true }),
                    DownloadNow::NoRoom(n) => json!({
                        "started": false,
                        "disk": mover::disk_name(&n.at),
                        "needed": n.needed,
                        "free": n.free,
                    }),
                }
            }
            // "Free up space": what is always kept stays, and so do files
            // that changed or are open, which are named in the answer.
            "item.free" => {
                let d = self.drive_arg(&p)?;
                let path = Self::path_arg(&p)?;
                let e2 = e.clone();
                let left = tokio::task::spawn_blocking(move || e2.free_unkept(d.id, &path)).await??;
                json!({ "left": left })
            }
            // The page of an item in the Trash, which the cloud still has.
            "trash.web_url" => {
                let id = p
                    .get("id")
                    .and_then(Value::as_i64)
                    .ok_or_else(|| anyhow!("which trash entry?"))?;
                json!({ "url": e.trash_web_url(id).await? })
            }
            "drive.about" => {
                let d = self.drive_arg(&p)?;
                let a = e.drive_about(d.id).await?;
                json!({"total": a.total, "used": a.used, "free": a.free})
            }
            "drive.services" => {
                let provs = e.api.config_providers().await?;
                // Wrappers and the local disk are advanced mode (§6.4).
                let advanced = p.get("advanced").and_then(Value::as_bool).unwrap_or(false);
                Value::Array(
                    provs
                        .into_iter()
                        .filter(|p| {
                            !p.hide
                                && !NOT_A_SYNC_FOLDER.contains(&p.name.as_str())
                                && (advanced || !ADVANCED_ONLY_SERVICES.contains(&p.name.as_str()))
                        })
                        .map(|p| json!({"type": p.name, "name": arborclone_core::engine::drives::service_name(&p.name), "description": p.description}))
                        .collect(),
                )
            }
            "drive.add" | "drive.sign_in" => {
                let kind = p
                    .get("type")
                    .and_then(Value::as_str)
                    .ok_or_else(|| anyhow!("which kind of cloud storage?"))?;
                let name = p.get("name").and_then(Value::as_str);
                let root = p.get("root_path").and_then(Value::as_str).unwrap_or("");
                let params: Map<String, Value> =
                    p.get("params").and_then(Value::as_object).cloned().unwrap_or_default();
                let mut unanswered = Vec::new();
                let mut ask = |q: &arborclone_rclone::ConfigQuestion| {
                    unanswered.push(q.name.clone());
                    Answer::Cancel
                };
                let ev = events.clone();
                let mut on_event = move |fe: FlowEvent| {
                    if let FlowEvent::OpenBrowser(url) = fe {
                        let _ = ev.send(json!({"open_browser": url}));
                    }
                };
                // `drive.sign_in`: the wizard signs in first and picks the
                // whole cloud or one folder afterwards (D-034).
                let r = if method == "drive.sign_in" {
                    e.sign_in(kind, service_name(kind), params, &mut ask, &mut on_event)
                        .await
                        .map(|remote| json!({"remote": remote}))
                } else {
                    e.add_drive(kind, name, params, root, &mut ask, &mut on_event)
                        .await
                        .map(|d| self.drive_json(&d))
                };
                match r {
                    Ok(v) => v,
                    Err(err) if !unanswered.is_empty() => {
                        bail!(
                            "{err:#}. Provide these settings with --param name=value: {}",
                            unanswered.join(", ")
                        )
                    }
                    Err(err) => return Err(err),
                }
            }
            // The button of the "Sign in to ... again" item (D-056).
            "drive.sign_in_again" => {
                let id = p
                    .get("drive_id")
                    .and_then(Value::as_i64)
                    .ok_or_else(|| anyhow!("which cloud?"))?;
                let ev = events.clone();
                let mut on_event = move |fe: FlowEvent| {
                    if let FlowEvent::OpenBrowser(url) = fe {
                        let _ = ev.send(json!({"open_browser": url}));
                    }
                };
                let d = e.sign_in_again(id, &mut |_| Answer::Cancel, &mut on_event).await?;
                self.drive_json(&d)
            }
            "drive.connect" if p.get("drive_id").is_some() => {
                // A disconnected drive, again: its own account and folder.
                let d = self.drive_arg(&p)?;
                let d = e.reconnect(d.id).await?;
                self.drive_json(&d)
            }
            "drive.connect" => {
                let spec = p
                    .get("remote")
                    .and_then(Value::as_str)
                    .ok_or_else(|| anyhow!("which remote?"))?;
                // `remote`, or the rclone form `remote:Folder/Subfolder`.
                let (remote, mut root) = arborclone_core::scope::parse_location(spec)?;
                if let Some(r) = p.get("root_path").and_then(Value::as_str) {
                    root = arborclone_core::scope::normalize_root(r)?;
                }
                let d = e
                    .connect_folder(&remote, &root, p.get("name").and_then(Value::as_str))
                    .await?;
                self.drive_json(&d)
            }
            "drive.accounts" => {
                let kind = p.get("type").and_then(Value::as_str).unwrap_or("");
                serde_json::to_value(e.accounts(kind).await?)?
            }
            "drive.folders" => {
                let remote = p
                    .get("remote")
                    .and_then(Value::as_str)
                    .ok_or_else(|| anyhow!("which remote?"))?;
                let path = p.get("path").and_then(Value::as_str).unwrap_or("");
                let path = arborclone_core::scope::normalize_root(path)?;
                json!({"path": path, "folders": e.list_folders(remote, &path).await?})
            }
            "drive.check_folder" => {
                let remote = p
                    .get("remote")
                    .and_then(Value::as_str)
                    .ok_or_else(|| anyhow!("which remote?"))?;
                let root = p.get("root_path").and_then(Value::as_str).unwrap_or("");
                serde_json::to_value(e.check_folder(remote, root).await?)?
            }
            // Settings > Advanced, "Cloud drives from your own rclone setup"
            // (D-090): what the person's own file holds, then the chosen ones.
            "drive.bring_in_candidates" => serde_json::to_value(
                e.bring_in_candidates(self.person_rclone.as_deref(), BRING_IN_HIDDEN_TYPES)
                    .await?,
            )?,
            "drive.bring_in" => {
                let names: Vec<String> = p
                    .get("names")
                    .and_then(Value::as_array)
                    .ok_or_else(|| anyhow!("which sign-ins?"))?
                    .iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect();
                let person = self
                    .person_rclone
                    .as_deref()
                    .ok_or_else(|| anyhow!("There is no rclone settings file on this computer."))?;
                let done = e.bring_in(person, &names).await?;
                Value::Array(
                    done.into_iter()
                        .map(|b| {
                            json!({
                                "name": b.name,
                                "drive": b.drive.map(|d| json!({"id": d.id, "name": d.display_name})),
                                "error": b.error,
                            })
                        })
                        .collect(),
                )
            }
            "drive.import" => {
                let added = e.import_remotes().await?;
                Value::Array(
                    added
                        .into_iter()
                        .map(|d| json!({"id": d.id, "name": d.display_name}))
                        .collect(),
                )
            }
            "drive.remove" => {
                let d = self.drive_arg(&p)?;
                let recover = p.get("recover").and_then(Value::as_bool).unwrap_or(false);
                let forget = p.get("forget").and_then(Value::as_bool).unwrap_or(false);
                let sign_out = p.get("sign_out").and_then(Value::as_bool).unwrap_or(false);
                let recovered = if d.state == DriveState::Connected {
                    e.disconnect(d.id, recover).await?
                } else {
                    None
                };
                if forget || sign_out {
                    e.forget_drive(d.id, sign_out).await?;
                }
                json!({"name": d.display_name, "recovered": recovered})
            }
            // Remove for good (D-061): what it will do, then do it.
            "drive.remove_preview" => {
                let d = self.drive_arg(&p)?;
                serde_json::to_value(e.remove_preview(d.id)?)?
            }
            // What needs attention: the drive's cloud was emptied on purpose.
            "drive.emptied_ok" => {
                let d = self.drive_arg(&p)?;
                e.emptied_on_purpose(d.id)?;
                json!({ "ok": true })
            }
            "drive.remove_for_good" => {
                let d = self.drive_arg(&p)?;
                let keep = p.get("keep_unsynced").and_then(Value::as_bool).unwrap_or(false);
                serde_json::to_value(e.remove_drive(d.id, keep).await?)?
            }
            "drive.rename" => {
                let d = self.drive_arg(&p)?;
                let new = p
                    .get("new_name")
                    .and_then(Value::as_str)
                    .ok_or_else(|| anyhow!("new name?"))?;
                let old_dir = self.folder(&d);
                let nd = e.rename_drive(d.id, new)?;
                if old_dir.exists() {
                    std::fs::rename(&old_dir, self.folder(&nd))?;
                }
                json!({"name": nd.display_name})
            }
            "drive.pause" | "drive.resume" => {
                let d = self.drive_arg(&p)?;
                e.set_paused(d.id, method == "drive.pause")?;
                self.awake_now.notify_one();
                self.wake.notify_one();
                json!({"name": d.display_name, "paused": method == "drive.pause"})
            }
            "pause_all" | "resume_all" => {
                for d in e.drives()? {
                    e.set_paused(d.id, method == "pause_all")?;
                }
                self.awake_now.notify_one();
                self.wake.notify_one();
                json!({"paused": method == "pause_all"})
            }
            "ls" => {
                let d = self.drive_arg(&p)?;
                let path = Self::path_arg(&p)?;
                if e.db.listed_at(d.id, &path)?.is_none() {
                    e.index_dir(&d, &path).await?;
                }
                let kids = e.db.children(d.id, &path)?;
                Value::Array(
                    kids.into_iter()
                        .map(|i| {
                            json!({
                                "name": i.path.name(),
                                "is_dir": i.is_dir,
                                "size": i.remote.as_ref().map(|r| r.size),
                                "state": i.local_state,
                                "pinned": i.pinned,
                                "unsyncable": i.unsyncable,
                            })
                        })
                        .collect(),
                )
            }
            "open" => {
                let d = self.drive_arg(&p)?;
                let path = Self::path_arg(&p)?;
                e.handle_event(ProviderEvent::HydrationRequested {
                    drive: d.id,
                    path: path.clone(),
                })?;
                e.run_until_idle(false, 50).await?;
                json!({"path": self.engine.provider.content_path(&d, &path)})
            }
            "download" => {
                let d = self.drive_arg(&p)?;
                let path = Self::path_arg(&p)?;
                let recursive = p.get("recursive").and_then(Value::as_bool).unwrap_or(true);
                e.pin(d.id, &path, recursive).await?;
                if p.get("wait").and_then(Value::as_bool).unwrap_or(true) {
                    e.run_until_idle(false, 10_000).await?;
                }
                json!({"path": self.engine.provider.content_path(&d, &path)})
            }
            "free" => {
                let d = self.drive_arg(&p)?;
                let path = Self::path_arg(&p)?;
                let recursive = p.get("recursive").and_then(Value::as_bool).unwrap_or(true);
                let kept = e.free(d.id, &path, recursive)?;
                json!({"kept": kept})
            }
            "sync" => {
                let ids: Vec<DriveId> = match self.drive_arg(&p) {
                    Ok(d) => vec![d.id],
                    Err(_) => e
                        .drives()?
                        .into_iter()
                        .filter(|d| d.state == DriveState::Connected)
                        .map(|d| d.id)
                        .collect(),
                };
                // Answered in bounded time whatever the drives are doing
                // (B2 of the 8 Dec retest, D-051): the work runs beside this
                // request and goes on after the answer when it takes longer.
                let wait = p
                    .get("wait_secs")
                    .and_then(Value::as_u64)
                    .unwrap_or(REFRESH_ANSWER_SECS)
                    .min(600);
                let (eng, drives) = (e.clone(), ids.clone());
                let work = tokio::spawn(async move { eng.refresh(&drives, Duration::from_secs(wait)).await });
                let reports: Vec<Value> = ids.iter().map(|id| json!({"drive_id": id})).collect();
                match tokio::time::timeout(Duration::from_secs(wait + 5), work).await {
                    Ok(done) => {
                        let run = done.context("Refresh stopped")??;
                        json!({"drives": reports, "ops": run, "still_working": run.waiting > 0})
                    }
                    Err(_) => {
                        tracing::info!("Refresh answered after {wait} s; the work goes on");
                        self.wake.notify_one();
                        json!({"drives": reports, "still_working": true})
                    }
                }
            }
            "drive.service_options" => {
                let kind = p
                    .get("type")
                    .and_then(Value::as_str)
                    .ok_or_else(|| anyhow!("which kind of cloud storage?"))?;
                let provs = e.api.config_providers().await?;
                let prov = provs
                    .into_iter()
                    .find(|x| x.name == kind)
                    .ok_or_else(|| anyhow!("unknown kind of cloud storage {kind:?}"))?;
                // A Popular tile for one S3 provider (Amazon S3): that
                // provider chosen, and only what it uses (UI batch 2).
                let mut form = match p.get("provider").and_then(Value::as_str) {
                    Some(provider) => service_form_for(&prov, provider)?,
                    None => service_form(&prov),
                };
                if kind == "drive" && !e.google_available() {
                    form["unavailable"] = json!(arborclone_core::oauth::GOOGLE_UNAVAILABLE);
                }
                form
            }
            "drive.suggest_name" => {
                let kind = p.get("type").and_then(Value::as_str).unwrap_or("");
                json!({"name": e.unique_display_name(arborclone_core::engine::drives::service_name(kind))?})
            }
            "drive.cancel_signin" => {
                e.api.oauth_stop().await?;
                json!({"cancelled": true})
            }
            "settings.get" => self.settings_json()?,
            // Read once by the app at its start (an uninstall kept it).
            "settings.take_start_at_sign_in" => {
                use arborclone_core::engine::drives::START_AT_SIGN_IN_KEPT;
                let kept = e.db.setting(START_AT_SIGN_IN_KEPT)?;
                if kept.as_deref().is_some_and(|k| !k.is_empty()) {
                    e.db.set_setting(START_AT_SIGN_IN_KEPT, "")?;
                }
                match kept.as_deref() {
                    Some("on") => json!(true),
                    Some("off") => json!(false),
                    _ => Value::Null,
                }
            }
            "settings.set" => {
                if let Some(rate) = p.get("bandwidth_limit").and_then(Value::as_str) {
                    let rate = if rate.trim().is_empty() { "off" } else { rate.trim() };
                    e.api.bwlimit(rate).await?;
                    e.db.set_setting("bandwidth_limit", rate)?;
                }
                if let Some(v) = p.get("trash_auto_empty_days") {
                    let days = match v {
                        Value::Null => None,
                        v => Some(
                            v.as_u64()
                                .and_then(|d| u32::try_from(d).ok())
                                .ok_or_else(|| anyhow!("the Trash empties itself after a number of days"))?,
                        ),
                    };
                    e.set_auto_empty_days(days)?;
                }
                if let Some(on) = p.get("update_check").and_then(Value::as_bool) {
                    update::Updates::set_on(&e.db, on)?;
                }
                if let Some(on) = p.get("keep_awake").and_then(Value::as_bool) {
                    e.set_keep_awake(on)?;
                    self.awake_now.notify_one();
                }
                if let Some(on) = p.get("detailed_logging").and_then(Value::as_bool) {
                    e.set_detailed_logging(on).await?;
                }
                if let Some(mins) = p.get("poll_minutes").and_then(Value::as_i64) {
                    // Only the drives that follow General (SERVICE-BATCH 1.5).
                    e.set_general_interval(mins)?;
                }
                if let Some(list) = p.get("ignore").and_then(Value::as_array) {
                    let pats: Vec<String> = list
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                        .collect();
                    e.db.set_setting("extra_ignore", &serde_json::to_string(&pats)?)?;
                }
                if let Some(changes) = p.get("ui") {
                    let _one = self.ui_changes.lock().unwrap();
                    let mut ui = ui_settings(e.db.setting(UI_SETTINGS)?.as_deref());
                    merge_ui_settings(&mut ui, changes)?;
                    e.db.set_setting(UI_SETTINGS, &serde_json::to_string(&ui)?)?;
                }
                self.settings_json()?
            }
            "trash.list" => {
                let names = self.drive_names()?;
                let asked = e.always_asked()?;
                serde_json::to_value(
                    e.trash_list()?
                        .into_iter()
                        .map(|t| {
                            let always = asked.contains(&(t.drive_id, t.path.clone()));
                            json!({"id": t.id, "drive_id": t.drive_id, "drive": names.get(&t.drive_id), "path": t.path, "is_dir": t.is_dir, "size": t.size, "deleted_at": t.deleted_at, "always_ask": always})
                        })
                        .collect::<Vec<_>>(),
                )?
            }
            "trash.restore" => {
                if p.get("all").and_then(Value::as_bool).unwrap_or(false) {
                    json!({"restored": e.restore_all()?})
                } else {
                    let id = p
                        .get("id")
                        .and_then(Value::as_i64)
                        .ok_or_else(|| anyhow!("which trash entry?"))?;
                    e.restore_trash(id, None)?;
                    json!({"restored": 1})
                }
            }
            // Asked right before `ids` are emptied: what must be asked about
            // whatever "Ask before emptying the Trash" says (D-118).
            "trash.question" => {
                let ids: Vec<i64> = serde_json::from_value(p.get("ids").cloned().unwrap_or_default())
                    .context("which trash entries?")?;
                let includes = self.deleted_at_once(&ids)?;
                json!({ "always_ask": !includes.is_empty(), "includes": includes })
            }
            // The two answers to a mass delete's item in Needs attention
            // (D-118).
            "trash.put_back" | "trash.leave" => {
                let id = p
                    .get("id")
                    .and_then(Value::as_i64)
                    .ok_or_else(|| anyhow!("which files?"))?;
                if method == "trash.put_back" {
                    json!({"restored": e.put_back_mass_delete(id)?})
                } else {
                    e.leave_mass_delete(id)?;
                    json!({})
                }
            }
            "trash.empty" => {
                // With `ids`: only those entries ("Delete selected from
                // the cloud"); the question counts what will be deleted.
                let ids: Option<Vec<i64>> = match p.get("ids") {
                    None | Some(Value::Null) => None,
                    Some(v) => Some(serde_json::from_value(v.clone()).context("which trash entries?")?),
                };
                let entries = match &ids {
                    Some(ids) => e.trash_selection(ids)?,
                    None => e.trash_list()?,
                };
                let summary = arborclone_core::engine::trash::TrashSummary {
                    count: entries.len(),
                    total_size: entries.iter().map(|t| t.size).sum(),
                };
                if !p.get("confirm").and_then(Value::as_bool).unwrap_or(false) {
                    let ids: Vec<i64> = entries.iter().map(|t| t.id).collect();
                    let mut includes = self.deleted_at_once(&ids)?.join(" ");
                    if !includes.is_empty() {
                        includes.push(' ');
                    }
                    bail!(
                        "this deletes {} item(s), {} bytes, from the cloud (to the service's own trash where it has one). {includes}Confirm with --yes",
                        summary.count,
                        summary.total_size
                    );
                }
                let wait = p
                    .get("wait_secs")
                    .and_then(Value::as_u64)
                    .unwrap_or(EMPTY_TRASH_ANSWER_SECS)
                    .min(600);
                e.request_empty_trash_of(ids.as_deref())?;
                let asked: Vec<i64> = entries.iter().map(|t| t.id).collect();
                let done = e.finish_emptying(&asked, Duration::from_secs(wait)).await?;
                if !done {
                    tracing::info!("emptying the trash answered after {wait} s; the deletions go on");
                    self.wake.notify_one();
                }
                // What was really deleted: an item that changed in the
                // cloud meanwhile is put back instead.
                let mut deleted = 0;
                for t in &entries {
                    if e.db.trash_entry(t.id)?.is_some_and(|t| t.status == "emptied") {
                        deleted += 1;
                    }
                }
                json!({"emptied": summary, "deleted": deleted, "still_working": !done, "left": e.trash_summary()?})
            }
            "conflicts.list" => {
                let all = p.get("all").and_then(Value::as_bool).unwrap_or(false);
                let mut out = Vec::new();
                let list = if all {
                    e.db.conflicts(true)?
                } else {
                    e.open_conflicts()?
                };
                for c in list {
                    let d = e.drive(c.drive_id).ok();
                    let mut v = serde_json::to_value(&c)?;
                    v["drive"] = json!(d.as_ref().map(|d| d.display_name.clone()));
                    // For "Show in folder".
                    v["copy_local_path"] = json!(d.map(|d| e.provider.content_path(&d, &c.conflict_copy_path)));
                    out.push(v);
                }
                Value::Array(out)
            }
            "conflicts.resolve" => {
                let id = p
                    .get("id")
                    .and_then(Value::as_i64)
                    .ok_or_else(|| anyhow!("which conflict?"))?;
                e.db.resolve_conflict(id)?;
                json!({"resolved": id})
            }
            // Requests to each cloud sign-in since the service started,
            // for the test kit's account of a round (D-055).
            "cloud.calls" => serde_json::to_value(e.api.calls_by_remote())?,
            "transfers" => serde_json::to_value(e.transfers.list())?,
            // What finished after number `after` (none when not given:
            // the app starting), for its notifications (SERVICE-BATCH 1.2).
            "transfers.finished" => {
                let (items, last) = e.transfers.finished_after(p.get("after").and_then(Value::as_u64));
                json!({ "items": items, "last": last })
            }
            "activity" => {
                // Filtered by the service (SERVICE-BATCH 2.4): one drive,
                // some kinds, files only, or each drive's newest few.
                let q = arborclone_core::db::ActivityQuery {
                    drive_id: p.get("drive_id").and_then(Value::as_i64),
                    kinds: p
                        .get("kinds")
                        .and_then(Value::as_array)
                        .map(|k| k.iter().filter_map(Value::as_str).map(str::to_string).collect()),
                    files_only: p.get("files_only").and_then(Value::as_bool).unwrap_or(false),
                    without_refusals: p.get("without_refusals").and_then(Value::as_bool).unwrap_or(false),
                    per_drive: p.get("per_drive").and_then(Value::as_u64).map(|n| n.min(100) as usize),
                    limit: p.get("limit").and_then(Value::as_u64).unwrap_or(200).min(5_000) as usize,
                };
                // Each line names its cloud drive: two drives can both have
                // a "Deck Photos" folder (N7 of the 6 Dec retest).
                let names = self.drive_names()?;
                let mut list = Vec::new();
                let rows = e.db.activity_query(&q)?;
                // Where each one's file or folder is now, for the panel.
                let now = if p.get("now_at").and_then(Value::as_bool).unwrap_or(false) {
                    e.now_at(&rows)?
                } else {
                    vec![None; rows.len()]
                };
                for (a, now) in rows.into_iter().zip(now) {
                    let drive = a.drive_id.and_then(|id| names.get(&id).cloned());
                    let line = arborclone_core::activity_line(drive.as_deref(), &a.message);
                    let mut v = serde_json::to_value(&a)?;
                    v["drive"] = json!(drive);
                    v["line"] = json!(line);
                    v["now_at"] = json!(now);
                    list.push(v);
                }
                Value::Array(list)
            }
            "unsyncable" => {
                let mut out = Vec::new();
                for d in e.drives()? {
                    for i in e.db.unsyncable_items(d.id)? {
                        out.push(json!({"drive": d.display_name, "path": i.path, "reason": i.unsyncable}));
                    }
                }
                Value::Array(out)
            }
            // What "Attention needed" is about, in plain words (bug 9 of
            // the alpha.1 trial: the tray said so and nothing more).
            "attention" => {
                let (items, still) = self.attention_view()?;
                json!({ "items": items, "dismissed_still_going_on": still })
            }
            // Hide an item of "What needs attention" (D-072). Nothing else
            // changes: no file, conflict copy, Trash entry or step.
            "attention.dismiss" | "attention.dismiss_all" => {
                let key = p.get("key").and_then(Value::as_str);
                if method == "attention.dismiss" && key.is_none() {
                    bail!("which item?");
                }
                let all = self.attention_items()?;
                let _one = self.dismissals.lock().unwrap();
                let mut d = attention::parse(e.db.setting(attention::SETTING)?.as_deref());
                let now = arborclone_core::db::now_ms();
                attention::update(
                    &mut d,
                    &all.iter().map(|(s, _)| s.clone()).collect::<Vec<_>>(),
                    now,
                    self.started_ms,
                );
                let mut n = 0;
                for (shown, item) in &all {
                    // Nothing syncs until the folder is back, or the file
                    // is closed, and only an answer settles a mass delete:
                    // these stay.
                    if item["kind"] == "folder" || item["kind"] == "move_open" || item["kind"] == "deleted" {
                        continue;
                    }
                    if key.is_some_and(|k| k != shown.key) || attention::hidden(&d, shown) {
                        continue;
                    }
                    attention::dismiss(&mut d, shown, now);
                    n += 1;
                }
                if method == "attention.dismiss" && n == 0 && !all.iter().any(|(s, _)| Some(s.key.as_str()) == key) {
                    bail!("There is no such item in What needs attention.");
                }
                e.db.set_setting(attention::SETTING, &serde_json::to_string(&d)?)?;
                json!({ "dismissed": n })
            }
            // Where the Arborclone folder lives: chosen on first run, before
            // any cloud is added (retest item 8). The service then starts
            // again on it, in this same process (D-039): it lets go of the
            // old folder itself, so nothing races for Windows' registration.
            "location.check" | "location.set" => {
                let path = p
                    .get("path")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .ok_or_else(|| anyhow!("which folder?"))?;
                let same = |a: &Path, b: &Path| {
                    a.display().to_string().trim_end_matches(['\\', '/']).to_lowercase()
                        == b.display().to_string().trim_end_matches(['\\', '/']).to_lowercase()
                };
                let current = self.config.sync_root.clone();
                let keep = same(Path::new(path), &current);
                // On a first run even the suggested folder is checked (it may
                // already hold other files) and then written down.
                if keep && !self.config.first_run {
                    return Ok(json!({ "ok": true, "path": current, "changed": false }));
                }
                let checked = if keep {
                    // First run, the suggested folder kept: it is checked
                    // like any other (nothing is there yet).
                    match check_location(Path::new(path), &self.config.state_dir.join("not-chosen-yet")) {
                        Ok(p) => p,
                        Err(reason) => return Ok(json!({ "ok": false, "reason": reason })),
                    }
                } else {
                    match check_location(Path::new(path), &current) {
                        Ok(p) => p,
                        Err(reason) => return Ok(json!({ "ok": false, "reason": reason })),
                    }
                };
                if method == "location.check" {
                    return Ok(json!({ "ok": true, "path": checked, "changed": true }));
                }
                if !e.drives()?.is_empty() {
                    bail!("The {APP_NAME} folder can be chosen only before the first cloud storage is added.");
                }
                std::fs::create_dir_all(&checked).with_context(|| format!("creating {}", checked.display()))?;
                std::fs::create_dir_all(&self.config.state_dir)?;
                #[cfg(windows)]
                if self.config.provider == ProviderKind::Native {
                    // Only this person's: other places than their own
                    // folder can let everyone read (D-101).
                    if let Err(e) = arborclone_provider_windows::moving::make_private(&checked) {
                        tracing::warn!("making the {APP_NAME} folder private: {e:#}");
                    }
                }
                write_location(&self.config.state_dir, &checked)?;
                let _ = std::fs::remove_file(location_error_file(&self.config.state_dir));
                tracing::info!("the {APP_NAME} folder will be {}", checked.display());
                self.restart_soon(false);
                json!({ "ok": true, "path": checked, "changed": true })
            }
            // Moving the Arborclone folder (D-101): what it would be, and
            // the move itself.
            "location.move_check" | "location.move" => {
                let path = p
                    .get("path")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| anyhow!("which folder?"))?;
                if self.updating() {
                    bail!("{APP_NAME} is being updated. Move the folder when that is done.");
                }
                if self.mid_move() {
                    bail!(mover::being_moved());
                }
                if self.config.first_run {
                    bail!("Choose where your {APP_NAME} folder goes first.");
                }
                if self.folder_missing() {
                    bail!("{FOLDER_MISSING_TITLE}. It can be moved once it is back.");
                }
                let plan = match disk_step(|| mover::check(&self.config, &*self.mover.disk, path))? {
                    Ok(plan) => plan,
                    Err(no) => return Ok(no),
                };
                let recycles = self.would_recycle(&plan)?;
                if method == "location.move" {
                    self.begin_move(&plan)?;
                }
                json!({
                    "ok": true,
                    "path": plan.to,
                    "from": self.config.sync_root,
                    "same_disk": plan.same_disk,
                    "bytes": plan.bytes,
                    "long_paths": plan.long_paths,
                    "recycles": recycles,
                })
            }
            "location.move_cancel" => json!({ "cancelled": self.mover.cancel() }),
            // "Try again" on a file that is open in another program.
            "location.move_retry" => json!({ "again": self.mover.try_again() }),
            // The result's dialog was shown.
            "location.move_seen" => {
                mover::result_seen(&e.db)?;
                json!({ "seen": true })
            }
            "attention.retry" => {
                let id = p.get("id").and_then(Value::as_i64);
                json!({ "retried": e.db.retry_failed(id)? })
            }
            "ops" => serde_json::to_value(e.db.ops(None)?)?,
            "shutdown" => {
                self.shutdown();
                json!({"stopping": true})
            }
            other => bail!("unknown method {other}"),
        })
    }
}

async fn write_line<W: AsyncWrite + Unpin>(w: &tokio::sync::Mutex<W>, v: &Value) -> std::io::Result<()> {
    let mut s = serde_json::to_string(v).unwrap_or_default();
    s.push('\n');
    let mut g = w.lock().await;
    g.write_all(s.as_bytes()).await?;
    g.flush().await
}

/// What the report's README says.
fn report_readme() -> String {
    format!(
        "A report for troubleshooting {APP_NAME} {VERSION}, saved on this computer.\r\n\r\n\
         summary.json: the versions, the cloud drives (by number and service), the steps waiting or failed,\r\n\
         what needs attention and the settings. logs: the last 3 days of {APP_NAME}'s and rclone's logs.\r\n\r\n\
         Nothing in it was sent anywhere. Names of files and folders are short codes (the same name has the\r\n\
         same code throughout this report), your folder is %USERPROFILE%, the {APP_NAME} folder is\r\n\
         <{APP_NAME} folder>, accounts, e-mail addresses, your user name and this computer's\r\n\
         name are masked, and tokens and passwords are removed.\r\n\
         The rclone settings file is never included.\r\n"
    )
}

/// The signed-in person's user name, which can differ from their folder's.
fn user_names() -> Vec<String> {
    ["USERNAME", "USER", "LOGNAME"]
        .iter()
        .filter_map(|v| std::env::var(v).ok())
        .collect()
}

/// Every text in `v` through the redactor; paths as paths.
fn redact_json(r: &mut report::Redactor, v: Value, key: Option<&str>) -> Value {
    const PATHS: &[&str] = &["path", "local_path", "conflict_copy_path", "cloud_folder", "root_path"];
    match v {
        Value::String(s) => {
            let absolute = s.contains(":\\") || s.starts_with('/') || s.starts_with('\\');
            Value::String(if key.is_some_and(|k| PATHS.contains(&k)) && !absolute {
                r.path(&s)
            } else {
                r.line(&s)
            })
        }
        Value::Array(a) => Value::Array(a.into_iter().map(|x| redact_json(r, x, key)).collect()),
        Value::Object(o) => Value::Object(
            o.into_iter()
                .map(|(k, x)| {
                    let x = redact_json(r, x, Some(&k));
                    (k, x)
                })
                .collect(),
        ),
        other => other,
    }
}

type FilterHandle = tracing_subscriber::reload::Handle<tracing_subscriber::EnvFilter, tracing_subscriber::Registry>;
static LOG_FILTER: std::sync::OnceLock<FilterHandle> = std::sync::OnceLock::new();
static LOG_FILE: std::sync::OnceLock<Arc<logfiles::DailyLog>> = std::sync::OnceLock::new();

/// The service's log filter: RUST_LOG, or info; with detailed logging,
/// debug for Arborclone's own code (SERVICE-BATCH 1.6).
fn log_filter(detailed: bool) -> tracing_subscriber::EnvFilter {
    if detailed {
        return tracing_subscriber::EnvFilter::new(
            "info,arborclone_core=debug,arborclone_daemon=debug,arborclone_rclone=debug,\
             arborclone_provider_windows=debug,arborclone_provider_stub=debug,arborclone_app=debug",
        );
    }
    tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into())
}

/// Detailed logging for the service's own log, without a restart.
pub fn set_detailed_logging(on: bool) {
    if let Some(h) = LOG_FILTER.get() {
        let _ = h.reload(log_filter(on));
    }
}

/// Where a log line goes: the day's file once [`log_to_files`] was
/// called, stderr before that (and in the command-line tools).
struct LogWriter;

impl std::io::Write for LogWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match LOG_FILE.get() {
            Some(f) => f.write_bytes(buf),
            None => std::io::stderr().write_all(buf)?,
        }
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Log to stderr (RUST_LOG controls the level; default info) until
/// [`log_to_files`].
pub fn init_logging() {
    use tracing_subscriber::layer::SubscriberExt;
    use tracing_subscriber::util::SubscriberInitExt;
    let (filter, handle) = tracing_subscriber::reload::Layer::new(log_filter(false));
    if tracing_subscriber::registry()
        .with(filter)
        .with(
            tracing_subscriber::fmt::layer()
                .with_ansi(false)
                .with_writer(|| LogWriter),
        )
        .try_init()
        .is_ok()
    {
        let _ = LOG_FILTER.set(handle);
    }
}

/// From now on the service's log goes into `daemon-YYYY-MM-DD.log` in
/// `logs`, kept for 14 days (SERVICE-BATCH 1.6).
pub fn log_to_files(logs: &Path) {
    let _ = LOG_FILE.set(Arc::new(logfiles::DailyLog::new(logs, "daemon")));
}

/// The update's helper has a log of its own beside it, since the service
/// writes to its log at the same time.
pub fn log_update_to_files(logs: &Path) {
    let _ = LOG_FILE.set(Arc::new(logfiles::DailyLog::new(logs, "update")));
}

/// Entry point used by both `arborclone-daemon` and `arborclonectl daemon`.
pub async fn run_from_env() -> Result<()> {
    run_service(
        Config::from_env,
        |logs| {
            std::fs::create_dir_all(logs)?;
            log_to_files(logs);
            Ok(())
        },
        |_| {},
    )
    .await
}

/// The service, started again whenever its folder is another one or came
/// back. `config`: the settings of each start; `logs`: where its log goes;
/// `started` hears of each (tests).
pub async fn run_service(
    config: impl Fn() -> Config,
    logs: impl Fn(&Path) -> std::io::Result<()>,
    started: impl Fn(&Arc<Daemon>),
) -> Result<()> {
    let mut moved = false;
    // The folder to go back to when the one just chosen cannot be used.
    let mut before: Option<PathBuf> = None;
    // Starting on a folder that came back a moment ago (its disk plugged in
    // again) may need more than one try.
    let mut back_tries = 0;
    loop {
        let config = config();
        // Before the data folder is opened or made (D-097).
        installed::check_service(&config)?;
        logs(&config.state_dir.join("logs"))?;
        let state_dir = config.state_dir.clone();
        let d = match Daemon::start(config).await {
            Ok(d) => d,
            // The folder just chosen on first run cannot be used: say why,
            // in plain words, and carry on with the previous one (D-039).
            Err(e) if moved && location_file(&state_dir).exists() => {
                tracing::error!("{e:#}");
                let _ = std::fs::write(location_error_file(&state_dir), plain_location_error(&e));
                match before.take() {
                    // Not the default folder: there are drives (D-092).
                    Some(p) => write_location(&state_dir, &p)?,
                    None => {
                        let _ = std::fs::remove_file(location_file(&state_dir));
                    }
                }
                moved = false;
                continue;
            }
            // The moved folder cannot be connected: back to the old one,
            // which is whole. Windows may need a moment first.
            Err(e)
                if e.downcast_ref::<mover::NotConnected>().is_some()
                    && back_tries <= 10
                    && mover::give_up_new_folder(&state_dir, &e)? =>
            {
                back_tries = 12;
                continue;
            }
            Err(e) if back_tries > 0 => {
                back_tries -= 1;
                tracing::warn!("starting on the {APP_NAME} folder that came back: {e:#}; trying again");
                tokio::time::sleep(Duration::from_secs(5)).await;
                continue;
            }
            Err(e) => return Err(e),
        };
        started(&d);
        let d2 = d.clone();
        let ctrl_c = tokio::spawn(async move {
            let _ = tokio::signal::ctrl_c().await;
            d2.shutdown();
        });
        let r = d.clone().run().await;
        ctrl_c.abort();
        if r.is_ok() && d.restart_requested() {
            let back = d.restart_back.load(std::sync::atomic::Ordering::SeqCst);
            if back {
                tracing::info!("starting again on the {APP_NAME} folder that is back");
            } else {
                tracing::info!("starting again on the newly chosen {APP_NAME} folder");
            }
            moved = !back;
            back_tries = if back { 12 } else { 0 };
            before = d.folder_before.lock().unwrap().take();
            continue;
        }
        return r;
    }
}

/// What the wizard says when the folder chosen on first run could not be
/// connected to Windows. No codes, paths or commands (PLAN.md section 6.4).
pub fn plain_location_error(e: &anyhow::Error) -> String {
    let busy = e.chain().any(|c| {
        let s = c.to_string();
        s.contains("0x8007017C") || s.contains("cloud operation is invalid")
    });
    if busy {
        format!(
            "Windows is still busy with the previous {APP_NAME} folder, so the new one could not be set up yet. \
             {APP_NAME} kept the previous folder. Wait a moment, then try again."
        )
    } else {
        format!(
            "{APP_NAME} could not set up its folder there, so it kept the previous one. \
             Try again, or choose another folder."
        )
    }
}

/// What the "Add cloud storage" wizard needs to sign in to a service
/// (PLAN.md §6.2): browser sign-in, a pasted token, or a form built from
/// the service's options (required ones first; the rest under Advanced).
/// [`service_form`] for one provider of a service that has several (S3):
/// the `provider` option is answered (`preset`), and options and examples
/// meant only for other providers are left out.
pub fn service_form_for(prov: &arborclone_rclone::ProviderInfo, provider: &str) -> Result<Value> {
    use arborclone_rclone::for_provider;
    let choice = prov
        .options
        .iter()
        .find(|o| o.name == "provider")
        .ok_or_else(|| anyhow!("{} has no providers to choose from", prov.name))?;
    let known = choice
        .examples
        .iter()
        .flatten()
        .any(|x| x.value.eq_ignore_ascii_case(provider));
    if !known {
        bail!("{} has no provider {provider:?}", prov.name);
    }
    let mut only = prov.clone();
    only.options = prov
        .options
        .iter()
        .filter(|o| o.name != "provider" && for_provider(&o.provider, provider))
        .cloned()
        .map(|mut o| {
            if let Some(ex) = o.examples.as_mut() {
                ex.retain(|x| for_provider(&x.provider, provider));
            }
            o
        })
        .collect();
    let mut form = service_form(&only);
    form["preset"] = json!({ "provider": provider });
    Ok(form)
}

pub fn service_form(prov: &arborclone_rclone::ProviderInfo) -> Value {
    let has = |n: &str| prov.options.iter().any(|o| o.name == n);
    let auth = if prov.name == "drime" || (has("access_token") && !has("token")) {
        "token"
    } else if has("token") && has("client_id") {
        "browser"
    } else {
        "form"
    };
    // Handled by the sign-in itself, or never wanted (D-008).
    let skip = |n: &str| {
        matches!(
            n,
            "token" | "auth_url" | "token_url" | "config_is_local" | "hard_delete"
        ) || (auth == "token" && n == "access_token")
    };
    let options: Vec<Value> = prov
        .options
        .iter()
        .filter(|o| o.hide == 0 && !skip(&o.name))
        .map(|o| {
            let advanced = o.advanced || (auth == "browser" && !o.required) || matches!(o.name.as_str(), "client_id" | "client_secret");
            json!({
                "name": o.name,
                "help": o.help.lines().next().unwrap_or(""),
                "required": o.required,
                "advanced": advanced,
                "password": o.is_password || o.sensitive,
                "default": o.default,
                "kind": o.kind,
                "examples": o.examples.as_ref().map(|ex| ex.iter().map(|e| json!({"value": e.value, "help": e.help})).collect::<Vec<_>>()),
            })
        })
        .collect();
    // "Where do I find this?": the page rclone's own help for the token
    // option points to, if it names one.
    let token_help = prov
        .options
        .iter()
        .find(|o| o.name == "access_token")
        .and_then(|o| o.help.split_whitespace().find(|w| w.starts_with("https://")))
        .map(|u| u.trim_end_matches(['.', ',', ')', '"']).to_string());
    json!({
        "type": prov.name,
        "name": arborclone_core::engine::drives::service_name(&prov.name),
        "description": prov.description,
        "auth": auth,
        "token_option": if auth == "token" { Some("access_token") } else { None },
        "token_help_url": token_help,
        "options": options,
    })
}

/// The one line the tray shows first. Something that needs the user comes
/// before everything; a service that refuses an account for now (D-055) is
/// said by name, because "Syncing" would not be true and "Attention
/// needed" would ask the user for something they cannot do. Before any
/// drive is set up (no Arborclone folder chosen, a wizard left before its
/// last step, the last drive removed) nothing can be up to date (D-070).
pub fn headline_state<S: AsRef<str>>(
    not_set_up: bool,
    attention: bool,
    all_paused: bool,
    waiting_for: &[S],
    pending: usize,
) -> String {
    if not_set_up {
        "Not set up yet".into()
    } else if attention {
        "Attention needed".into()
    } else if all_paused {
        "Paused".into()
    } else if let [one] = waiting_for {
        format!("Waiting for {}", one.as_ref())
    } else if !waiting_for.is_empty() {
        "Waiting for cloud services".into()
    } else if pending > 0 {
        "Syncing".into()
    } else {
        "Up to date".into()
    }
}

#[cfg(test)]
mod headline_tests {
    use super::headline_state;

    #[test]
    fn a_service_that_refuses_for_now_is_named_and_is_not_attention() {
        assert_eq!(
            headline_state(false, false, false, &["OneDrive"], 4),
            "Waiting for OneDrive"
        );
        assert_eq!(
            headline_state(false, false, false, &["OneDrive"], 0),
            "Waiting for OneDrive"
        );
        assert_eq!(
            headline_state(false, false, false, &["Google Drive", "OneDrive"], 0),
            "Waiting for cloud services"
        );
    }

    #[test]
    fn the_other_headlines_are_as_before() {
        assert_eq!(headline_state(false, true, false, &["OneDrive"], 4), "Attention needed");
        assert_eq!(headline_state::<&str>(false, false, true, &[], 4), "Paused");
        assert_eq!(headline_state::<&str>(false, false, false, &[], 4), "Syncing");
        assert_eq!(headline_state::<&str>(false, false, false, &[], 0), "Up to date");
    }

    #[test]
    fn nothing_set_up_is_never_up_to_date() {
        assert_eq!(headline_state::<&str>(true, false, false, &[], 0), "Not set up yet");
        assert_eq!(headline_state(true, true, true, &["OneDrive"], 3), "Not set up yet");
    }
}

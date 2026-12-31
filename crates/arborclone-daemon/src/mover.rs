//! Moving the Arborclone folder: who does what when (docs/design/MOVE-FOLDER.md,
//! D-101). The record in the data folder says how far the move got; it is
//! written before each step, and [`at_start`] decides by it alone:
//!
//! - cut off before the folder has its new name: undone, and said so;
//! - after that: finished. The service starts on the new folder with
//!   everything held, puts it in order, clears the old one, and only then
//!   does syncing go on.
//!
//! To another disk the old folder stays whole until the new one is in use.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};
use arborclone_core::db::Db;
use arborclone_core::folder::{clearly_absent, folder_id, is_same_folder, remember_folder};
use arborclone_core::moving::{self, disk, Blocked, Cancelled, Left, List, MoveDisk, Place, Places, Record, Stage};
use arborclone_core::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{write_location, Config, Daemon};

/// What is said to anything that has to wait for the move.
pub fn being_moved() -> String {
    format!("The {APP_NAME} folder is being moved. Try again when that is done.")
}

/// Refused while the folder is being moved (change M), and waited for when
/// a move begins: whatever changes files, drives or a cloud on request.
pub const NOT_DURING_A_MOVE: &[&str] = &[
    "drive.add",
    "drive.sign_in",
    "drive.sign_in_again",
    "drive.connect",
    "drive.import",
    "drive.bring_in",
    "drive.remove",
    "drive.remove_for_good",
    "drive.rename",
    "trash.restore",
    "trash.put_back",
    "trash.empty",
    "folder.start_new",
    "location.set",
    "search.place",
    "ls",
    "open",
    "download",
    "free",
    "sync",
];

pub const FAILED_TITLE: &str = concat!("The ", app_name!(), " folder could not be moved");

/// How many open files Needs attention names before "and 2 more".
const NAMED: usize = 3;

/// A move waits because something is open: the title of its item on Needs
/// attention, which names the file.
pub fn open_title(s: &Shown) -> String {
    match &s.files[..] {
        [] => "Something in the folder is open in another program".into(),
        _ if s.changing => "A file keeps changing".into(),
        [one] => format!("{} is open in another program", name(one)),
        all => format!("{} files are open in another program", all.len()),
    }
}

fn name(p: &Path) -> String {
    p.file_name().unwrap_or(p.as_os_str()).to_string_lossy().into_owned()
}

/// "a, b and c", or "a, b, c and 2 more".
fn first_names(files: &[PathBuf]) -> String {
    let mut parts: Vec<String> = files.iter().take(NAMED).map(|p| name(p)).collect();
    let last = match files.len() {
        n if n > NAMED => format!("{} more", n - NAMED),
        _ => parts.pop().unwrap_or_default(),
    };
    format!("{} and {last}", parts.join(", "))
}

pub fn open_text(s: &Shown) -> String {
    format!(
        "{} Your folder is still at {}. Syncing stays paused until you try again or cancel.",
        if s.changing {
            "Another program keeps saving to it. Close that program, then try again.".into()
        } else if s.files.len() > 1 {
            format!("{}. Save and close them, then try again.", first_names(&s.files))
        } else {
            "Save and close it, then try again.".to_string()
        },
        s.from.display()
    )
}

/// The words under [`FAILED_TITLE`] in What needs attention.
pub fn failed_text(o: &Outcome) -> String {
    format!(
        "{} Your folder is still at {}.",
        o.why.as_deref().unwrap_or("Something went wrong."),
        o.from.display()
    )
}

/// How a move ended, kept until it was shown.
const RESULT: &str = "move_result";
/// A working folder that could not be removed (its disk was away).
const LEFTOVER: &str = "move_leftover";

/// A file that is another one at more looks in a row than this, and for this
/// long, is one that a program keeps saving: the person is asked.
const LOOKS: u32 = 4;
const CHANGING_FOR: Duration = Duration::from_secs(20);
/// How long a rename that Windows refuses is tried again before it is said
/// that something is open: Explorer and scanners let go within seconds.
const RENAME_TRIES: Duration = Duration::from_secs(10);

/// What the windows show of a move under way.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Shown {
    /// "waiting" (transfers finish), "open" (a file is), "copying",
    /// "checking" (the copies are compared) or "switching".
    pub stage: &'static str,
    pub from: PathBuf,
    pub to: PathBuf,
    pub same_disk: bool,
    pub done: u64,
    pub total: u64,
    /// The files that are open, where they can be named; or the one that
    /// keeps changing.
    pub files: Vec<PathBuf>,
    /// Not open: a program saves it again and again ("open").
    pub changing: bool,
    pub can_cancel: bool,
}

/// How a move ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outcome {
    pub id: String,
    pub ok: bool,
    pub from: PathBuf,
    pub to: PathBuf,
    pub same_disk: bool,
    /// Why it was undone, in plain words.
    pub why: Option<String>,
    /// Files that stayed in the old folder, and why each.
    #[serde(default)]
    pub left: Vec<Left>,
    /// How many old files went to the Recycle Bin instead of being
    /// deleted: the cloud does not have them as they are.
    #[serde(default)]
    pub recycled: usize,
    /// The old folder could not be looked at: nothing in it was deleted.
    #[serde(default)]
    pub not_cleared: bool,
    /// Its dialog was shown.
    #[serde(default)]
    pub seen: bool,
}

/// The mover of one running service.
pub struct Mover {
    pub disk: Arc<dyn MoveDisk>,
    shown: Mutex<Option<Shown>>,
    cancel: AtomicBool,
    again: AtomicBool,
    /// Held while a move is under way, so that a second start of the
    /// service never takes the move for one that was cut off.
    lock: Mutex<Option<std::fs::File>>,
    /// Begun before this start: to be finished by it.
    pub(crate) unfinished: Option<Record>,
    /// The service ends: leave the move as it is, the next start decides.
    stop: AtomicBool,
    /// The folder is disconnected or renamed: only a start on it helps.
    away: AtomicBool,
    /// The move's thread is at work.
    working: AtomicBool,
}

/// The service was told to end in the middle of a move.
#[derive(Debug)]
struct Stopped;

impl std::fmt::Display for Stopped {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the service ends")
    }
}

impl std::error::Error for Stopped {}

impl Mover {
    pub fn new(disk: Arc<dyn MoveDisk>, found: AtStart) -> Self {
        // With the folder away, that is what is shown.
        let going_on = found.unfinished.as_ref().filter(|_| found.hold.is_none());
        let shown = going_on.map(|r| Shown {
            stage: "switching",
            from: r.from.clone(),
            to: r.to.clone(),
            same_disk: r.same_disk,
            done: r.bytes,
            total: r.bytes,
            files: Vec::new(),
            changing: false,
            can_cancel: false,
        });
        Self {
            disk,
            shown: Mutex::new(shown),
            cancel: Default::default(),
            again: Default::default(),
            lock: Mutex::new(found.lock),
            unfinished: found.unfinished,
            stop: Default::default(),
            away: Default::default(),
            working: Default::default(),
        }
    }

    pub fn shown(&self) -> Option<Shown> {
        self.shown.lock().unwrap().clone()
    }

    fn show(&self, f: impl FnOnce(&mut Shown)) {
        if let Some(s) = self.shown.lock().unwrap().as_mut() {
            f(s);
        }
    }

    /// Stop the move, while that is still possible.
    pub fn cancel(&self) -> bool {
        let g = self.shown.lock().unwrap();
        let can = g.as_ref().is_some_and(|s| s.can_cancel);
        if can {
            self.cancel.store(true, SeqCst);
        }
        can
    }

    /// "Try again" on an open file.
    pub fn try_again(&self) -> bool {
        let open = self.shown().is_some_and(|s| s.stage == "open");
        if open {
            self.again.store(true, SeqCst);
        }
        open
    }

    fn go_on(&self) -> Result<()> {
        if self.stop.load(SeqCst) {
            return Err(Stopped.into());
        }
        if self.cancel.load(SeqCst) {
            return Err(Cancelled.into());
        }
        Ok(())
    }

    /// From here on Cancel is gone; unless it came first.
    fn begin_switch(&self) -> Result<()> {
        let mut g = self.shown.lock().unwrap();
        self.go_on()?;
        if let Some(s) = g.as_mut() {
            s.stage = "switching";
            s.files.clear();
            s.can_cancel = false;
        }
        Ok(())
    }

    /// Say which files are open, or which one keeps changing, and wait for "Try again"
    /// or Cancel.
    fn wait_for_person(&self, files: Vec<PathBuf>, changing: bool) -> Result<()> {
        self.again.store(false, SeqCst);
        self.show(|s| {
            s.stage = "open";
            s.files = files;
            s.changing = changing;
            s.can_cancel = true;
        });
        loop {
            self.go_on()?;
            if self.again.swap(false, SeqCst) {
                self.show(|s| {
                    s.stage = "checking";
                    s.files.clear();
                    s.changing = false;
                });
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// The folder went away while the move is being finished: that is what
    /// is shown, and waited for, until the start that comes with it.
    pub(crate) fn folder_went_away(&self) {
        self.shown.lock().unwrap().take();
    }

    /// Windows let go of the folder: only a start on it helps, however the
    /// move ends.
    pub(crate) fn needs_a_start(&self) {
        self.away.store(true, SeqCst);
    }

    fn over(&self) {
        self.shown.lock().unwrap().take();
        self.lock.lock().unwrap().take();
    }

    /// The service ends, or starts again: the step under way finishes, and
    /// then another start may look at the move.
    pub(crate) async fn stop(&self) {
        self.stop.store(true, SeqCst);
        while self.working.load(SeqCst) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        self.lock.lock().unwrap().take();
    }
}

/// For tests, in developer builds only: with `ARBORCLONE_MOVE_TEST_DIR` set,
/// the service ends here at once, as in a crash, if `stop-<name>` is in that
/// folder, and waits here while `wait-<name>` is.
fn point(name: &str) {
    let Some(dir) = dev_env_os("ARBORCLONE_MOVE_TEST_DIR").map(PathBuf::from) else {
        return;
    };
    if dir.join(format!("stop-{name}")).exists() {
        eprintln!("stopped at {name}, as a test asked");
        std::process::abort();
    }
    let wait = dir.join(format!("wait-{name}"));
    if wait.exists() {
        let _ = std::fs::write(dir.join(format!("at-{name}")), "");
        while wait.exists() {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// Whether a test asks for `name` to fail (see [`point`]).
fn fails(name: &str) -> bool {
    dev_env_os("ARBORCLONE_MOVE_TEST_DIR").is_some_and(|d| Path::new(&d).join(format!("fail-{name}")).exists())
}

/// `disk`, where everything in `other` counts as another disk (tests).
pub fn with_another_disk(disk: Arc<dyn MoveDisk>, other: Option<PathBuf>) -> Arc<dyn MoveDisk> {
    struct Two(Arc<dyn MoveDisk>, PathBuf);
    impl MoveDisk for Two {
        fn same_disk(&self, a: &Path, b: &Path) -> Result<bool> {
            Ok(a.starts_with(&self.1) == b.starts_with(&self.1) && self.0.same_disk(a, b)?)
        }
        fn kind(&self, p: &Path, m: &std::fs::Metadata) -> moving::Kind {
            self.0.kind(p, m)
        }
        fn name_shown(&self, p: &Path) -> PathBuf {
            self.0.name_shown(p)
        }
        fn names_fold_case(&self) -> bool {
            self.0.names_fold_case()
        }
        fn free_bytes(&self, p: &Path) -> Result<Option<u64>> {
            self.0.free_bytes(p)
        }
        fn is_open_for_writing(&self, p: &Path) -> Result<bool> {
            self.0.is_open_for_writing(p)
        }
        fn keeps_from_renaming(&self, root: &Path) -> Result<Vec<PathBuf>> {
            self.0.keeps_from_renaming(root)
        }
        fn recycle(&self, p: &Path) -> Result<()> {
            self.0.recycle(p)
        }
        fn release_old(&self, old: &Path) -> Result<()> {
            self.0.release_old(old)
        }
        fn make_private(&self, p: &Path) -> Result<()> {
            self.0.make_private(p)
        }
    }
    match other {
        Some(o) => Arc::new(Two(disk, o)),
        None => disk,
    }
}

/// What a start found of a move.
#[derive(Default)]
pub struct AtStart {
    /// To be finished by this start.
    pub unfinished: Option<Record>,
    /// The folder can't be reached: everything waits for it here.
    pub hold: Option<PathBuf>,
    lock: Option<std::fs::File>,
}

/// Held as long as the answer is kept, by one service at a time; Windows
/// and Unix let go of it when the process ends, however it ends. A virus
/// scanner or the search index that looks at the file is no other service:
/// one that only reads is no hindrance, and any other is waited for. Without
/// that, a service started again after a crash could end at once.
fn take_lock(state: &Path) -> Result<std::fs::File> {
    let p = state.join("move.lock");
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(false);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Others may read it, and none may write: a second service writes.
        const FILE_SHARE_READ: u32 = 1;
        o.share_mode(FILE_SHARE_READ);
    }
    let busy = || anyhow!("{APP_NAME} is running already, and is moving its folder.");
    let f = match arborclone_core::folder::patiently(|| o.open(&p)) {
        Err(e) if in_use(&e) => return Err(busy()),
        f => f.with_context(|| format!("writing {}", p.display()))?,
    };
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;
        // SAFETY: the file is open for as long as the call lasts.
        if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            return Err(busy());
        }
    }
    Ok(f)
}

/// Before the service touches the folder or Windows: undo a move that was
/// cut off early, or point the service at the new folder.
pub fn at_start(config: &mut Config, db: &Db, disk: &dyn MoveDisk) -> Result<AtStart> {
    let state = config.state_dir.clone();
    let Some(mut r) = Record::load(&state)? else {
        Record::clear_rest(&state);
        remove_leftover(db);
        return Ok(AtStart::default());
    };
    let lock = Some(take_lock(&state)?);
    tracing::info!("a move of the {APP_NAME} folder was under way ({:?})", r.stage);
    let restarted = || format!("{APP_NAME} or this computer was restarted during the move.");
    let undone = match r.stage {
        Stage::Copying => {
            r.why = Some(restarted());
            true
        }
        Stage::Switching if r.same_disk => match moving::place(&r) {
            Place::Old => {
                r.why = Some(restarted());
                true
            }
            Place::New => {
                r.at(&state, Stage::Settling)?;
                false
            }
            // Its disk is away: nothing is known until it is back.
            Place::Unknown => {
                return Ok(AtStart {
                    hold: Some(r.from.clone()),
                    unfinished: Some(r),
                    lock,
                })
            }
        },
        // The new folder has its name only once everything is in it.
        Stage::Switching if r.to_id.is_some() && is_same_folder(&r.to, r.to_id.as_deref()) => {
            r.at(&state, Stage::Settling)?;
            false
        }
        Stage::Switching => {
            r.why = Some(restarted());
            true
        }
        Stage::Undoing => true,
        Stage::Settling | Stage::Clearing => false,
    };
    if !undone {
        use_folder(config, db, &r.to, r.new_id())?;
        // Every file is looked for once more, before anything is connected.
        let there = is_same_folder(&r.to, r.new_id());
        if r.stage == Stage::Settling && !r.same_disk && there {
            let whole = moving::load_list(&state).and_then(|list| moving::complete(&r.from, &r.to, &list, &|_| Ok(())));
            if let Err(e) = whole {
                tracing::error!("the new folder is not complete: {e:#}");
                r.why = Some(plain(&e, &r, &state, disk));
                return go_back(config, db, disk, r, lock);
            }
        }
        point("settling");
        return Ok(AtStart {
            hold: (!there).then(|| r.to.clone()),
            unfinished: Some(r),
            lock,
        });
    }
    go_back(config, db, disk, r, lock)
}

fn go_back(
    config: &mut Config,
    db: &Db,
    disk: &dyn MoveDisk,
    mut r: Record,
    lock: Option<std::fs::File>,
) -> Result<AtStart> {
    let state = config.state_dir.clone();
    use_folder(config, db, &r.from, r.from_id.as_deref())?;
    match undo(&state, db, disk, &mut r) {
        Ok(()) => Ok(AtStart::default()),
        Err(e) => {
            // The service then waits for its folder, and tries again.
            tracing::error!("putting the {APP_NAME} folder back: {e:#}");
            Ok(AtStart {
                hold: Some(r.from.clone()),
                unfinished: Some(r),
                lock,
            })
        }
    }
}

/// Whether a start on the folder would do better now than the last one did
/// (the service is waiting for its folder in the middle of a move).
pub fn worth_another_start(state: &Path) -> bool {
    let Ok(Some(r)) = Record::load(state) else { return false };
    match r.stage {
        Stage::Copying => true,
        // Back at the old place is no way while something else is there.
        Stage::Undoing if r.same_disk && moving::place(&r) == Place::New => is_free(&r.from),
        Stage::Undoing | Stage::Switching if r.same_disk => moving::place(&r) != Place::Unknown,
        Stage::Undoing | Stage::Switching => is_same_folder(&r.from, r.from_id.as_deref()),
        Stage::Settling | Stage::Clearing => is_same_folder(&r.to, r.new_id()),
    }
}

/// Nothing at `p`, or an empty folder that can give way.
fn is_free(p: &Path) -> bool {
    match std::fs::read_dir(p) {
        Ok(mut d) => d.next().is_none(),
        Err(e) => clearly_absent(&e),
    }
}

/// The new folder was never connected and cannot be: back to the old one.
/// Whether there was such a move; the next start is on the old folder.
/// The next start does the work.
pub fn give_up_new_folder(state: &Path, why: &anyhow::Error) -> Result<bool> {
    let Ok(Some(mut r)) = Record::load(state) else {
        return Ok(false);
    };
    if r.stage != Stage::Settling || !is_same_folder(&r.to, r.new_id()) {
        return Ok(false);
    }
    tracing::error!("the moved {APP_NAME} folder can't be used: {why:#}");
    r.why = Some("Windows could not connect the new folder.".into());
    r.at(state, Stage::Undoing)?;
    Ok(true)
}

/// The folder could not be connected to the system.
#[derive(Debug)]
pub struct NotConnected;

impl std::fmt::Display for NotConnected {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "connecting the {APP_NAME} folder to Windows")
    }
}

impl std::error::Error for NotConnected {}

/// For tests: the new folder cannot be connected.
pub(crate) fn may_connect(found: &AtStart) -> Result<()> {
    if found.unfinished.is_some() && found.hold.is_none() && fails("connect") {
        return Err(anyhow!("a test asked for this").context(NotConnected));
    }
    Ok(())
}

/// The new folder is connected: from here on only forward.
pub(crate) fn connected(state: &Path, found: &mut AtStart) -> Result<()> {
    match found.unfinished.as_mut() {
        Some(r) if found.hold.is_none() => r.at(state, Stage::Clearing),
        _ => Ok(()),
    }
}

/// `to` is the folder from now on, for this start and the next ones.
fn use_folder(config: &mut Config, db: &Db, to: &Path, id: Option<&str>) -> Result<()> {
    write_location(&config.state_dir, to)?;
    if is_same_folder(to, id) {
        remember_folder(db, to)?;
    } else {
        arborclone_core::folder::remember_folder_as(db, to, id)?;
    }
    config.sync_root = to.to_path_buf();
    config.first_run = false;
    Ok(())
}

/// Put everything back as before the move. The old folder is whole: to
/// another disk nothing in it was touched, on the same disk it has its old
/// name again. Can be done again.
fn undo(state: &Path, db: &Db, disk: &dyn MoveDisk, r: &mut Record) -> Result<()> {
    r.at(state, Stage::Undoing)?;
    point("undoing");
    if r.same_disk {
        match moving::place(r) {
            Place::Old => {}
            Place::New => {
                moving::make_way(&r.from)?;
                rename_patiently(&r.to, &r.from)?;
            }
            Place::Unknown => bail!("{} is not at either place", r.from.display()),
        }
    } else {
        if r.to_id.is_some() && is_same_folder(&r.to, r.to_id.as_deref()) {
            // Copies, all of them: not worth keeping the old folder waiting.
            if let Err(e) = patiently_release(disk, &r.to) {
                tracing::warn!("letting go of the copies in {}: {e:#}", r.to.display());
            }
            // Without its list nothing is known to be a copy: all of it stays.
            if !moving::discard(&r.to, &moving::load_list(state).unwrap_or_default()) {
                tracing::warn!("{} holds something new and stays", r.to.display());
            }
        }
        if let Err(e) = moving::remove_work(r) {
            tracing::warn!("{e:#}; tried again at the next starts");
            db.set_setting(LEFTOVER, &serde_json::to_string(&r)?)?;
        } else if r.work().ancestors().nth(1).is_some_and(|p| !p.exists()) {
            // The disk went away with it.
            db.set_setting(LEFTOVER, &serde_json::to_string(&r)?)?;
        }
    }
    moving::remove_made_above(r);
    if let Some(why) = &r.why {
        tracing::warn!("the {APP_NAME} folder was not moved: {why}");
        keep_result(
            db,
            &Outcome {
                id: r.id.clone(),
                ok: false,
                from: r.from.clone(),
                to: r.to.clone(),
                same_disk: r.same_disk,
                why: Some(why.clone()),
                left: Vec::new(),
                recycled: 0,
                not_cleared: false,
                seen: false,
            },
        )?;
    }
    Record::done(state)
}

/// A working folder whose disk was away when its move was undone.
fn remove_leftover(db: &Db) {
    let Ok(Some(s)) = db.setting(LEFTOVER) else { return };
    let Ok(r) = serde_json::from_str::<Record>(&s) else {
        return;
    };
    // Its disk is there again, and the folder or nothing is on it.
    if r.work().ancestors().nth(1).is_some_and(Path::is_dir) && moving::remove_work(&r).is_ok() {
        let _ = db.delete_setting(LEFTOVER);
    }
}

fn keep_result(db: &Db, o: &Outcome) -> Result<()> {
    db.set_setting(RESULT, &serde_json::to_string(o)?)?;
    Ok(())
}

pub fn result(db: &Db) -> Option<Outcome> {
    serde_json::from_str(&db.setting(RESULT).ok()??).ok()
}

/// Its dialog was shown. A failure stays in What needs attention.
pub fn result_seen(db: &Db) -> Result<()> {
    match result(db) {
        Some(o) if o.ok => Ok(db.delete_setting(RESULT)?),
        Some(o) => keep_result(db, &Outcome { seen: true, ..o }),
        None => Ok(()),
    }
}

fn patiently_release(disk: &dyn MoveDisk, p: &Path) -> Result<()> {
    let t = Instant::now();
    loop {
        match disk.release_old(p) {
            Err(_) if t.elapsed() < RENAME_TRIES => std::thread::sleep(Duration::from_millis(300)),
            done => return done,
        }
    }
}

fn rename_patiently(from: &Path, to: &Path) -> Result<()> {
    let t = Instant::now();
    loop {
        match disk::rename_no_replace(from, to) {
            Ok(()) => return Ok(()),
            Err(e) if t.elapsed() < RENAME_TRIES && in_use(&e) => {
                std::thread::sleep(Duration::from_millis(300));
            }
            Err(e) => {
                return Err(e).with_context(|| format!("renaming {} to {}", from.display(), to.display()));
            }
        }
    }
}

/// "D:", for words about a disk.
pub fn disk_name(p: &Path) -> String {
    match p.components().next() {
        #[cfg(windows)]
        Some(std::path::Component::Prefix(x)) => x.as_os_str().to_string_lossy().to_string(),
        _ => "the disk".into(),
    }
}

/// The folder that was there before the move, above the new one, is not.
fn new_disk_gone(r: &Record) -> bool {
    let first_made = r.made_above.as_deref().unwrap_or(&r.to);
    !first_made.parent().is_some_and(Path::is_dir)
}

/// Why it did not work, for the person.
fn plain(e: &anyhow::Error, r: &Record, state: &Path, disk: &dyn MoveDisk) -> String {
    if let Some(b) = e.downcast_ref::<Blocked>() {
        return b.to_string();
    }
    if let Some(n) = e.downcast_ref::<NotKnown>() {
        return n.to_string();
    }
    let full = e.chain().filter_map(|c| c.downcast_ref::<std::io::Error>()).any(|e| {
        e.kind() == std::io::ErrorKind::StorageFull || (cfg!(windows) && matches!(e.raw_os_error(), Some(39 | 112)))
    });
    // SQLite says it in words of its own.
    if full || format!("{e:#}").contains("database or disk is full") {
        // The move also writes a little to the data folder, maybe on another
        // disk: the fuller one of the two it was.
        let free = |p: &Path| disk.free_bytes(p).ok().flatten();
        let at = match (free(state), free(&r.to)) {
            (Some(s), Some(t)) if s < t => state,
            _ => &r.to,
        };
        return format!("There isn't enough space left on {}.", disk_name(at));
    }
    if !r.same_disk && new_disk_gone(r) {
        return format!("{} was disconnected while files were being copied.", disk_name(&r.to));
    }
    if std::fs::symlink_metadata(&r.from).is_err() {
        return format!("{} can't be reached.", r.from.display());
    }
    "Something went wrong while the folder was being moved. The log has the details.".into()
}

/// What moving to a folder would be, or why it can't be.
pub struct Plan {
    pub to: PathBuf,
    pub same_disk: bool,
    pub bytes: u64,
    /// Everything with content, for a move to another disk.
    files: List,
    /// Paths over what some programs can open.
    pub long_paths: bool,
}

/// The answer for the windows, or the plan.
pub fn check(c: &Config, disk: &dyn MoveDisk, path: &str) -> Result<std::result::Result<Plan, Value>> {
    let no = |reason: String| {
        Ok(Err(
            json!({ "ok": false, "kind": "place", "title": "This folder can't be used", "reason": reason }),
        ))
    };
    if c.root_given {
        return no(format!(
            "This {APP_NAME} was started with a fixed folder (ARBORCLONE_ROOT). It can't be moved."
        ));
    }
    let from = &c.sync_root;
    let to = match check_place(Path::new(path.trim()), from, &c.state_dir) {
        Ok(p) => p,
        Err(reason) => return no(reason),
    };
    let same_disk = disk.same_disk(from, &to)?;
    let found = disk::walk(disk, from, &|| Ok(()))?;
    if !same_disk {
        if let Some(b) = moving::stopped_by(disk, from, &found) {
            return no(b.to_string());
        }
    }
    let bytes = moving::size_of(&found);
    if !same_disk {
        let need = moving::needed(bytes);
        if let Some(free) = disk.free_bytes(&to)?.filter(|f| *f < need) {
            return Ok(Err(json!({
                "ok": false,
                "kind": "space",
                "disk": disk_name(&to),
                "needed": need,
                "free": free,
            })));
        }
    }
    let base = to.as_os_str().len() + 1;
    let long_paths = cfg!(windows) && found.iter().any(|f| base + f.path.as_os_str().len() >= 260);
    let files = if same_disk {
        List::new()
    } else {
        moving::list_of(&found)
    };
    Ok(Ok(Plan {
        to,
        files,
        same_disk,
        bytes,
        long_paths,
    }))
}

fn check_place(path: &Path, from: &Path, state: &Path) -> std::result::Result<PathBuf, String> {
    #[cfg(windows)]
    {
        arborclone_provider_windows::location::check_move(path, from, state)
    }
    #[cfg(not(windows))]
    {
        if !path.is_absolute() {
            return Err("Type a full folder path.".into());
        }
        let to = if path.file_name().is_some_and(|n| n == APP_NAME) {
            path.to_path_buf()
        } else {
            path.join(APP_NAME)
        };
        if to.starts_with(from) {
            return Err(format!(
                "That is inside the present {APP_NAME} folder. Choose a place outside it."
            ));
        }
        crate::check_location(&to, state)
    }
}

/// How the part of a move before the restart ended.
enum End {
    /// The folder is the new one, or has to be connected again, or could
    /// not be put back yet: a start decides.
    Restart,
    /// Everything is as before, and the folder was never let go of.
    Undone,
    /// The service ends.
    Stopped,
}

impl Daemon {
    /// How many old files would go to the Recycle Bin (see `Outcome`).
    pub fn would_recycle(&self, plan: &Plan) -> Result<usize> {
        if plan.same_disk {
            return Ok(0);
        }
        let places = Places::new(&*self.mover.disk, &plan.files);
        let uploaded = self.engine.uploaded_files(&places)?;
        Ok(plan.files.values().filter(|e| !e.is_in(&uploaded, &places)).count())
    }

    /// Write the move down and begin it. Everything after this goes on
    /// whatever the windows do.
    pub fn begin_move(self: &Arc<Self>, plan: &Plan) -> Result<()> {
        let state = &self.config.state_dir;
        {
            let mut g = self.mover.shown.lock().unwrap();
            if g.is_some() {
                bail!(being_moved());
            }
            let lock = take_lock(state)?;
            if Record::load(state)?.is_some() {
                bail!(being_moved());
            }
            *self.mover.lock.lock().unwrap() = Some(lock);
            *g = Some(Shown {
                stage: "waiting",
                from: self.config.sync_root.clone(),
                to: plan.to.clone(),
                same_disk: plan.same_disk,
                done: 0,
                total: plan.bytes,
                files: Vec::new(),
                changing: false,
                can_cancel: true,
            });
        }
        self.mover.cancel.store(false, SeqCst);
        let begun = Record::new(&self.config.sync_root, &plan.to, plan.same_disk).and_then(|mut r| {
            r.bytes = plan.bytes;
            r.save(state)?;
            Ok(r)
        });
        let mut r = match begun {
            Ok(r) => r,
            Err(e) => {
                self.mover.over();
                return Err(e);
            }
        };
        // An older result says nothing any more.
        let _ = self.engine.db.delete_setting(RESULT);
        tracing::info!(
            "moving the {APP_NAME} folder from {} to {}",
            r.from.display(),
            r.to.display()
        );
        self.engine.hold_for_move();
        self.mover.working.store(true, SeqCst);
        let me = self.clone();
        tokio::spawn(async move {
            let d = me.clone();
            let end = tokio::task::spawn_blocking(move || d.move_until_restart(&mut r)).await;
            let end = end.unwrap_or_else(|e| {
                tracing::error!("moving the {APP_NAME} folder stopped: {e}");
                End::Restart
            });
            me.mover.working.store(false, SeqCst);
            match end {
                End::Stopped => {}
                End::Restart => me.restart_on_folder(),
                End::Undone => {
                    me.mover.over();
                    me.engine.end_move_hold();
                    me.look_at_everything();
                }
            }
        });
        Ok(())
    }

    /// After a move everything is looked at again: here and in the clouds.
    pub(crate) fn look_at_everything(&self) {
        for d in self.engine.drives().unwrap_or_default() {
            if d.state == DriveState::Connected {
                if let Err(e) = self.engine.scan_drive(d.id) {
                    tracing::warn!("looking through {}: {e:#}", d.display_name);
                }
                let _ = self.engine.request_full_poll(d.id);
            }
        }
        self.wake.notify_one();
    }

    fn move_until_restart(&self, r: &mut Record) -> End {
        point("recorded");
        let e = match self.copy_and_switch(r) {
            Ok(()) => return End::Restart,
            Err(e) => e,
        };
        if e.downcast_ref::<Stopped>().is_some() {
            return End::Stopped;
        }
        if e.downcast_ref::<Cancelled>().is_some() {
            tracing::info!("the move of the {APP_NAME} folder was cancelled");
        } else {
            tracing::warn!("moving the {APP_NAME} folder: {e:#}");
            r.why = Some(plain(&e, r, &self.config.state_dir, &*self.mover.disk));
        }
        match undo(&self.config.state_dir, &self.engine.db, &*self.mover.disk, r) {
            Ok(()) if !self.mover.away.load(SeqCst) => End::Undone,
            Ok(()) => End::Restart,
            Err(e) => {
                tracing::error!("putting the {APP_NAME} folder back: {e:#}");
                End::Restart
            }
        }
    }

    /// Steps and transfers under way finish.
    fn wait_for_rest(&self) -> Result<()> {
        while !self.engine.at_rest() {
            self.mover.go_on()?;
            self.mover.show(|s| s.stage = "waiting");
            std::thread::sleep(Duration::from_millis(50));
        }
        self.mover.go_on()
    }

    fn copy_and_switch(&self, r: &mut Record) -> Result<()> {
        let m = &self.mover;
        self.wait_for_rest()?;
        point("waited");
        if r.same_disk {
            return self.switch_same_disk(r);
        }
        let state = &self.config.state_dir;
        r.made_above = moving::missing_above(&r.to);
        r.save(state)?;
        let work = r.work();
        let above = work.parent().unwrap_or(Path::new(""));
        std::fs::create_dir_all(above).with_context(|| format!("making {}", above.display()))?;
        std::fs::create_dir(&work).with_context(|| format!("making {}", work.display()))?;
        m.disk.make_private(&work)?;
        self.engine.db.copy_to(&moving::database_copy(state))?;
        m.show(|s| s.stage = "copying");
        let done = std::cell::Cell::new(0i64);
        let on = |n: i64| {
            m.go_on()?;
            if n != 0 {
                done.set((done.get() + n).max(0));
                m.show(|s| {
                    s.stage = "copying";
                    s.done = done.get() as u64;
                    s.total = s.total.max(s.done);
                });
                point("copying");
            }
            Ok(())
        };
        let mut list = List::new();
        // Looks after the first copy that still found something changed.
        let (mut looks, mut since) = (0, Instant::now());
        loop {
            match moving::copy_changes(&*m.disk, &r.from, &work, &mut list, &on) {
                Ok(Some(what)) => {
                    m.show(|s| s.stage = "checking");
                    point("checking");
                    if looks == 0 {
                        since = Instant::now();
                    }
                    looks += 1;
                    if looks > LOOKS {
                        if since.elapsed() >= CHANGING_FOR {
                            m.wait_for_person(vec![r.from.join(what)], true)?;
                            looks = 0;
                        }
                        std::thread::sleep(Duration::from_millis(200));
                    }
                    continue;
                }
                Ok(None) => {}
                Err(e) => match e.downcast_ref::<Blocked>() {
                    Some(Blocked::Open(p)) => {
                        m.wait_for_person(p.clone(), false)?;
                        looks = 0;
                        continue;
                    }
                    _ => return Err(e),
                },
            }
            self.records_know(&list)?;
            // A download someone started meanwhile.
            if !self.engine.at_rest() {
                self.wait_for_rest()?;
                m.show(|s| s.stage = "checking");
                continue;
            }
            match self.switch_to_copy(r, &work, &mut list) {
                Ok(()) => return Ok(()),
                Err(e) => match e.downcast_ref::<Blocked>() {
                    Some(Blocked::Open(p)) => {
                        r.at(state, Stage::Copying)?;
                        m.wait_for_person(p.clone(), false)?;
                        looks = 0;
                    }
                    Some(Blocked::Changing(p)) => {
                        r.at(state, Stage::Copying)?;
                        m.wait_for_person(vec![p.clone()], true)?;
                        looks = 0;
                    }
                    _ => return Err(e),
                },
            }
        }
    }

    /// Every cloud-only file can be made again from the records.
    fn records_know(&self, list: &List) -> Result<()> {
        let places = Places::new(&*self.mover.disk, list);
        if let Some(p) = self.engine.not_yet_known_in_cloud(&places)? {
            return Err(NotKnown(p).into());
        }
        Ok(())
    }

    fn switch_same_disk(&self, r: &mut Record) -> Result<()> {
        let m = &self.mover;
        let state = &self.config.state_dir;
        r.made_above = moving::missing_above(&r.to);
        r.save(state)?;
        loop {
            m.begin_switch()?;
            r.at(state, Stage::Switching)?;
            point("switching");
            moving::make_way(&r.to)?;
            let t = Instant::now();
            let refused = loop {
                match disk::rename_no_replace(&r.from, &r.to) {
                    Ok(()) => break false,
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                        return Err(Blocked::Taken(r.to.clone()).into())
                    }
                    Err(e) if in_use(&e) => {
                        if t.elapsed() >= RENAME_TRIES || !m.disk.keeps_from_renaming(&r.from)?.is_empty() {
                            break true;
                        }
                        std::thread::sleep(Duration::from_millis(300));
                    }
                    Err(e) => {
                        return Err(e).with_context(|| format!("renaming {} to {}", r.from.display(), r.to.display()))
                    }
                }
            };
            if !refused {
                break;
            }
            r.at(state, Stage::Copying)?;
            m.wait_for_person(m.disk.keeps_from_renaming(&r.from)?, false)?;
            self.wait_for_rest()?;
        }
        m.away.store(true, SeqCst);
        point("renamed");
        self.engine.provider.disconnect();
        if let Err(e) = m.disk.make_private(&r.to) {
            tracing::warn!("{e:#}");
        }
        r.at(state, Stage::Settling)
    }

    fn switch_to_copy(&self, r: &mut Record, work: &Path, list: &mut List) -> Result<()> {
        let m = &self.mover;
        let state = &self.config.state_dir;
        m.begin_switch()?;
        r.at(state, Stage::Switching)?;
        point("switching");
        // Nobody is served from here on: what changed until now is copied
        // once more, and what changes later stays in the old folder.
        m.away.store(true, SeqCst);
        self.engine.provider.disconnect();
        point("disconnected");
        // Until a look finds nothing: a file that changed under the last one
        // would not be in the new folder, and be taken for deleted there.
        let mut looks = 0;
        while let Some(what) = moving::copy_changes(&*m.disk, &r.from, work, list, &|_| Ok(()))? {
            looks += 1;
            if looks > LOOKS {
                return Err(Blocked::Changing(r.from.join(what)).into());
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        self.records_know(list)?;
        moving::save_list(state, list)?;
        r.to_id = folder_id(work).with_context(|| format!("looking at {}", work.display()))?;
        r.save(state)?;
        point("listed");
        moving::make_way(&r.to)?;
        let t = Instant::now();
        loop {
            match disk::rename_no_replace(work, &r.to) {
                Ok(()) => break,
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    return Err(Blocked::Taken(r.to.clone()).into())
                }
                Err(_) if t.elapsed() < RENAME_TRIES => std::thread::sleep(Duration::from_millis(300)),
                Err(e) => return Err(e).with_context(|| format!("renaming {} to {}", work.display(), r.to.display())),
            }
        }
        point("renamed");
        r.at(state, Stage::Settling)
    }

    /// The service has started on the new folder, with everything held: put
    /// it in order and clear the old one.
    pub(crate) fn finish_move(&self, r: &Record) -> Result<()> {
        let state = &self.config.state_dir;
        let db = &self.engine.db;
        let list = if r.same_disk {
            List::new()
        } else {
            moving::load_list(state)?
        };
        let places = (!r.same_disk).then(|| Places::new(&*self.mover.disk, &list));
        let uploaded = match &places {
            Some(p) => self.engine.uploaded_files(p)?,
            None => Default::default(),
        };
        point("started");
        let mut tries = 0;
        loop {
            tries += 1;
            match self.engine.settle_after_move(places.as_ref()) {
                Ok(m) if m.is_empty() => break,
                Ok(m) if tries >= 3 => {
                    self.engine.forget_until_next_look(&m)?;
                    break;
                }
                Ok(m) => tracing::warn!("{} cloud-only item(s) are not back yet; trying again", m.len()),
                Err(e) => tracing::warn!("putting the new folder in order: {e:#}; trying again"),
            }
            self.mover.go_on()?;
            std::thread::sleep(Duration::from_secs(1));
        }
        point("settled");
        // The old files go only while the new folder is there to be used.
        if !self.engine.folder_there() {
            bail!("{} is away", r.to.display());
        }
        let (mut left, mut recycled, mut not_cleared) = (Vec::new(), 0, false);
        if let Some(places) = &places {
            let in_cloud = |p: &Path| list.get(p).is_some_and(|e| e.is_in(&uploaded, places));
            match moving::clear_old(&*self.mover.disk, &r.from, &list, &in_cloud) {
                Ok(l) => {
                    recycled = list
                        .values()
                        .filter(|e| e.is_file() && !in_cloud(&e.path) && !l.iter().any(|x| x.path == e.path))
                        .count();
                    left = l;
                }
                Err(e) => {
                    tracing::warn!("clearing the old folder: {e:#}");
                    not_cleared = true;
                }
            }
        }
        point("cleared");
        tracing::info!(
            "the {APP_NAME} folder was moved to {}; {} file(s) stayed in the old one",
            r.to.display(),
            left.len()
        );
        keep_result(
            db,
            &Outcome {
                id: r.id.clone(),
                ok: true,
                from: r.from.clone(),
                to: r.to.clone(),
                same_disk: r.same_disk,
                why: None,
                left,
                recycled,
                not_cleared,
                seen: false,
            },
        )?;
        point("result");
        Record::done(state)
    }

    /// The task that finishes a move after the restart. Until it is done
    /// everything waits; what fails is tried again.
    pub(crate) async fn finish_and_go_on(self: Arc<Self>) {
        let Some(r) = self.mover.unfinished.clone() else { return };
        loop {
            let (me, r) = (self.clone(), r.clone());
            self.mover.working.store(true, SeqCst);
            let done = tokio::task::spawn_blocking(move || {
                let done = me.finish_move(&r);
                me.mover.working.store(false, SeqCst);
                done
            })
            .await;
            match done {
                Ok(Ok(())) => break,
                Ok(Err(e)) if e.downcast_ref::<Stopped>().is_some() => return,
                Ok(Err(e)) => tracing::error!("finishing the move of the {APP_NAME} folder: {e:#}; trying again"),
                Err(e) => {
                    self.mover.working.store(false, SeqCst);
                    tracing::error!("finishing the move of the {APP_NAME} folder stopped: {e}; trying again");
                }
            }
            tokio::time::sleep(Duration::from_secs(20)).await;
        }
        self.mover.over();
        self.engine.end_move_hold();
        if let Err(e) = self.bring_drives_in().await {
            tracing::warn!("connecting the drives after the move: {e:#}");
        }
        self.look_at_everything();
    }

    /// The folder is being moved, and is not merely away.
    pub(crate) fn mid_move(&self) -> bool {
        self.mover.shown().is_some()
    }
}

/// Whether a rename was refused because something has a file open.
fn in_use(e: &std::io::Error) -> bool {
    e.kind() == std::io::ErrorKind::PermissionDenied || (cfg!(windows) && matches!(e.raw_os_error(), Some(5 | 32 | 33)))
}

/// A cloud-only file whose place in the cloud the records do not have.
#[derive(Debug)]
struct NotKnown(String);

impl std::fmt::Display for NotKnown {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} was renamed or moved here, and the cloud doesn't have that yet. Let syncing finish first.",
            self.0
        )
    }
}

impl std::error::Error for NotKnown {}

#[cfg(test)]
mod tests {
    use super::*;

    /// 10 bytes free where the path has "full" in it.
    struct Free;
    impl MoveDisk for Free {
        fn kind(&self, _: &Path, _: &std::fs::Metadata) -> moving::Kind {
            moving::Kind::File
        }
        fn same_disk(&self, _: &Path, _: &Path) -> Result<bool> {
            Ok(false)
        }
        fn recycle(&self, _: &Path) -> Result<()> {
            Ok(())
        }
        fn free_bytes(&self, p: &Path) -> Result<Option<u64>> {
            Ok(Some(if p.display().to_string().contains("full") {
                10
            } else {
                1 << 40
            }))
        }
    }

    /// The move writes to the data folder too: moving away from a full C: is
    /// a good reason to move, and must not end with D: being called full.
    #[cfg(windows)]
    #[test]
    fn the_disk_called_full_is_the_one_that_is() {
        let t = arborclone_testdir::tempdir().unwrap();
        let state = Path::new(r"C:\full\data");
        let full = || anyhow!(std::io::Error::from_raw_os_error(112)).context("writing");
        let r = Record::new(t.path(), Path::new(r"D:\Arborclone"), false).unwrap();
        assert!(plain(&full(), &r, state, &Free).ends_with("left on C:."));
        assert!(plain(&anyhow!("database or disk is full"), &r, state, &Free).ends_with("left on C:."));
        let r = Record::new(t.path(), Path::new(r"D:\full\Arborclone"), false).unwrap();
        assert!(plain(&full(), &r, Path::new(r"C:\data"), &Free).ends_with("left on D:."));
    }

    #[test]
    fn a_disk_is_called_disconnected_only_when_it_is() {
        let t = arborclone_testdir::tempdir().unwrap();
        let (from, disk) = (t.path().join("Arborclone"), t.path().join("disk"));
        std::fs::create_dir_all(&from).unwrap();
        std::fs::create_dir_all(&disk).unwrap();
        let e = || anyhow!(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
        for to in [disk.join("Arborclone"), disk.join("a").join("b").join("Arborclone")] {
            let mut r = Record::new(&from, &to, false).unwrap();
            r.made_above = moving::missing_above(&to);
            // Before anything was made there, and after it went again.
            assert!(!plain(&e(), &r, t.path(), &Free).contains("disconnected"), "{to:?}");
            let away = t.path().join("unplugged");
            std::fs::rename(&disk, &away).unwrap();
            assert!(plain(&e(), &r, t.path(), &Free).contains("was disconnected"), "{to:?}");
            std::fs::rename(&away, &disk).unwrap();
        }
    }
}

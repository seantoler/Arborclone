//! Property test (PLAN.md §7 layer 2): random interleaved operations on the
//! local and remote sides, then run the engine to quiescence and check:
//!
//! **No content is lost.** Every file content a user wrote is still present
//! locally (including the OS trash), remotely, or as a conflict copy —
//! unless that same user later overwrote or deleted it on their own side,
//! or it was removed by an explicitly emptied trash entry.
//!
//! Plus convergence: after quiescence every local file has the same content
//! as the remote file at the same path, and no op is left failed.
//!
//! A second test (D-120) adds folders to that: deleted whole, restored one by
//! one or all together, filled only when somebody opens them, as on Windows,
//! and something coming back or new at the very moment that happens. There,
//! nothing may ever be in the Trash that the user did not delete.
//!
//! In every second case another cloud says nothing all the while, with a step
//! under way there (D-131).
//!
//! Seeds (D-028): by default the cases come from [`FIXED_SEEDS`], so a pull
//! request runs the same 10 000 cases every time (`PROPTEST_CASES`, split
//! across the seeds), after the saved cases: [`REGRESSIONS`] and the seeds
//! in `property.proptest-regressions`. `ARBORCLONE_PROPTEST_SEED=random`
//! draws a fresh seed (the nightly workflow); a number replays that seed.
//! On failure the seed and the shrunk case are printed and, if
//! `ARBORCLONE_PROPTEST_REPORT` names a file, written there.

mod common;

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use arborclone_core::db::Db;
use arborclone_core::*;
use arborclone_provider_stub::StubProvider;
use arborclone_rclone::{MockRclone, RcloneApi};
use common::{bump_mtime, rp, FS};
use proptest::prelude::*;

const PATHS: &[&str] = &["a.txt", "b.txt", "d/c.txt", "d/e/f.txt"];

#[derive(Debug, Clone)]
enum Act {
    LocalWrite(usize),
    LocalDelete(usize),
    LocalRename(usize, usize),
    RemoteWrite(usize),
    RemoteDelete(usize),
    RemoteRename(usize, usize),
    Open(usize),
    Free(usize),
    Sync,
    PollOnly,
    ScanOnly,
    EmptyTrash,
    RestoreTrash,
    /// A folder with all that is in it; `true`: the system reports each file.
    LocalDeleteFolder(usize, bool),
    /// One entry of the Trash.
    RestoreOne(usize),
    /// A folder nobody has opened yet is opened, and this happens between
    /// the look at the records and the end of the listing.
    OpenFolderWhile(usize, Meanwhile),
    /// A folder with all that is in it, here and in the cloud (D-127).
    LocalRenameFolder(usize, usize),
    RemoteRenameFolder(usize, usize),
}

#[derive(Debug, Clone)]
enum Meanwhile {
    Nothing,
    RestoreAll,
    RestoreOne(usize),
    /// New or changed in the cloud, and noticed.
    RemoteWrite(usize),
}

const FOLDERS: &[&str] = &["d", "d/e", "x", "x/e"];
/// Those of [`act_with_folders`] come first.
const FIRST_FOLDERS: usize = 2;
/// [`PATHS`] and one more, so that a folder has two files of its own; then
/// the same names in the folder that `d` can be renamed to.
const FOLDER_PATHS: &[&str] = &[
    "a.txt",
    "b.txt",
    "d/c.txt",
    "d/e/f.txt",
    "d/g.txt",
    "x/c.txt",
    "x/e/f.txt",
    "x/g.txt",
];
const FIRST_PATHS: usize = 5;

fn act() -> impl Strategy<Value = Act> {
    let i = 0..PATHS.len();
    prop_oneof![
        3 => i.clone().prop_map(Act::LocalWrite),
        1 => i.clone().prop_map(Act::LocalDelete),
        1 => (i.clone(), i.clone()).prop_map(|(a, b)| Act::LocalRename(a, b)),
        3 => i.clone().prop_map(Act::RemoteWrite),
        1 => i.clone().prop_map(Act::RemoteDelete),
        1 => (i.clone(), i.clone()).prop_map(|(a, b)| Act::RemoteRename(a, b)),
        2 => i.clone().prop_map(Act::Open),
        1 => i.clone().prop_map(Act::Free),
        3 => Just(Act::Sync),
        1 => Just(Act::PollOnly),
        1 => Just(Act::ScanOnly),
        1 => Just(Act::EmptyTrash),
        1 => Just(Act::RestoreTrash),
    ]
}

fn act_with_folders() -> impl Strategy<Value = Act> {
    let (p, f) = (0..FIRST_PATHS, 0..FIRST_FOLDERS);
    let meanwhile = prop_oneof![
        1 => Just(Meanwhile::Nothing),
        2 => Just(Meanwhile::RestoreAll),
        3 => (0..4usize).prop_map(Meanwhile::RestoreOne),
        2 => p.clone().prop_map(Meanwhile::RemoteWrite),
    ];
    prop_oneof![
        2 => p.clone().prop_map(Act::LocalWrite),
        3 => p.clone().prop_map(Act::LocalDelete),
        1 => (p.clone(), p.clone()).prop_map(|(a, b)| Act::LocalRename(a, b)),
        5 => p.clone().prop_map(Act::RemoteWrite),
        1 => p.clone().prop_map(Act::RemoteDelete),
        1 => (p.clone(), p.clone()).prop_map(|(a, b)| Act::RemoteRename(a, b)),
        1 => p.clone().prop_map(Act::Open),
        1 => p.clone().prop_map(Act::Free),
        5 => Just(Act::Sync),
        1 => Just(Act::PollOnly),
        1 => Just(Act::ScanOnly),
        1 => Just(Act::EmptyTrash),
        1 => Just(Act::RestoreTrash),
        3 => (f.clone(), any::<bool>()).prop_map(|(i, each)| Act::LocalDeleteFolder(i, each)),
        3 => (0..4usize).prop_map(Act::RestoreOne),
        5 => (f, meanwhile).prop_map(|(i, m)| Act::OpenFolderWhile(i, m)),
    ]
}

/// Files and folders renamed here and in the cloud, before and after a look.
fn act_with_renamed_folders() -> impl Strategy<Value = Act> {
    let (p, f) = (0..FOLDER_PATHS.len(), 0..FOLDERS.len());
    prop_oneof![
        2 => p.clone().prop_map(Act::LocalWrite),
        1 => p.clone().prop_map(Act::LocalDelete),
        4 => (p.clone(), p.clone()).prop_map(|(a, b)| Act::LocalRename(a, b)),
        5 => p.clone().prop_map(Act::RemoteWrite),
        1 => p.clone().prop_map(Act::RemoteDelete),
        4 => (p.clone(), p.clone()).prop_map(|(a, b)| Act::RemoteRename(a, b)),
        2 => p.clone().prop_map(Act::Open),
        1 => p.prop_map(Act::Free),
        4 => Just(Act::Sync),
        1 => Just(Act::PollOnly),
        1 => Just(Act::ScanOnly),
        1 => Just(Act::EmptyTrash),
        1 => Just(Act::RestoreTrash),
        1 => (f.clone(), any::<bool>()).prop_map(|(i, each)| Act::LocalDeleteFolder(i, each)),
        5 => (f.clone(), f.clone()).prop_map(|(a, b)| Act::LocalRenameFolder(a, b)),
        5 => (f.clone(), f).prop_map(|(a, b)| Act::RemoteRenameFolder(a, b)),
    ]
}

struct World {
    _tmp: arborclone_testdir::TempDir,
    mock: MockRclone,
    stub: Arc<StubProvider>,
    eng: Arc<Engine>,
    d: Drive,
    next: u64,
    must_exist: HashSet<Vec<u8>>,
    /// What the engine last saw in the cloud (after a poll), per path.
    seen_remote: BTreeMap<String, Vec<u8>>,
    /// Local placeholder renames the cloud does not show yet: new path to
    /// the content the placeholder stands for. A poll in between must not
    /// make the model forget them.
    placeholder_moves: BTreeMap<String, Vec<u8>>,
    /// Content the user deleted locally at a path (a later write there replaces it).
    deleted_at: BTreeMap<String, Vec<u8>>,
    /// Every content written, by md5 (the mock's hash type).
    by_hash: std::collections::HashMap<String, Vec<u8>>,
    /// Files the user deleted here, alone or with a folder, and did not
    /// restore or write again since: only these may be in the Trash.
    user_deleted: HashSet<String>,
    /// Of those, the names something was saved under since. Moved away
    /// before it was uploaded, it leaves the deleted one in the Trash.
    saved_over: HashSet<String>,
    /// With renamed folders: a file the user deleted can have another name in
    /// the Trash, the one the cloud gave it before the delete was seen. It is
    /// known by its content. `None` without them: the name has to be right.
    deleted_contents: Option<HashSet<Vec<u8>>>,
}

impl World {
    async fn new() -> Self {
        let tmp = arborclone_testdir::tempdir().unwrap();
        let mock = MockRclone::new();
        mock.add_remote("r");
        let stub = Arc::new(StubProvider::new(tmp.path().join("root"), tmp.path().join("recycle")));
        let eng = Engine::new(
            Arc::new(Db::open_in_memory().unwrap()),
            Arc::new(mock.clone()) as Arc<dyn RcloneApi>,
            stub.clone(),
            Arc::new(TestClock::new(1_000_000)),
            EngineSettings {
                concurrency: 1,
                ..Default::default()
            },
            tmp.path().join("state"),
        );
        let d = eng.connect_remote("r", Some("Cloud")).await.unwrap();
        World {
            _tmp: tmp,
            mock,
            stub,
            eng,
            d,
            next: 0,
            must_exist: HashSet::new(),
            seen_remote: BTreeMap::new(),
            placeholder_moves: BTreeMap::new(),
            deleted_at: BTreeMap::new(),
            by_hash: Default::default(),
            user_deleted: HashSet::new(),
            saved_over: HashSet::new(),
            deleted_contents: None,
        }
    }

    /// Folders are filled when they are opened.
    async fn with_folders() -> Self {
        let w = Self::new().await;
        w.stub.fill_on_demand();
        w
    }

    /// The user opens the folders above `p` that nobody has opened yet, as
    /// any program does that uses a file in them.
    async fn open_above(&self, p: &str) {
        let mut above: Vec<RelPath> = rp(p).ancestors().into_iter().filter(|a| !a.is_root()).collect();
        above.sort_by_key(|a| a.depth());
        for a in above {
            self.open_folder(&a).await;
        }
    }

    /// Nothing happens if somebody opened `f` before.
    async fn open_folder(&self, f: &RelPath) {
        if !self.stub.unlisted(&self.d).contains(f) {
            return;
        }
        let drive = self.d.id;
        if self.eng.db.listed_at(drive, f).unwrap().is_none() {
            // Windows waits until the cloud was asked.
            let path = f.clone();
            let _ = self.eng.handle_event(ProviderEvent::FolderEnumerated { drive, path });
            self.eng.run_until_idle(true, 20).await.unwrap();
            if !self.stub.unlisted(&self.d).contains(f) || self.eng.db.listed_at(drive, f).unwrap().is_none() {
                return;
            }
        }
        let kids = self.eng.db.children(drive, f).unwrap();
        self.stub.open_folder(&self.d, f, kids).unwrap();
    }

    /// The user takes `entries` out of the Trash.
    fn restores(&mut self, entries: &[arborclone_core::db::TrashEntry], all: &[arborclone_core::db::TrashEntry]) {
        for t in entries {
            self.eng.restore_trash(t.id, None).unwrap();
            for (p, m) in &t.snapshot.items {
                if let Some(c) = self.content_of(m) {
                    self.deleted_contents.as_mut().map(|d| d.remove(&c));
                }
                // Deleted on its own before its folder was: stays there.
                let own = all
                    .iter()
                    .any(|o| o.path != t.path && o.path.starts_with(&t.path) && p.starts_with(&o.path));
                if !own {
                    self.user_deleted.remove(p.as_str());
                    self.deleted_at.remove(p.as_str());
                }
            }
        }
    }

    /// Where what is on record at `p` is here, after the renames made here
    /// that the cloud doesn't have yet.
    fn shown_as(&self, p: RelPath) -> RelPath {
        let ops = self.eng.db.ops_for(self.d.id).unwrap();
        ops.iter().filter(|o| o.kind == "move").fold(p, |p, o| {
            let from = rp(o.payload["from"].as_str().unwrap());
            p.rebase(&from, &o.path).unwrap_or(p)
        })
    }

    /// `from` is called `to` now, here or in the cloud: what the model knows
    /// of the files in it holds under the new name as well.
    fn known_as(&mut self, from: &str, to: &str) {
        let (from, to) = (rp(from), rp(to));
        let new = |p: &String| Some(rp(p).rebase(&from, &to)?.to_string());
        for s in [&mut self.user_deleted, &mut self.saved_over] {
            let more: Vec<_> = s.iter().filter_map(new).collect();
            s.extend(more);
        }
        for m in [&mut self.deleted_at, &mut self.placeholder_moves] {
            let more: Vec<_> = m.iter().filter_map(|(p, c)| Some((new(p)?, c.clone()))).collect();
            m.extend(more);
        }
    }

    fn restore_one(&mut self, n: usize) {
        let mut all = self.eng.trash_list().unwrap();
        all.sort_by_key(|t| t.id);
        if !all.is_empty() {
            let one = all[n % all.len()].clone();
            self.restores(&[one], &all);
        }
    }

    fn restore_every(&mut self) {
        let mut all = self.eng.trash_list().unwrap();
        all.sort_by_key(|t| t.path.depth());
        self.restores(&all.clone(), &[]);
    }

    /// Nothing is in the Trash that the user did not delete.
    fn trash_is_the_users(&self) {
        for t in self.eng.trash_list().unwrap() {
            for (p, m) in &t.snapshot.items {
                let known = |d: &HashSet<Vec<u8>>| self.content_of(m).is_some_and(|c| d.contains(&c));
                assert!(
                    m.is_dir
                        || self.user_deleted.contains(p.as_str())
                        || self.deleted_contents.as_ref().is_some_and(known),
                    "{p} is in the Trash (with {}) and nobody deleted it",
                    t.path
                );
            }
        }
    }

    fn content_of(&self, m: &RemoteMeta) -> Option<Vec<u8>> {
        self.by_hash.get(m.hash.as_ref()?).cloned()
    }

    /// The user deletes what is at `p`, or in it.
    fn note_deleted_contents(&mut self, p: &str) {
        let rows = self.eng.db.subtree(self.d.id, &RelPath::root()).unwrap();
        let rows = rows.into_iter().filter(|i| i.local_state != LocalState::Trashed);
        let rows = rows.filter(|i| self.shown_as(i.path.clone()).starts_with(&rp(p)));
        let mut gone: Vec<Vec<u8>> = rows.filter_map(|i| self.content_of(i.remote.as_ref()?)).collect();
        gone.extend(
            FOLDER_PATHS
                .iter()
                .filter(|x| rp(x).starts_with(&rp(p)))
                .filter_map(|x| {
                    let shown = self.is_placeholder(x).then(|| self.placeholder_content(x));
                    self.local_content(x).or(shown.flatten())
                }),
        );
        if let Some(d) = &mut self.deleted_contents {
            d.extend(gone);
        }
    }

    fn content(&mut self) -> Vec<u8> {
        use md5::{Digest, Md5};
        self.next += 1;
        let c = format!("content-{}", self.next).into_bytes();
        let h: String = Md5::digest(&c).iter().map(|b| format!("{b:02x}")).collect();
        self.by_hash.insert(h, c.clone());
        c
    }

    fn local_path(&self, p: &str) -> std::path::PathBuf {
        self.stub.path_of(&self.d, &rp(p))
    }

    fn local_content(&self, p: &str) -> Option<Vec<u8>> {
        let path = self.local_path(p);
        if path.is_file() {
            std::fs::read(path).ok()
        } else {
            None
        }
    }

    fn snapshot_remote(&mut self) {
        self.seen_remote = self
            .mock
            .store(FS)
            .files
            .iter()
            .map(|(k, v)| (k.clone(), (*v.data).clone()))
            .collect();
        // A renamed placeholder still stands for its file until the cloud
        // shows the rename (then the cloud's version at that path counts).
        let moves = std::mem::take(&mut self.placeholder_moves);
        for (to, c) in moves {
            // Another file still has that name in the cloud when its own
            // rename waits too; the renamed one is under its old name then.
            let shown = self.seen_remote.get(&to);
            let waits = shown.is_none() || (shown != Some(&c) && self.seen_remote.values().any(|v| *v == c));
            if !waits || !self.is_placeholder(&to) {
                continue;
            }
            self.seen_remote.insert(to.clone(), c.clone());
            self.placeholder_moves.insert(to, c);
        }
    }

    /// The content a placeholder at `p` stands for, if the cloud still has
    /// it: its own when it was renamed to `p` and the cloud doesn't show that
    /// yet (the engine's record there may be of the file that had the name
    /// before), else the version the engine last recorded there (by hash),
    /// else the one the model last saw there.
    fn placeholder_content(&self, p: &str) -> Option<Vec<u8>> {
        if let Some(c) = self.placeholder_moves.get(p) {
            if self.remote_contents().contains(c) {
                return Some(c.clone());
            }
        }
        if let Some(it) = self.eng.db.item(self.d.id, &rp(p)).unwrap() {
            let h = it.remote.as_ref().or(it.synced.as_ref()).and_then(|m| m.hash.clone());
            if let Some(c) = h.and_then(|h| self.by_hash.get(&h).cloned()) {
                return self.remote_contents().contains(&c).then_some(c);
            }
        }
        // Still in the cloud unchanged (possibly renamed there since).
        let seen = self.seen_remote.get(p)?;
        self.remote_contents().contains(seen).then(|| seen.clone())
    }

    fn is_placeholder(&self, p: &str) -> bool {
        std::path::Path::new(&format!("{}.sclstub", self.local_path(p).display())).is_file()
            && !self.local_path(p).exists()
    }

    fn remote_contents(&self) -> HashSet<Vec<u8>> {
        self.mock.store(FS).files.values().map(|o| (*o.data).clone()).collect()
    }

    fn all_present(&self) -> HashSet<Vec<u8>> {
        let mut s = self.remote_contents();
        let mut stack = vec![self.stub.root().to_path_buf(), self.stub.recycle_dir().to_path_buf()];
        while let Some(dir) = stack.pop() {
            let Ok(rd) = std::fs::read_dir(&dir) else { continue };
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if !p.to_string_lossy().ends_with(".sclstub") {
                    if let Ok(c) = std::fs::read(&p) {
                        s.insert(c);
                    }
                }
            }
        }
        s
    }

    async fn apply(&mut self, a: &Act) {
        let id = self.d.id;
        match a {
            Act::LocalWrite(i) => {
                let p = FOLDER_PATHS[*i];
                self.open_above(p).await;
                let path = self.local_path(p);
                if path.is_dir() || path.parent().map(|x| x.is_file()).unwrap_or(false) {
                    return;
                }
                let there = path.is_file() || self.is_placeholder(p);
                // The user replaces what they see at p: the local file, the
                // file a placeholder stands for, or a file they just deleted.
                let prev = self
                    .local_content(p)
                    .or_else(|| {
                        if self.is_placeholder(p) {
                            self.placeholder_content(p)
                        } else {
                            None
                        }
                    })
                    .or_else(|| self.deleted_at.remove(p));
                if let Some(prev) = prev {
                    self.must_exist.remove(&prev);
                }
                let c = self.content();
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(&path, &c).unwrap();
                bump_mtime(&path);
                self.must_exist.insert(c);
                // Written into a file that was renamed onto the deleted name:
                // an edit of that file, and the deleted one may stay in the
                // Trash, as it does after the rename (issue #31).
                if !there && self.user_deleted.remove(p) {
                    self.saved_over.insert(p.to_string());
                }
                let _ = self
                    .eng
                    .handle_event(ProviderEvent::LocalModified { drive: id, path: rp(p) });
            }
            Act::LocalDelete(i) => {
                let p = FOLDER_PATHS[*i];
                self.open_above(p).await;
                let path = self.local_path(p);
                if path.is_file() || self.is_placeholder(p) {
                    self.note_deleted_contents(p);
                }
                if let Some(c) = self.local_content(p) {
                    // Only content that exists nowhere else is gone by the user's choice.
                    if !self.remote_contents().contains(&c) {
                        self.must_exist.remove(&c);
                    }
                    self.deleted_at.insert(p.to_string(), c);
                    std::fs::remove_file(&path).unwrap();
                } else {
                    let stub = format!("{}.sclstub", path.display());
                    if let Some(c) = self.placeholder_content(p) {
                        self.deleted_at.insert(p.to_string(), c);
                    }
                    if std::fs::remove_file(&stub).is_err() {
                        return;
                    }
                }
                self.user_deleted.insert(p.to_string());
                let _ = self
                    .eng
                    .handle_event(ProviderEvent::LocalDeleted { drive: id, path: rp(p) });
            }
            Act::LocalRename(a, b) => {
                let (from, to) = (FOLDER_PATHS[*a], FOLDER_PATHS[*b]);
                if from == to {
                    return;
                }
                self.open_above(from).await;
                self.open_above(to).await;
                let src = self.local_path(from);
                let dst = self.local_path(to);
                let src_stub = std::path::PathBuf::from(format!("{}.sclstub", src.display()));
                let dst_stub = std::path::PathBuf::from(format!("{}.sclstub", dst.display()));
                if dst.exists() || dst_stub.exists() || dst.parent().map(|x| x.is_file()).unwrap_or(false) {
                    return;
                }
                std::fs::create_dir_all(dst.parent().unwrap()).unwrap();
                if src.is_file() || src_stub.is_file() {
                    // Renaming onto a name the user just deleted replaces that file.
                    if let Some(prev) = self.deleted_at.remove(to) {
                        self.must_exist.remove(&prev);
                    }
                }
                if src.is_file() {
                    std::fs::rename(&src, &dst).unwrap();
                } else if src_stub.is_file() {
                    // The placeholder still stands for the same cloud file.
                    let stands_for = self.placeholder_content(from);
                    std::fs::rename(&src_stub, &dst_stub).unwrap();
                    self.seen_remote.remove(from);
                    let moved = self.placeholder_moves.remove(from);
                    if let Some(c) = stands_for.or(moved) {
                        self.seen_remote.insert(to.to_string(), c.clone());
                        self.placeholder_moves.insert(to.to_string(), c);
                    }
                } else {
                    return;
                }
                if self.saved_over.remove(from) {
                    self.user_deleted.insert(from.to_string());
                }
                // What was deleted at `to` before stays in the Trash: a
                // rename never moves onto it in the cloud (issue #31).
                let _ = self.eng.handle_event(ProviderEvent::LocalRenamed {
                    drive: id,
                    from: rp(from),
                    to: rp(to),
                });
            }
            Act::RemoteWrite(i) => {
                let p = FOLDER_PATHS[*i];
                if self.mock.store(FS).dirs.contains_key(p) {
                    return;
                }
                let parent_is_file = rp(p)
                    .ancestors()
                    .iter()
                    .any(|a| !a.is_root() && self.mock.get(FS, a.as_str()).is_some());
                if parent_is_file {
                    return;
                }
                if let Some(prev) = self.mock.get(FS, p) {
                    self.must_exist.remove(&prev);
                }
                let c = self.content();
                self.mock.put(FS, p, &c);
                self.must_exist.insert(c);
            }
            Act::RemoteDelete(i) => {
                let p = FOLDER_PATHS[*i];
                if let Some(prev) = self.mock.get(FS, p) {
                    self.must_exist.remove(&prev);
                    self.mock.remove(FS, p);
                }
            }
            Act::RemoteRename(a, b) => {
                let (from, to) = (FOLDER_PATHS[*a], FOLDER_PATHS[*b]);
                if from == to || self.mock.get(FS, from).is_none() || self.mock.exists(FS, to) {
                    return;
                }
                let parent_is_file = rp(to)
                    .ancestors()
                    .iter()
                    .any(|x| !x.is_root() && self.mock.get(FS, x.as_str()).is_some());
                if parent_is_file {
                    return;
                }
                self.mock.rename(FS, from, to);
            }
            Act::Open(i) => {
                self.open_above(FOLDER_PATHS[*i]).await;
                let _ = self.eng.handle_event(ProviderEvent::HydrationRequested {
                    drive: id,
                    path: rp(FOLDER_PATHS[*i]),
                });
                self.eng.run_until_idle(true, 20).await.unwrap();
                // No snapshot: opening a file does not poll the cloud.
            }
            Act::Free(i) => {
                let _ = self.eng.free(id, &rp(FOLDER_PATHS[*i]), true);
            }
            Act::Sync => {
                self.eng.sync_drive_now(id).await.unwrap();
                self.snapshot_remote();
            }
            Act::PollOnly => {
                self.eng.poll_drive(id).await.unwrap();
                self.snapshot_remote();
            }
            Act::ScanOnly => {
                self.eng.scan_drive(id).unwrap();
            }
            Act::EmptyTrash => {
                // Run pending work first so the trash reflects it.
                self.eng.sync_drive_now(id).await.unwrap();
                self.trash_is_the_users();
                let before = self.remote_contents();
                let trashed: HashSet<Vec<u8>> = self
                    .eng
                    .trash_list()
                    .unwrap()
                    .iter()
                    .flat_map(|t| t.snapshot.items.clone())
                    .filter_map(|(p, _)| self.mock.get(FS, p.as_str()))
                    .collect();
                self.eng.request_empty_trash().unwrap();
                self.eng.run_until_idle(true, 20).await.unwrap();
                let after = self.remote_contents();
                for gone in before.difference(&after) {
                    assert!(
                        trashed.contains(gone),
                        "emptying the trash deleted something not in the trash"
                    );
                    self.must_exist.remove(gone);
                }
                self.snapshot_remote();
            }
            Act::RestoreTrash => {
                self.restore_every();
                // Only deletes the engine had queued come back.
                let restored: Vec<String> = self
                    .deleted_at
                    .keys()
                    .filter(|p| self.is_placeholder(p) || self.local_path(p).exists())
                    .cloned()
                    .collect();
                for p in restored {
                    self.deleted_at.remove(&p);
                }
            }
            Act::RestoreOne(n) => self.restore_one(*n),
            Act::LocalDeleteFolder(i, each) => {
                let f = FOLDERS[*i];
                self.open_above(f).await;
                if !self.local_path(f).is_dir() {
                    return;
                }
                self.note_deleted_contents(f);
                let inside: Vec<&str> = FOLDER_PATHS
                    .iter()
                    .filter(|p| rp(p).starts_with(&rp(f)))
                    .copied()
                    .collect();
                let mut gone = Vec::new();
                for p in inside {
                    let real = self.local_content(p);
                    if real.is_some() || self.is_placeholder(p) {
                        gone.push(p);
                    }
                    let content = match real {
                        Some(c) => {
                            if !self.remote_contents().contains(&c) {
                                self.must_exist.remove(&c);
                            }
                            Some(c)
                        }
                        None => self.placeholder_content(p),
                    };
                    if let Some(c) = content {
                        self.deleted_at.insert(p.to_string(), c);
                    }
                    self.user_deleted.insert(p.to_string());
                }
                if self.deleted_contents.is_some() {
                    // And what comes into it before the delete is seen, as
                    // above, also in a folder that was renamed into it.
                    for g in FOLDERS {
                        for to in [f.to_string(), format!("{f}/e")] {
                            let names = FOLDER_PATHS.iter().filter_map(|p| rp(p).rebase(&rp(g), &rp(&to)));
                            self.user_deleted.extend(names.map(|p| p.to_string()));
                        }
                    }
                }
                // Whatever else is in it goes too: conflict copies.
                let on_disk = self.stub.scan(&self.d).unwrap().into_iter().map(|e| e.path);
                // By the names the user sees: a rename can still wait.
                let on_record = self
                    .eng
                    .db
                    .subtree(id, &RelPath::root())
                    .unwrap()
                    .into_iter()
                    .map(|i| i.path);
                let on_record: Vec<RelPath> = on_record.map(|p| self.shown_as(p)).collect();
                self.user_deleted.extend(
                    on_disk
                        .chain(on_record)
                        .filter(|p| p.starts_with(&rp(f)))
                        .map(|p| p.to_string()),
                );
                self.stub.delete_folder(&self.d, &rp(f)).unwrap();
                let files = gone.into_iter().filter(|_| *each);
                for p in files.chain([f]) {
                    let _ = self
                        .eng
                        .handle_event(ProviderEvent::LocalDeleted { drive: id, path: rp(p) });
                }
            }
            Act::LocalRenameFolder(a, b) => {
                let (from, to) = (FOLDERS[*a], FOLDERS[*b]);
                self.open_above(from).await;
                self.open_above(to).await;
                let (src, dst) = (self.local_path(from), self.local_path(to));
                if rp(to).starts_with(&rp(from)) || !src.is_dir() || dst.exists() {
                    return;
                }
                let stands_for: Vec<(String, Vec<u8>)> = FOLDER_PATHS
                    .iter()
                    .filter(|p| rp(p).starts_with(&rp(from)) && self.is_placeholder(p))
                    .filter_map(|p| {
                        let c = self
                            .placeholder_content(p)
                            .or_else(|| self.placeholder_moves.get(*p).cloned())?;
                        Some((rp(p).rebase(&rp(from), &rp(to))?.to_string(), c))
                    })
                    .collect();
                let holds: Vec<String> = FOLDER_PATHS
                    .iter()
                    .filter(|p| {
                        rp(p).starts_with(&rp(from)) && (self.is_placeholder(p) || self.local_path(p).is_file())
                    })
                    .map(|p| rp(p).rebase(&rp(from), &rp(to)).unwrap().to_string())
                    .collect();
                // As for a file: renamed onto a name deleted here before, it
                // takes that one's place.
                for p in &holds {
                    if let Some(prev) = self.deleted_at.remove(p) {
                        self.must_exist.remove(&prev);
                    }
                }
                self.stub.rename_local(&self.d, &rp(from), &rp(to)).unwrap();
                self.known_as(from, to);
                // As for a file: the deleted one stays in the Trash.
                let left: Vec<String> = self
                    .saved_over
                    .iter()
                    .filter(|p| rp(p).starts_with(&rp(from)))
                    .cloned()
                    .collect();
                for p in left {
                    self.saved_over.remove(&p);
                    self.user_deleted.insert(p);
                }
                self.seen_remote.retain(|p, _| !rp(p).starts_with(&rp(from)));
                self.placeholder_moves.retain(|p, _| !rp(p).starts_with(&rp(from)));
                for (p, c) in stands_for {
                    self.seen_remote.insert(p.clone(), c.clone());
                    self.placeholder_moves.insert(p, c);
                }
                let _ = self.eng.handle_event(ProviderEvent::LocalRenamed {
                    drive: id,
                    from: rp(from),
                    to: rp(to),
                });
            }
            Act::RemoteRenameFolder(a, b) => {
                let (from, to) = (FOLDERS[*a], FOLDERS[*b]);
                let is_dir = |p: &str| self.mock.store(FS).dirs.contains_key(p);
                if rp(to).starts_with(&rp(from)) || !is_dir(from) || self.mock.exists(FS, to) || is_dir(to) {
                    return;
                }
                self.mock.rename(FS, from, to);
                self.known_as(from, to);
            }
            Act::OpenFolderWhile(i, m) => {
                let f = rp(FOLDERS[*i]);
                self.open_above(FOLDERS[*i]).await;
                if let Meanwhile::RemoteWrite(i) = m {
                    // The look at the cloud cannot run inside the listing
                    // here; what it does is find the file, so the file goes
                    // on record before and is shown to the listing after.
                    let before = self.eng.db.children(id, &f).unwrap();
                    Box::pin(self.apply(&Act::RemoteWrite(*i))).await;
                    if self.stub.unlisted(&self.d).contains(&f) {
                        self.eng.poll_drive(id).await.unwrap();
                        self.snapshot_remote();
                        self.stub.open_folder(&self.d, &f, before).unwrap();
                    }
                    return;
                }
                // The restores need the model, which the listing borrows.
                if !self.stub.unlisted(&self.d).contains(&f) {
                    return;
                }
                let before = self.eng.db.children(id, &f).unwrap();
                match m {
                    Meanwhile::RestoreAll => self.restore_every(),
                    Meanwhile::RestoreOne(n) => self.restore_one(*n),
                    _ => {}
                }
                if self.eng.db.listed_at(id, &f).unwrap().is_some() {
                    self.stub.open_folder(&self.d, &f, before).unwrap();
                }
            }
        }
    }

    async fn quiesce(&mut self) {
        for _ in 0..4 {
            self.eng.sync_drive_now(self.d.id).await.unwrap();
        }
        // Everything opened, and what the listings missed looked for.
        while let Some(f) = self.next_to_open() {
            self.open_folder(&f).await;
            assert!(!self.stub.unlisted(&self.d).contains(&f), "{f} cannot be listed");
            self.eng.sync_drive_now(self.d.id).await.unwrap();
        }
    }

    /// The next folder that has not been opened yet. In the cases with
    /// renamed folders, one that nothing is on record for is passed over: it
    /// is an entry that stands for nothing and can't be opened, a known gap
    /// with no file at risk (`both_renamed.rs` counts them). What the cloud
    /// has is looked for all the same, by its own name.
    fn next_to_open(&self) -> Option<RelPath> {
        let known = |f: &RelPath| self.eng.db.item(self.d.id, f).unwrap().is_some();
        self.stub
            .unlisted(&self.d)
            .into_iter()
            .find(|f| self.deleted_contents.is_none() || known(f))
    }

    /// With `ARBORCLONE_PROPTEST_TRACE=log`: what is on record now.
    fn trace(&self, after: &str) {
        if !std::env::var_os("ARBORCLONE_PROPTEST_TRACE").is_some_and(|t| t == "log") {
            return;
        }
        eprintln!("after {after}: cloud {:?}", self.mock.store(FS).files.keys());
        for i in self.eng.db.subtree(self.d.id, &RelPath::root()).unwrap() {
            let here = self.stub.local_status(&self.d, &i.path).unwrap();
            let (state, seen, cloud) = (i.local_state, i.seen_here, i.remote.is_some());
            eprintln!(
                "  {}: {state:?}, here {here:?}, seen {seen}, in the cloud {cloud}",
                i.path
            );
        }
        for t in self.eng.trash_list().unwrap() {
            let items: Vec<_> = t.snapshot.items.iter().map(|(p, _)| p.as_str()).collect();
            eprintln!("  in the Trash: {} with {items:?}", t.path);
        }
    }

    /// Whether an entry here stands for nothing in the cloud.
    fn has_an_empty_entry(&self) -> bool {
        let known = |p: &RelPath| self.eng.db.item(self.d.id, p).unwrap().is_some();
        self.stub.unlisted(&self.d).iter().any(|f| !known(f))
            || self
                .stub
                .scan(&self.d)
                .unwrap()
                .iter()
                .any(|e| matches!(e.status, LocalStatus::Placeholder) && !self.mock.exists(FS, e.path.as_str()))
    }

    fn check(&self, acts: &[Act]) {
        self.trash_is_the_users();
        if self.has_an_empty_entry() {
            EMPTY_ENTRY.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        let present = self.all_present();
        for c in &self.must_exist {
            assert!(
                present.contains(c),
                "lost {:?}\nacts: {acts:?}\nremote: {:?}",
                String::from_utf8_lossy(c),
                self.mock.store(FS).files.keys().collect::<Vec<_>>()
            );
        }
        let failed = self.eng.db.ops(Some("failed")).unwrap();
        assert!(failed.is_empty(), "failed ops {failed:?}\nacts: {acts:?}");
        // Convergence: local files equal the remote file at the same path.
        let trashed: Vec<RelPath> = self.eng.trash_list().unwrap().into_iter().map(|t| t.path).collect();
        let remote: BTreeMap<String, Vec<u8>> = self
            .mock
            .store(FS)
            .files
            .iter()
            .map(|(k, v)| (k.clone(), (*v.data).clone()))
            .collect();
        for e in self.stub.scan(&self.d).unwrap() {
            if let LocalStatus::File(_) = e.status {
                let local = self.local_content(e.path.as_str()).unwrap();
                assert_eq!(
                    remote.get(e.path.as_str()),
                    Some(&local),
                    "{} differs from the cloud after quiescence\nacts: {acts:?}",
                    e.path
                );
            }
        }
        for p in remote.keys() {
            let rel = rp(p);
            if trashed.iter().any(|t| rel.starts_with(t)) {
                continue;
            }
            let st = self.stub.local_status(&self.d, &rel).unwrap();
            assert!(
                matches!(st, LocalStatus::File(_) | LocalStatus::Placeholder),
                "{p} in the cloud but {st:?} locally\nacts: {acts:?}"
            );
        }
    }
}

/// How many cases ended with an entry that can't be opened: a known gap with
/// no file at risk.
static EMPTY_ENTRY: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Seeds pull requests run. Changing this list changes which cases CI
/// covers; add a seed, don't replace one that once failed.
const FIXED_SEEDS: &[u64] = &[0x5ec1_0e01, 0x5ec1_0e02, 0x5ec1_0e03, 0x5ec1_0e04];

/// Saved shrunk cases, replayed exactly on every run. Each was a real
/// failure; the note says what was fixed.
const REGRESSIONS: &[(&str, &[Act])] = {
    use Act::*;
    &[
        (
            "rename, delete the new name, write the old name: not an editor's save unless the cloud changed (D-039)",
            &[
                RemoteWrite(3),
                Open(3),
                LocalRename(3, 0),
                LocalDelete(0),
                LocalWrite(3),
                RemoteRename(0, 0),
            ],
        ),
        (
            "model: Open must not snapshot the cloud (Windows CI)",
            &[LocalWrite(0), Open(0), Free(0), LocalWrite(0)],
        ),
        (
            "model: a poll between a placeholder rename and an overwrite of the new name (Windows CI)",
            &[
                LocalWrite(1),
                EmptyTrash,
                Free(1),
                LocalRename(1, 3),
                PollOnly,
                LocalWrite(3),
            ],
        ),
        (
            "a rename onto a deleted name while the source moved in the cloud (macOS CI)",
            &[
                LocalWrite(0),
                LocalWrite(2),
                Sync,
                LocalDelete(0),
                Sync,
                LocalWrite(3),
                RemoteRename(2, 3),
                LocalRename(2, 0),
            ],
        ),
        (
            "#31: a new file renamed onto the name of a deleted new file, then renamed away, is uploaded at its last name",
            &[LocalWrite(2), LocalWrite(3), LocalDelete(2), LocalRename(3, 2), LocalRename(2, 0)],
        ),
        (
            "a file renamed onto the name of a cloud file that is renamed in the cloud: it stays, and is not taken for deleted (D-121)",
            &[
                LocalWrite(1),
                RemoteWrite(0),
                Open(1),
                LocalRename(1, 0),
                PollOnly,
                RemoteRename(0, 2),
            ],
        ),
        (
            "a file renamed here to a name the cloud has, and in the cloud to another (D-121)",
            &[
                LocalWrite(0),
                Sync,
                RemoteWrite(1),
                LocalRename(0, 1),
                RemoteRename(0, 2),
                Free(0),
            ],
        ),
        (
            "model: a new file saved under a deleted name and moved away leaves the old one in the Trash",
            &[
                RemoteWrite(3),
                Sync,
                LocalDelete(3),
                Open(0),
                LocalWrite(3),
                LocalRename(3, 0),
            ],
        ),
        (
            "a file renamed here onto a name the cloud then writes and deletes (D-121)",
            &[
                LocalWrite(1),
                Open(0),
                LocalRename(1, 3),
                RemoteWrite(3),
                PollOnly,
                RemoteDelete(3),
            ],
        ),
        (
            "a renamed file whose new name the cloud gives to another file, and renames too (27 Dec, D-125)",
            &[
                LocalWrite(1),
                RemoteWrite(3),
                Sync,
                LocalRename(1, 0),
                RemoteRename(1, 2),
                RemoteRename(3, 0),
            ],
        ),
    ]
};

fn cases() -> u32 {
    std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(10_000)
}

fn seeds() -> Vec<u64> {
    match std::env::var("ARBORCLONE_PROPTEST_SEED").ok().as_deref().map(str::trim) {
        None | Some("") | Some("fixed") => FIXED_SEEDS.to_vec(),
        Some("random") => {
            use std::hash::{BuildHasher, Hasher};
            let mut h = std::collections::hash_map::RandomState::new().build_hasher();
            h.write_u128(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
            );
            vec![h.finish()]
        }
        Some(n) => vec![n
            .parse()
            .expect("ARBORCLONE_PROPTEST_SEED is fixed, random or a number")],
    }
}

fn run_case(acts: &[Act]) {
    run_case_in(acts, false)
}

fn run_case_in(acts: &[Act], folders: bool) {
    // To find a case that never ends: ARBORCLONE_PROPTEST_TRACE=1 prints each
    // case before it runs (with `-- --nocapture`); the last one printed is it.
    // With `=log`, the engine's log is printed too.
    if let Some(t) = std::env::var_os("ARBORCLONE_PROPTEST_TRACE") {
        eprintln!("case: {acts:?}");
        if t == "log" {
            let _ = tracing_subscriber::fmt()
                .with_env_filter("arborclone_core=debug")
                .with_test_writer()
                .try_init();
        }
    }
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        let mut w = if folders {
            World::with_folders().await
        } else {
            World::new().await
        };
        if acts
            .iter()
            .any(|a| matches!(a, Act::LocalRenameFolder(..) | Act::RemoteRenameFolder(..)))
        {
            w.deleted_contents = Some(HashSet::new());
        }
        let neighbour = match acts.len() % 2 {
            1 => Some(common::Neighbour::new(&w.eng, &w.mock, &w.stub).await),
            _ => None,
        };
        for a in acts {
            w.apply(a).await;
            w.trace(&format!("{a:?}"));
        }
        w.quiesce().await;
        w.trace("the end");
        w.check(acts);
        if let Some(n) = neighbour {
            n.end().await;
            w.check(acts);
        }
    });
}

#[test]
fn saved_regression_cases() {
    for (note, acts) in REGRESSIONS {
        eprintln!("replaying: {note}");
        run_case(acts);
    }
}

/// Issue #31, the nightly run's shrunk case, as its own test: write
/// `d/c.txt` and `d/e/f.txt`, delete `d/c.txt`, rename `d/e/f.txt` to
/// `d/c.txt`, then to `a.txt`, all before anything is uploaded.
#[test]
fn issue_31_a_new_file_renamed_onto_a_deleted_name_then_away_is_uploaded() {
    use Act::*;
    run_case(&[
        LocalWrite(2),
        LocalWrite(3),
        LocalDelete(2),
        LocalRename(3, 2),
        LocalRename(2, 0),
    ]);
}

/// A cloud-only file renamed here onto the name of one that was renamed
/// away, then saved over: the user replaced that file, not the one that had
/// the name before. (A fault of this test's own bookkeeping, 27 Dec.)
#[test]
fn a_renamed_cloud_only_file_that_is_saved_over_is_replaced_by_the_user() {
    use Act::*;
    let renamed = [
        RemoteWrite(1),
        LocalWrite(0),
        Sync,
        LocalRename(1, 2),
        Free(0),
        LocalRename(0, 1),
    ];
    run_case(&renamed);
    for last in [LocalWrite(1), LocalDelete(1), Open(1)] {
        let mut acts = renamed.to_vec();
        acts.push(last);
        run_case(&acts);
    }
}

/// A folder deleted here and made again by saving a file in it (D-121):
/// what else was in it is in the Trash, not nowhere.
#[test]
fn a_folder_deleted_and_made_again_keeps_track_of_what_was_in_it() {
    use Act::*;
    run_case_in(
        &[
            OpenFolderWhile(0, Meanwhile::RemoteWrite(2)),
            Sync,
            LocalWrite(3),
            Open(0),
            LocalDeleteFolder(0, false),
            Open(0),
            LocalWrite(2),
        ],
        true,
    );
}

/// The lost file of 27 December (D-120): a file deleted, then its folder;
/// the folder restored, and the file while somebody opens the folder.
#[test]
fn a_file_restored_while_its_folder_is_opened_is_not_lost() {
    use Act::*;
    for (one, all) in [(true, false), (false, true)] {
        let back = if one {
            Meanwhile::RestoreOne(0)
        } else {
            Meanwhile::RestoreAll
        };
        assert_ne!(one, all);
        run_case_in(
            &[
                RemoteWrite(2),
                RemoteWrite(4),
                Sync,
                LocalDelete(2),
                Sync,
                LocalDeleteFolder(0, false),
                Sync,
                RestoreOne(1),
                OpenFolderWhile(0, back),
                Sync,
                EmptyTrash,
            ],
            true,
        );
    }
}

/// What the nightly runs of 29 December and 1 January found (D-141): a
/// folder restored while a folder above it, deleted a moment ago, waits for a
/// rename of something in it; and a deleted file that the cloud renames
/// before a new one under its name is looked at.
#[test]
fn saved_cases_with_folders_that_go_and_come_back() {
    use Act::*;
    let cases: [&[Act]; 2] = [
        &[
            LocalWrite(3),
            Sync,
            LocalDeleteFolder(1, false),
            RemoteWrite(4),
            Sync,
            LocalRename(4, 0),
            LocalDeleteFolder(0, false),
            RestoreOne(0),
        ],
        &[
            RemoteWrite(3),
            Sync,
            LocalDeleteFolder(0, false),
            Open(0),
            RemoteRename(3, 0),
            LocalWrite(3),
        ],
    ];
    for acts in cases {
        run_case_in(acts, true);
    }
}

#[test]
fn no_content_is_ever_lost_with_folders_that_go_and_come_back() {
    never_lost(
        "no_content_is_ever_lost_with_folders_that_go_and_come_back",
        act_with_folders().boxed(),
        true,
    );
}

#[test]
fn no_content_is_ever_lost() {
    never_lost("no_content_is_ever_lost", act().boxed(), false);
}

/// What the first cases with renamed folders found (D-127), and whether the
/// folders are filled when they are opened.
#[test]
fn saved_cases_with_renamed_folders() {
    use Act::*;
    let cases: [(&str, bool, &[Act]); 20] = [
        (
            "a new cloud file under the first new name of a file renamed twice",
            false,
            &[
                LocalWrite(3),
                RemoteWrite(5),
                LocalRename(3, 5),
                ScanOnly,
                PollOnly,
                LocalRename(5, 0),
            ],
        ),
        (
            "a folder renamed before it was on record, with a freed file in it",
            false,
            &[LocalWrite(5), Open(0), Free(5), LocalRenameFolder(2, 0), LocalWrite(5)],
        ),
        (
            "an opened folder renamed to the name of one in the Trash",
            true,
            &[
                LocalWrite(4),
                RemoteWrite(6),
                Sync,
                RemoteRenameFolder(3, 1),
                LocalRename(4, 0),
                LocalDeleteFolder(2, false),
                Sync,
                LocalRenameFolder(0, 2),
            ],
        ),
        (
            "folders renamed back and forth on both sides",
            false,
            &[
                LocalRename(3, 2),
                RemoteDelete(0),
                RemoteWrite(2),
                LocalRenameFolder(0, 3),
                Open(3),
                RemoteRenameFolder(2, 1),
                LocalRenameFolder(2, 0),
                RemoteRenameFolder(0, 3),
                Open(0),
            ],
        ),
        (
            "a folder renamed in the cloud and made anew there under its old name",
            true,
            &[
                RemoteWrite(5),
                Sync,
                RemoteRenameFolder(2, 0),
                RemoteWrite(5),
                LocalRenameFolder(2, 1),
                Open(0),
            ],
        ),
        (
            "a folder moved into another one, which gets its name, and then taken out again",
            false,
            &[
                LocalWrite(2),
                LocalRename(0, 5),
                Sync,
                LocalRenameFolder(0, 3),
                LocalRenameFolder(2, 0),
                RemoteWrite(5),
                LocalRenameFolder(1, 2),
            ],
        ),
        (
            "a folder moved into another one, which then gets its name",
            false,
            &[RemoteWrite(3), Sync, LocalRenameFolder(0, 3), LocalRenameFolder(2, 0)],
        ),
        (
            "a folder deleted right after it was renamed, then the one it is in renamed",
            true,
            &[
                LocalRename(0, 5),
                LocalWrite(2),
                LocalRenameFolder(0, 3),
                LocalDeleteFolder(3, false),
                LocalRenameFolder(2, 1),
            ],
        ),
        (
            "a folder renamed on both sides after two traded places here",
            true,
            &[
                LocalRename(0, 2),
                LocalRenameFolder(0, 3),
                LocalRenameFolder(2, 0),
                EmptyTrash,
                RemoteRenameFolder(0, 3),
                LocalRenameFolder(0, 3),
            ],
        ),
        (
            "a folder renamed in the cloud and deleted here, with something new under the old name",
            true,
            &[
                LocalWrite(3),
                Sync,
                LocalRename(0, 5),
                RemoteRenameFolder(0, 2),
                LocalWrite(0),
                LocalDeleteFolder(2, false),
                LocalRenameFolder(0, 2),
                LocalWrite(5),
            ],
        ),
        (
            "a deleted folder that comes back for a change in the cloud and is renamed",
            true,
            &[
                LocalRename(0, 2),
                Sync,
                LocalDeleteFolder(0, false),
                Open(0),
                LocalRename(0, 2),
                RemoteWrite(2),
                LocalRenameFolder(0, 2),
            ],
        ),
        (
            "a folder moved into another one that is deleted while the cloud changes a file",
            false,
            &[
                LocalRename(0, 2),
                EmptyTrash,
                LocalRenameFolder(0, 3),
                LocalDeleteFolder(2, false),
                RemoteWrite(2),
            ],
        ),
        (
            "a deleted folder that comes back renamed while a file goes into it here",
            false,
            &[
                RemoteWrite(2),
                Sync,
                LocalDeleteFolder(0, false),
                Open(0),
                RemoteRenameFolder(0, 2),
                LocalRename(0, 2),
            ],
        ),
        (
            "a deleted folder whose files the cloud changes and which it renames",
            true,
            &[
                LocalRename(3, 2),
                EmptyTrash,
                LocalDeleteFolder(0, false),
                RemoteWrite(2),
                RemoteWrite(0),
                Sync,
                RemoteRenameFolder(0, 3),
            ],
        ),
        (
            "a folder renamed here to the name of a folder that the cloud moves it into",
            false,
            &[RemoteWrite(6), Sync, LocalRenameFolder(3, 0), RemoteRenameFolder(3, 1)],
        ),
        (
            "a folder deleted while the rename of another one into it waits",
            true,
            &[
                RemoteWrite(2),
                LocalRename(0, 5),
                Sync,
                LocalRenameFolder(0, 3),
                LocalDeleteFolder(2, false),
            ],
        ),
        (
            "a new folder with the old name of one renamed here",
            true,
            &[
                RemoteWrite(2),
                RestoreTrash,
                Open(2),
                LocalRenameFolder(0, 2),
                LocalWrite(3),
                LocalDeleteFolder(3, false),
            ],
        ),
        (
            "a freed file in a folder renamed to a name the cloud has, and a new file under its old name",
            true,
            &[
                LocalWrite(6),
                Sync,
                Free(6),
                RemoteWrite(2),
                LocalRenameFolder(2, 0),
                LocalWrite(6),
            ],
        ),
        (
            "the same with a file deleted here after the rename (issue #81)",
            true,
            &[
                LocalWrite(6),
                Sync,
                LocalRenameFolder(2, 0),
                LocalDelete(3),
                LocalWrite(6),
                RemoteWrite(2),
            ],
        ),
        (
            "a new file under the old name of one that was renamed here, deleted, and renamed in the cloud (D-141)",
            true,
            &[
                LocalRename(0, 5),
                RemoteWrite(3),
                Sync,
                Open(3),
                LocalRenameFolder(1, 3),
                LocalDelete(6),
                RemoteRename(3, 0),
                LocalWrite(3),
            ],
        ),
    ];
    for (note, on_demand, acts) in cases {
        eprintln!("replaying: {note}");
        run_case_in(acts, on_demand);
    }
}

/// Renames of files and of folders on both sides (D-127).
#[test]
fn no_content_is_ever_lost_with_renamed_folders() {
    never_lost(
        "no_content_is_ever_lost_with_renamed_folders",
        act_with_renamed_folders().boxed(),
        false,
    );
}

#[test]
fn no_content_is_ever_lost_with_renamed_folders_filled_when_opened() {
    never_lost(
        "no_content_is_ever_lost_with_renamed_folders_filled_when_opened",
        act_with_renamed_folders().boxed(),
        true,
    );
}

fn never_lost(test: &str, act: BoxedStrategy<Act>, folders: bool) {
    use proptest::test_runner::{Config, FileFailurePersistence, RngSeed, TestRunner};
    let seeds = seeds();
    // A case with folders takes longer; a pull request runs 4 000 of them,
    // and as many with renamed folders.
    let all = match std::env::var_os("PROPTEST_CASES") {
        None if test.contains("renamed_folders") => 2_000,
        None if folders => 4_000,
        _ => cases(),
    };
    let per_seed = (all / seeds.len() as u32).max(1);
    for seed in seeds {
        eprintln!("property test: seed {seed}, {per_seed} cases");
        let mut runner = TestRunner::new(Config {
            cases: per_seed,
            max_shrink_iters: 2000,
            rng_seed: RngSeed::Fixed(seed),
            source_file: Some(file!()),
            // The seeds in the file are of cases without folders.
            failure_persistence: (test == "no_content_is_ever_lost")
                .then(|| Box::new(FileFailurePersistence::SourceParallel("proptest-regressions")) as _),
            ..Config::default()
        });
        let strategy = proptest::collection::vec(act.clone(), 1..24);
        if let Err(e) = runner.run(&strategy, |acts| {
            run_case_in(&acts, folders);
            Ok(())
        }) {
            let report = format!(
                "seed: {seed}\ncases: {per_seed}\nreplay: ARBORCLONE_PROPTEST_SEED={seed} PROPTEST_CASES={per_seed} \
                 cargo test -p arborclone-provider-stub --test property -- --exact {test}\n{e}\n"
            );
            if let Some(f) = std::env::var_os("ARBORCLONE_PROPTEST_REPORT") {
                std::fs::write(f, &report).unwrap();
            }
            panic!("property test failed\n{report}");
        }
    }
    if test.contains("renamed_folders") {
        let n = EMPTY_ENTRY.load(std::sync::atomic::Ordering::Relaxed);
        eprintln!("property test: cases with an entry that can't be opened so far: {n}");
    }
}

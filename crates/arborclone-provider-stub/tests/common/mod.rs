#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::Arc;

use arborclone_core::db::Db;
use arborclone_core::*;
use arborclone_provider_stub::StubProvider;
use arborclone_rclone::{MockRclone, RcloneApi};

pub struct H {
    pub tmp: arborclone_testdir::TempDir,
    pub mock: MockRclone,
    pub stub: Arc<StubProvider>,
    pub eng: Arc<Engine>,
    pub clock: Arc<TestClock>,
    pub d: Drive,
}

pub const FS: &str = "r:";

pub fn rp(s: &str) -> RelPath {
    RelPath::new(s).unwrap()
}

pub async fn harness() -> H {
    harness_with(MockRclone::new(), None).await
}

pub fn default_settings() -> EngineSettings {
    EngineSettings {
        concurrency: 2,
        ..Default::default()
    }
}

pub async fn harness_with_settings(settings: EngineSettings) -> H {
    harness_full(MockRclone::new(), None, settings).await
}

pub async fn harness_with(mock: MockRclone, db_path: Option<PathBuf>) -> H {
    harness_full(mock, db_path, default_settings()).await
}

pub async fn harness_full(mock: MockRclone, db_path: Option<PathBuf>, settings: EngineSettings) -> H {
    let tmp = arborclone_testdir::tempdir().unwrap();
    mock.add_remote("r");
    let stub = Arc::new(StubProvider::new(
        tmp.path().join("Arborclone"),
        tmp.path().join("recycle"),
    ));
    let db = Arc::new(match db_path {
        Some(p) => Db::open(&p).unwrap(),
        None => Db::open(&tmp.path().join("state.db")).unwrap(),
    });
    let clock = Arc::new(TestClock::new(1_000_000));
    let eng = Engine::new(
        db,
        Arc::new(mock.clone()) as Arc<dyn RcloneApi>,
        stub.clone(),
        clock.clone(),
        settings,
        tmp.path().join("state"),
    );
    let d = eng.connect_remote("r", Some("Cloud")).await.unwrap();
    H {
        tmp,
        mock,
        stub,
        eng,
        clock,
        d,
    }
}

impl H {
    pub fn local(&self, p: &str) -> PathBuf {
        self.stub.path_of(&self.d, &rp(p))
    }
    pub fn write_local(&self, p: &str, data: &[u8]) {
        let path = self.local(p);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, data).unwrap();
        // Make sure the mtime moves even on coarse clocks.
        bump_mtime(&path);
    }
    pub fn read_local(&self, p: &str) -> Option<Vec<u8>> {
        std::fs::read(self.local(p)).ok()
    }
    pub fn is_placeholder(&self, p: &str) -> bool {
        self.stub.local_status(&self.d, &rp(p)).unwrap() == LocalStatus::Placeholder
    }
    pub fn status(&self, p: &str) -> LocalStatus {
        self.stub.local_status(&self.d, &rp(p)).unwrap()
    }
    pub fn put(&self, p: &str, data: &[u8]) {
        self.mock.put(FS, p, data);
    }
    pub fn remote(&self, p: &str) -> Option<Vec<u8>> {
        self.mock.get(FS, p)
    }
    pub async fn sync(&self) {
        self.eng.sync_drive_now(self.d.id).await.unwrap();
    }
    pub fn item(&self, p: &str) -> Option<arborclone_core::db::Item> {
        self.eng.db.item(self.d.id, &rp(p)).unwrap()
    }
    pub fn recycled(&self) -> Vec<Vec<u8>> {
        let mut v = Vec::new();
        for e in std::fs::read_dir(self.stub.recycle_dir()).unwrap() {
            let p = e.unwrap().path();
            if p.is_file() {
                v.push(std::fs::read(p).unwrap());
            }
        }
        v
    }
    /// Download a file the way "open" does.
    pub async fn open(&self, p: &str) {
        self.eng
            .handle_event(ProviderEvent::HydrationRequested {
                drive: self.d.id,
                path: rp(p),
            })
            .unwrap();
        self.eng.run_until_idle(true, 50).await.unwrap();
    }
    pub fn conflict_copies(&self, dir: &str) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(self.local(dir))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
            .filter(|n| n.contains("(conflict - "))
            .collect();
        v.sort();
        v
    }
    pub fn remote_conflict_copies(&self) -> Vec<String> {
        self.mock
            .store(FS)
            .files
            .keys()
            .filter(|k| k.contains("(conflict - "))
            .cloned()
            .collect()
    }
}

/// Push a file's mtime forward by a second so every write is visible.
pub fn bump_mtime(path: &std::path::Path) {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let t = std::time::SystemTime::now() + std::time::Duration::from_secs(n);
    let f = std::fs::OpenOptions::new().write(true).open(path).unwrap();
    f.set_modified(t).unwrap();
}

/// Everything recorded about files: what must be the same afterwards.
pub fn records(e: &Engine) -> Vec<String> {
    let c = e.db.lock();
    let mut out = Vec::new();
    for t in ["drives", "items", "trash", "ops", "conflicts", "freed"] {
        let mut st = c.prepare(&format!("SELECT * FROM {t}")).unwrap();
        let n = st.column_count();
        let mut rows: Vec<String> = st
            .query_map([], |r| {
                Ok((0..n)
                    .map(|i| format!("{:?}", r.get_ref(i).unwrap()))
                    .collect::<Vec<_>>()
                    .join("|"))
            })
            .unwrap()
            .map(|r| format!("{t}: {}", r.unwrap()))
            .collect();
        rows.sort();
        out.extend(rows);
    }
    out
}

/// A drive with one of each: downloaded, cloud-only, edited and not
/// uploaded, new and not uploaded, in Arborclone's Trash with Empty Trash
/// already asked for, and renamed with the rename still waiting.
pub async fn busy_drive() -> H {
    let h = harness().await;
    for p in [
        "docs/kept.txt",
        "docs/cloud-only.txt",
        "docs/edited.txt",
        "docs/gone.txt",
        "docs/old name.txt",
    ] {
        h.put(p, p.as_bytes());
    }
    h.sync().await;
    for p in ["docs/kept.txt", "docs/edited.txt", "docs/gone.txt", "docs/old name.txt"] {
        h.open(p).await;
    }
    h.sync().await;
    std::fs::remove_file(h.local("docs/gone.txt")).unwrap();
    h.sync().await;
    assert_eq!(h.eng.trash_list().unwrap().len(), 1, "a real delete goes to the Trash");
    // From here on nothing runs: the steps wait.
    h.write_local("docs/edited.txt", b"edited here, not uploaded");
    h.write_local("docs/new.txt", b"new here, not uploaded");
    for p in ["docs/edited.txt", "docs/new.txt"] {
        h.eng
            .handle_event(ProviderEvent::LocalModified {
                drive: h.d.id,
                path: rp(p),
            })
            .unwrap();
    }
    std::fs::rename(h.local("docs/old name.txt"), h.local("docs/new name.txt")).unwrap();
    h.eng
        .handle_event(ProviderEvent::LocalRenamed {
            drive: h.d.id,
            from: rp("docs/old name.txt"),
            to: rp("docs/new name.txt"),
        })
        .unwrap();
    h.eng.request_empty_trash().unwrap();
    h
}

/// A second cloud that says nothing, with a rename under way there, while a
/// test works with the first one (D-131). Nothing it is asked is answered
/// until [`Neighbour::end`].
pub struct Neighbour {
    eng: Arc<Engine>,
    mock: MockRclone,
    drive: Drive,
    run: tokio::task::JoinHandle<()>,
}

pub const NEIGHBOUR: &str = "neighbour:";

impl Neighbour {
    pub async fn new(eng: &Arc<Engine>, mock: &MockRclone, stub: &StubProvider) -> Neighbour {
        mock.add_remote("neighbour");
        mock.put(NEIGHBOUR, "old.txt", b"next door");
        let drive = eng.connect_remote("neighbour", Some("Next door")).await.unwrap();
        eng.sync_drive_now(drive.id).await.unwrap();
        let at = |p: &str| {
            let mut s = stub.path_of(&drive, &rp(p)).into_os_string();
            s.push(arborclone_provider_stub::STUB_EXT);
            PathBuf::from(s)
        };
        std::fs::rename(at("old.txt"), at("new.txt")).unwrap();
        eng.handle_event(ProviderEvent::LocalRenamed {
            drive: drive.id,
            from: rp("old.txt"),
            to: rp("new.txt"),
        })
        .unwrap();
        mock.go_silent(NEIGHBOUR, None);
        let e = eng.clone();
        let run = tokio::spawn(async move {
            e.run_until_idle(true, 1).await.unwrap();
        });
        while mock.unanswered() == 0 {
            tokio::task::yield_now().await;
        }
        Neighbour {
            eng: eng.clone(),
            mock: mock.clone(),
            drive,
            run,
        }
    }

    /// It was silent all along; now it answers, and its rename is done.
    pub async fn end(self) {
        assert_eq!(self.mock.unanswered(), 1, "the other cloud's step was still under way");
        self.mock.answer_again(NEIGHBOUR);
        self.run.await.unwrap();
        self.eng.sync_drive_now(self.drive.id).await.unwrap();
        assert_eq!(self.mock.get(NEIGHBOUR, "new.txt").as_deref(), Some(&b"next door"[..]));
        assert_eq!(self.mock.store(NEIGHBOUR).files.len(), 1);
    }
}

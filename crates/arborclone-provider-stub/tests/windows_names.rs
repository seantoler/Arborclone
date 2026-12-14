//! Layer 2: cloud names Windows refuses, shown with look-alikes (D-071),
//! with the stub provider under Windows' name rules on any system. The
//! cloud name never changes; a file made here with a look-alike reaches the
//! cloud with the real character; a rename in the cloud follows here.

mod common;

use std::sync::Arc;

use arborclone_core::db::Db;
use arborclone_core::provider::NameRules;
use arborclone_core::*;
use arborclone_provider_stub::StubProvider;
use arborclone_rclone::{MockRclone, RcloneApi};
use common::*;

struct W {
    _tmp: tempfile::TempDir,
    mock: MockRclone,
    stub: Arc<StubProvider>,
    eng: Arc<Engine>,
    d: Drive,
}

async fn windows_rules() -> W {
    let tmp = tempfile::tempdir().unwrap();
    let mock = MockRclone::new();
    mock.add_remote("r");
    let stub = Arc::new(
        StubProvider::new(tmp.path().join("Arborclone"), tmp.path().join("recycle")).with_rules(NameRules::WINDOWS),
    );
    let eng = Engine::new(
        Arc::new(Db::open(&tmp.path().join("state.db")).unwrap()),
        Arc::new(mock.clone()) as Arc<dyn RcloneApi>,
        stub.clone(),
        Arc::new(TestClock::new(1_000_000)),
        default_settings(),
        tmp.path().join("state"),
    );
    let d = eng.connect_remote("r", Some("Cloud")).await.unwrap();
    W {
        _tmp: tmp,
        mock,
        stub,
        eng,
        d,
    }
}

impl W {
    async fn sync(&self) {
        self.eng.sync_drive_now(self.d.id).await.unwrap();
    }
    fn on_disk(&self, name: &str) -> std::path::PathBuf {
        self.stub.drive_dir(&self.d).join(name)
    }
}

#[tokio::test]
async fn shown_with_look_alikes_and_the_cloud_name_kept() {
    let w = windows_rules().await;
    w.mock.put(FS, "what?.txt", b"question");
    w.mock.put(FS, "dir*/in:side.txt", b"inside");
    w.sync().await;
    assert!(w.on_disk("what\u{ff1f}.txt.sclstub").exists());
    assert!(w.on_disk("dir\u{ff0a}").join("in\u{ff1a}side.txt.sclstub").exists());
    assert!(w.eng.db.unsyncable_items(w.d.id).unwrap().is_empty());

    // Made here with a look-alike: the cloud gets the real character.
    std::fs::write(w.on_disk("dir\u{ff0a}").join("new\u{ff5c}.txt"), b"new").unwrap();
    w.sync().await;
    assert_eq!(w.mock.get(FS, "dir*/new|.txt").as_deref(), Some(&b"new"[..]));
    assert!(w.mock.get(FS, "dir*/new\u{ff5c}.txt").is_none());

    // Renamed in the cloud: shown under its new look-alike name here.
    w.mock.rename(FS, "what?.txt", "why<1>.txt");
    w.sync().await;
    assert!(w.on_disk("why\u{ff1c}1\u{ff1e}.txt.sclstub").exists());
    assert!(!w.on_disk("what\u{ff1f}.txt.sclstub").exists());

    // Nothing in the cloud has a look-alike it did not have.
    let names: Vec<String> = w.mock.store(FS).files.keys().cloned().collect();
    assert!(
        names
            .iter()
            .all(|n| !n.contains(['\u{ff1f}', '\u{ff0a}', '\u{ff1a}', '\u{ff5c}', '\u{ff1c}'])),
        "{names:?}"
    );
}

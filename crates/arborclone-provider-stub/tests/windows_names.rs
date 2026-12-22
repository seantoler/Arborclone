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
    _tmp: arborclone_testdir::TempDir,
    mock: MockRclone,
    stub: Arc<StubProvider>,
    eng: Arc<Engine>,
    d: Drive,
}

async fn windows_rules() -> W {
    let tmp = arborclone_testdir::tempdir().unwrap();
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

/// Whether `name` (as on disk) is in the drive's folder, cloud-only or not.
fn in_folder(w: &W, name: &str) -> bool {
    w.on_disk(name).exists() || w.on_disk(&format!("{name}.sclstub")).exists()
}

/// Bug list (15 Dec): a cloud file whose "can't sync" reason goes while the
/// file itself stays as it was must then be in the folder. Here the other
/// of two names that would look the same goes from the cloud; the one left
/// was neither shown nor listed as not synced, and the next look at the
/// folder took its absence for a delete made here.
#[tokio::test]
async fn when_the_clashing_name_goes_the_one_left_is_shown() {
    let w = windows_rules().await;
    w.mock.put(FS, "a?.txt", b"ascii");
    w.mock.put(FS, "a\u{ff1f}.txt", b"full width");
    w.sync().await;
    assert_eq!(w.eng.db.unsyncable_items(w.d.id).unwrap().len(), 2);
    assert!(!in_folder(&w, "a\u{ff1f}.txt"));

    w.mock.remove(FS, "a\u{ff1f}.txt");
    w.sync().await;
    w.sync().await;
    assert!(w.eng.db.unsyncable_items(w.d.id).unwrap().is_empty());
    assert!(
        in_folder(&w, "a\u{ff1f}.txt"),
        "neither in the folder nor listed as not synced"
    );
    assert!(w.eng.trash_list().unwrap().is_empty(), "taken for a delete made here");
    assert_eq!(w.mock.get(FS, "a?.txt").as_deref(), Some(&b"ascii"[..]));
}

/// The same after an upgrade: data from alpha.2, which listed a cloud name
/// with `:` as not synced ("Windows does not allow the character ':'"),
/// reaches a version that shows it with a look-alike. The cloud file has
/// not changed, and it must come into the folder (OneDrive's
/// `report:final.txt` in the test machine, 15 Dec).
#[tokio::test]
async fn a_name_listed_as_not_synced_by_an_older_rule_comes_into_the_folder() {
    let w = windows_rules().await;
    w.mock.put(FS, "rename-state/report:final.txt", b"report");
    w.sync().await;
    // As alpha.2 left it: the record, the reason, and nothing on disk.
    let mut it = w
        .eng
        .db
        .item(w.d.id, &RelPath::new("rename-state/report:final.txt").unwrap())
        .unwrap()
        .unwrap();
    std::fs::remove_file(w.on_disk("rename-state").join("report\u{ff1a}final.txt.sclstub")).unwrap();
    it.unsyncable = Some("Windows does not allow the character ':' in names".into());
    w.eng.db.upsert_item(&it).unwrap();

    w.sync().await;
    w.sync().await;
    assert!(w.eng.db.unsyncable_items(w.d.id).unwrap().is_empty());
    assert!(
        in_folder(&w, "rename-state/report\u{ff1a}final.txt"),
        "neither in the folder nor listed as not synced"
    );
    assert!(w.eng.trash_list().unwrap().is_empty(), "taken for a delete made here");
    assert!(w.mock.exists(FS, "rename-state/report:final.txt"));
}

/// Data a version with the bug left behind: the reason already gone, the
/// record says cloud-only, and the file was never put in the folder. The
/// next start puts it there, once, rather than taking it for a delete made
/// here (which would send it to Arborclone's Trash).
#[tokio::test]
async fn a_cloud_only_file_the_last_version_never_put_in_the_folder_is_put_there() {
    let w = windows_rules().await;
    w.mock.put(FS, "rename-state/report:final.txt", b"report");
    w.sync().await;
    std::fs::remove_file(w.on_disk("rename-state").join("report\u{ff1a}final.txt.sclstub")).unwrap();
    // As that version's data is: the one-time look not done yet.
    w.eng
        .db
        .set_setting(&format!("repair:missing-placeholders:{}", w.d.id), "due")
        .unwrap();

    w.sync().await;
    w.sync().await;
    assert!(
        in_folder(&w, "rename-state/report\u{ff1a}final.txt"),
        "neither in the folder nor listed as not synced"
    );
    assert!(w.eng.trash_list().unwrap().is_empty(), "taken for a delete made here");

    // Once only: deleted here after that, it goes to the Trash as usual.
    std::fs::remove_file(w.on_disk("rename-state").join("report\u{ff1a}final.txt.sclstub")).unwrap();
    w.sync().await;
    assert_eq!(w.eng.trash_list().unwrap().len(), 1);
}

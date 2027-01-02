//! Disconnecting takes the cloud-only files out of a drive's folder, and
//! connecting again puts them back (D-126). The drive counts as connected
//! before the last of them is back. Whatever happens in between, a late word
//! from Windows about their going or a look at the folder, nobody deleted
//! them: none may go to Arborclone's Trash. (Windows CI, 28 December: a file
//! freed in a kept folder was in the Trash after Disconnect and Connect.)

mod common;
use common::*;

use arborclone_core::*;

const KEPT: &str = "docs/kept.txt";
const FREED: &str = "docs/plain.txt";
const NEVER_OPENED: &str = "docs/never.txt";
const ONLY_CLOUD: &str = "cloud/in/a.txt";

/// One file with content here, one freed again, two never opened, one of
/// them in folders that hold nothing else.
async fn drive() -> H {
    let h = harness().await;
    for f in [KEPT, FREED, NEVER_OPENED, ONLY_CLOUD] {
        h.put(f, f.as_bytes());
    }
    h.sync().await;
    h.open(KEPT).await;
    h.open(FREED).await;
    h.sync().await;
    h.eng.free(h.d.id, &rp(FREED), false).unwrap();
    h.sync().await;
    assert!(h.is_placeholder(FREED));
    h
}

/// Disconnect, and connect again with `meanwhile` right after the folder is
/// registered; every step that is due then runs before the files are back.
async fn connect_again(h: &H, meanwhile: impl FnOnce(&Engine, DriveId) + Send + 'static) {
    h.eng.disconnect(h.d.id, false).await.unwrap();
    assert_eq!(h.status(FREED), LocalStatus::Absent);
    let (eng, clock, id) = (h.eng.clone(), h.clock.clone(), h.d.id);
    h.stub.when_registered(move || {
        let run = std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            meanwhile(&eng, id);
            clock.advance(5_000);
            rt.block_on(eng.run_until_idle(true, 1_000)).unwrap();
        });
        run.join().unwrap();
    });
    h.eng.reconnect(h.d.id).await.unwrap();
    for _ in 0..3 {
        h.sync().await;
        h.clock.advance(5_000);
    }
}

fn nothing_was_deleted(h: &H) {
    let trash: Vec<String> = h.eng.trash_list().unwrap().iter().map(|t| t.path.to_string()).collect();
    assert_eq!(trash, Vec::<String>::new(), "in the Trash, and nobody deleted it");
    for f in [FREED, NEVER_OPENED, ONLY_CLOUD] {
        assert!(h.is_placeholder(f), "{f} is shown again: {:?}", h.status(f));
    }
    assert_eq!(h.read_local(KEPT).as_deref(), Some(KEPT.as_bytes()));
    for f in [KEPT, FREED, NEVER_OPENED, ONLY_CLOUD] {
        assert!(h.remote(f).is_some(), "{f} is still in the cloud");
    }
}

#[tokio::test]
async fn a_late_word_that_a_cloud_only_file_went_is_no_delete() {
    let h = drive().await;
    connect_again(&h, |eng, drive| {
        for f in [FREED, NEVER_OPENED, ONLY_CLOUD, "cloud/in", "cloud"] {
            let path = rp(f);
            eng.handle_event(ProviderEvent::LocalDeleted { drive, path }).unwrap();
        }
    })
    .await;
    nothing_was_deleted(&h);
}

#[tokio::test]
async fn a_look_at_the_folder_before_the_files_are_back_finds_no_delete() {
    let h = drive().await;
    connect_again(&h, |eng, drive| {
        eng.scan_drive(drive).unwrap();
    })
    .await;
    nothing_was_deleted(&h);
}

/// What the user did delete, before the drive was disconnected and after it
/// is back, still goes to the Trash.
#[tokio::test]
async fn a_real_delete_still_counts() {
    let h = drive().await;
    h.eng.disconnect(h.d.id, false).await.unwrap();
    std::fs::remove_file(h.local(KEPT)).unwrap();
    h.eng.reconnect(h.d.id).await.unwrap();
    for _ in 0..3 {
        h.sync().await;
        h.clock.advance(5_000);
    }
    let mut freed = h.local(FREED).into_os_string();
    freed.push(arborclone_provider_stub::STUB_EXT);
    std::fs::remove_file(freed).unwrap();
    let (drive, path) = (h.d.id, rp(FREED));
    h.eng.handle_event(ProviderEvent::LocalDeleted { drive, path }).unwrap();
    for _ in 0..3 {
        h.sync().await;
        h.clock.advance(5_000);
    }
    let mut trash: Vec<String> = h.eng.trash_list().unwrap().iter().map(|t| t.path.to_string()).collect();
    trash.sort();
    assert_eq!(trash, [KEPT, FREED]);
}

/// A step for a cloud-only file is picked while the drive is connected, and
/// starts when disconnecting has looked for running steps already and has
/// taken the file out of the folder. Nobody deleted it. (Windows CI, 2 January
/// 2027: the freed file was in the Trash after Disconnect and Connect.)
#[tokio::test]
async fn a_step_picked_before_disconnecting_finds_no_delete() {
    for f in [FREED, NEVER_OPENED, "cloud"] {
        let h = drive().await;
        h.eng.enqueue_reconcile(h.d.id, &rp(f), 0).unwrap();
        let op = h.eng.db.ops_for(h.d.id).unwrap().pop().unwrap();
        assert_eq!(op.path, rp(f));
        let eng = h.eng.clone();
        h.stub.when_released(move || {
            let run = std::thread::spawn(move || {
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .unwrap();
                rt.block_on(eng.start_picked_for_test(op)).unwrap();
            });
            run.join().unwrap();
        });
        connect_again(&h, |_, _| {}).await;
        nothing_was_deleted(&h);
    }
}

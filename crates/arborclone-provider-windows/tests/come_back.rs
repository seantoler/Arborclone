//! Layer 3 (D-120): a file that comes back, or is new, at the very moment
//! its folder is being listed for the first time. The run of 27 December
//! lost one that way: "Put them back" restored it while File Explorer was
//! listing its folder, nothing put it in the folder, the next look took it
//! for deleted here, and emptying the Trash deleted it from the cloud.
//!
//! The listing is held in the callback Windows waits for, so each of these
//! happens every time and not by luck. A real sync root; the cloud is a
//! folder beside it.
#![cfg(windows)]

mod common;

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use arborclone_core::*;
use arborclone_provider_windows::{ListingHook, ListingStep};
use common::*;

/// Holds the listing of one folder at one step.
#[derive(Default)]
struct Gate {
    at: Mutex<Option<(String, ListingStep)>>,
    held: AtomicBool,
    go: AtomicBool,
}

impl Gate {
    fn hook(self: &Arc<Self>) -> ListingHook {
        let g = self.clone();
        ListingHook(Arc::new(move |step, dir: &Path| {
            let name = dir.file_name().unwrap_or_default().to_string_lossy().to_string();
            if *g.at.lock().unwrap() != Some((name, step)) {
                return;
            }
            g.held.store(true, Ordering::SeqCst);
            // Windows gives up on an answer after a minute.
            let until = Instant::now() + Duration::from_secs(40);
            while !g.go.load(Ordering::SeqCst) && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(10));
            }
        }))
    }
}

/// The names in a folder, listed from another process.
fn names(dir: &Path) -> String {
    ps(&format!(
        "((Get-ChildItem -LiteralPath {} -Force).Name | Sort-Object) -join ','",
        q(dir)
    ))
}

fn in_trash(h: &H) -> Vec<String> {
    let mut v: Vec<String> = h.eng.trash_list().unwrap().iter().map(|t| t.path.to_string()).collect();
    v.sort();
    v
}

async fn nothing_left_to_do(h: &H) {
    wait_for("nothing left to do", 60, || h.eng.db.ops(None).unwrap().is_empty()).await;
}

const FILES: [&str; 4] = ["a.txt", "b.txt", "c.txt", "kept.txt"];

/// A drive with folder `d`, back from the Trash and not listed since;
/// `c.txt` and `b.txt`, deleted on their own before, are still in the Trash.
async fn folder_back(second_look: bool) -> (H, Arc<Gate>) {
    let gate = Arc::new(Gate::default());
    let hook = gate.hook();
    let h = harness_cfg(
        |c| {
            std::fs::create_dir_all(c.join("d")).unwrap();
            for f in FILES {
                std::fs::write(c.join("d").join(f), format!("this is {f}")).unwrap();
            }
        },
        |cfg| {
            cfg.on_listing = Some(hook);
            cfg.second_look = second_look;
        },
    )
    .await;
    assert_eq!(names(&h.local("d")), FILES.join(","));
    // The second look at the folder is over.
    tokio::time::sleep(Duration::from_millis(600)).await;
    ps(&format!(
        "Remove-Item -LiteralPath {},{}",
        q(&h.local("d/b.txt")),
        q(&h.local("d/c.txt"))
    ));
    wait_for("the two in the Trash", 30, || in_trash(&h) == ["d/b.txt", "d/c.txt"]).await;
    ps(&format!(
        "Remove-Item -Recurse -Force -LiteralPath {}",
        q(&h.local("d"))
    ));
    wait_for("the folder in the Trash", 30, || {
        in_trash(&h).contains(&"d".to_string())
    })
    .await;
    nothing_left_to_do(&h).await;
    let mut all = h.eng.trash_list().unwrap();
    all.sort_by_key(|t| t.path.depth());
    for t in all {
        if !["d/b.txt", "d/c.txt"].contains(&t.path.as_str()) {
            h.eng.restore_trash(t.id, None).unwrap();
        }
    }
    nothing_left_to_do(&h).await;
    assert_eq!(in_trash(&h), ["d/b.txt", "d/c.txt"]);
    assert!(h.local("d").exists());
    assert!(!h.prov.is_populated(&h.d, &rp("d")), "the folder came back listed");
    (h, gate)
}

/// Lists `d` from another process, and does `meanwhile` while Windows waits
/// for the answer. Returns what that process saw.
async fn listed_while(h: &H, gate: &Gate, step: ListingStep, meanwhile: impl AsyncFnOnce()) -> String {
    *gate.at.lock().unwrap() = Some(("d".into(), step));
    let dir = h.local("d");
    let seen = tokio::task::spawn_blocking(move || names(&dir));
    wait_for("the folder being listed", 30, || gate.held.load(Ordering::SeqCst)).await;
    meanwhile().await;
    gate.go.store(true, Ordering::SeqCst);
    let seen = seen.await.unwrap();
    *gate.at.lock().unwrap() = None;
    seen
}

fn restore(h: &H, path: &str) {
    let t = h
        .eng
        .trash_list()
        .unwrap()
        .into_iter()
        .find(|t| t.path.as_str() == path);
    h.eng.restore_trash(t.expect("in the Trash").id, None).unwrap();
}

/// `path` is in its folder without anybody looking for what is missing.
async fn put_there(h: &H, path: &str) {
    let until = Instant::now() + Duration::from_secs(3);
    while !h.local(path).exists() && Instant::now() < until {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(h.local(path).exists(), "{path} was not put back in its folder");
}

/// The look every 10 seconds takes none of `d` for deleted, and emptying
/// the Trash deletes only `gone` from the cloud.
async fn none_lost(h: &H, files: &[&str], gone: &[&str]) {
    h.eng.scan_drive(h.d.id).unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    nothing_left_to_do(h).await;
    assert_eq!(in_trash(h), gone, "in the Trash");
    for f in files {
        assert!(h.local(f).exists(), "{f} is not in its folder");
    }
    h.eng.request_empty_trash().unwrap();
    wait_for("the Trash emptied", 60, || {
        h.eng.db.ops(None).unwrap().is_empty() && in_trash(h).is_empty()
    })
    .await;
    for f in files {
        assert!(h.cloud_file(f).is_some(), "{f} was deleted from the cloud");
    }
    for f in gone {
        assert_eq!(h.cloud_file(f), None, "{f} is still in the cloud");
    }
}

/// Restore of one file (the fault as found).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_file_restored_while_its_folder_is_listed_is_put_there() {
    if !cloud_files_supported() {
        return;
    }
    for step in [ListingStep::Ready, ListingStep::Handed] {
        let (h, gate) = folder_back(true).await;
        listed_while(&h, &gate, step, async || restore(&h, "d/c.txt")).await;
        put_there(&h, "d/c.txt").await;
        none_lost(&h, &["d/a.txt", "d/c.txt", "d/kept.txt"], &["d/b.txt"]).await;
    }
}

/// Restore all.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn files_restored_together_while_their_folder_is_listed_are_put_there() {
    if !cloud_files_supported() {
        return;
    }
    let (h, gate) = folder_back(true).await;
    listed_while(&h, &gate, ListingStep::Ready, async || {
        assert_eq!(h.eng.restore_all().unwrap(), 2);
    })
    .await;
    put_there(&h, "d/b.txt").await;
    put_there(&h, "d/c.txt").await;
    none_lost(&h, &["d/a.txt", "d/b.txt", "d/c.txt", "d/kept.txt"], &[]).await;
}

/// The files of a main folder that was not deleted after all (D-113). The
/// one that had reached the Trash before Windows asked about the main folder
/// comes back while its folder is listed.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_file_put_back_with_its_main_folder_while_its_folder_is_listed_is_put_there() {
    if !cloud_files_supported() {
        return;
    }
    let (h, gate) = folder_back(true).await;
    listed_while(&h, &gate, ListingStep::Ready, async || {
        h.eng
            .handle_event(ProviderEvent::LocalDeletedWithDrive {
                drive: h.d.id,
                path: rp("d/c.txt"),
            })
            .unwrap();
        wait_for("put back", 20, || in_trash(&h) == ["d/b.txt"]).await;
    })
    .await;
    put_there(&h, "d/c.txt").await;
    none_lost(&h, &["d/a.txt", "d/c.txt", "d/kept.txt"], &["d/b.txt"]).await;
}

/// A new file in the cloud.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_new_cloud_file_found_while_its_folder_is_listed_is_put_there() {
    if !cloud_files_supported() {
        return;
    }
    let (h, gate) = folder_back(true).await;
    listed_while(&h, &gate, ListingStep::Ready, async || {
        h.put_cloud("d/new.txt", b"new in the cloud");
        h.poll().await;
        assert!(h.item("d/new.txt").is_some(), "found in the cloud");
    })
    .await;
    put_there(&h, "d/new.txt").await;
    none_lost(&h, &["d/a.txt", "d/kept.txt", "d/new.txt"], &["d/b.txt", "d/c.txt"]).await;
}

/// A file that could not be shown on this computer until just then.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_file_that_can_be_shown_again_while_its_folder_is_listed_is_put_there() {
    if !cloud_files_supported() {
        return;
    }
    let (h, gate) = folder_back(true).await;
    let cannot = |why: Option<&str>| {
        let mut it = h.item("d/a.txt").unwrap();
        it.unsyncable = why.map(str::to_string);
        h.eng.db.upsert_item(&it).unwrap();
    };
    cannot(Some("a folder in the cloud has the same name"));
    listed_while(&h, &gate, ListingStep::Ready, async || cannot(None)).await;
    put_there(&h, "d/a.txt").await;
    none_lost(&h, &["d/a.txt", "d/kept.txt"], &["d/b.txt", "d/c.txt"]).await;
}

/// `c.txt` restored while `d` was listed, by a version without the look
/// that follows a listing: in neither the folder nor the Trash.
async fn missed() -> H {
    let (h, gate) = folder_back(false).await;
    listed_while(&h, &gate, ListingStep::Ready, async || restore(&h, "d/c.txt")).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(!h.local("d/c.txt").exists(), "this test needs a file that was missed");
    assert!(h.prov.is_populated(&h.d, &rp("d")));
    assert_eq!(in_trash(&h), ["d/b.txt"]);
    h
}

/// The second safeguard alone: a file that was never seen in its folder
/// since it came back is put there. Deleted after that, it goes to the
/// Trash as any other.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_file_missed_by_the_listing_is_put_there_and_can_be_deleted_again() {
    if !cloud_files_supported() {
        return;
    }
    let h = missed().await;
    h.eng.scan_drive(h.d.id).unwrap();
    put_there(&h, "d/c.txt").await;
    nothing_left_to_do(&h).await;
    assert_eq!(in_trash(&h), ["d/b.txt"]);
    // At once, before anything looks at the folder again.
    ps(&format!("Remove-Item -LiteralPath {}", q(&h.local("d/c.txt"))));
    wait_for("in the Trash", 30, || in_trash(&h) == ["d/b.txt", "d/c.txt"]).await;
    none_lost(&h, &["d/a.txt", "d/kept.txt"], &["d/b.txt", "d/c.txt"]).await;
}

/// The same with the service stopped and started in between, both times.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_restart_changes_nothing_about_a_file_missed_by_the_listing() {
    if !cloud_files_supported() {
        return;
    }
    let mut h = missed().await;
    h.stop();
    h.start_again();
    h.eng.scan_drive(h.d.id).unwrap();
    put_there(&h, "d/c.txt").await;
    nothing_left_to_do(&h).await;
    assert_eq!(in_trash(&h), ["d/b.txt"]);
    // Deleted while the service is stopped: nothing asks it, and its record
    // says the file was there.
    h.stop();
    ps(&format!("Remove-Item -LiteralPath {}", q(&h.local("d/c.txt"))));
    h.start_again();
    h.eng.scan_drive(h.d.id).unwrap();
    wait_for("in the Trash", 30, || in_trash(&h) == ["d/b.txt", "d/c.txt"]).await;
    none_lost(&h, &["d/a.txt", "d/kept.txt"], &["d/b.txt", "d/c.txt"]).await;
}

/// A file deleted as soon as it is back in its folder, before the service
/// looked at the folder again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_file_deleted_as_soon_as_it_is_back_goes_to_the_trash_again() {
    if !cloud_files_supported() {
        return;
    }
    let (h, gate) = folder_back(true).await;
    // Back in a folder nobody has listed: the listing brings it.
    restore(&h, "d/c.txt");
    // Back in a folder that is listed: put there at once.
    let dir = h.local("d");
    let again = q(&dir.join("b.txt"));
    let first = q(&dir.join("c.txt"));
    ps(&format!(
        "$n = (Get-ChildItem -LiteralPath {} -Force).Name; Remove-Item -LiteralPath {first}",
        q(&dir)
    ));
    let waits = tokio::task::spawn_blocking(move || {
        ps(&format!(
            "while (-not (Test-Path -LiteralPath {again})) {{ [Threading.Thread]::Sleep(5) }}; Remove-Item -LiteralPath {again}"
        ))
    });
    tokio::time::sleep(Duration::from_secs(1)).await;
    restore(&h, "d/b.txt");
    waits.await.unwrap();
    wait_for("both in the Trash", 30, || in_trash(&h) == ["d/b.txt", "d/c.txt"]).await;
    drop(gate);
    none_lost(&h, &["d/a.txt", "d/kept.txt"], &["d/b.txt", "d/c.txt"]).await;
}

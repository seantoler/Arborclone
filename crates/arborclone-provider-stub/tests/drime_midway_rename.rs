//! 10b on Drime in the round of 13 Dec (one folder): delete `c.txt`, then
//! rename `sub/f.txt` to `c.txt` and on to `a.txt`. rclone's Drime backend
//! moves a file to another folder under a new name in three steps: a
//! temporary name `a.txt.<8 letters>` in the old folder, the move, then the
//! new name. A look at the cloud between the steps took the temporary name
//! for a rename made in the cloud: the local `a.txt` went to the
//! temporary name, then `a.txt` (gone here) into Arborclone's Trash, and
//! the temporary name, gone in the cloud, to the Recycle Bin.
//!
//! The mock does Drime's steps (`set_rename_step_latency`); each test looks
//! at the cloud at moments in every step.

mod common;

use arborclone_core::provider::ProviderEvent;
use arborclone_rclone::mock::DRIME_TEMP_SUFFIX;
use arborclone_rclone::MockRclone;
use common::*;

const STEP_MS: u64 = 300;
/// Moments of a look, from the start of the run: in the first step (the
/// temporary name in the old folder), in the second (in the new folder),
/// and after the last.
const LOOKS: [u64; 7] = [20, 150, 280, 350, 500, 650, 900];

const F: &[u8] = b"the file that is renamed";

async fn drime() -> H {
    harness_with(MockRclone::new().like_drime(), None).await
}

fn rename_here(h: &H, from: &str, to: &str) {
    std::fs::rename(h.local(from), h.local(to)).unwrap();
    h.eng
        .handle_event(ProviderEvent::LocalRenamed {
            drive: h.d.id,
            from: rp(from),
            to: rp(to),
        })
        .unwrap();
}

/// 10b as the kit does it, with one look at the cloud `look_ms` into the
/// run (both folders), then the run finished and the cloud looked at again.
async fn ten_b(look_ms: u64) -> H {
    let h = drime().await;
    h.write_local("b/c.txt", b"c, deleted here");
    h.write_local("b/sub/f.txt", F);
    h.sync().await;
    assert_eq!(h.remote("b/sub/f.txt").as_deref(), Some(F));

    std::fs::remove_file(h.local("b/c.txt")).unwrap();
    h.eng
        .handle_event(ProviderEvent::LocalDeleted {
            drive: h.d.id,
            path: rp("b/c.txt"),
        })
        .unwrap();
    rename_here(&h, "b/sub/f.txt", "b/c.txt");
    rename_here(&h, "b/c.txt", "b/a.txt");
    h.clock.advance(2_000);

    h.mock.set_rename_step_latency(STEP_MS);
    let look = async {
        tokio::time::sleep(std::time::Duration::from_millis(look_ms)).await;
        h.eng.index_dir(&h.d, &rp("b/sub")).await.unwrap();
        h.eng.index_dir(&h.d, &rp("b")).await.unwrap();
        let _ = h.eng.run_until_idle(false, 5).await;
    };
    let run = async {
        h.eng.run_until_idle(true, 50).await.unwrap();
    };
    tokio::join!(run, look);
    h.mock.set_rename_step_latency(0);
    assert_eq!(
        h.remote("b/a.txt").as_deref(),
        Some(F),
        "look at {look_ms} ms: the rename reached the cloud"
    );
    // The next looks see the finished rename.
    for _ in 0..3 {
        let _ = h.eng.poll_drive(h.d.id).await;
        h.eng.index_dir(&h.d, &rp("b/sub")).await.unwrap();
        h.eng.index_dir(&h.d, &rp("b")).await.unwrap();
        h.sync().await;
        h.clock.advance(2_000);
    }
    h
}

/// The worst case: emptying Arborclone's Trash afterwards must never
/// delete the renamed file from the cloud. Before the fix, `a.txt` was in
/// the Trash with the record of the file it is, so Empty Trash deleted the
/// good `a.txt` from Drime.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn emptying_the_trash_after_a_look_during_drimes_rename_steps_keeps_the_renamed_file_in_the_cloud() {
    for ms in LOOKS {
        let h = ten_b(ms).await;
        for t in h.eng.db.trash(None).unwrap() {
            if t.status == "pending" {
                h.eng.empty_trash_entry(t.id).await.unwrap();
            }
        }
        assert_eq!(
            h.remote("b/a.txt").as_deref(),
            Some(F),
            "look at {ms} ms: a.txt is still in the cloud after Empty Trash"
        );
        assert!(
            h.remote("b/c.txt").is_none(),
            "look at {ms} ms: c.txt, deleted here, is emptied"
        );
    }
}

/// The cause: a look between the steps is the rename half done. The file
/// stays here under its new name; nothing goes into the Trash but `c.txt`,
/// nothing to the Recycle Bin, no temporary name anywhere.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_look_during_drimes_rename_steps_leaves_the_file_here_and_nothing_in_the_trash_or_recycle_bin() {
    for ms in LOOKS {
        let h = ten_b(ms).await;
        assert_eq!(
            h.read_local("b/a.txt").as_deref(),
            Some(F),
            "look at {ms} ms: a.txt stays on this PC with its content"
        );
        let trashed: Vec<String> = h
            .eng
            .db
            .trash(None)
            .unwrap()
            .into_iter()
            .filter(|t| t.status == "pending")
            .map(|t| t.path.to_string())
            .collect();
        assert_eq!(
            trashed,
            vec!["b/c.txt".to_string()],
            "look at {ms} ms: only c.txt is in the Trash"
        );
        assert!(
            h.recycled().is_empty(),
            "look at {ms} ms: nothing went to the Recycle Bin"
        );
        let temp = format!("a.txt.{DRIME_TEMP_SUFFIX}");
        for p in [format!("b/sub/{temp}"), format!("b/{temp}")] {
            assert!(!h.local(&p).exists(), "look at {ms} ms: no {p} here");
            assert!(h.item(&p).is_none(), "look at {ms} ms: no record of {p}");
        }
        let mut cloud: Vec<String> = h
            .mock
            .store(FS)
            .files
            .keys()
            .filter(|k| k.starts_with("b/"))
            .cloned()
            .collect();
        cloud.sort();
        assert_eq!(
            cloud,
            vec!["b/a.txt".to_string(), "b/c.txt".to_string()],
            "look at {ms} ms"
        );
        let it = h.item("b/a.txt").expect("a record of a.txt");
        assert!(it.synced.is_some(), "look at {ms} ms: a.txt is in sync");
        assert!(
            h.item("b/sub/f.txt").is_none(),
            "look at {ms} ms: no record at the old name"
        );
    }
}

/// A folder goes the same way on Drime (`DirMove` uses the same steps).
///
/// Looking only at the end, this test passed with the fault put back (25
/// Dec). The order of events, recorded then with the steps held for up to 10
/// seconds each: in the first step the folder here was renamed to the
/// temporary name, files and all; in the second it lost its place in the
/// cloud in the records, and the looks queued for that waited for the
/// rename. The finished rename writes down the folder alone, not what is in
/// it. So the next look met each file at its new place as one it knows by
/// its ID, and moved it back here. A single file has no such second look:
/// the rename writes down that very file, and what bore the temporary name
/// went to the Recycle Bin. No file in a folder was lost, but a person saw
/// it under a strange name meanwhile, so that is looked at too, during the
/// steps.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_look_during_drimes_folder_rename_steps_leaves_the_folder_here() {
    for ms in LOOKS {
        let h = drime().await;
        h.write_local("b/sub/in/one.txt", b"one");
        h.write_local("b/sub/in/two.txt", b"two");
        h.sync().await;
        rename_here(&h, "b/sub/in", "b/out");
        h.clock.advance(2_000);
        h.mock.set_rename_step_latency(STEP_MS);
        let look = async {
            tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
            h.eng.index_dir(&h.d, &rp("b/sub")).await.unwrap();
            h.eng.index_dir(&h.d, &rp("b")).await.unwrap();
            let _ = h.eng.run_until_idle(false, 5).await;
            for (n, content) in [("one.txt", b"one"), ("two.txt", b"two")] {
                assert_eq!(
                    h.read_local(&format!("b/out/{n}")).as_deref(),
                    Some(&content[..]),
                    "just after a look at {ms} ms: {n} is where it was put"
                );
            }
            for p in ["b/sub", "b"] {
                let p = format!("{p}/out.{DRIME_TEMP_SUFFIX}");
                assert!(!h.local(&p).exists(), "just after a look at {ms} ms: no {p} here");
                assert!(h.item(&p).is_none(), "just after a look at {ms} ms: no record of {p}");
            }
        };
        let run = async {
            h.eng.run_until_idle(true, 50).await.unwrap();
        };
        tokio::join!(run, look);
        h.mock.set_rename_step_latency(0);
        for _ in 0..3 {
            let _ = h.eng.poll_drive(h.d.id).await;
            h.sync().await;
            h.clock.advance(2_000);
        }
        assert_eq!(
            h.read_local("b/out/one.txt").as_deref(),
            Some(&b"one"[..]),
            "look at {ms} ms"
        );
        assert_eq!(
            h.read_local("b/out/two.txt").as_deref(),
            Some(&b"two"[..]),
            "look at {ms} ms"
        );
        assert_eq!(
            h.remote("b/out/one.txt").as_deref(),
            Some(&b"one"[..]),
            "look at {ms} ms"
        );
        assert!(
            h.eng.db.trash(None).unwrap().iter().all(|t| t.status != "pending"),
            "look at {ms} ms: nothing in the Trash"
        );
        assert!(
            h.recycled().is_empty(),
            "look at {ms} ms: nothing went to the Recycle Bin"
        );
        let temp = format!("out.{DRIME_TEMP_SUFFIX}");
        assert!(!h.local(&format!("b/sub/{temp}")).exists() && !h.local(&format!("b/{temp}")).exists());
    }
}

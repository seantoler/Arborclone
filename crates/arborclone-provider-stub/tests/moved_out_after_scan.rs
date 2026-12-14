//! 8a on Drime in the round of 14 Dec (whole clouds, rerun): a file moved
//! from the Drime drive's folder to the Google drive's. Arborclone looked
//! at the Drime path before Windows' "moved out" notice was handled, found
//! the file gone and put it into its Trash; the notice then found the file
//! in the Trash and left it there. Empty Trash would have deleted from
//! Drime a file that was only moved. A move to another drive is a copy
//! (D-037): the cloud original stays and shows again as a placeholder.
//!
//! Nothing here depends on the service: the order is the engine's and
//! Windows'. Each test runs with a cloud that has hashes and keeps times
//! (as Google Drive and OneDrive) and with a Drime-like one.

mod common;

use arborclone_core::provider::ProviderEvent;
use arborclone_core::*;
use arborclone_rclone::MockRclone;
use common::*;

const FS_B: &str = "s:";
const BODY: &[u8] = b"moved from one cloud drive to the other\r\n";

struct Two {
    h: H,
    b: Drive,
}

async fn two_drives(mock: MockRclone) -> Two {
    let h = harness_with(mock, None).await;
    h.mock.add_remote("s");
    let b = h.eng.connect_remote("s", Some("Other")).await.unwrap();
    Two { h, b }
}

fn clouds() -> [(&'static str, MockRclone); 2] {
    [
        (
            "a cloud with hashes and kept times (Google Drive, OneDrive)",
            MockRclone::new(),
        ),
        ("a Drime-like cloud", MockRclone::new().like_drime()),
    ]
}

impl Two {
    fn a(&self) -> &Drive {
        &self.h.d
    }

    fn path(&self, d: &Drive, p: &str) -> std::path::PathBuf {
        self.h.stub.path_of(d, &rp(p))
    }

    fn status(&self, d: &Drive, p: &str) -> LocalStatus {
        self.h.stub.local_status(d, &rp(p)).unwrap()
    }

    async fn pass(&self, ms: i64) {
        let mut left = ms;
        while left > 0 {
            self.h.clock.advance(100.min(left));
            left -= 100;
            self.h.eng.run_until_idle(false, 20).await.unwrap();
        }
    }

    fn pending_trash(&self) -> Vec<String> {
        self.h
            .eng
            .db
            .trash(None)
            .unwrap()
            .into_iter()
            .filter(|t| t.status == "pending")
            .map(|t| t.path.to_string())
            .collect()
    }

    /// The order of 8a: the file (or folder) leaves drive A's folder for
    /// drive B's; the change in A's folder is looked at and the file put
    /// into the Trash; only then do Windows' notices come.
    async fn move_out_seen_as_delete_first(&self, p: &str) {
        let (a, b) = (self.a().clone(), self.b.clone());
        let dst = self.path(&b, p);
        std::fs::create_dir_all(dst.parent().unwrap()).unwrap();
        std::fs::rename(self.path(&a, p), &dst).unwrap();
        self.h
            .eng
            .handle_event(ProviderEvent::LocalDeleted {
                drive: a.id,
                path: rp(p),
            })
            .unwrap();
        self.pass(5_000).await;
        assert_eq!(
            self.pending_trash(),
            vec![p.to_string()],
            "the setting of 8a: the scan put {p} into the Trash first"
        );
        self.h
            .eng
            .handle_event(ProviderEvent::LocalMovedOut {
                drive: a.id,
                path: rp(p),
            })
            .unwrap();
        self.h
            .eng
            .handle_event(ProviderEvent::LocalMovedIn {
                drive: b.id,
                path: rp(p),
                from_drive: a.id,
                from: rp(p),
            })
            .unwrap();
        self.pass(20_000).await;
        self.h.eng.run_until_idle(true, 50).await.unwrap();
    }

    async fn empty_the_trash(&self) {
        for t in self.h.eng.db.trash(None).unwrap() {
            if t.status == "pending" {
                self.h.eng.empty_trash_entry(t.id).await.unwrap();
            }
        }
    }
}

async fn a_file_synced_in_a(mock: MockRclone) -> Two {
    let t = two_drives(mock).await;
    let p = t.path(t.a(), "c8/from A.txt");
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, BODY).unwrap();
    t.h.eng.sync_drive_now(t.a().id).await.unwrap();
    assert_eq!(t.h.mock.get(FS, "c8/from A.txt").as_deref(), Some(BODY));
    t
}

/// The worst case: Empty Trash afterwards never deletes the moved file
/// from the cloud it was moved from.
#[tokio::test]
async fn emptying_the_trash_after_a_move_to_another_drive_seen_as_a_delete_first_keeps_the_file_in_the_first_cloud() {
    for (cloud, mock) in clouds() {
        let t = a_file_synced_in_a(mock).await;
        t.move_out_seen_as_delete_first("c8/from A.txt").await;
        t.empty_the_trash().await;
        assert_eq!(
            t.h.mock.get(FS, "c8/from A.txt").as_deref(),
            Some(BODY),
            "{cloud}: the file stays in the cloud it was moved from"
        );
        assert_eq!(
            t.h.mock.get(FS_B, "c8/from A.txt").as_deref(),
            Some(BODY),
            "{cloud}: and arrives in the other"
        );
    }
}

/// The notice is handled even though the scan got there first: the move
/// is a copy, the file is out of the Trash and shows again as a
/// placeholder where it was.
#[tokio::test]
async fn a_move_to_another_drive_seen_as_a_delete_first_is_a_move_out_and_nothing_stays_in_the_trash() {
    for (cloud, mock) in clouds() {
        let t = a_file_synced_in_a(mock).await;
        t.move_out_seen_as_delete_first("c8/from A.txt").await;
        assert!(t.pending_trash().is_empty(), "{cloud}: nothing in the Trash");
        assert_eq!(
            t.status(t.a(), "c8/from A.txt"),
            LocalStatus::Placeholder,
            "{cloud}: the file shows again where it was, as a cloud-only file"
        );
        let it =
            t.h.eng
                .db
                .item(t.a().id, &rp("c8/from A.txt"))
                .unwrap()
                .expect("its record");
        assert_eq!(it.local_state, LocalState::Placeholder, "{cloud}");
        assert_eq!(std::fs::read(t.path(&t.b, "c8/from A.txt")).unwrap(), BODY, "{cloud}");
        assert!(t.h.recycled().is_empty(), "{cloud}: nothing went to the Recycle Bin");
    }
}

/// A folder the same way.
#[tokio::test]
async fn a_folder_moved_to_another_drive_seen_as_a_delete_first_stays_in_the_first_cloud() {
    for (cloud, mock) in clouds() {
        let t = two_drives(mock).await;
        for n in ["one", "two"] {
            let p = t.path(t.a(), &format!("c8/dir/{n}.txt"));
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, n.as_bytes()).unwrap();
        }
        t.h.eng.sync_drive_now(t.a().id).await.unwrap();
        t.move_out_seen_as_delete_first("c8/dir").await;
        assert!(t.pending_trash().is_empty(), "{cloud}: nothing in the Trash");
        t.empty_the_trash().await;
        for n in ["one", "two"] {
            let p = format!("c8/dir/{n}.txt");
            assert_eq!(
                t.h.mock.get(FS, &p).as_deref(),
                Some(n.as_bytes()),
                "{cloud}: {p} stays"
            );
            assert_eq!(
                t.h.mock.get(FS_B, &p).as_deref(),
                Some(n.as_bytes()),
                "{cloud}: {p} arrives"
            );
            assert_eq!(
                t.status(t.a(), &p),
                LocalStatus::Placeholder,
                "{cloud}: {p} shows again"
            );
        }
    }
}

/// What a move must not change: a file deleted here (no "moved out"
/// notice) still goes into the Trash, and Empty Trash deletes it.
#[tokio::test]
async fn a_file_deleted_here_still_goes_into_the_trash_and_empty_trash_deletes_it() {
    for (cloud, mock) in clouds() {
        let t = a_file_synced_in_a(mock).await;
        std::fs::remove_file(t.path(t.a(), "c8/from A.txt")).unwrap();
        t.h.eng
            .handle_event(ProviderEvent::LocalDeleted {
                drive: t.a().id,
                path: rp("c8/from A.txt"),
            })
            .unwrap();
        t.pass(5_000).await;
        t.h.eng.run_until_idle(true, 50).await.unwrap();
        assert_eq!(t.pending_trash(), vec!["c8/from A.txt".to_string()], "{cloud}");
        t.empty_the_trash().await;
        assert!(
            t.h.mock.get(FS, "c8/from A.txt").is_none(),
            "{cloud}: deleted from the cloud"
        );
    }
}

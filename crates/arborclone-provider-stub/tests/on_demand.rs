//! The panel's menu for a file or folder (D-114): what it offers, "Download
//! now", "Free up space" and the page on the web.

mod common;
use common::*;

use arborclone_core::engine::on_demand::{DownloadNow, ItemActions};
use arborclone_core::*;

const GB: u64 = 1_000_000_000;

async fn drive() -> H {
    let h = harness().await;
    for f in ["A/1.txt", "A/2.txt", "A/deep/x.txt", "B/1.txt", "top.txt"] {
        h.put(f, f.as_bytes());
    }
    h.sync().await;
    h
}

async fn can(h: &H, p: &str) -> ItemActions {
    h.eng.item_actions(h.d.id, &rp(p)).await.unwrap()
}

fn marks(h: &H) -> Vec<(String, bool)> {
    h.eng
        .db
        .subtree(h.d.id, &RelPath::root())
        .unwrap()
        .into_iter()
        .map(|i| (i.path.to_string(), i.pinned))
        .collect()
}

fn start(h: &H, p: &str) -> DownloadNow {
    h.eng.download_now(h.d.id, &rp(p)).unwrap()
}

async fn settle(h: &H) {
    for _ in 0..4 {
        h.eng.run_until_idle(true, 100).await.unwrap();
        h.clock.advance(5_000);
    }
}

#[tokio::test]
async fn the_menu_offers_what_can_be_done_now() {
    let h = drive().await;
    let a = can(&h, "top.txt").await;
    assert!(a.there && a.download && !a.free && !a.is_dir, "{a:?}");
    h.open("top.txt").await;
    settle(&h).await;
    let a = can(&h, "top.txt").await;
    assert!(a.there && !a.download && a.free, "{a:?}");
    h.open("A/1.txt").await;
    settle(&h).await;
    let a = can(&h, "A").await;
    assert!(a.is_dir && a.download && a.free, "some of each: {a:?}");

    // Something in it isn't uploaded yet: nothing to free.
    h.write_local("A/new.txt", b"new");
    h.eng.scan_drive(h.d.id).unwrap();
    assert!(!can(&h, "A").await.free);
    settle(&h).await;
    assert!(can(&h, "A").await.free);

    // Always keep: nothing to free. Paused: nothing to download.
    h.eng.pin(h.d.id, &rp("B"), true).await.unwrap();
    settle(&h).await;
    let a = can(&h, "B").await;
    assert!(a.there && !a.free && !a.download, "{a:?}");
    assert!(!can(&h, "B/1.txt").await.free, "kept by its folder");
    h.eng.set_paused(h.d.id, true).unwrap();
    assert!(!can(&h, "A").await.download);
    h.eng.set_paused(h.d.id, false).unwrap();

    // Gone, or in the Trash: no menu.
    std::fs::remove_file(h.local("top.txt")).unwrap();
    assert_eq!(can(&h, "top.txt").await, ItemActions::default());
    h.sync().await;
    assert_eq!(can(&h, "top.txt").await, ItemActions::default());
    assert_eq!(can(&h, "never.txt").await, ItemActions::default());
}

#[tokio::test]
async fn download_now_downloads_what_is_there_once_and_sets_no_mark() {
    let h = drive().await;
    h.eng.pin(h.d.id, &rp("B"), true).await.unwrap();
    settle(&h).await;
    let before = marks(&h);
    // Changed here, and in use: neither is touched.
    h.open("A/1.txt").await;
    settle(&h).await;
    h.write_local("A/1.txt", b"changed here");
    h.stub.set_open(h.d.id, &rp("A/1.txt"), true);
    assert_eq!(start(&h, "A"), DownloadNow::Started);
    settle(&h).await;
    assert_eq!(h.read_local("A/1.txt").as_deref(), Some(&b"changed here"[..]));
    assert_eq!(h.read_local("A/2.txt").as_deref(), Some(&b"A/2.txt"[..]));
    assert_eq!(h.read_local("A/deep/x.txt").as_deref(), Some(&b"A/deep/x.txt"[..]));
    assert!(h.is_placeholder("top.txt"), "not asked for");
    assert_eq!(marks(&h), before, "no Always keep mark was set or lost");
    // What comes later stays in the cloud.
    h.put("A/later.txt", b"later");
    h.sync().await;
    assert!(h.is_placeholder("A/later.txt"));
    h.stub.set_open(h.d.id, &rp("A/1.txt"), false);
    settle(&h).await;
    assert_eq!(h.remote("A/1.txt").as_deref(), Some(&b"changed here"[..]));
}

/// A file freed inside a kept folder is downloaded, and stays free to go
/// again: the mark of the folder doesn't come back over it.
#[tokio::test]
async fn a_file_freed_in_a_kept_folder_keeps_that() {
    let h = drive().await;
    h.eng.pin(h.d.id, &rp("B"), true).await.unwrap();
    settle(&h).await;
    h.eng.free(h.d.id, &rp("B/1.txt"), false).unwrap();
    assert!(h.is_placeholder("B/1.txt"));
    start(&h, "B/1.txt");
    settle(&h).await;
    assert!(!h.is_placeholder("B/1.txt"));
    assert!(h.eng.db.is_freed(h.d.id, &rp("B/1.txt")).unwrap());
}

/// Files added in the cloud that the index doesn't know yet are in the
/// folder "now" as well.
#[tokio::test]
async fn download_now_looks_at_the_cloud_first() {
    let h = drive().await;
    h.put("A/just-added.txt", b"just added");
    start(&h, "A");
    settle(&h).await;
    assert_eq!(h.read_local("A/just-added.txt").as_deref(), Some(&b"just added"[..]));
}

#[tokio::test]
async fn without_room_nothing_starts_and_both_sizes_are_said() {
    let h = drive().await;
    h.stub.set_free(Some(GB / 2));
    let DownloadNow::NoRoom(n) = start(&h, "A") else {
        panic!("it started")
    };
    assert_eq!(n.free, GB / 2);
    assert!(n.needed > GB, "with some room to spare: {}", n.needed);
    assert!(h.eng.db.ops(None).unwrap().is_empty());
    settle(&h).await;
    assert!(h.is_placeholder("A/1.txt"));
}

#[tokio::test]
async fn room_that_runs_out_halfway_stops_the_rest_cleanly() {
    let h = harness_with_settings(EngineSettings {
        concurrency: 1,
        ..Default::default()
    })
    .await;
    for i in 0..6 {
        h.put(&format!("A/{i}.txt"), b"content");
    }
    h.sync().await;
    h.stub.set_free(Some(10 * GB));
    start(&h, "A");
    // The step that queues the files, then the disk fills up as the third
    // is looked at.
    let stub = h.stub.clone();
    h.stub
        .when_looked_at(h.d.id, &rp("A/2.txt"), move || stub.set_free(Some(0)));
    settle(&h).await;
    let here = (0..6).filter(|i| !h.is_placeholder(&format!("A/{i}.txt"))).count();
    assert!((1..6).contains(&here), "{here} of 6 were downloaded");
    for i in 0..6 {
        let c = h.read_local(&format!("A/{i}.txt"));
        assert!(
            c.is_none() || c.as_deref() == Some(b"content"),
            "a file cut short: {c:?}"
        );
    }
    assert!(h.eng.db.ops(None).unwrap().is_empty(), "nothing goes on waiting");
    let said: Vec<_> = h
        .eng
        .db
        .activity(50)
        .unwrap()
        .into_iter()
        .filter(|a| a.message.contains("not enough space"))
        .collect();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].is_error);
}

#[tokio::test]
async fn a_restart_goes_on_with_the_rest() {
    let h = drive().await;
    start(&h, "A");
    let again = Engine::new(
        h.eng.db.clone(),
        std::sync::Arc::new(h.mock.clone()),
        h.stub.clone(),
        h.clock.clone(),
        default_settings(),
        h.tmp.path().join("state"),
    );
    let h = H { eng: again, ..h };
    settle(&h).await;
    for f in ["A/1.txt", "A/2.txt", "A/deep/x.txt"] {
        assert_eq!(h.read_local(f).as_deref(), Some(f.as_bytes()), "{f}");
    }
}

/// Freed while the rest still waits to be downloaded: that is a stop.
#[tokio::test]
async fn freeing_the_folder_stops_what_still_waits() {
    let h = drive().await;
    h.open("A/1.txt").await;
    settle(&h).await;
    start(&h, "A");
    h.eng.free_unkept(h.d.id, &rp("A")).unwrap();
    settle(&h).await;
    for f in ["A/1.txt", "A/2.txt", "A/deep/x.txt"] {
        assert!(h.is_placeholder(f), "{f}");
    }
}

#[tokio::test]
async fn free_up_space_leaves_changed_open_and_kept_files() {
    let h = drive().await;
    h.put("A/kept/k.txt", b"kept");
    h.put("A/changed.txt", b"as it was");
    h.sync().await;
    start(&h, "A");
    settle(&h).await;
    h.eng.pin(h.d.id, &rp("A/kept"), true).await.unwrap();
    settle(&h).await;
    assert!(can(&h, "A").await.free);
    // Between the menu and the click: one changes, one is opened.
    h.write_local("A/changed.txt", b"changed meanwhile, longer");
    h.stub.set_open(h.d.id, &rp("A/2.txt"), true);
    let mut left: Vec<String> = h
        .eng
        .free_unkept(h.d.id, &rp("A"))
        .unwrap()
        .iter()
        .map(|p| p.to_string())
        .collect();
    left.sort();
    assert_eq!(left, ["A/2.txt", "A/changed.txt"]);
    assert_eq!(
        h.read_local("A/changed.txt").as_deref(),
        Some(&b"changed meanwhile, longer"[..])
    );
    assert_eq!(h.read_local("A/2.txt").as_deref(), Some(&b"A/2.txt"[..]));
    assert_eq!(h.read_local("A/kept/k.txt").as_deref(), Some(&b"kept"[..]));
    assert!(h.item("A/kept").unwrap().pinned, "its mark stays");
    assert!(h.is_placeholder("A/1.txt") && h.is_placeholder("A/deep/x.txt"));
}

#[tokio::test]
async fn an_item_gone_meanwhile_is_refused_in_plain_words() {
    let h = drive().await;
    h.open("top.txt").await;
    settle(&h).await;
    std::fs::rename(h.local("top.txt"), h.local("renamed.txt")).unwrap();
    let e = h.eng.free_unkept(h.d.id, &rp("top.txt")).unwrap_err().to_string();
    assert_eq!(e, "top.txt isn't there any more.");
    let e = h.eng.download_now(h.d.id, &rp("top.txt")).unwrap_err().to_string();
    assert_eq!(e, "top.txt isn't in the cloud any more.");
    assert!(
        h.eng.download_now(h.d.id, &RelPath::root()).is_err(),
        "never a whole drive"
    );
}

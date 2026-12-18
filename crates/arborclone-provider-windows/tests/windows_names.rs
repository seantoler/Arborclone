//! Layer 3: cloud names holding characters Windows does not allow (D-071).
//! They are shown with the look-alikes rclone's local backend uses on
//! Windows (`?` as `？`, `*` as `＊`, ...), and the cloud name never changes.
//!
//! The fake cloud is a folder read through rclone's local backend, which on
//! Windows does what OneDrive does: a file stored as `what？.txt` is listed
//! as `what?.txt`, and a name rclone is given as `what?.txt` is stored as
//! `what？.txt`. A name given to rclone as `what？.txt` (the look-alike sent
//! as it is) would be stored as `what‛？.txt`, so a `‛` in the cloud folder
//! means Arborclone changed a cloud name. Real rclone, real engine.
#![cfg(windows)]

mod common;

use std::path::Path;

use arborclone_core::LocalState;
use common::*;

macro_rules! require_cloud_files {
    () => {
        if !cloud_files_supported() {
            return;
        }
    };
}

/// Lists a folder from another process, as opening it in Explorer does.
fn names(dir: &Path) -> Vec<String> {
    let s = ps(&format!(
        "[Console]::OutputEncoding = [Text.Encoding]::UTF8; ((Get-ChildItem -LiteralPath {} -Force).Name | Sort-Object) -join '|'",
        q(dir)
    ));
    let mut v: Vec<String> = s
        .trim()
        .split('|')
        .filter(|n| !n.is_empty())
        .map(str::to_string)
        .collect();
    v.sort();
    v
}

/// Every name in the cloud folder, at any depth, as stored.
fn cloud_names(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            out.push(e.file_name().to_string_lossy().to_string());
            if e.path().is_dir() {
                stack.push(e.path());
            }
        }
    }
    out.sort();
    out
}

fn no_cloud_name_changed(h: &H) {
    let all = cloud_names(&h.cloud);
    assert!(
        !all.iter().any(|n| n.contains('\u{201b}')),
        "a cloud name was changed (rclone was given a look-alike): {all:?}"
    );
}

fn read(p: &Path) -> String {
    ps(&format!("[IO.File]::ReadAllText({})", q(p))).trim_end().to_string()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn names_windows_refuses_are_shown_with_look_alikes_and_kept_in_the_cloud() {
    require_cloud_files!();
    let h = harness_with(|c| {
        // Cloud names `what?.txt`, `star* dir/inner:x.txt` and `trail.`.
        std::fs::write(c.join("what\u{ff1f}.txt"), b"question").unwrap();
        std::fs::create_dir_all(c.join("star\u{ff0a} dir")).unwrap();
        std::fs::write(c.join("star\u{ff0a} dir").join("inner\u{ff1a}x.txt"), b"inner").unwrap();
        std::fs::write(c.join("plain.txt"), b"plain").unwrap();
    })
    .await;
    h.poll().await;
    assert!(h.item("what?.txt").is_some(), "rclone lists the cloud name with `?`");
    assert_eq!(h.item("what?.txt").unwrap().unsyncable, None);

    // Shown with look-alikes, in Explorer's own listing.
    assert_eq!(
        names(&h.local("")),
        vec!["plain.txt", "star\u{ff0a} dir", "what\u{ff1f}.txt"]
    );
    assert_eq!(names(&h.local("star\u{ff0a} dir")), vec!["inner\u{ff1a}x.txt"]);
    // Opened: the cloud's content.
    assert_eq!(read(&h.local("what\u{ff1f}.txt")), "question");
    assert_eq!(read(&h.local("star\u{ff0a} dir/inner\u{ff1a}x.txt")), "inner");
    wait_for("downloaded", 20, || {
        h.item("what?.txt").map(|i| i.local_state) == Some(LocalState::Downloaded)
    })
    .await;

    // Edited here: the same cloud file gets the new content.
    ps(&format!(
        "[IO.File]::WriteAllText({}, 'edited here')",
        q(&h.local("what\u{ff1f}.txt"))
    ));
    wait_for("the edit in the cloud", 60, || {
        h.cloud_file("what\u{ff1f}.txt").as_deref() == Some(&b"edited here"[..])
    })
    .await;

    // Renamed here, to another name Windows refuses: the cloud name has the
    // real character.
    ps(&format!(
        "Rename-Item -LiteralPath {} -NewName 'why\u{ff0a}.txt'",
        q(&h.local("what\u{ff1f}.txt"))
    ));
    wait_for("the rename in the cloud", 60, || {
        h.cloud_file("why\u{ff0a}.txt").is_some() && h.cloud_file("what\u{ff1f}.txt").is_none()
    })
    .await;
    wait_for("recorded under the cloud name", 30, || h.item("why*.txt").is_some()).await;

    // Moved into the folder whose name has a look-alike.
    ps(&format!(
        "Move-Item -LiteralPath {} -Destination {}",
        q(&h.local("why\u{ff0a}.txt")),
        q(&h.local("star\u{ff0a} dir/why\u{ff0a}.txt"))
    ));
    wait_for("the move in the cloud", 60, || {
        h.cloud_file("star\u{ff0a} dir/why\u{ff0a}.txt").is_some() && h.cloud_file("why\u{ff0a}.txt").is_none()
    })
    .await;

    // Made here with a look-alike: uploaded with the real character.
    ps(&format!(
        "[IO.File]::WriteAllText({}, 'new here')",
        q(&h.local("new\u{ff5c}.txt"))
    ));
    wait_for("the new file in the cloud", 60, || {
        h.cloud_file("new\u{ff5c}.txt").as_deref() == Some(&b"new here"[..])
    })
    .await;
    wait_for("recorded under the cloud name", 30, || {
        h.item("new|.txt").map(|i| i.remote.is_some()).unwrap_or(false)
    })
    .await;

    // Renamed in the cloud: shown under the new name here.
    std::fs::rename(h.cloud_path("plain.txt"), h.cloud_path("plain\u{ff1c}1\u{ff1e}.txt")).unwrap();
    h.poll().await;
    wait_for("the cloud's rename here", 30, || {
        h.local("plain\u{ff1c}1\u{ff1e}.txt").exists()
    })
    .await;
    assert!(!h.local("plain.txt").exists());

    wait_for("nothing waiting", 60, || {
        h.eng.db.ops(Some("pending")).unwrap().is_empty()
    })
    .await;
    no_cloud_name_changed(&h);
    assert!(h.eng.db.unsyncable_items(h.d.id).unwrap().is_empty());
}

/// Two cloud names that would have the same name here stay on the "can't
/// sync" list, with why; neither is shown, and the cloud keeps both.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_cloud_names_that_would_look_the_same_here_are_not_synced() {
    require_cloud_files!();
    let h = harness_with(|c| {
        // Cloud names `a?.txt` and `a？.txt` (rclone stores a real `？` as `‛？`).
        std::fs::write(c.join("a\u{ff1f}.txt"), b"ascii").unwrap();
        std::fs::write(c.join("a\u{201b}\u{ff1f}.txt"), b"full width").unwrap();
        std::fs::write(c.join("b\u{201b}\u{ff1f}.txt"), b"alone").unwrap();
    })
    .await;
    h.poll().await;
    let bad: Vec<(String, String)> = h
        .eng
        .db
        .unsyncable_items(h.d.id)
        .unwrap()
        .into_iter()
        .map(|i| (i.path.as_str().to_string(), i.unsyncable.unwrap_or_default()))
        .collect();
    assert_eq!(bad.len(), 2, "{bad:?}");
    assert!(
        bad.iter()
            .any(|(p, why)| p == "a?.txt" && why.contains("a\u{ff1f}.txt")),
        "{bad:?}"
    );
    assert!(
        bad.iter()
            .any(|(p, why)| p == "a\u{ff1f}.txt" && why.contains("a?.txt")),
        "{bad:?}"
    );
    // A real `？` with nothing to collide with is shown as it is, and
    // edited under its own cloud name.
    assert_eq!(names(&h.local("")), vec!["b\u{ff1f}.txt"]);
    assert_eq!(read(&h.local("b\u{ff1f}.txt")), "alone");
    ps(&format!(
        "[IO.File]::WriteAllText({}, 'alone, edited')",
        q(&h.local("b\u{ff1f}.txt"))
    ));
    wait_for("the edit in the cloud", 60, || {
        h.cloud_file("b\u{201b}\u{ff1f}.txt").as_deref() == Some(&b"alone, edited"[..])
    })
    .await;
    assert_eq!(h.cloud_file("a\u{ff1f}.txt").unwrap(), b"ascii");
    assert_eq!(h.cloud_file("a\u{201b}\u{ff1f}.txt").unwrap(), b"full width");
    assert_eq!(
        cloud_names(&h.cloud),
        vec!["a\u{201b}\u{ff1f}.txt", "a\u{ff1f}.txt", "b\u{201b}\u{ff1f}.txt"]
    );
}

/// Deleted here, then restored from Arborclone's Trash; and a conflict: both
/// keep the cloud name.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn trash_restore_and_conflicts_keep_the_cloud_name() {
    require_cloud_files!();
    let h = harness_with(|c| {
        std::fs::write(c.join("gone\u{ff1f}.txt"), b"to the trash").unwrap();
        std::fs::write(c.join("both\u{ff1a}.txt"), b"cloud v1").unwrap();
    })
    .await;
    h.poll().await;
    assert_eq!(read(&h.local("gone\u{ff1f}.txt")), "to the trash");
    assert_eq!(read(&h.local("both\u{ff1a}.txt")), "cloud v1");
    wait_for("downloaded", 20, || {
        h.item("both:.txt").map(|i| i.local_state) == Some(LocalState::Downloaded)
            && h.item("gone?.txt").map(|i| i.local_state) == Some(LocalState::Downloaded)
    })
    .await;

    // Explorer's Delete key: to the Recycle Bin, and into Arborclone's Trash
    // under the cloud name. The cloud keeps the file.
    ps(&format!(
        "Add-Type -AssemblyName Microsoft.VisualBasic; [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile({}, 'OnlyErrorDialogs', 'SendToRecycleBin')",
        q(&h.local("gone\u{ff1f}.txt"))
    ));
    wait_for("in Arborclone's Trash", 20, || {
        h.eng
            .trash_list()
            .unwrap()
            .iter()
            .any(|t| t.path.as_str() == "gone?.txt")
    })
    .await;
    assert_eq!(h.cloud_file("gone\u{ff1f}.txt").unwrap(), b"to the trash");
    let t = h
        .eng
        .trash_list()
        .unwrap()
        .into_iter()
        .find(|t| t.path.as_str() == "gone?.txt")
        .unwrap();
    h.eng.restore_trash(t.id, None).unwrap();
    wait_for("restored here under its look-alike name", 20, || {
        h.local("gone\u{ff1f}.txt").exists()
    })
    .await;
    assert_eq!(read(&h.local("gone\u{ff1f}.txt")), "to the trash");

    // A conflict: changed here and in the cloud. Both versions kept.
    h.put_cloud("both\u{ff1a}.txt", b"cloud v2");
    ps(&format!(
        "[IO.File]::WriteAllText({}, 'local edit')",
        q(&h.local("both\u{ff1a}.txt"))
    ));
    h.poll().await;
    let copies =
        |names: Vec<String>| -> Vec<String> { names.into_iter().filter(|n| n.contains("(conflict - ")).collect() };
    wait_for("a conflict copy here and in the cloud", 60, || {
        copies(names(&h.local(""))).len() == 1 && copies(cloud_names(&h.cloud)).len() == 1
    })
    .await;
    let here = copies(names(&h.local("")));
    assert!(here[0].starts_with("both\u{ff1a}"), "{here:?}");
    assert_eq!(
        copies(cloud_names(&h.cloud)),
        here,
        "the same name here and in the cloud's folder"
    );
    assert_eq!(h.eng.db.conflicts(false).unwrap().len(), 1);
    wait_for("nothing waiting", 60, || {
        h.eng.db.ops(Some("pending")).unwrap().is_empty()
    })
    .await;
    no_cloud_name_changed(&h);
}

/// Bug list (15 Dec): when one of two names that would look the same here
/// goes from the cloud, the one left is shown in Explorer, with the cloud's
/// content, and nothing is taken for a delete made here. It was neither in
/// the folder nor listed as not synced while the status said "Up to date"
/// (OneDrive's `report:final.txt` in the test machine).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn when_the_clashing_name_goes_the_one_left_is_shown_in_explorer() {
    require_cloud_files!();
    let h = harness_with(|c| {
        // Cloud names `a?.txt` and `a？.txt` (rclone stores a real `？` as `‛？`).
        std::fs::write(c.join("a\u{ff1f}.txt"), b"ascii").unwrap();
        std::fs::write(c.join("a\u{201b}\u{ff1f}.txt"), b"full width").unwrap();
        std::fs::write(c.join("plain.txt"), b"plain").unwrap();
    })
    .await;
    h.poll().await;
    assert_eq!(h.eng.db.unsyncable_items(h.d.id).unwrap().len(), 2);
    assert_eq!(names(&h.local("")), vec!["plain.txt"]);

    std::fs::remove_file(h.cloud_path("a\u{201b}\u{ff1f}.txt")).unwrap();
    h.poll().await;
    assert!(h.eng.db.unsyncable_items(h.d.id).unwrap().is_empty());
    assert_eq!(
        names(&h.local("")),
        vec!["a\u{ff1f}.txt", "plain.txt"],
        "neither in the folder nor listed as not synced"
    );
    assert_eq!(read(&h.local("a\u{ff1f}.txt")), "ascii");
    // A later look at the folder, as at the service's next start.
    h.eng.scan_drive(h.d.id).unwrap();
    wait_for("nothing waiting", 30, || {
        h.eng.db.ops(Some("pending")).unwrap().is_empty()
    })
    .await;
    assert!(h.eng.trash_list().unwrap().is_empty(), "taken for a delete made here");
    assert_eq!(h.cloud_file("a\u{ff1f}.txt").unwrap(), b"ascii");
    no_cloud_name_changed(&h);
}

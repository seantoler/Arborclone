//! Moving the Arborclone folder on real Windows folders (D-101): what is
//! only in the cloud is never downloaded, every state and mark is there
//! again in the new place, and the old folder goes as decided.

#![cfg(windows)]

mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use arborclone_core::moving::*;
use arborclone_core::*;
use arborclone_provider_windows::moving::{make_private, WindowsDisk};
use arborclone_provider_windows::{attributes, in_sync, recycle_bin, WindowsProvider, WindowsProviderConfig};
use common::*;

macro_rules! require_cloud_files {
    () => {
        if !cloud_files_supported() {
            return;
        }
    };
}

/// The file's text, read by another program.
fn read_elsewhere(p: &Path) -> String {
    ps(&format!("[IO.File]::ReadAllText({})", q(p)))
}

/// One move at a time: Windows mixes up registered folders for some
/// milliseconds after one got a longer path (see
/// `a_longer_path_leaves_other_registered_folders_alone`), and two services
/// that move at once are not what runs on a PC.
static MOVING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// A drive with one of each, everything settled, its service stopped and
/// everything held.
async fn one_of_each() -> H {
    let mut h = harness_with(|c| {
        for p in [
            "docs/kept",
            "docs/plain",
            "docs/cloud",
            "docs/edited",
            "never/opened/deep",
        ] {
            let p = c.join(format!("{p}.txt"));
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, p.file_stem().unwrap().to_string_lossy().repeat(1000)).unwrap();
        }
    })
    .await;
    h.eng.poll_drive(h.d.id).await.unwrap();
    // Browsed once, and read or kept, by another program, as Windows serves
    // them; "never" stays unopened.
    assert_eq!(
        ps(&format!("(Get-ChildItem -LiteralPath {}).Count", q(&h.local("docs")))),
        "4"
    );
    for p in ["docs/plain.txt", "docs/edited.txt"] {
        read_elsewhere(&h.local(p));
    }
    h.eng.pin(h.d.id, &rp("docs/kept.txt"), true).await.unwrap();
    wait_for("read, kept and settled", 30, || {
        let down = |p: &str| {
            h.eng
                .db
                .item(h.d.id, &rp(p))
                .unwrap()
                .is_some_and(|i| i.local_state == LocalState::Downloaded)
        };
        down("docs/plain.txt")
            && down("docs/edited.txt")
            && down("docs/kept.txt")
            && h.eng.db.ops(None).unwrap().is_empty()
    })
    .await;
    h.stop();
    std::fs::write(h.local("docs/edited.txt"), "edited, not uploaded").unwrap();
    std::fs::write(h.root.join("loose.txt"), "at the top").unwrap();
    h.eng.hold_for_move();
    h
}

/// The service started again on `root`, which the folder was moved to.
fn start_on(h: &mut H, root: &Path) {
    let mut cfg = WindowsProviderConfig::new(root);
    cfg.account = h.account.clone();
    cfg.display_name = format!("Arborclone test {}", h.account);
    cfg.moved = true;
    let p = Arc::new(WindowsProvider::start(cfg, h.eng.db.clone(), h.rclone.endpoint().clone()).unwrap());
    let e = Engine::new(
        h.eng.db.clone(),
        h.eng.api.clone(),
        p.clone(),
        Arc::new(SystemClock),
        h.eng.settings.clone(),
        h.base.join("state"),
    );
    e.hold_for_move();
    h.prov = p;
    h.eng = e;
    h.root = root.to_path_buf();
}

fn items(h: &H) -> Vec<String> {
    let mut v: Vec<_> = h
        .eng
        .db
        .subtree(h.d.id, &RelPath::root())
        .unwrap()
        .iter()
        .map(|i| format!("{i:?}"))
        .collect();
    v.sort();
    v
}

fn cloud_files(h: &H) -> Vec<PathBuf> {
    fn walk(d: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(d).unwrap().flatten() {
            if e.path().is_dir() {
                walk(&e.path(), out);
            } else {
                out.push(e.path());
            }
        }
    }
    let mut v = Vec::new();
    walk(&h.cloud, &mut v);
    v.sort();
    v
}

async fn as_it_was(h: &H) {
    let read = |p: &str| std::fs::read_to_string(h.local(p)).unwrap();
    assert_eq!(read("docs/kept.txt"), "kept".repeat(1000));
    assert_eq!(read("docs/plain.txt"), "plain".repeat(1000));
    assert_eq!(read("docs/edited.txt"), "edited, not uploaded");
    assert_eq!(std::fs::read_to_string(h.root.join("loose.txt")).unwrap(), "at the top");
    let a = |p: &str| attributes(&h.local(p)).unwrap();
    assert!(a("docs/cloud.txt").dehydrated(), "still only in the cloud");
    assert!(a("docs/kept.txt").pinned(), "Always keep stays");
    assert!(in_sync(&h.local("docs/plain.txt")).unwrap());
    // Everything opens again: a cloud-only file, and a folder never opened.
    let (deep, cloud) = (h.local("never/opened/deep.txt"), h.local("docs/cloud.txt"));
    let (d, c) = tokio::task::spawn_blocking(move || (read_elsewhere(&deep), read_elsewhere(&cloud)))
        .await
        .unwrap();
    assert_eq!(d, "deep".repeat(1000));
    assert_eq!(c, "cloud".repeat(1000));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn to_another_place_by_copying_everything_is_as_it_was() {
    require_cloud_files!();
    let _one = MOVING.lock().await;
    let mut h = one_of_each().await;
    let disk = WindowsDisk;
    // A cloud-only file whose time here is not the cloud's (Drime sets its
    // own at an upload): round of 25 Dec.
    let shown = |p: PathBuf| std::fs::symlink_metadata(p).unwrap().modified().unwrap();
    let time = shown(h.local("docs/cloud.txt"));
    let mut it = h.item("docs/cloud.txt").unwrap();
    let r = it.remote.as_mut().unwrap();
    r.mtime_ns = r.mtime_ns.map(|t| t + 20_000_000_000);
    h.eng.db.upsert_item(&it).unwrap();
    let in_cloud = std::fs::OpenOptions::new()
        .write(true)
        .open(h.cloud_path("docs/cloud.txt"))
        .unwrap();
    let t = in_cloud.metadata().unwrap().modified().unwrap();
    in_cloud.set_modified(t + std::time::Duration::from_secs(20)).unwrap();
    drop(in_cloud);
    let (from, before, cloud) = (h.root.clone(), items(&h), cloud_files(&h));
    let to = h.base.join("new disk").join("Arborclone");
    std::fs::create_dir_all(&to).unwrap();
    make_private(&to).unwrap();
    // The service is stopped: listing and copying work without it.
    let mut list = List::new();
    while copy_changes(&disk, &from, &to, &mut list, &|_| Ok(()))
        .unwrap()
        .is_some()
    {}
    let kind = |p: &str| list.get(Path::new(p)).map(|e| e.kind.clone());
    assert_eq!(kind(r"Cloud\docs\cloud.txt").as_deref(), Some("cloud"));
    assert_eq!(kind(r"Cloud\never").as_deref(), Some("cloud"), "a folder never opened");
    assert_eq!(kind(r"Cloud\docs\plain.txt").as_deref(), Some("file"));
    assert!(
        attributes(&from.join(r"Cloud\docs\cloud.txt")).unwrap().dehydrated(),
        "not downloaded"
    );
    let places = Places::new(&disk, &list);
    assert_eq!(h.eng.not_yet_known_in_cloud(&places).unwrap(), None);

    start_on(&mut h, &to);
    assert_eq!(
        WindowsProvider::registered_path(&h.account).unwrap().as_deref(),
        Some(to.as_path())
    );
    assert!(h.eng.settle_after_move(Some(&places)).unwrap().is_empty());
    assert!(
        h.eng.settle_after_move(Some(&places)).unwrap().is_empty(),
        "again, after a cut"
    );
    assert_eq!(items(&h), before, "no record changes");
    assert_eq!(shown(h.local("docs/cloud.txt")), time, "the time it showed");
    // The old folder is whole until now.
    assert_eq!(
        std::fs::read_to_string(from.join(r"Cloud\docs\plain.txt")).unwrap(),
        "plain".repeat(1000)
    );
    let up = h.eng.uploaded_files(&places).unwrap();
    let left = clear_old(&disk, &from, &list, &|p| {
        up.get(&places.key(p)).is_some_and(|fp| list[p].is(fp))
    })
    .unwrap();
    assert_eq!(left, vec![], "nothing is left");
    assert!(!from.exists());
    let binned = |p: &str| recycle_bin::find(&from.join(p)).unwrap().len();
    assert_eq!(binned(r"Cloud\docs\edited.txt"), 1, "not uploaded: in the Recycle Bin");
    assert_eq!(binned("loose.txt"), 1);
    assert_eq!(binned(r"Cloud\docs\plain.txt"), 0, "in the cloud: deleted");
    assert_eq!(
        WindowsProvider::registered_path(&h.account).unwrap().as_deref(),
        Some(to.as_path())
    );
    as_it_was(&h).await;
    assert_eq!(cloud_files(&h), cloud, "the cloud is as it was");
    // Syncing goes on: the edit is uploaded, nothing is taken for deleted.
    h.eng.end_move_hold();
    h.eng.sync_drive_now(h.d.id).await.unwrap();
    assert_eq!(
        std::fs::read_to_string(h.cloud_path("docs/edited.txt")).unwrap(),
        "edited, not uploaded"
    );
    assert!(h.eng.trash_list().unwrap().is_empty());
    assert_eq!(cloud_files(&h), cloud);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_the_same_disk_the_folder_is_renamed_while_it_is_served() {
    require_cloud_files!();
    let _one = MOVING.lock().await;
    let mut h = one_of_each().await;
    let (from, before, cloud) = (h.root.clone(), items(&h), cloud_files(&h));
    // Served again in the old place: the real rename happens then.
    start_on(&mut h, &from.clone());
    let to = h.base.join("elsewhere").join("Arborclone");
    let disk = WindowsDisk;
    assert!(disk.same_disk(&from, &to).unwrap());
    let open = std::fs::File::open(h.local("docs/plain.txt")).unwrap();
    make_way(&to).unwrap();
    assert!(disk::rename_no_replace(&from, &to).is_err(), "a file is open");
    assert_eq!(
        disk.keeps_from_renaming(&from).unwrap(),
        vec![h.local("docs/plain.txt")]
    );
    assert!(from.exists() && !to.exists());
    drop(open);
    assert!(disk.keeps_from_renaming(&from).unwrap().is_empty());
    disk::rename_no_replace(&from, &to).unwrap();
    h.prov.disconnect();
    start_on(&mut h, &to);
    assert!(h.eng.settle_after_move(None).unwrap().is_empty());
    assert_eq!(items(&h), before, "no record changes");
    as_it_was(&h).await;
    assert_eq!(cloud_files(&h), cloud);
    h.eng.end_move_hold();
    h.eng.sync_drive_now(h.d.id).await.unwrap();
    assert_eq!(
        std::fs::read_to_string(h.cloud_path("docs/edited.txt")).unwrap(),
        "edited, not uploaded"
    );
    assert!(h.eng.trash_list().unwrap().is_empty());
    assert_eq!(cloud_files(&h), cloud);
}

/// The new folder is registered and then given up: the old one is served
/// again, with its cloud-only files.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn going_back_after_the_new_folder_was_registered() {
    require_cloud_files!();
    let _one = MOVING.lock().await;
    let mut h = one_of_each().await;
    let (from, before) = (h.root.clone(), items(&h));
    let to = h.base.join("new disk").join("Arborclone");
    std::fs::create_dir_all(&to).unwrap();
    let mut list = List::new();
    while copy_changes(&WindowsDisk, &from, &to, &mut list, &|_| Ok(()))
        .unwrap()
        .is_some()
    {}
    start_on(&mut h, &to);
    h.prov.disconnect();
    WindowsDisk.release_old(&to).unwrap();
    assert!(discard(&to, &list));
    start_on(&mut h, &from);
    assert_eq!(items(&h), before);
    as_it_was(&h).await;
}

/// The first connection to a registered folder whose path got longer leaves
/// Windows without its name: from then on it takes every folder on the disk
/// that a program opens for part of it, also OneDrive's, and those stay
/// broken (24 Dec). The other folder here is another account's.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_longer_path_leaves_other_registered_folders_alone() {
    require_cloud_files!();
    let _one = MOVING.lock().await;
    let other = harness_with(|c| {
        for i in 0..20 {
            std::fs::create_dir_all(c.join(format!("never{i}"))).unwrap();
            std::fs::write(c.join(format!("never{i}/deep.txt")), "deep").unwrap();
        }
    })
    .await;
    other.eng.poll_drive(other.d.id).await.unwrap();
    let count = ps(&format!("(Get-ChildItem -LiteralPath {}).Count", q(&other.local(""))));
    assert_eq!(count, "20");
    let mut h = one_of_each().await;
    let (from, before) = (h.root.clone(), items(&h));
    let to = h.base.join("a longer path").join("Arborclone");
    make_way(&to).unwrap();
    disk::rename_no_replace(&from, &to).unwrap();
    start_on(&mut h, &to);
    let all = format!(
        "$ok = 0; foreach ($i in 0..19) {{ try {{ if ([IO.File]::ReadAllText((Join-Path {} \"never$i\\deep.txt\")) -eq 'deep') {{ $ok++ }} }} catch {{ }} }}; $ok",
        q(&other.local(""))
    );
    let ok = tokio::task::spawn_blocking(move || ps(&all)).await.unwrap();
    assert_eq!(ok, "20", "files the other folder's own program could still give");
    assert_eq!(items(&h), before);
    as_it_was(&h).await;
}

/// Windows can send a request for a folder in another registered folder to
/// this one (see above; seen between two programs, 24 Dec). "Nothing is in
/// it" would be kept for good: the folder looks empty, and its own program
/// is never asked again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_folder_that_is_not_ours_is_never_said_to_be_empty() {
    require_cloud_files!();
    let _one = MOVING.lock().await;
    let h = harness_with(|c| {
        std::fs::create_dir_all(c.join("never")).unwrap();
        std::fs::write(c.join("never/deep.txt"), "deep").unwrap();
    })
    .await;
    h.eng.poll_drive(h.d.id).await.unwrap();
    assert_eq!(
        ps(&format!("(Get-ChildItem -LiteralPath {}).Name", q(&h.local("")))),
        "never"
    );
    // To the provider this folder is now in no drive of its own.
    let mut away = h.d.clone();
    away.display_name = "Another".into();
    h.eng.db.update_drive(&away).unwrap();
    let names = format!("[IO.Directory]::GetFileSystemEntries({}).Count", q(&h.local("never")));
    let said = ps(&format!("try {{ {names} }} catch {{ 'refused' }}"));
    assert_eq!(said, "refused");
    // The next one to ask gets what is in it.
    h.eng.db.update_drive(&h.d).unwrap();
    assert_eq!(ps(&names), "1");
    assert_eq!(read_elsewhere(&h.local("never/deep.txt")), "deep");
}

/// A drive disconnected before its folder was ever opened (found in the
/// round of 25 Dec): Windows asks what is in the folder before it makes it an
/// ordinary one. The answer was a refusal, so a cloud folder in no drive
/// stayed behind, and that stopped every move to another disk.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_drive_disconnected_unopened_leaves_an_ordinary_folder_and_no_move_is_stopped() {
    require_cloud_files!();
    let _one = MOVING.lock().await;
    let h = harness_with(|c| {
        std::fs::create_dir_all(c.join("never")).unwrap();
        std::fs::write(c.join("never/deep.txt"), "deep").unwrap();
    })
    .await;
    let before = h.cloud_snapshot();
    h.eng.disconnect(h.d.id, false).await.unwrap();
    assert_eq!(h.cloud_snapshot(), before, "nothing changed in the cloud");
    assert!(h.local("").is_dir(), "the folder keeps its place and name");
    // What a move to another disk makes of it.
    let to = h.base.join("another disk");
    std::fs::create_dir_all(&to).unwrap();
    let mut list = List::new();
    while copy_changes(&WindowsDisk, &h.root, &to, &mut list, &|_| Ok(()))
        .unwrap()
        .is_some()
    {}
    let kind = list.get(Path::new("Cloud")).map(|e| e.kind.clone());
    assert_ne!(kind.as_deref(), Some("cloud"), "it is an ordinary folder");
    let places = Places::new(&WindowsDisk, &list);
    assert_eq!(h.eng.not_yet_known_in_cloud(&places).unwrap(), None);
}

/// The bin that does not take a file must not cost it.
#[test]
fn the_recycle_bin_takes_a_file_or_it_stays() {
    let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("w{}-bin", std::process::id()));
    let base = arborclone_testdir::removed_at_the_end(base);
    std::fs::create_dir_all(&base).unwrap();
    let p = base.join("mine.txt");
    std::fs::write(&p, "mine").unwrap();
    WindowsDisk.recycle(&p).unwrap();
    assert!(!p.exists());
    let e = recycle_bin::find(&p).unwrap();
    assert_eq!(e.len(), 1);
    assert_eq!(std::fs::read(&e[0].content).unwrap(), b"mine");
    // Held open: Windows refuses, and it is where it was, alone.
    std::fs::write(&p, "again").unwrap();
    let open = std::fs::OpenOptions::new().read(true).open(&p).unwrap();
    let hold = {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1 | 2)
            .open(&p)
            .unwrap()
    };
    assert!(WindowsDisk.recycle(&p).is_err());
    drop((open, hold));
    assert_eq!(std::fs::read(&p).unwrap(), b"again");
    assert_eq!(std::fs::read_dir(&base).unwrap().count(), 1, "no second name is left");
    purge_own_recycle_bin_entries(&base);
}

/// Everyone else is out, and what is made in it follows.
#[test]
fn a_private_folder_is_this_persons_alone() {
    let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("w{}-acl", std::process::id()));
    let base = arborclone_testdir::removed_at_the_end(base);
    let p = base.join("Arborclone");
    std::fs::create_dir_all(&p).unwrap();
    let rights = |p: &Path| ps(&format!("(Get-Acl -LiteralPath {}).Sddl", q(p)));
    // By number: Windows shortens some accounts in the text above, such as
    // the built-in administrator (LA), who runs the tests in CI.
    let who = |p: &Path| {
        let mut who: Vec<String> = ps(&format!(
            "(Get-Acl -LiteralPath {}).GetAccessRules($true, $true, [Security.Principal.SecurityIdentifier]) \
             | ForEach-Object {{ $_.IdentityReference.Value }}",
            q(p)
        ))
        .lines()
        .map(|l| l.trim().to_string())
        .collect();
        who.sort();
        who
    };
    let above = rights(&base);
    make_private(&p).unwrap();
    std::fs::write(p.join("x.txt"), "x").unwrap();
    let me = recycle_bin::current_user_sid().unwrap();
    for (at, inherited) in [(p.clone(), false), (p.join("x.txt"), true)] {
        let s = rights(&at);
        let dacl = s.split("D:").nth(1).unwrap();
        assert_eq!(
            dacl.starts_with('P') || dacl.starts_with("AIP") || dacl.starts_with("PAI"),
            !inherited,
            "{s}"
        );
        // SYSTEM, Administrators and this person; nobody else.
        let mut only = vec!["S-1-5-18".to_string(), "S-1-5-32-544".to_string(), me.clone()];
        only.sort();
        assert_eq!(who(&at), only, "{s}");
    }
    assert_eq!(rights(&base), above, "the folder above is not touched");
}

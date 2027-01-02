//! Layer 3: issue #81 in a real folder. A folder is renamed here, the cloud
//! doesn't follow, and a new file is saved under the old name. Nobody deleted
//! the file the cloud has there, so it is never overwritten (D-141). Real
//! rclone, real engine, a cloud that is a folder of the run.
#![cfg(windows)]

mod common;

use std::time::Duration;

use arborclone_core::*;
use common::*;

macro_rules! require_cloud_files {
    () => {
        if !cloud_files_supported() {
            return;
        }
    };
}

const FIRST: &[u8] = b"what the cloud has";
const SECOND: &[u8] = b"a new file under the old name";

/// A drive with `Books/in/1.txt`, downloaded and freed again.
async fn with_a_freed_file() -> H {
    let h = harness_with(|c| {
        std::fs::create_dir_all(c.join("Books").join("in")).unwrap();
        std::fs::write(c.join("Books").join("in").join("1.txt"), FIRST).unwrap();
    })
    .await;
    let file = h.local("Books/in/1.txt");
    ps(&format!(
        "Get-ChildItem -LiteralPath {} -Recurse | Out-Null; [IO.File]::ReadAllText({}) | Out-Null",
        q(&h.local("")),
        q(&file)
    ));
    wait_for("downloaded", 30, || {
        h.item("Books/in/1.txt").map(|i| i.local_state) == Some(LocalState::Downloaded)
    })
    .await;
    wait_for("nothing left to do", 30, || {
        h.eng.db.ops_for(h.d.id).unwrap().is_empty()
    })
    .await;
    assert!(h.eng.free(h.d.id, &rp("Books/in/1.txt"), false).unwrap().is_empty());
    assert_eq!(h.status("Books/in/1.txt"), LocalStatus::Placeholder, "freed");
    h
}

/// Both files are in the cloud and can be opened here; the Trash is empty.
async fn both_are_kept(h: &H) {
    wait_for("the new file in the cloud", 60, || {
        h.cloud_snapshot()
            .iter()
            .any(|(p, _, _)| h.cloud_file(&p.replace('\\', "/")).as_deref() == Some(SECOND))
    })
    .await;
    wait_for("nothing left to do", 30, || {
        h.eng.db.ops_for(h.d.id).unwrap().is_empty()
    })
    .await;
    h.poll().await;
    assert!(h.eng.trash_list().unwrap().is_empty(), "nobody deleted anything");
    assert_eq!(
        h.cloud_file("Books/in/1.txt").as_deref(),
        Some(FIRST),
        "the cloud's file was overwritten: {:?}",
        h.cloud_snapshot()
    );
    // Read by another program, from the folder here.
    let here = || {
        ps(&format!(
            "(Get-ChildItem -LiteralPath {} -File | ForEach-Object {{ [IO.File]::ReadAllText($_.FullName) }} | Sort-Object) -join '|'",
            q(&h.local("Books/in"))
        ))
    };
    let want = format!("{}|{}", String::from_utf8_lossy(SECOND), String::from_utf8_lossy(FIRST));
    let mut got = String::new();
    wait_for("both files here", 30, || {
        got = here();
        got == want
    })
    .await;
}

/// As found: the cloud has the folder's new name already, and the new file is
/// saved before the rename's turn (the drive is paused until then).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_folder_renamed_to_a_name_the_cloud_has_and_a_new_file_in_the_old_one() {
    require_cloud_files!();
    let h = with_a_freed_file().await;
    h.eng.set_paused(h.d.id, true).unwrap();
    h.put_cloud("Archive/other.txt", b"in the way");
    ps(&format!(
        "[IO.Directory]::Move({b}, {a}); [IO.Directory]::CreateDirectory({i}) | Out-Null; [IO.File]::WriteAllText({f}, '{s}')",
        b = q(&h.local("Books")),
        a = q(&h.local("Archive")),
        i = q(&h.local("Books/in")),
        f = q(&h.local("Books/in/1.txt")),
        s = String::from_utf8_lossy(SECOND),
    ));
    tokio::time::sleep(Duration::from_secs(2)).await;
    h.eng.set_paused(h.d.id, false).unwrap();
    both_are_kept(&h).await;
}

/// A folder with a file that is only in the cloud, renamed to a name that is
/// never synced: shown under its old name again, and not in the Trash.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_folder_renamed_to_a_name_that_is_never_synced() {
    require_cloud_files!();
    let h = with_a_freed_file().await;
    ps(&format!(
        "[IO.Directory]::Move({}, {})",
        q(&h.local("Books")),
        q(&h.local("Books.tmp"))
    ));
    wait_for("Books is shown again", 60, || h.local("Books").exists()).await;
    wait_for("nothing left to do", 30, || {
        h.eng.db.ops_for(h.d.id).unwrap().is_empty()
    })
    .await;
    h.poll().await;
    assert!(h.eng.trash_list().unwrap().is_empty(), "nobody deleted anything");
    assert_eq!(h.cloud_file("Books/in/1.txt").as_deref(), Some(FIRST));
    let file = h.local("Books/in/1.txt");
    let read = ps(&format!(
        "Get-ChildItem -LiteralPath {} | Out-Null; [IO.File]::ReadAllText({})",
        q(&h.local("Books/in")),
        q(&file)
    ));
    assert_eq!(read.as_bytes(), FIRST);
}

/// The first case by File Explorer itself: renamed in its window, and the new
/// file copied in there.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "opens an Explorer window: ARBORCLONE_EXPLORER_WINDOW_TEST=1 and --include-ignored"]
async fn renamed_and_copied_in_by_file_explorer() {
    require_cloud_files!();
    if !arborclone_testdir::switched_on(
        "ARBORCLONE_EXPLORER_WINDOW_TEST",
        "to open an Explorer window for this test",
    ) {
        return;
    }
    let h = with_a_freed_file().await;
    let new = h.base.join("new");
    std::fs::create_dir_all(&new).unwrap();
    std::fs::write(new.join("1.txt"), SECOND).unwrap();
    h.eng.set_paused(h.d.id, true).unwrap();
    h.put_cloud("Archive/other.txt", b"in the way");
    let dir = h.local("");
    let dir = dir.display().to_string();
    let dir = dir.trim_end_matches('\\');
    let out = ps(&format!(
        "Start-Process explorer.exe -ArgumentList '\"{dir}\"'; Start-Sleep 4; \
         $sh = New-Object -ComObject Shell.Application; \
         $w = @($sh.Windows() | Where-Object {{ $_.Document.Folder.Self.Path -eq '{dir}' }})[0]; \
         if (-not $w) {{ 'no window'; return }}; \
         try {{ $w.Document.Folder.ParseName('Books').Name = 'Archive'; Start-Sleep 2; \
         $w.Document.Folder.NewFolder('Books'); Start-Sleep 1; \
         $b = $w.Document.Folder.ParseName('Books').GetFolder; $b.NewFolder('in'); Start-Sleep 1; \
         $b.ParseName('in').GetFolder.CopyHere('{new}\\1.txt', 16); Start-Sleep 3 }} \
         finally {{ $w.Quit() }}; 'done'",
        new = new.display(),
    ));
    if out.trim() == "no window" {
        arborclone_testdir::skipped("no Explorer window could be opened here (no desktop)");
        return;
    }
    assert!(h.local("Archive").is_dir(), "renamed by File Explorer: {out}");
    assert_eq!(
        std::fs::read(h.local("Books/in/1.txt")).unwrap(),
        SECOND,
        "copied in by File Explorer: {out}"
    );
    h.eng.set_paused(h.d.id, false).unwrap();
    both_are_kept(&h).await;
}

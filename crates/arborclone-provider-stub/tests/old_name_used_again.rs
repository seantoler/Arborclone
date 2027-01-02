//! A file or its folder is renamed or moved here, the cloud doesn't follow,
//! and a new file is saved under the old name (issue #81). What the cloud has
//! there is the renamed file, not an older version of the new one: nobody
//! deleted it, and for a cloud-only file it is the only copy. It must never
//! be overwritten.
//!
//! Every way a rename is not done in the cloud, for a file and for its
//! folder, for every state the file can be in, and the new file saved before
//! the rename's step has run, after it, or never. At the end the Trash is
//! emptied: what was only renamed may not be in it with its only copy.

mod common;
use common::*;

use arborclone_core::*;
use arborclone_rclone::ErrorKind;

const OLD: &str = "Books/in/1.txt";
const FIRST: &[u8] = b"what the cloud has";
const SECOND: &[u8] = b"a new file under the old name";
const FS_B: &str = "s:";

#[derive(Debug, Clone, Copy, PartialEq)]
enum File {
    NeverOpened,
    Downloaded,
    Freed,
    Kept,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum NotDone {
    /// The cloud has the new name already.
    NameTaken,
    /// The cloud refuses the rename for good.
    Refused,
    /// The new name is one that is never synced.
    NeverSynced,
    /// It left the drive for a folder elsewhere.
    MovedOut,
    /// It left for another cloud drive.
    OtherDrive,
    /// Arborclone wasn't running.
    Closed,
    /// The drive was disconnected meanwhile.
    Disconnected,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum NewFile {
    Before,
    After,
    Never,
}

async fn drive(file: File) -> H {
    let h = harness().await;
    h.mock.add_remote("s");
    h.put(OLD, FIRST);
    h.put("Books/2.txt", b"another");
    h.sync().await;
    let (drive, path) = (h.d.id, rp(OLD));
    match file {
        File::NeverOpened => {}
        File::Downloaded => h.open(OLD).await,
        File::Freed => {
            h.open(OLD).await;
            h.eng.free(drive, &path, false).unwrap();
        }
        File::Kept => {
            h.eng
                .handle_event(ProviderEvent::PinRequested {
                    drive,
                    path,
                    recursive: false,
                })
                .unwrap();
        }
    }
    h.sync().await;
    h
}

/// Arborclone is closed and started again.
fn start_again(h: &mut H) {
    h.eng = Engine::new(
        h.eng.db.clone(),
        h.eng.api.clone(),
        h.stub.clone(),
        h.clock.clone(),
        default_settings(),
        h.tmp.path().join("state"),
    );
    h.eng.recover().unwrap();
    for d in h.eng.drives().unwrap() {
        h.eng.come_in_at_start(&d).unwrap();
    }
}

async fn settle(h: &H) {
    for _ in 0..5 {
        h.sync().await;
        h.clock.advance(5_000);
    }
}

/// Everything there is, in every cloud and on this computer.
fn contents(h: &H) -> Vec<Vec<u8>> {
    let mut all: Vec<Vec<u8>> = Vec::new();
    for fs in [FS, FS_B] {
        all.extend(h.mock.store(fs).files.values().map(|f| (*f.data).clone()));
    }
    let mut dirs = vec![h.tmp.path().to_path_buf()];
    while let Some(d) = dirs.pop() {
        for e in std::fs::read_dir(d).unwrap().flatten() {
            if e.path().is_dir() {
                dirs.push(e.path());
            } else if e.path().extension().is_some_and(|x| x == "txt" || x == "tmp") {
                all.push(std::fs::read(e.path()).unwrap());
            }
        }
    }
    all
}

async fn lost(file: File, why: NotDone, folder: bool, new: NewFile) -> Option<String> {
    let mut h = drive(file).await;
    let b = h.eng.connect_remote("s", Some("Other")).await.unwrap();
    let from = if folder { "Books" } else { OLD };
    let to = match (why, folder) {
        (NotDone::NeverSynced, true) => "Archive.tmp",
        (NotDone::NeverSynced, false) => "Books/in/new.tmp",
        (_, true) => "Archive",
        (_, false) => "Books/in/new.txt",
    };
    match why {
        NotDone::NameTaken if folder => h.put("Archive/other.txt", b"in the way"),
        NotDone::NameTaken => h.put(to, b"in the way"),
        NotDone::Refused => {
            let call = if folder { "sync/move" } else { "operations/movefile" };
            h.mock.fail_next(call, ErrorKind::BadRequest, 1);
        }
        _ => {}
    }
    // The entry of a cloud-only file has another name on disk here.
    let stub = |p: std::path::PathBuf| {
        let mut s = p.into_os_string();
        s.push(arborclone_provider_stub::STUB_EXT);
        std::path::PathBuf::from(s)
    };
    let mut src = h.local(from);
    let mut dst = match why {
        NotDone::MovedOut => h.tmp.path().join("outside").join(rp(to).name()),
        NotDone::OtherDrive => h.stub.path_of(&b, &rp(rp(to).name())),
        _ => h.local(to),
    };
    if !src.exists() {
        (src, dst) = (stub(src), stub(dst));
    }
    std::fs::create_dir_all(dst.parent().unwrap()).unwrap();
    std::fs::rename(&src, &dst).unwrap();
    let (drive, from) = (h.d.id, rp(from));
    match why {
        NotDone::Closed => {}
        NotDone::MovedOut | NotDone::OtherDrive => {
            let path = from.clone();
            h.eng
                .handle_event(ProviderEvent::LocalMovedOut { drive, path })
                .unwrap();
            if why == NotDone::OtherDrive {
                h.eng
                    .handle_event(ProviderEvent::LocalMovedIn {
                        drive: b.id,
                        path: rp(rp(to).name()),
                        from_drive: drive,
                        from,
                    })
                    .unwrap();
            }
        }
        _ => h
            .eng
            .handle_event(ProviderEvent::LocalRenamed {
                drive,
                from,
                to: rp(to),
            })
            .unwrap(),
    }
    if new != NewFile::Before {
        if why == NotDone::Closed {
            start_again(&mut h);
        }
        settle(&h).await;
    }
    if why == NotDone::Disconnected {
        // The cloud-only files are out of the folder now, renamed or not.
        h.eng.disconnect(drive, false).await.unwrap();
    }
    // Shown there again as cloud-only, no new file can be made under that
    // name, only what is shown saved over.
    let new_file = new != NewFile::Never && !h.is_placeholder(OLD);
    if new_file {
        h.write_local(OLD, SECOND);
    }
    if why == NotDone::Closed {
        // The new file, too, was saved while it was closed.
        start_again(&mut h);
    } else if why == NotDone::Disconnected {
        h.eng.reconnect(drive).await.unwrap();
    } else if new_file {
        let path = rp(OLD);
        h.eng
            .handle_event(ProviderEvent::LocalModified { drive, path })
            .unwrap();
    }
    settle(&h).await;
    h.eng.sync_drive_now(b.id).await.unwrap();
    settle(&h).await;
    h.eng.request_empty_trash().unwrap();
    settle(&h).await;
    let all = contents(&h);
    let gone: Vec<&str> = [("the first file", FIRST, true), ("the new file", SECOND, new_file)]
        .into_iter()
        .filter(|(_, c, made)| *made && !all.iter().any(|a| a == c))
        .map(|(n, _, _)| n)
        .collect();
    (!gone.is_empty()).then(|| {
        format!(
            "{file:?}, {why:?}, folder {folder}, new file {new:?}: lost {gone:?}; cloud {:?}",
            h.mock.store(FS).files.keys().collect::<Vec<_>>()
        )
    })
}

async fn nothing_is_lost(why: NotDone) {
    let mut all = Vec::new();
    for file in [File::NeverOpened, File::Downloaded, File::Freed, File::Kept] {
        for folder in [true, false] {
            for new in [NewFile::Before, NewFile::After, NewFile::Never] {
                all.extend(lost(file, why, folder, new).await);
            }
        }
    }
    assert!(all.is_empty(), "{} lost:\n{}", all.len(), all.join("\n"));
}

#[tokio::test]
async fn the_cloud_has_the_new_name_already() {
    nothing_is_lost(NotDone::NameTaken).await;
}

#[tokio::test]
async fn the_cloud_refuses_the_rename() {
    nothing_is_lost(NotDone::Refused).await;
}

#[tokio::test]
async fn the_new_name_is_never_synced() {
    nothing_is_lost(NotDone::NeverSynced).await;
}

#[tokio::test]
async fn moved_out_of_the_drive() {
    nothing_is_lost(NotDone::MovedOut).await;
}

#[tokio::test]
async fn moved_to_another_drive() {
    nothing_is_lost(NotDone::OtherDrive).await;
}

#[tokio::test]
async fn renamed_while_arborclone_was_closed() {
    nothing_is_lost(NotDone::Closed).await;
}

#[tokio::test]
async fn renamed_and_the_drive_disconnected() {
    nothing_is_lost(NotDone::Disconnected).await;
}

/// "Try again" after the cloud refused to rename a cloud-only file: it is
/// renamed there, also on a cloud that gives its files no ID.
#[tokio::test]
async fn a_refused_rename_of_a_cloud_only_file_can_be_tried_again() {
    for mock in [
        arborclone_rclone::MockRclone::new(),
        arborclone_rclone::MockRclone::new().without_ids(),
    ] {
        let h = harness_with(mock, None).await;
        h.put(OLD, FIRST);
        h.sync().await;
        h.open(OLD).await;
        let (drive, from, to) = (h.d.id, rp(OLD), rp("Books/in/new.txt"));
        h.eng.free(drive, &from, false).unwrap();
        h.sync().await;
        h.mock.fail_next("operations/movefile", ErrorKind::BadRequest, 1);
        let stub = |p: &RelPath| {
            let mut s = h.stub.path_of(&h.d, p).into_os_string();
            s.push(arborclone_provider_stub::STUB_EXT);
            s
        };
        std::fs::rename(stub(&from), stub(&to)).unwrap();
        h.eng
            .handle_event(ProviderEvent::LocalRenamed { drive, from, to })
            .unwrap();
        h.eng.run_until_idle(true, 20).await.unwrap();
        assert_eq!(h.eng.db.ops(Some("failed")).unwrap().len(), 1, "refused");
        h.eng.db.retry_failed(None).unwrap();
        settle(&h).await;
        let cloud: Vec<String> = h.mock.store(FS).files.keys().cloned().collect();
        assert_eq!(cloud, ["Books/in/new.txt"]);
        assert!(h.is_placeholder("Books/in/new.txt"));
        assert_eq!(h.status(OLD), LocalStatus::Absent);
    }
}

/// Nothing was renamed: a cloud-only file deleted while Arborclone was closed
/// is in the Trash, as before, and stays in the cloud until that is emptied.
#[tokio::test]
async fn a_cloud_only_file_deleted_while_closed_goes_to_the_trash() {
    let mut h = drive(File::Freed).await;
    let mut entry = h.local(OLD).into_os_string();
    entry.push(arborclone_provider_stub::STUB_EXT);
    std::fs::remove_file(entry).unwrap();
    start_again(&mut h);
    settle(&h).await;
    let trash: Vec<String> = h.eng.trash_list().unwrap().iter().map(|t| t.path.to_string()).collect();
    assert_eq!(trash, [OLD]);
    assert!(h.mock.store(FS).files.contains_key(OLD));
}

//! The first look at a drive's folder repairs, once, what 0.1.0-alpha.3 and
//! before could leave behind: a cloud-only file that was never put in the
//! folder. A file that was deleted here before that look is not one of
//! those: it goes to Arborclone's Trash like any other (D-124). Before, it came
//! back by itself, and a delete of many files was not asked about.

mod common;
use common::*;

use arborclone_core::*;

const FILES: [&str; 3] = ["a.txt", "Notes/b.txt", "Notes/c.txt"];

/// A drive whose files are in the folder, cloud-only, and at whose folder
/// nobody has looked yet.
async fn shown() -> H {
    let h = harness().await;
    for f in FILES {
        h.put(f, f.as_bytes());
    }
    h.eng.poll_drive(h.d.id).await.unwrap();
    h.eng.run_until_idle(true, 10_000).await.unwrap();
    for f in FILES {
        assert!(h.is_placeholder(f), "{f}");
    }
    h
}

fn delete(h: &H, p: &str, reported: bool) {
    let mut path = h.local(p).into_os_string();
    path.push(arborclone_provider_stub::STUB_EXT);
    std::fs::remove_file(path).unwrap();
    if reported {
        let (drive, path) = (h.d.id, rp(p));
        h.eng.handle_event(ProviderEvent::LocalDeleted { drive, path }).unwrap();
    }
}

async fn look(h: &H) {
    h.eng.scan_drive(h.d.id).unwrap();
    for _ in 0..4 {
        h.clock.advance(4_000);
        h.eng.run_until_idle(true, 10_000).await.unwrap();
    }
}

fn went_to_the_trash(h: &H) {
    let mut there: Vec<String> = h
        .eng
        .trash_list()
        .unwrap()
        .iter()
        .map(|t| t.path.as_str().to_string())
        .collect();
    there.sort();
    assert_eq!(there, ["Notes/b.txt", "a.txt"]);
    assert_eq!(h.status("a.txt"), LocalStatus::Absent, "it came back by itself");
    assert_eq!(h.status("Notes/b.txt"), LocalStatus::Absent, "it came back by itself");
    assert!(h.is_placeholder("Notes/c.txt"));
    assert!(FILES.iter().all(|f| h.remote(f).is_some()), "still in the cloud");
}

#[tokio::test]
async fn deleted_before_the_first_look_at_a_new_drive() {
    let h = shown().await;
    delete(&h, "a.txt", true);
    delete(&h, "Notes/b.txt", true);
    look(&h).await;
    went_to_the_trash(&h);
}

#[tokio::test]
async fn deleted_before_the_first_look_and_nothing_said_so() {
    let h = shown().await;
    delete(&h, "a.txt", false);
    delete(&h, "Notes/b.txt", false);
    look(&h).await;
    went_to_the_trash(&h);
}

/// A drive from an older version, at its first look after the update.
#[tokio::test]
async fn deleted_before_the_repair_of_an_older_versions_drive() {
    let h = shown().await;
    h.eng
        .db
        .set_setting(&format!("repair:missing-placeholders:{}", h.d.id), "due")
        .unwrap();
    delete(&h, "a.txt", true);
    delete(&h, "Notes/b.txt", true);
    look(&h).await;
    went_to_the_trash(&h);
}

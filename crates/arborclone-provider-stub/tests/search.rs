//! Search of file and folder names (SERVICE-BATCH 3.1): names only, case
//! ignored, the start of the name and then the start of a word first;
//! cloud-only items found; never a file's contents; the database only, no
//! cloud call.

mod common;
use common::*;

use arborclone_core::engine::search::SearchHit;
use arborclone_core::*;

fn names(hits: &[SearchHit]) -> Vec<String> {
    hits.iter().map(|h| h.path.to_string()).collect()
}

async fn recital_drive() -> H {
    let h = harness().await;
    h.put("Recital 2027/Spring recital, full.mp4", &vec![7u8; 2048]);
    h.put("Students/Winter recital/programme.txt", b"the order of the evening");
    h.put("Recital budget.xlsx", b"sums");
    h.put("notes.txt", b"the recital is on the 18th");
    h.put("Precital.txt", b"made-up word");
    h.put("Élan vital.pdf", b"pdf");
    h.sync().await;
    h
}

#[tokio::test]
async fn cloud_only_items_are_found_by_their_names() {
    let h = recital_drive().await;
    // Nothing downloaded: everything here is cloud only.
    assert_eq!(h.status("Recital budget.xlsx"), LocalStatus::Placeholder);
    let hits = h.eng.search("recital", 50).unwrap();
    assert_eq!(
        names(&hits),
        [
            // The start of the name first, then the start of a word, then
            // the middle of one; by name within each.
            "Recital 2027",
            "Recital budget.xlsx",
            "Recital 2027/Spring recital, full.mp4",
            "Students/Winter recital",
            "Precital.txt",
        ]
    );
    let spring = &hits[2];
    assert_eq!(spring.name, "Spring recital, full.mp4");
    assert!(!spring.is_dir);
    assert_eq!(spring.size, Some(2048));
    assert!(!spring.on_computer, "cloud only");
    assert_eq!(spring.drive_id, h.d.id);
    let folder = &hits[0];
    assert!(folder.is_dir);
    assert_eq!(folder.size, None, "no size for a folder");
    assert!(!folder.on_computer);
}

#[tokio::test]
async fn a_name_inside_a_files_contents_is_not_found() {
    let h = recital_drive().await;
    let hits = names(&h.eng.search("recital", 50).unwrap());
    assert!(!hits.contains(&"notes.txt".to_string()), "{hits:?}");
    // Nor the folders above a match: "Students" holds one, but its name
    // does not match.
    assert!(!hits.contains(&"Students".to_string()), "{hits:?}");
    assert!(h.eng.search("evening", 50).unwrap().is_empty());
}

#[tokio::test]
async fn case_is_ignored_and_letters_beyond_english_too() {
    let h = recital_drive().await;
    assert_eq!(
        names(&h.eng.search("RECITAL BUD", 50).unwrap()),
        ["Recital budget.xlsx"]
    );
    assert_eq!(names(&h.eng.search("élan", 50).unwrap()), ["Élan vital.pdf"]);
    assert_eq!(names(&h.eng.search("ÉLAN", 50).unwrap()), ["Élan vital.pdf"]);
    // A % or _ is a letter like any other, not a wildcard.
    assert!(h.eng.search("%", 50).unwrap().is_empty());
    assert!(h.eng.search("_", 50).unwrap().is_empty());
    // Nothing for an empty search.
    assert!(h.eng.search("  ", 50).unwrap().is_empty());
}

#[tokio::test]
async fn a_downloaded_file_and_a_folder_holding_one_are_on_this_computer() {
    let h = recital_drive().await;
    h.open("Students/Winter recital/programme.txt").await;
    let hits = h.eng.search("winter", 50).unwrap();
    assert_eq!(names(&hits), ["Students/Winter recital"]);
    assert!(hits[0].on_computer, "it holds a downloaded file");
    let hits = h.eng.search("programme", 50).unwrap();
    assert!(hits[0].on_computer);
    assert_eq!(hits[0].size, Some(24));
    // The limit is kept.
    assert_eq!(h.eng.search("recital", 2).unwrap().len(), 2);
}

#[tokio::test]
async fn a_search_makes_no_cloud_call() {
    let h = recital_drive().await;
    let before = h.mock.calls().len();
    for q in ["recital", "e", "ÉLAN", "nothing like this"] {
        h.eng.search(q, 50).unwrap();
    }
    assert_eq!(h.mock.calls().len(), before, "{:?}", &h.mock.calls()[before..]);
}

#[tokio::test]
async fn a_renamed_item_is_found_by_its_new_name() {
    let h = recital_drive().await;
    h.eng
        .db
        .move_subtree(h.d.id, &rp("Recital 2027"), &rp("Concert 2027"))
        .unwrap();
    let hits = names(&h.eng.search("concert", 50).unwrap());
    assert_eq!(hits, ["Concert 2027"]);
    let hits = names(&h.eng.search("spring", 50).unwrap());
    assert_eq!(hits, ["Concert 2027/Spring recital, full.mp4"]);
}

/// Show in folder on a search result in a folder never opened: the
/// placeholders along its path are made, and nothing is downloaded.
#[tokio::test]
async fn show_in_folder_places_the_item_without_downloading_it() {
    let h = recital_drive().await;
    let before = h.mock.calls().len();
    let p = h
        .eng
        .place(h.d.id, &rp("Recital 2027/Spring recital, full.mp4"))
        .unwrap();
    assert_eq!(
        p,
        h.stub.content_path(&h.d, &rp("Recital 2027/Spring recital, full.mp4"))
    );
    assert_eq!(
        h.status("Recital 2027/Spring recital, full.mp4"),
        LocalStatus::Placeholder
    );
    assert_eq!(h.mock.calls().len(), before, "no cloud call");
    // A folder is placed as a folder.
    let p = h.eng.place(h.d.id, &rp("Students/Winter recital")).unwrap();
    assert!(p.is_dir());
    // Only items the index has.
    assert!(h.eng.place(h.d.id, &rp("Students/not there.txt")).is_err());
}

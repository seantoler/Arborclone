#![cfg(windows)]
//! The wizard's Folder step says how much room the chosen drive has
//! (UI batch 2): from the nearest folder that exists.

#[test]
fn free_space_is_read_from_the_nearest_folder_that_exists() {
    let tmp = arborclone_testdir::tempdir().unwrap();
    let here = arborclone_app::disk::free_bytes(tmp.path()).expect("free space of a folder");
    assert!(here > 0);
    let later = tmp.path().join("not").join("made").join("yet");
    let there = arborclone_app::disk::free_bytes(&later).expect("from the folder that exists");
    // The same drive; other programs may write meanwhile.
    assert!(there.abs_diff(here) < 1 << 30, "{here} {there}");
    assert_eq!(arborclone_app::disk::free_bytes(std::path::Path::new("")), None);
}

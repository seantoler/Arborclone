//! All activity (SERVICE-BATCH 2.4): each row with its size and whether it
//! is a folder; the service filters by drive and kind, and gives each
//! drive's latest files.

mod common;
use common::*;

use arborclone_core::db::ActivityQuery;

#[tokio::test]
async fn rows_carry_their_size_and_the_service_filters_them() {
    let h = harness().await;
    h.sync().await;
    h.write_local("notes.txt", b"twelve bytes");
    std::fs::create_dir_all(h.local("Photos")).unwrap();
    h.write_local("Photos/a.jpg", &[7u8; 3000]);
    h.sync().await;
    let all = h.eng.db.activity(200).unwrap();
    let row = |path: &str, kind: &str| {
        all.iter()
            .find(|a| a.path.as_deref() == Some(path) && a.kind == kind)
            .unwrap_or_else(|| panic!("no {kind} row for {path}: {all:#?}"))
            .clone()
    };
    let notes = row("notes.txt", "upload");
    assert_eq!((notes.size, notes.is_dir), (Some(12), false));
    assert_eq!(row("Photos/a.jpg", "upload").size, Some(3000));

    // By kind, and by drive.
    let uploads = h
        .eng
        .db
        .activity_query(&ActivityQuery {
            kinds: Some(vec!["upload".into()]),
            limit: 200,
            ..Default::default()
        })
        .unwrap();
    assert!(!uploads.is_empty() && uploads.iter().all(|a| a.kind == "upload"));
    let other_drive = h
        .eng
        .db
        .activity_query(&ActivityQuery {
            drive_id: Some(h.d.id + 100),
            limit: 200,
            ..Default::default()
        })
        .unwrap();
    assert!(other_drive.is_empty());
    let mine = h
        .eng
        .db
        .activity_query(&ActivityQuery {
            drive_id: Some(h.d.id),
            limit: 200,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(mine.len(), all.iter().filter(|a| a.drive_id == Some(h.d.id)).count());

    // Each drive's latest files: folders left out, newest first.
    for i in 0..5 {
        h.eng
            .db
            .log_activity(Some(h.d.id + 1), None, "download", &format!("other {i}"), false);
    }
    let latest = h
        .eng
        .db
        .activity_query(&ActivityQuery {
            per_drive: Some(3),
            files_only: true,
            limit: 200,
            ..Default::default()
        })
        .unwrap();
    let of = |d: i64| latest.iter().filter(|a| a.drive_id == Some(d)).collect::<Vec<_>>();
    assert_eq!(of(h.d.id).len(), 3);
    assert!(of(h.d.id).iter().all(|a| !a.is_dir));
    assert_eq!(
        of(h.d.id + 1).iter().map(|a| a.message.as_str()).collect::<Vec<_>>(),
        ["other 4", "other 3", "other 2"]
    );
}

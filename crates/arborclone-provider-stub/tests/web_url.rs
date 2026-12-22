//! Open on the web (SERVICE-BATCH.md 1.1): the address for each service and
//! mode, built from one table and the folder's ID only; the one cloud call
//! is the listing that gives the folder's ID, made once.

mod common;
use common::*;

use serde_json::{json, Map, Value};

fn settings(v: Value) -> Map<String, Value> {
    v.as_object().unwrap().clone()
}

#[tokio::test]
async fn the_address_for_each_service_and_mode() {
    let h = harness().await;
    let m = &h.mock;
    // A store for each made-up service, with a folder in it.
    for (name, kind, extra) in [
        ("g", "drive", json!({})),
        (
            "od",
            "onedrive",
            json!({"drive_id": "a5b84c99c87c9e84", "drive_type": "personal"}),
        ),
        (
            "odb",
            "onedrive",
            json!({"drive_id": "b!xyz", "drive_type": "business"}),
        ),
        ("dr", "drime", json!({})),
        ("bx", "box", json!({})),
        ("pc", "pcloud", json!({})),
    ] {
        let mut s = settings(extra);
        s.insert("type".into(), json!(kind));
        m.add_remote_typed(name, s);
        m.put(&format!("{name}:"), "Work/Trip/a.txt", b"a");
    }
    m.add_remote_with("al", settings(json!({"type": "alias", "remote": "g:Work"})));
    let whole = |r: &str| {
        let eng = h.eng.clone();
        let r = r.to_string();
        async move {
            let d = eng.connect_remote(&r, Some(&format!("{r} whole"))).await.unwrap();
            let u = eng.web_url(d.id).await.unwrap();
            eng.remove_drive(d.id, false).await.unwrap();
            u
        }
    };
    assert_eq!(
        whole("g").await.as_deref(),
        Some("https://drive.google.com/drive/my-drive")
    );
    assert_eq!(whole("od").await.as_deref(), Some("https://onedrive.live.com/"));
    assert_eq!(whole("odb").await, None, "OneDrive for work or school: no fixed page");
    assert_eq!(whole("dr").await.as_deref(), Some("https://app.drime.cloud/drive"));
    assert_eq!(whole("bx").await.as_deref(), Some("https://app.box.com/folder/0"));
    assert_eq!(whole("pc").await.as_deref(), Some("https://my.pcloud.com/"));

    let folder = |r: &str| {
        let eng = h.eng.clone();
        let r = r.to_string();
        async move {
            let d = eng
                .connect_folder(&r, "Work/Trip", Some(&format!("{r} folder")))
                .await
                .unwrap();
            let u = eng.web_url(d.id).await.unwrap();
            eng.remove_drive(d.id, false).await.unwrap();
            u
        }
    };
    let gid = m.dir_id_of("g:", "Work/Trip").unwrap();
    assert_eq!(
        folder("g").await,
        Some(format!("https://drive.google.com/drive/folders/{gid}"))
    );
    let oid = m.dir_id_of("od:", "Work/Trip").unwrap();
    assert_eq!(
        folder("od").await,
        Some(format!("https://onedrive.live.com?cid=a5b84c99c87c9e84&id={oid}"))
    );
    let bid = m.dir_id_of("bx:", "Work/Trip").unwrap();
    assert_eq!(folder("bx").await, Some(format!("https://app.box.com/folder/{bid}")));
    // Drime gives no address for a folder (checked 21 Dec): its drive page.
    assert_eq!(folder("dr").await.as_deref(), Some("https://app.drime.cloud/drive"));
    assert_eq!(folder("pc").await, None, "no known folder page");
    // Through an alias: the folder it names, in the service underneath.
    let wid = m.dir_id_of("g:", "Work").unwrap();
    let d = h.eng.connect_remote("al", Some("Aliased")).await.unwrap();
    assert_eq!(
        h.eng.web_url(d.id).await.unwrap(),
        Some(format!("https://drive.google.com/drive/folders/{wid}"))
    );
}

#[tokio::test]
async fn the_folder_id_is_asked_once_and_nothing_else_reaches_the_cloud() {
    let h = harness().await;
    let mut s = Map::new();
    s.insert("type".into(), json!("drive"));
    h.mock.add_remote_typed("g", s);
    h.mock.put("g:", "Work/a.txt", b"a");
    let d = h.eng.connect_folder("g", "Work", Some("Work")).await.unwrap();
    let before = h.mock.calls();
    let first = h.eng.web_url(d.id).await.unwrap();
    let second = h.eng.web_url(d.id).await.unwrap();
    assert!(first.is_some());
    assert_eq!(first, second);
    let made: Vec<String> = h.mock.calls()[before.len()..]
        .iter()
        .filter(|c| !c.starts_with("config/"))
        .cloned()
        .collect();
    assert_eq!(made, ["operations/list"], "one listing, once");
    // Known without asking: in the drive list's answer.
    assert_eq!(h.eng.web_url_known(d.id).unwrap(), first);
}

//! The UI layer end to end (PLAN.md §10 Phase 5): the exact calls the
//! windows make (`Client::ui_call`, `Client::add_drive`), against a real
//! daemon and rclone. Covers the wizard's data flow and the Trash window's
//! restore and empty.

mod common;

use common::*;
use serde_json::json;

/// What the wizard does for an "Other" service: read the form, suggest a
/// name, add the drive with the filled-in settings, rename it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn wizard_flow_adds_a_drive_from_a_generated_form() {
    let d = daemon().await;
    let c = &d.client;
    let services = c.ui_call("drive.services", json!({})).await.unwrap();
    let types: Vec<&str> = services
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|s| s["type"].as_str())
        .collect();
    assert!(types.contains(&"drive") && types.contains(&"dropbox"));
    // Wrappers and the local disk are advanced mode only (§6.4).
    for t in ["alias", "crypt", "union", "local"] {
        assert!(!types.contains(&t), "{t} offered by default");
    }
    let adv = c.ui_call("drive.services", json!({"advanced": true})).await.unwrap();
    assert!(adv.as_array().unwrap().iter().any(|s| s["type"] == "alias"));
    let form = c
        .ui_call("drive.service_options", json!({"type": "alias"}))
        .await
        .unwrap();
    assert_eq!(form["auth"], "form");
    let remote = form["options"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["name"] == "remote")
        .expect("the alias form asks where the files are");
    assert_eq!(remote["required"], true);
    assert_eq!(remote["advanced"], false);
    // The three featured services sign in the right way.
    for (t, auth) in [("drive", "browser"), ("onedrive", "browser"), ("drime", "token")] {
        let f = c.ui_call("drive.service_options", json!({"type": t})).await.unwrap();
        assert_eq!(f["auth"], auth, "{t}");
        // Hard-delete options are never offered (D-008).
        assert!(!f["options"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["name"] == "hard_delete"));
    }
    let name = c.ui_call("drive.suggest_name", json!({"type": "alias"})).await.unwrap()["name"]
        .as_str()
        .unwrap()
        .to_string();
    let mut opened = Vec::new();
    let added = c
        .add_drive(
            json!({"type": "alias", "name": name, "params": {"remote": d.cloud().display().to_string()}}),
            &mut |u| opened.push(u),
        )
        .await
        .unwrap();
    assert!(opened.is_empty(), "no browser for a form service");
    let id = added["id"].as_i64().unwrap();
    let renamed = c
        .ui_call("drive.rename", json!({"drive_id": id, "new_name": "My Files"}))
        .await
        .unwrap();
    assert_eq!(renamed["name"], "My Files");
    let drives = c.ui_call("drive.list", json!({})).await.unwrap();
    let dr = drives
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["id"] == id)
        .unwrap()
        .clone();
    assert!(std::path::Path::new(dr["folder"].as_str().unwrap()).is_dir());
    // The next suggestion does not clash.
    let again = c.ui_call("drive.suggest_name", json!({"type": "alias"})).await.unwrap();
    assert_eq!(again["name"], name, "the first name is free again after the rename");
}

/// T2 of the 7 Dec retest: the Trash window could restore selected items
/// but delete from the cloud only everything at once. "Delete selected
/// from the cloud" deletes the chosen entries and leaves the others in
/// Arborclone's Trash, and what it asks to confirm counts only those.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn deleting_selected_trash_items_leaves_the_others() {
    let d = daemon().await;
    let c = &d.client;
    for (n, data) in [("a.txt", &b"aaaa"[..]), ("b.txt", b"bb"), ("c.txt", b"c")] {
        std::fs::write(d.cloud().join(n), data).unwrap();
    }
    let added = c
        .add_drive(
            json!({"type": "alias", "name": "Cloud", "params": {"remote": d.cloud().display().to_string()}}),
            &mut |_| {},
        )
        .await
        .unwrap();
    let folder = std::path::PathBuf::from(added["folder"].as_str().unwrap());
    c.ui_call("sync", json!({})).await.unwrap();
    for n in ["a.txt", "b.txt", "c.txt"] {
        std::fs::remove_file(folder.join(format!("{n}{}", arborclone_provider_stub_ext()))).unwrap();
    }
    wait_for("three trash entries", 20, || async {
        c.ui_call("trash.list", json!({}))
            .await
            .unwrap()
            .as_array()
            .unwrap()
            .len()
            == 3
    })
    .await;
    let list = c.ui_call("trash.list", json!({})).await.unwrap();
    let id_of = |n: &str| {
        list.as_array().unwrap().iter().find(|t| t["path"] == n).unwrap()["id"]
            .as_i64()
            .unwrap()
    };
    // Unconfirmed: nothing happens, and the question counts the selection.
    let asked = c
        .ui_call("trash.empty", json!({"ids": [id_of("b.txt")]}))
        .await
        .unwrap_err()
        .to_string();
    assert!(asked.contains("1 item(s), 2 bytes"), "{asked}");
    assert!(d.cloud().join("b.txt").exists());

    let r = c
        .ui_call("trash.empty", json!({"confirm": true, "ids": [id_of("b.txt")]}))
        .await
        .unwrap();
    assert_eq!(r["emptied"]["count"], 1, "{r}");
    assert_eq!(r["deleted"], 1, "{r}");
    assert_eq!(r["left"]["count"], 2, "{r}");
    assert!(
        !d.cloud().join("b.txt").exists(),
        "the selected one is deleted from the cloud"
    );
    assert!(
        d.cloud().join("a.txt").exists() && d.cloud().join("c.txt").exists(),
        "the others are still in the cloud"
    );
    let left = c.ui_call("trash.list", json!({})).await.unwrap();
    let mut names: Vec<_> = left
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["path"].as_str().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, ["a.txt", "c.txt"], "and still in Arborclone's Trash");
    // An empty selection is not "everything".
    assert!(c
        .ui_call("trash.empty", json!({"confirm": true, "ids": []}))
        .await
        .is_err());
    assert!(d.cloud().join("a.txt").exists());
    // An entry that is no longer in the Trash is not deleted by its old ID.
    c.ui_call("trash.restore", json!({"id": id_of("a.txt")})).await.unwrap();
    let r = c
        .ui_call("trash.empty", json!({"confirm": true, "ids": [id_of("a.txt")]}))
        .await;
    assert!(r.is_err(), "{r:?}");
    assert!(d.cloud().join("a.txt").exists());
}

/// "Delete from the cloud" of one item that changed in the cloud since it
/// was deleted here (D-114): the new contents stay in the cloud, the file is
/// back in the folder, and the answer says that nothing was deleted.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn one_trash_item_that_changed_in_the_cloud_is_put_back() {
    let d = daemon().await;
    let c = &d.client;
    for n in ["a.txt", "b.txt", "c.txt"] {
        std::fs::write(d.cloud().join(n), n).unwrap();
    }
    let added = c
        .add_drive(
            json!({"type": "alias", "name": "Cloud", "params": {"remote": d.cloud().display().to_string()}}),
            &mut |_| {},
        )
        .await
        .unwrap();
    let folder = std::path::PathBuf::from(added["folder"].as_str().unwrap());
    c.ui_call("sync", json!({})).await.unwrap();
    let here = |n: &str| folder.join(format!("{n}{}", arborclone_provider_stub_ext()));
    for n in ["a.txt", "b.txt", "c.txt"] {
        std::fs::remove_file(here(n)).unwrap();
    }
    let list = || async { c.ui_call("trash.list", json!({})).await.unwrap() };
    wait_for("three trash entries", 20, || async {
        list().await.as_array().unwrap().len() == 3
    })
    .await;
    let id = list()
        .await
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["path"] == "b.txt")
        .unwrap()["id"]
        .clone();
    std::fs::write(d.cloud().join("b.txt"), "written by someone else since").unwrap();
    let r = c
        .ui_call("trash.empty", json!({"confirm": true, "ids": [id]}))
        .await
        .unwrap();
    assert_eq!(r["deleted"], 0, "{r}");
    assert_eq!(
        std::fs::read_to_string(d.cloud().join("b.txt")).unwrap(),
        "written by someone else since"
    );
    wait_for("the file is back", 20, || async { here("b.txt").exists() }).await;
    let left = list().await;
    let mut names: Vec<_> = left
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["path"].as_str().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, ["a.txt", "c.txt"], "the others still wait in the Trash");
    assert!(d.cloud().join("a.txt").exists() && d.cloud().join("c.txt").exists());
}

/// The panel's menu of a file, through the service (D-114): what it offers,
/// "Download now", "Free up space"; and paths that lead out of the drive, or
/// a drive that isn't there, are refused with nothing read or written.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_menu_of_a_file_downloads_and_frees_it_and_stays_in_the_drive() {
    let d = daemon().await;
    let c = &d.client;
    std::fs::create_dir_all(d.cloud().join("Books")).unwrap();
    std::fs::write(d.cloud().join("Books/one.txt"), "one").unwrap();
    // Beside the drive's folder in the cloud, and beside it here.
    let beside = d.cloud().parent().unwrap().join("beside.txt");
    std::fs::write(&beside, "not in the drive").unwrap();
    let added = c
        .add_drive(
            json!({"type": "alias", "name": "Cloud", "params": {"remote": d.cloud().display().to_string()}}),
            &mut |_| {},
        )
        .await
        .unwrap();
    let id = added["id"].as_i64().unwrap();
    let folder = std::path::PathBuf::from(added["folder"].as_str().unwrap());
    c.ui_call("sync", json!({})).await.unwrap();
    let at = json!({"drive_id": id, "path": "Books/one.txt"});
    let a = c.ui_call("item.actions", at.clone()).await.unwrap();
    assert_eq!(
        (&a["there"], &a["is_dir"], &a["download"], &a["free"]),
        (&json!(true), &json!(false), &json!(true), &json!(false)),
        "{a}"
    );
    let r = c.ui_call("item.download", at.clone()).await.unwrap();
    assert_eq!(r, json!({"started": true}));
    let real = folder.join("Books").join("one.txt");
    wait_for("the download", 20, || async {
        std::fs::read_to_string(&real).is_ok_and(|s| s == "one")
    })
    .await;
    let a = c.ui_call("item.actions", at.clone()).await.unwrap();
    assert_eq!((&a["download"], &a["free"]), (&json!(false), &json!(true)), "{a}");
    let r = c.ui_call("item.free", at.clone()).await.unwrap();
    assert_eq!(r, json!({"left": []}));
    assert!(!real.exists(), "cloud only again");
    let a = c.ui_call("item.actions", at).await.unwrap();
    assert_eq!((&a["download"], &a["free"]), (&json!(true), &json!(false)), "{a}");

    let up = "..\\beside.txt";
    for path in [
        "../beside.txt",
        "Books/../../beside.txt",
        up,
        "C:/Windows/win.ini",
        "/etc/passwd",
    ] {
        for m in ["item.actions", "item.download", "item.free"] {
            let r = c.ui_call(m, json!({"drive_id": id, "path": path})).await;
            let nothing = m == "item.actions" && r.as_ref().is_ok_and(|a| a["there"] == false);
            assert!(r.is_err() || nothing, "{m} {path}: {r:?}");
        }
    }
    for m in ["item.actions", "item.download", "item.free"] {
        let r = c
            .ui_call(m, json!({"drive_id": id + 77, "path": "Books/one.txt"}))
            .await;
        assert!(r.is_err(), "{m}: {r:?}");
    }
    let none = c.ui_call("trash.web_url", json!({"id": 4711})).await.unwrap();
    assert_eq!(none["url"], json!(null), "not in the Trash: no page");
    assert_eq!(std::fs::read_to_string(&beside).unwrap(), "not in the drive");
    assert_eq!(std::fs::read_to_string(d.cloud().join("Books/one.txt")).unwrap(), "one");
    assert!(!real.exists());
}

/// Trash window: a local delete waits in the trash with the cloud copy
/// intact; Restore brings it back; Empty deletes it from the cloud.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn trash_restore_and_empty_from_the_ui_layer() {
    let d = daemon().await;
    let c = &d.client;
    std::fs::write(d.cloud().join("keep.txt"), b"keep").unwrap();
    std::fs::write(d.cloud().join("old.txt"), b"old").unwrap();
    let added = c
        .add_drive(
            json!({"type": "alias", "name": "Cloud", "params": {"remote": d.cloud().display().to_string()}}),
            &mut |_| {},
        )
        .await
        .unwrap();
    let folder = std::path::PathBuf::from(added["folder"].as_str().unwrap());
    c.ui_call("sync", json!({})).await.unwrap();
    let stub = |n: &str| folder.join(format!("{n}{}", arborclone_provider_stub_ext()));
    assert!(stub("old.txt").exists(), "placeholder present");

    // Delete locally: into the trash, nothing sent.
    std::fs::remove_file(stub("old.txt")).unwrap();
    wait_for("trash entry", 20, || async {
        c.ui_call("trash.list", json!({}))
            .await
            .unwrap()
            .as_array()
            .unwrap()
            .len()
            == 1
    })
    .await;
    let list = c.ui_call("trash.list", json!({})).await.unwrap();
    assert_eq!(list[0]["path"], "old.txt");
    assert_eq!(list[0]["drive"], "Cloud");
    assert!(d.cloud().join("old.txt").exists());
    let st = c.ui_call("status", json!({})).await.unwrap();
    assert_eq!(st["trash"]["count"], 1);
    // The tray notifies once per new entry (item 16).
    assert_eq!(st["trash_latest"], list[0]["id"]);

    // Restore selected.
    let id = list[0]["id"].as_i64().unwrap();
    c.ui_call("trash.restore", json!({"id": id})).await.unwrap();
    wait_for("placeholder restored", 20, || async { stub("old.txt").exists() }).await;
    assert!(c
        .ui_call("trash.list", json!({}))
        .await
        .unwrap()
        .as_array()
        .unwrap()
        .is_empty());

    // Delete again and empty the trash: gone from the cloud.
    std::fs::remove_file(stub("old.txt")).unwrap();
    wait_for("trash entry again", 20, || async {
        c.ui_call("trash.list", json!({}))
            .await
            .unwrap()
            .as_array()
            .unwrap()
            .len()
            == 1
    })
    .await;
    // Without confirmation nothing happens.
    assert!(c.ui_call("trash.empty", json!({})).await.is_err());
    assert!(d.cloud().join("old.txt").exists());
    let r = c.ui_call("trash.empty", json!({"confirm": true})).await.unwrap();
    assert_eq!(r["emptied"]["count"], 1);
    assert!(!d.cloud().join("old.txt").exists());
    assert!(d.cloud().join("keep.txt").exists());
}

/// Windows can reach only the methods they need: not `shutdown`, not
/// `ops`, not `drive.add` (which goes through its own command).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn windows_cannot_call_methods_outside_the_allowlist() {
    let d = daemon().await;
    for m in ["shutdown", "ops", "drive.add", "download", "free"] {
        let e = d.client.ui_call(m, json!({})).await.unwrap_err();
        assert!(e.to_string().contains("not available"), "{m}: {e}");
    }
    assert!(arborclone_app::daemon::is_running(&d.client).await);
}

/// Settings save and apply: bandwidth limit, poll interval, ignore list.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn settings_round_trip() {
    let d = daemon().await;
    let c = &d.client;
    let s = c.ui_call("settings.get", json!({})).await.unwrap();
    assert_eq!(s["bandwidth_limit"], "off");
    assert_eq!(s["poll_minutes"], 5);
    let s = c
        .ui_call(
            "settings.set",
            json!({"bandwidth_limit": "2M", "poll_minutes": 15, "ignore": ["*.bak", " ", "build/"]}),
        )
        .await
        .unwrap();
    assert_eq!(s["bandwidth_limit"], "2M");
    assert_eq!(s["poll_minutes"], 15);
    assert_eq!(s["ignore"], json!(["*.bak", "build/"]));
    let s = c.ui_call("settings.set", json!({"bandwidth_limit": ""})).await.unwrap();
    assert_eq!(s["bandwidth_limit"], "off");
}

/// UI batch 2: the app's own settings (appearance, the Empty Trash
/// question, notification choices, the Settings window's size) live in the
/// service with the others, so every window and a reinstall that keeps the
/// settings see the same values.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_apps_own_settings_are_kept_in_the_service() {
    let d = daemon().await;
    let c = &d.client;
    let s = c.ui_call("settings.get", json!({})).await.unwrap();
    assert_eq!(s["ui"], json!({}), "nothing chosen yet: {s}");
    let s = c
        .ui_call(
            "settings.set",
            json!({"ui": {"appearance": "dark", "ask_before_empty": false, "settings_size": [900, 700]}}),
        )
        .await
        .unwrap();
    assert_eq!(
        s["ui"],
        json!({"appearance": "dark", "ask_before_empty": false, "settings_size": [900, 700]})
    );
    // One key at a time keeps the others; null takes a choice away.
    let s = c
        .ui_call(
            "settings.set",
            json!({"ui": {"appearance": "light", "settings_size": null}}),
        )
        .await
        .unwrap();
    assert_eq!(s["ui"], json!({"appearance": "light", "ask_before_empty": false}));
    // The other settings are untouched.
    assert_eq!(s["poll_minutes"], 5);
    // Only plain names, and nothing large.
    for bad in [
        json!({"ui": {"Bad Name": 1}}),
        json!({"ui": {"big": "x".repeat(5000)}}),
        json!({"ui": "not an object"}),
    ] {
        assert!(c.ui_call("settings.set", bad.clone()).await.is_err(), "{bad} was taken");
    }
    // Kept in the service's database, with its other settings.
    let again = d.client.ui_call("settings.get", json!({})).await.unwrap();
    assert_eq!(again["ui"]["appearance"], "light");
    let stored = d
        .daemon
        .engine
        .db
        .setting("ui")
        .unwrap()
        .expect("stored in the database");
    assert!(stored.contains("light"), "{stored}");
}

/// UI batch 2: the search list leaves out services that cannot hold a
/// synced folder (read-only or not a file store, D-050's audit), even in
/// advanced mode, and keeps the rest.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn services_that_cannot_hold_a_synced_folder_are_not_offered() {
    let d = daemon().await;
    for advanced in [false, true] {
        let list = d
            .client
            .ui_call("drive.services", json!({"advanced": advanced}))
            .await
            .unwrap();
        let types: Vec<&str> = list
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["type"].as_str().unwrap())
            .collect();
        for gone in ["http", "doi", "archive", "google photos", "internetarchive"] {
            assert!(
                !types.contains(&gone),
                "{gone} offered (advanced {advanced}): {types:?}"
            );
        }
        for kept in ["drive", "onedrive", "drime", "s3", "koofr", "dropbox", "webdav"] {
            assert!(types.contains(&kept), "{kept} missing (advanced {advanced})");
        }
    }
}

/// UI batch 2: the Amazon S3 tile asks only what Amazon needs. Asked with
/// a provider, the form has that provider chosen and leaves out what only
/// other providers use; their examples go too.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn amazon_s3_is_offered_with_amazon_chosen() {
    let d = daemon().await;
    let f = d
        .client
        .ui_call("drive.service_options", json!({"type": "s3", "provider": "AWS"}))
        .await
        .unwrap();
    assert_eq!(f["preset"], json!({"provider": "AWS"}), "{f}");
    let names: Vec<&str> = f["options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["name"].as_str().unwrap())
        .collect();
    assert!(
        !names.contains(&"provider"),
        "the provider is chosen already: {names:?}"
    );
    for want in ["access_key_id", "secret_access_key", "region"] {
        assert!(names.contains(&want), "{want} missing: {names:?}");
    }
    assert!(!names.contains(&"ibm_api_key"), "IBM's own option is shown for Amazon");
    let region = f["options"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["name"] == "region")
        .unwrap();
    let values: Vec<&str> = region["examples"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["value"].as_str().unwrap())
        .collect();
    assert!(
        values.contains(&"us-east-1") && values.contains(&"eu-west-1"),
        "{values:?}"
    );
    assert!(
        !values.contains(&"nl-ams"),
        "another provider's region is offered: {values:?}"
    );
    // Without a provider, the form is as before: the provider is asked.
    let all = d
        .client
        .ui_call("drive.service_options", json!({"type": "s3"}))
        .await
        .unwrap();
    assert!(all["preset"].is_null());
    assert!(all["options"]
        .as_array()
        .unwrap()
        .iter()
        .any(|o| o["name"] == "provider"));
    // An unknown provider is refused.
    assert!(d
        .client
        .ui_call("drive.service_options", json!({"type": "s3", "provider": "Nobody"}))
        .await
        .is_err());
}

fn arborclone_provider_stub_ext() -> &'static str {
    ".sclstub"
}

/// Daemon lifecycle: the app starts its service (`Arborclone --service`)
/// when none answers, and Quit stops it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_app_starts_its_service_and_quit_stops_it() {
    let tmp = arborclone_testdir::tempdir().unwrap();
    std::fs::write(tmp.path().join("rclone.conf"), "").unwrap();
    let socket = if cfg!(windows) {
        format!(r"\\.\pipe\arborclone-app-lifecycle-{}", std::process::id())
    } else {
        tmp.path().join("d.sock").display().to_string()
    };
    let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_Arborclone"));
    cmd.arg("--service")
        .env("ARBORCLONE_SOCKET", &socket)
        .env("ARBORCLONE_STATE_DIR", tmp.path().join("state"))
        .env("ARBORCLONE_ROOT", tmp.path().join("root"))
        .env("ARBORCLONE_RCLONE_CONFIG", tmp.path().join("rclone.conf"))
        .env("RCLONE_CONFIG", tmp.path().join("rclone.conf"))
        .env("ARBORCLONE_RCLONE", arborclone_rclone::locate::find_rclone().unwrap())
        .env("ARBORCLONE_PROVIDER", "stub");
    let c = arborclone_app::Client::new(socket);
    assert!(!arborclone_app::daemon::is_running(&c).await);
    let logs = tmp.path().join("state").join("logs");
    let started = arborclone_app::daemon::ensure_running_with(&c, cmd, &logs).await;
    assert!(
        started.as_ref().map(|s| *s).unwrap_or(false),
        "started it: {started:?}
{}",
        std::fs::read_to_string(logs.join("daemon.log")).unwrap_or_default()
    );
    let st = c.call("status", json!({})).await.unwrap();
    assert_eq!(st["app"], arborclone_core::APP_NAME);
    // Already running: used as is.
    let again = std::process::Command::new("does-not-exist");
    assert!(!arborclone_app::daemon::ensure_running_with(&c, again, &logs)
        .await
        .unwrap());
    arborclone_app::daemon::stop(&c).await;
    wait_for("service stopped", 20, || async {
        !arborclone_app::daemon::is_running(&c).await
    })
    .await;
}

/// The wizard's "Just one folder" flow (D-034), call for call: sign in,
/// browse the cloud's folders, check the choice, connect it; then a second
/// folder with the same account, no new sign-in; overlaps refused.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn wizard_connects_one_folder_and_reuses_the_account() {
    let d = daemon().await;
    let c = &d.client;
    for (p, data) in [
        ("Work/Projects/inside.txt", "in"),
        ("Work/Other/o.txt", "o"),
        ("Work/secret.txt", "s"),
    ] {
        let f = d.cloud().join(p);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, data).unwrap();
    }
    let params = json!({"type": "alias", "params": {"remote": d.cloud().display().to_string()}});
    let account = c.sign_in(params, &mut |_| {}).await.unwrap()["remote"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(c
        .ui_call("drive.list", json!({}))
        .await
        .unwrap()
        .as_array()
        .unwrap()
        .is_empty());
    let top = c
        .ui_call("drive.folders", json!({"remote": account, "path": ""}))
        .await
        .unwrap();
    assert_eq!(top["folders"], json!(["Work"]));
    let work = c
        .ui_call("drive.folders", json!({"remote": account, "path": "Work"}))
        .await
        .unwrap();
    assert_eq!(work["folders"], json!(["Other", "Projects"]));
    let chosen = c
        .ui_call(
            "drive.check_folder",
            json!({"remote": account, "root_path": "Work/Projects"}),
        )
        .await
        .unwrap();
    assert_eq!(chosen["suggested_name"], "Projects");
    let added = c
        .ui_call(
            "drive.connect",
            json!({"remote": account, "root_path": "Work/Projects", "name": "Projects"}),
        )
        .await
        .unwrap();
    let folder = std::path::PathBuf::from(added["folder"].as_str().unwrap());
    c.ui_call("sync", json!({})).await.unwrap();
    assert!(folder
        .join(format!("inside.txt{}", arborclone_provider_stub_ext()))
        .exists());
    assert!(!folder
        .join(format!("secret.txt{}", arborclone_provider_stub_ext()))
        .exists());

    // Same account again: listed, and a second folder needs no sign-in.
    let accounts = c.ui_call("drive.accounts", json!({"type": "alias"})).await.unwrap();
    assert_eq!(accounts, json!([{"remote": account, "drives": ["Projects"]}]));
    let err = c
        .ui_call("drive.check_folder", json!({"remote": account, "root_path": "Work"}))
        .await
        .unwrap_err()
        .to_string();
    assert!(err.contains("already syncs"), "{err}");
    c.ui_call(
        "drive.connect",
        json!({"remote": account, "root_path": "Work/Other", "name": "Other"}),
    )
    .await
    .unwrap();
    let drives = c.ui_call("drive.list", json!({})).await.unwrap();
    let folders: Vec<_> = drives
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["cloud_folder"].clone())
        .collect();
    assert_eq!(folders, vec![json!("Work/Projects"), json!("Work/Other")]);
    let conf = std::fs::read_to_string(d.tmp.path().join("rclone.conf")).unwrap();
    assert_eq!(conf.matches("type = alias").count(), 1, "{conf}");
}

/// `Arborclone --uninstall` (what the Windows uninstaller runs, D-036): it
/// stops the service, keeps every file with content, keeps Arborclone's own
/// state unless `--delete-data` is given (the uninstaller's box; finding 1
/// of the 4 Dec retest, D-044), always keeps the Recovered folder, leaves
/// the rclone config and the cloud exactly as they were, and works without
/// rclone at all.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn uninstall_mode_stops_the_service_and_keeps_files_and_sign_ins() {
    let tmp = arborclone_testdir::tempdir().unwrap();
    let cloud = tmp.path().join("cloud");
    std::fs::create_dir_all(cloud.join("docs")).unwrap();
    std::fs::write(cloud.join("docs/a.txt"), b"downloaded").unwrap();
    std::fs::write(cloud.join("b.txt"), b"cloud only").unwrap();
    std::fs::write(tmp.path().join("rclone.conf"), "").unwrap();
    let socket = format!(r"\\.\pipe\arborclone-app-uninstall-{}", std::process::id());
    let state = tmp.path().join("state");
    let root = tmp.path().join("root");
    let env = |cmd: &mut std::process::Command| {
        cmd.env("ARBORCLONE_SOCKET", &socket)
            .env("ARBORCLONE_STATE_DIR", &state)
            .env("ARBORCLONE_ROOT", &root)
            .env("ARBORCLONE_RCLONE_CONFIG", tmp.path().join("rclone.conf"))
            .env("RCLONE_CONFIG", tmp.path().join("rclone.conf"))
            .env("ARBORCLONE_PROVIDER", "stub")
            .env(
                "ARBORCLONE_SYNC_ROOT_ACCOUNT",
                format!("test-uninstall-{}", std::process::id()),
            );
    };
    let mut svc = std::process::Command::new(env!("CARGO_BIN_EXE_Arborclone"));
    svc.arg("--service")
        .env("ARBORCLONE_RCLONE", arborclone_rclone::locate::find_rclone().unwrap());
    env(&mut svc);
    let c = arborclone_app::Client::new(socket.clone());
    if let Err(e) = arborclone_app::daemon::ensure_running_with(&c, svc, &state.join("logs")).await {
        panic!(
            "{e:#}
{}",
            std::fs::read_to_string(state.join("logs/daemon.log")).unwrap_or_default()
        );
    }
    let added = c
        .add_drive(
            json!({"type": "alias", "name": "Cloud", "params": {"remote": cloud.display().to_string()}}),
            &mut |_| {},
        )
        .await
        .unwrap();
    let folder = std::path::PathBuf::from(added["folder"].as_str().unwrap());
    c.call("sync", json!({})).await.unwrap();
    c.call("open", json!({"drive": "Cloud", "path": "docs/a.txt"}))
        .await
        .unwrap();
    assert_eq!(std::fs::read(folder.join("docs/a.txt")).unwrap(), b"downloaded");
    std::fs::create_dir_all(state.join("Recovered")).unwrap();
    std::fs::write(state.join("Recovered/kept.txt"), b"recovered").unwrap();
    let conf_before = std::fs::read(tmp.path().join("rclone.conf")).unwrap();
    assert!(!conf_before.is_empty());

    let mut un = std::process::Command::new(env!("CARGO_BIN_EXE_Arborclone"));
    un.arg("--uninstall")
        // No rclone needed: uninstalling never talks to a cloud.
        .env("ARBORCLONE_RCLONE", tmp.path().join("no-rclone.exe"));
    env(&mut un);
    let out = un.output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let log = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(log.contains("service_stopped: true"), "{log}");
    assert!(!arborclone_app::daemon::is_running(&c).await);
    assert!(state.join("state.db").exists(), "Arborclone's state is kept: {log}");
    assert_eq!(std::fs::read(state.join("Recovered/kept.txt")).unwrap(), b"recovered");
    // The box ticked: Arborclone's state goes, Recovered stays.
    let mut un = std::process::Command::new(env!("CARGO_BIN_EXE_Arborclone"));
    un.args(["--uninstall", "--delete-data"])
        .env("ARBORCLONE_RCLONE", tmp.path().join("no-rclone.exe"));
    env(&mut un);
    let out = un.output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let log = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(!state.join("state.db").exists(), "Arborclone's state is gone: {log}");
    assert_eq!(std::fs::read(state.join("Recovered/kept.txt")).unwrap(), b"recovered");
    assert_eq!(
        std::fs::read(folder.join("docs/a.txt")).unwrap(),
        b"downloaded",
        "downloaded file kept"
    );
    assert_eq!(
        std::fs::read(tmp.path().join("rclone.conf")).unwrap(),
        conf_before,
        "sign-ins kept"
    );
    assert_eq!(std::fs::read(cloud.join("b.txt")).unwrap(), b"cloud only");
    assert_eq!(std::fs::read(cloud.join("docs/a.txt")).unwrap(), b"downloaded");
    assert_eq!(
        std::fs::read_dir(&cloud).unwrap().count(),
        2,
        "nothing added in the cloud"
    );
}

/// Bug 1 of the alpha.1 trial: a drive limited to one folder, disconnected
/// and connected again from its tray entry, came back as the whole cloud.
/// Its folder limit must survive, and must never widen silently.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn connect_again_keeps_the_drives_folder() {
    let d = daemon().await;
    let c = &d.client;
    for (p, data) in [("_synclone-test/in.txt", "in"), ("outside.txt", "out")] {
        let f = d.cloud().join(p);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, data).unwrap();
    }
    let params = json!({"type": "alias", "params": {"remote": d.cloud().display().to_string()}});
    let account = c.sign_in(params, &mut |_| {}).await.unwrap()["remote"]
        .as_str()
        .unwrap()
        .to_string();
    let added = c
        .ui_call(
            "drive.connect",
            json!({"remote": account, "root_path": "_synclone-test", "name": "OneDrive_synclone-test"}),
        )
        .await
        .unwrap();
    let id = added["id"].as_i64().unwrap();
    c.ui_call("drive.remove", json!({"drive_id": id})).await.unwrap();
    // The tray's "Connect again".
    arborclone_app::tray::connect_again(c, id).await.unwrap();
    let drives = c.ui_call("drive.list", json!({})).await.unwrap();
    let drives = drives.as_array().unwrap();
    assert_eq!(drives.len(), 1, "no second drive: {drives:?}");
    assert_eq!(drives[0]["id"], id);
    assert_eq!(drives[0]["state"], "connected");
    assert_eq!(drives[0]["cloud_folder"], "_synclone-test");
    // Again, after another disconnect: still the same drive and folder.
    c.ui_call("drive.remove", json!({"drive_id": id})).await.unwrap();
    arborclone_app::tray::connect_again(c, id).await.unwrap();
    let drives = c.ui_call("drive.list", json!({})).await.unwrap();
    assert_eq!(drives.as_array().unwrap().len(), 1, "{drives}");
    assert_eq!(drives[0]["cloud_folder"], "_synclone-test");
    assert_eq!(drives[0]["state"], "connected");
    c.ui_call("sync", json!({})).await.unwrap();
    let folder = std::path::PathBuf::from(drives[0]["folder"].as_str().unwrap());
    assert!(!folder
        .join(format!("outside.txt{}", arborclone_provider_stub_ext()))
        .exists());
}

/// Bug 8 of the alpha.1 trial: the Trash window's delete button seemed to
/// need two presses. One suspicion was that "Empty trash" answered before
/// the work was done; it does not (the cause was the window, see
/// webdriver.rs). This keeps it that way: when it answers, the trash is
/// empty and the files are gone from the cloud.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn emptying_the_trash_is_done_when_it_answers() {
    let d = daemon().await;
    let c = &d.client;
    for i in 0..8 {
        std::fs::write(d.cloud().join(format!("old{i}.txt")), b"old").unwrap();
    }
    let added = c
        .add_drive(
            json!({"type": "alias", "name": "Cloud", "params": {"remote": d.cloud().display().to_string()}}),
            &mut |_| {},
        )
        .await
        .unwrap();
    let folder = std::path::PathBuf::from(added["folder"].as_str().unwrap());
    c.ui_call("sync", json!({})).await.unwrap();
    for i in 0..8 {
        std::fs::remove_file(folder.join(format!("old{i}.txt{}", arborclone_provider_stub_ext()))).unwrap();
    }
    wait_for("trash entries", 60, || async {
        c.ui_call("trash.list", json!({}))
            .await
            .unwrap()
            .as_array()
            .unwrap()
            .len()
            == 8
    })
    .await;
    let r = c.ui_call("trash.empty", json!({"confirm": true})).await.unwrap();
    assert_eq!(r["emptied"]["count"], 8);
    let left = c.ui_call("trash.list", json!({})).await.unwrap();
    assert_eq!(
        left.as_array().unwrap().len(),
        0,
        "still listed when it answered: {left}\n{r}"
    );
    let in_cloud: Vec<_> = std::fs::read_dir(d.cloud())
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert!(in_cloud.is_empty(), "still in the cloud: {in_cloud:?}");
}

/// Bug 9 of the alpha.1 trial: the tray said "Attention needed" and gave
/// no way to find out why. The attention window lists each reason in
/// plain words, and a failed step can be tried again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn attention_needed_explains_itself() {
    let d = daemon().await;
    let c = &d.client;
    std::fs::write(d.cloud().join("notes.txt"), b"v1").unwrap();
    let added = c
        .add_drive(
            json!({"type": "alias", "name": "Cloud", "params": {"remote": d.cloud().display().to_string()}}),
            &mut |_| {},
        )
        .await
        .unwrap();
    let id = added["id"].as_i64().unwrap();
    c.ui_call("sync", json!({})).await.unwrap();
    assert_eq!(c.ui_call("status", json!({})).await.unwrap()["state"], "Up to date");
    assert!(c.ui_call("attention", json!({})).await.unwrap()["items"]
        .as_array()
        .unwrap()
        .is_empty());
    // A step that failed for good.
    let db = &d.daemon.engine.db;
    let op = db
        .enqueue_op(
            "hydrate",
            id,
            &arborclone_core::RelPath::new("notes.txt").unwrap(),
            &json!({}),
            i64::MAX,
        )
        .unwrap();
    db.fail_op(op, "the service said: 503 Service Unavailable").unwrap();
    assert_eq!(
        c.ui_call("status", json!({})).await.unwrap()["state"],
        "Attention needed"
    );
    let a = c.ui_call("attention", json!({})).await.unwrap();
    let items = a["items"].as_array().unwrap();
    assert_eq!(items.len(), 1, "{a}");
    // The drive is in its own field, for the meta line (SERVICE-BATCH 2.3).
    assert_eq!(items[0]["title"], "Could not download \u{201c}notes.txt\u{201d}");
    assert_eq!(items[0]["drive"], "Cloud");
    assert!(items[0]["details"].as_str().unwrap().contains("503"));
    // Dismissed from the window (D-072): hidden, and the step that keeps
    // failing still makes the tray say so.
    let r = c
        .ui_call("attention.dismiss", json!({"key": items[0]["key"]}))
        .await
        .unwrap();
    assert_eq!(r["dismissed"], 1, "{r}");
    let a = c.ui_call("attention", json!({})).await.unwrap();
    assert!(a["items"].as_array().unwrap().is_empty(), "{a}");
    assert_eq!(
        c.ui_call("status", json!({})).await.unwrap()["state"],
        "Attention needed"
    );
    assert_eq!(
        c.ui_call("attention.dismiss_all", json!({})).await.unwrap()["dismissed"],
        0
    );
    // Try again: it runs, and nothing needs attention any more.
    c.ui_call("attention.retry", json!({"id": items[0]["id"]}))
        .await
        .unwrap();
    wait_for("retried", 20, || async {
        c.ui_call("status", json!({})).await.unwrap()["state"] != "Attention needed"
    })
    .await;
    assert!(c.ui_call("attention", json!({})).await.unwrap()["items"]
        .as_array()
        .unwrap()
        .is_empty());
}

/// A service that refuses for now is waited out and is not "Attention
/// needed" (D-055); a sign-in the service calls invalid is one item in
/// What needs attention, with what the button needs (D-056).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_sign_in_that_is_gone_is_one_item_in_what_needs_attention() {
    let d = daemon().await;
    let c = &d.client;
    let added = c
        .add_drive(
            json!({"type": "alias", "name": "Cloud", "params": {"remote": d.cloud().display().to_string()}}),
            &mut |_| {},
        )
        .await
        .unwrap();
    let id = added["id"].as_i64().unwrap();
    c.ui_call("sync", json!({})).await.unwrap();
    let eng = &d.daemon.engine;

    eng.refused_for_test(id, "failed to get root: accessDenied: Access denied");
    let s = c.ui_call("status", json!({})).await.unwrap();
    assert!(s["state"].as_str().unwrap().starts_with("Waiting for "), "{s}");
    assert!(c.ui_call("attention", json!({})).await.unwrap()["items"]
        .as_array()
        .unwrap()
        .is_empty());

    eng.refused_for_test(
        id,
        "failed to get root: couldn't fetch token: invalid_grant: maybe token expired? - try refreshing with \"rclone config reconnect onedrive:\"",
    );
    assert_eq!(
        c.ui_call("status", json!({})).await.unwrap()["state"],
        "Attention needed"
    );
    let a = c.ui_call("attention", json!({})).await.unwrap();
    let items = a["items"].as_array().unwrap();
    assert_eq!(items.len(), 1, "{a}");
    assert_eq!(items[0]["kind"], "sign_in");
    assert_eq!(items[0]["drive_id"], id);
    let title = items[0]["title"].as_str().unwrap();
    assert!(title.starts_with("Sign in to ") && title.ends_with(" again"), "{title}");
    let text = items[0]["text"].as_str().unwrap();
    assert!(text.contains("Nothing has been changed or removed"), "{text}");
    for word in ["rclone", "remote", "token", "invalid_grant"] {
        assert!(
            !arborclone_core::without_app_name(&format!("{title} {text}"))
                .to_lowercase()
                .contains(word),
            "{word} in: {title} {text}"
        );
    }

    eng.forget_holds_for_test();
    assert!(c.ui_call("attention", json!({})).await.unwrap()["items"]
        .as_array()
        .unwrap()
        .is_empty());
}

/// Retest item 8 (1 Dec): on first run, before any cloud is added, the
/// Arborclone folder can be put elsewhere; afterwards it cannot. The choice
/// is written to the state folder, where the restarted service reads it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_arborclone_folder_is_chosen_on_first_run_only() {
    let d = daemon().await;
    let c = &d.client;
    let s = c.ui_call("settings.get", json!({})).await.unwrap();
    assert_eq!(s["sync_root_can_change"], true);
    // Outside the temp folder (Windows refuses sync roots there).
    let base = arborclone_testdir::removed_at_the_end(
        std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("loc-{}", std::process::id())),
    );
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(base.join("busy")).unwrap();
    std::fs::write(base.join("busy/x.txt"), b"x").unwrap();
    // GitHub's Windows runners build on a ReFS drive (a Dev Drive). The
    // owner's rule is NTFS only, so there the refusal is the file system's.
    let probe = c
        .ui_call("location.check", json!({"path": base.join("new")}))
        .await
        .unwrap();
    if probe["ok"] == false {
        let why = probe["reason"].as_str().unwrap();
        assert!(
            why.contains("Cloud files work only on drives formatted as NTFS"),
            "{probe}"
        );
        eprintln!("NOTE: the build folder is not on NTFS ({why}); the rest needs an NTFS drive");
        let _ = std::fs::remove_dir_all(&base);
        return;
    }
    let r = c
        .ui_call("location.set", json!({"path": base.join("busy")}))
        .await
        .unwrap();
    assert_eq!(r["ok"], false);
    assert!(r["reason"].as_str().unwrap().contains("not empty"), "{r}");
    if cfg!(windows) {
        let r = c.ui_call("location.check", json!({"path": "C:\\"})).await.unwrap();
        assert!(r["reason"].as_str().unwrap().contains("not the whole drive"), "{r}");
    }
    // The current folder: nothing to change.
    let r = c.ui_call("location.set", json!({"path": d.root()})).await.unwrap();
    assert_eq!((r["ok"].clone(), r["changed"].clone()), (json!(true), json!(false)));
    // A new folder: written down for the next start.
    let chosen = base.join("Arborclone");
    let r = c.ui_call("location.set", json!({"path": chosen})).await.unwrap();
    assert_eq!(
        (r["ok"].clone(), r["changed"].clone()),
        (json!(true), json!(true)),
        "{r}"
    );
    assert!(chosen.is_dir());
    assert_eq!(
        arborclone_daemon::chosen_location(&d.config.state_dir),
        Some(chosen.clone())
    );
    // The service then starts again on it, in its own process (D-039):
    // `run` returns, and `run_from_env` starts it with the chosen folder.
    // This test's service runs from an explicit config, so do that here.
    let t = std::time::Instant::now();
    while arborclone_app::daemon::is_running(c).await {
        assert!(
            t.elapsed() < std::time::Duration::from_secs(20),
            "the service never let go"
        );
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let mut again = d.config.clone();
    again.sync_root = chosen.clone();
    let restarted = arborclone_daemon::Daemon::start(again).await.expect("starts again");
    tokio::spawn(restarted.clone().run());
    arborclone_app::daemon::wait_for_folder(c, &chosen.display().to_string())
        .await
        .expect("answers from the chosen folder");
    // Once a cloud is added it stays where it is.
    c.add_drive(
        json!({"type": "alias", "name": "Cloud", "params": {"remote": d.cloud().display().to_string()}}),
        &mut |_| {},
    )
    .await
    .unwrap();
    assert_eq!(
        c.ui_call("settings.get", json!({})).await.unwrap()["sync_root_can_change"],
        false
    );
    let err = c
        .ui_call("location.set", json!({"path": base.join("Other")}))
        .await
        .unwrap_err();
    assert!(format!("{err:#}").contains("only before the first cloud"), "{err:#}");
    let _ = std::fs::remove_dir_all(&base);
}

/// N7 of the 6 Dec retest: "Downloaded Deck Photos/PXL_....jpg" could be
/// either drive, since both have a Deck Photos folder. Every line the
/// Recent activity window shows names its cloud drive; the file's size is
/// under the entry, not in the line.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn recent_activity_lines_name_their_cloud_drive() {
    let d = daemon().await;
    let c = &d.client;
    let mut folders = Vec::new();
    for name in ["OneDrive_test", "Drime_test"] {
        let cloud = d.cloud().join(name);
        std::fs::create_dir_all(cloud.join("Deck Photos")).unwrap();
        let added = c
            .add_drive(
                json!({"type": "alias", "name": name, "params": {"remote": cloud.display().to_string()}}),
                &mut |_| {},
            )
            .await
            .unwrap();
        folders.push(std::path::PathBuf::from(added["folder"].as_str().unwrap()));
    }
    c.ui_call("sync", json!({})).await.unwrap();
    for f in &folders {
        std::fs::create_dir_all(f.join("Deck Photos")).unwrap();
        std::fs::write(f.join("Deck Photos").join("photo.jpg"), vec![1u8; 2048]).unwrap();
    }
    let lines = || async {
        c.ui_call("activity", json!({"limit": 200}))
            .await
            .unwrap()
            .as_array()
            .unwrap()
            .clone()
    };
    wait_for("both uploads in Recent activity", 40, || async {
        let l = lines().await;
        ["OneDrive_test", "Drime_test"].iter().all(|n| {
            l.iter()
                .any(|a| a["line"] == format!("{n}: Uploaded Deck Photos/photo.jpg"))
        })
    })
    .await;
    for a in lines().await {
        let line = a["line"].as_str().unwrap();
        if let Some(drive) = a["drive"].as_str() {
            assert!(line.contains(drive), "{line:?} does not name {drive}");
            assert_eq!(line.matches(drive).count(), 1, "{line:?} names it twice");
        }
        assert!(!line.contains("bytes") && !line.contains(" KB"), "a size in {line:?}");
        if a["message"] == "Uploaded Deck Photos/photo.jpg" {
            assert_eq!(a["details"], "Size: 2.00 KB (2,048 bytes)");
        }
    }
}

/// N6 and N5 of the 6 Dec retest. A copy for everyone was uninstalled from
/// another account while a person's Arborclone was running: `rclone.exe`
/// stayed in Program Files, and `state.db-shm` and `state.db-wal` in that
/// person's data folder, because both programs were still running when
/// the files were deleted. And after an uninstall that deletes the
/// settings, an empty data folder stayed.
///
/// Here a program runs from the install folder, as the other person's
/// rclone did, and holds a file of the data folder open. With the box
/// ticked the uninstall stops it, waits until it has exited, and leaves
/// neither the files nor the empty folder.
#[cfg(windows)]
#[test]
fn uninstall_stops_what_runs_from_the_install_folder_and_leaves_no_empty_data_folder() {
    use std::process::{Command, Stdio};
    let tmp = arborclone_testdir::tempdir().unwrap();
    let install = tmp.path().join("Program Files").join("Arborclone");
    let state = tmp.path().join("state");
    std::fs::create_dir_all(&install).unwrap();
    std::fs::create_dir_all(state.join("logs")).unwrap();
    std::fs::write(state.join("state.db"), b"db").unwrap();
    std::fs::write(state.join("logs").join("daemon.log"), b"log").unwrap();
    std::fs::write(tmp.path().join("rclone.conf"), "[x]\ntype = alias\n").unwrap();
    let sys = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    std::fs::copy(
        std::path::Path::new(&sys).join(r"System32\cmd.exe"),
        install.join("rclone.exe"),
    )
    .unwrap();
    // Waits for ever on its input, with state.db-wal open for writing.
    let mut left_running = Command::new(install.join("rclone.exe"))
        .args(["/d", "/c", "pause"])
        .stdin(Stdio::piped())
        .stdout(std::fs::File::create(state.join("state.db-wal")).unwrap())
        .spawn()
        .unwrap();
    let uninstall = |extra: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_Arborclone"))
            .arg("--uninstall")
            .args(extra)
            .env(
                "ARBORCLONE_SOCKET",
                format!(r"\.\pipe\arborclone-app-n6-{}", std::process::id()),
            )
            .env("ARBORCLONE_STATE_DIR", &state)
            .env("ARBORCLONE_ROOT", tmp.path().join("root"))
            .env("ARBORCLONE_RCLONE_CONFIG", tmp.path().join("rclone.conf"))
            .env("RCLONE_CONFIG", tmp.path().join("rclone.conf"))
            .env("ARBORCLONE_PROVIDER", "stub")
            .env(
                "ARBORCLONE_SYNC_ROOT_ACCOUNT",
                format!("test-{}-n6", std::process::id()),
            )
            .env("ARBORCLONE_UNINSTALL_PROGRAM_DIR", &install)
            .output()
            .unwrap();
        assert!(out.status.success());
        String::from_utf8_lossy(&out.stderr).to_string()
    };
    let log = uninstall(&["--delete-data"]);
    let exited = left_running.try_wait().unwrap().is_some();
    if !exited {
        let _ = left_running.kill();
    }
    let _ = left_running.wait();
    assert!(exited, "the program in the install folder was left running: {log}");
    // The uninstaller waits until a program's file is free (AppWaitUntilFree):
    // a virus scanner may look at it for a moment after its program ended.
    arborclone_core::folder::patiently(|| std::fs::remove_file(install.join("rclone.exe")))
        .expect("its file can be deleted");
    std::fs::remove_dir(&install).expect("and the install folder");
    assert!(
        !state.exists(),
        "the data folder is gone, not left empty: {:?}\n{log}",
        std::fs::read_dir(&state).map(|d| d.flatten().map(|e| e.file_name()).collect::<Vec<_>>())
    );
    assert!(tmp.path().join("rclone.conf").exists(), "sign-ins kept");

    // With something recovered in it, the folder stays, with only that.
    std::fs::create_dir_all(state.join("Recovered")).unwrap();
    std::fs::write(state.join("Recovered").join("kept.txt"), b"recovered").unwrap();
    std::fs::write(state.join("state.db"), b"db").unwrap();
    uninstall(&["--delete-data"]);
    let left: Vec<_> = std::fs::read_dir(&state)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(left, ["Recovered"]);
    assert_eq!(
        std::fs::read(state.join("Recovered").join("kept.txt")).unwrap(),
        b"recovered"
    );
    // An empty Recovered folder is nothing to keep.
    std::fs::remove_file(state.join("Recovered").join("kept.txt")).unwrap();
    uninstall(&["--delete-data"]);
    assert!(!state.exists());
}

/// The tray panel (D-087) works its view out from the service's own
/// answers: a drive with a failed step says "Needs attention", and so does
/// the footer, never "Up to date".
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_panel_reads_its_view_from_the_service() {
    use arborclone_app::panel::{self, Clock, Filter};
    let d = daemon().await;
    let c = &d.client;
    let clock = Clock {
        now_ms: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64,
        utc_offset_min: 0,
    };
    let m = panel::model(&panel::gather(c, None).await.unwrap(), &clock, &Filter::default());
    assert!(!m.set_up);
    assert_eq!(m.footer.text, "Not set up yet");

    std::fs::write(d.cloud().join("notes.txt"), b"v1").unwrap();
    let added = c
        .add_drive(
            json!({"type": "alias", "name": "Cloud", "params": {"remote": d.cloud().display().to_string()}}),
            &mut |_| {},
        )
        .await
        .unwrap();
    let id = added["id"].as_i64().unwrap();
    c.ui_call("sync", json!({})).await.unwrap();
    let m = panel::model(&panel::gather(c, None).await.unwrap(), &clock, &Filter::default());
    assert!(m.set_up);
    assert_eq!(m.drives.len(), 1);
    assert_eq!(m.drives[0].name, "Cloud");
    assert_eq!(m.drives[0].status.text, "Up to date");
    assert_eq!(m.drives[0].logo, None, "an alias drive gets a lettered tile");
    // The service's letter, as the frames show it (D-089): "A" for alias.
    assert_eq!(m.drives[0].letter, "A");
    assert_eq!(m.footer.text, "Up to date");
    assert_eq!(m.attention_count, 0);

    let db = &d.daemon.engine.db;
    let op = db
        .enqueue_op(
            "hydrate",
            id,
            &arborclone_core::RelPath::new("notes.txt").unwrap(),
            &json!({}),
            i64::MAX,
        )
        .unwrap();
    db.fail_op(op, "the service said: 503 Service Unavailable").unwrap();
    let m = panel::model(&panel::gather(c, None).await.unwrap(), &clock, &Filter::default());
    assert_eq!(m.drives[0].status.text, "Needs attention");
    assert_eq!(m.footer.text, "Needs attention");
    assert_eq!(m.attention_count, 1);
    assert_eq!(m.notices[0].op_id, Some(op));
    assert_eq!(m.notices[0].tone, "problem");
}

/// The panel asks for each drive's newest few rows. Programs that look at
/// many cloud-only files are refused one by one, and those rows must not
/// push the files that were really synced out of the answer. The refusals
/// stay in the service's own list, with who asked. Rows as alpha.4 saved
/// them are in it too.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn refused_downloads_do_not_push_real_files_out_of_the_panel() {
    use arborclone_app::panel::{gather, ACTIVITY_LIMIT, LATEST_ASKED};
    let d = daemon().await;
    let added = d
        .client
        .add_drive(
            json!({"type": "alias", "name": "Cloud", "params": {"remote": d.cloud().display().to_string()}}),
            &mut |_| {},
        )
        .await
        .unwrap();
    let id = added["id"].as_i64().unwrap();
    let db = &d.daemon.engine.db;
    let path = arborclone_core::RelPath::new("a.txt").unwrap();
    db.log_activity(Some(id), Some(&path), "download", "Downloaded a.txt", false);
    for n in 0..ACTIVITY_LIMIT + 5 {
        let p = arborclone_core::RelPath::new(format!("p{n}.jpg").as_str()).unwrap();
        let kind = if n % 2 == 0 { "download" } else { "refused" };
        let said = format!("Not downloaded: File Explorer wanted a preview of {p}");
        db.log_activity_with(
            Some(id),
            Some(&p),
            kind,
            &said,
            Some("Requested by explorer.exe"),
            false,
        );
    }
    let i = gather(&d.client, None).await.unwrap();
    for (what, rows) in [("All activity", &i.activity), ("the drive's latest files", &i.latest)] {
        let rows = rows.as_array().unwrap();
        assert!(
            rows.iter().any(|r| r["message"] == "Downloaded a.txt"),
            "{what}: pushed out: {rows:?}"
        );
        assert!(
            !rows
                .iter()
                .any(|r| r["message"].as_str().unwrap().starts_with("Not downloaded: ")),
            "{what}: {rows:?}"
        );
    }
    const { assert!(LATEST_ASKED < ACTIVITY_LIMIT) };
    let all = d.client.call("activity", json!({"limit": 1000})).await.unwrap();
    let kept = all.as_array().unwrap().iter().filter(|r| {
        r["message"].as_str().unwrap().starts_with("Not downloaded: ") && r["details"] == "Requested by explorer.exe"
    });
    assert_eq!(kept.count() as u64, ACTIVITY_LIMIT + 5, "kept in the service's list");
}

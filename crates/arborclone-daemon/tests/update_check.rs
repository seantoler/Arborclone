//! SERVICE-BATCH 3.4, layer 2: the new-version check against a local
//! stand-in for GitHub that records every request, on the test clock.

use std::sync::{Arc, Mutex};

use std::path::Path;

use arborclone_core::db::Db;
use arborclone_daemon::update::{Updates, WEEK_MS};
use arborclone_daemon::{Config, Daemon, ProviderKind};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const HOUR: i64 = 60 * 60 * 1000;
const START: i64 = 1_797_538_500_000;

/// The requests the stand-in got: the request line and the header lines.
type Seen = Arc<Mutex<Vec<Vec<String>>>>;

/// A stand-in for GitHub's list of releases: answers `body` with
/// `status`, and records each request.
async fn github(status: u16, body: Arc<Mutex<String>>) -> (String, Seen) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!(
        "http://{}/repos/seantoler/Arborclone/releases?per_page=10",
        l.local_addr().unwrap()
    );
    let seen: Seen = Arc::default();
    let s2 = seen.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut c, _)) = l.accept().await else { return };
            let mut buf = Vec::new();
            let mut b = [0u8; 4096];
            while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                let Ok(n) = c.read(&mut b).await else { break };
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&b[..n]);
            }
            let text = String::from_utf8_lossy(&buf).to_string();
            let lines: Vec<String> = text
                .split("\r\n")
                .take_while(|l| !l.is_empty())
                .map(str::to_string)
                .collect();
            s2.lock().unwrap().push(lines);
            let body = body.lock().unwrap().clone();
            let resp = format!(
                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = c.write_all(resp.as_bytes()).await;
        }
    });
    (url, seen)
}

fn releases(tags: &[&str]) -> String {
    let list: Vec<serde_json::Value> = tags
        .iter()
        .map(|t| {
            serde_json::json!({
                "tag_name": t,
                "html_url": format!("https://github.com/seantoler/Arborclone/releases/tag/{t}"),
                "prerelease": t.contains('-'),
                "draft": false
            })
        })
        .collect();
    serde_json::to_string(&list).unwrap()
}

#[tokio::test]
async fn once_a_week_by_the_clock_and_at_the_first_start() {
    let body = Arc::new(Mutex::new(releases(&["v0.1.0-alpha.3"])));
    let (url, seen) = github(200, body).await;
    let db = Db::open_in_memory().unwrap();
    let u = Updates::new(url, "0.1.0-alpha.3");
    // The first start after an install: at once.
    let r = u.tick(&db, START).await.expect("asked at the first start").unwrap();
    assert_eq!(r.found, None, "the latest already");
    // Then hourly turns for four weeks: one request each week.
    let mut t = START;
    for _ in 0..(4 * 7 * 24) {
        t += HOUR;
        let _ = u.tick(&db, t).await;
    }
    assert_eq!(seen.lock().unwrap().len(), 1 + 4, "one a week");
    assert_eq!(Updates::checked_at(&db).unwrap(), Some(START + 4 * WEEK_MS));
}

#[tokio::test]
async fn with_the_switch_off_there_is_no_request_at_all() {
    let body = Arc::new(Mutex::new(releases(&["v0.1.0-alpha.4"])));
    let (url, seen) = github(200, body).await;
    let db = Db::open_in_memory().unwrap();
    assert!(Updates::is_on(&db).unwrap(), "on by default");
    Updates::set_on(&db, false).unwrap();
    let u = Updates::new(url, "0.1.0-alpha.3");
    let mut t = START;
    for _ in 0..(366 * 24) {
        assert!(u.tick(&db, t).await.is_none());
        t += HOUR;
    }
    assert!(seen.lock().unwrap().is_empty());
    assert_eq!(u.notice(&db).unwrap(), None);
}

#[tokio::test]
async fn the_request_sends_the_three_headers_and_nothing_else() {
    let body = Arc::new(Mutex::new(releases(&["v0.1.0-alpha.3"])));
    let (url, seen) = github(200, body).await;
    let db = Db::open_in_memory().unwrap();
    Updates::new(url.clone(), "0.1.0-alpha.3")
        .check(&db, START)
        .await
        .unwrap();
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 1);
    let req = &seen[0];
    assert_eq!(req[0], "GET /repos/seantoler/Arborclone/releases?per_page=10 HTTP/1.1");
    let mut headers: Vec<(String, String)> = req[1..]
        .iter()
        .map(|l| {
            let (k, v) = l.split_once(':').unwrap();
            (k.trim().to_ascii_lowercase(), v.trim().to_string())
        })
        .collect();
    headers.sort();
    let host = url.trim_start_matches("http://").split('/').next().unwrap().to_string();
    assert_eq!(
        headers,
        [
            ("accept".to_string(), "application/vnd.github+json".to_string()),
            ("host".to_string(), host),
            ("user-agent".to_string(), "Arborclone".to_string()),
            ("x-github-api-version".to_string(), "2022-11-28".to_string()),
        ],
        "HTTP's own Host, then exactly the three headers: no cookie, no version of this install"
    );
}

#[tokio::test]
async fn the_notice_comes_once_for_each_new_version() {
    let body = Arc::new(Mutex::new(releases(&["v0.1.0-alpha.4", "v0.1.0-alpha.3"])));
    let (url, _) = github(200, body.clone()).await;
    let db = Db::open_in_memory().unwrap();
    let u = Updates::new(url, "0.1.0-alpha.3");
    let r = u.check(&db, START).await.unwrap();
    let f = r.found.expect("alpha.4 is newer");
    assert_eq!(f.version, "0.1.0-alpha.4");
    assert_eq!(
        f.url,
        "https://github.com/seantoler/Arborclone/releases/tag/v0.1.0-alpha.4"
    );
    assert_eq!(u.notice(&db).unwrap(), Some(f.clone()));
    Updates::noted(&db, &f.version).unwrap();
    assert_eq!(u.notice(&db).unwrap(), None, "once");
    // The same version found again next week: no second notice.
    u.check(&db, START + WEEK_MS).await.unwrap();
    assert_eq!(u.notice(&db).unwrap(), None);
    // A newer one: a notice again.
    *body.lock().unwrap() = releases(&["v0.1.0-alpha.5", "v0.1.0-alpha.4"]);
    u.check(&db, START + 2 * WEEK_MS).await.unwrap();
    assert_eq!(u.notice(&db).unwrap().unwrap().version, "0.1.0-alpha.5");
    // Switched off meanwhile: no notice.
    Updates::set_on(&db, false).unwrap();
    assert_eq!(u.notice(&db).unwrap(), None);
    // Once installed, the version is no longer news.
    Updates::set_on(&db, true).unwrap();
    assert_eq!(
        Updates::new("http://unused", "0.1.0-alpha.5").notice(&db).unwrap(),
        None
    );
}

#[tokio::test]
async fn a_failed_check_waits_for_next_weeks_turn() {
    let body = Arc::new(Mutex::new("{\"message\": \"rate limited\"}".to_string()));
    let (url, seen) = github(403, body).await;
    let db = Db::open_in_memory().unwrap();
    let u = Updates::new(url, "0.1.0-alpha.3");
    assert!(u.tick(&db, START).await.unwrap().is_err());
    for h in 1..(7 * 24) {
        assert!(u.tick(&db, START + h * HOUR).await.is_none(), "retried after {h} h");
    }
    assert!(u.tick(&db, START + WEEK_MS).await.is_some());
    assert_eq!(seen.lock().unwrap().len(), 2);
}

fn config(base: &Path, update_url: Option<String>) -> Config {
    let mut c = Config::from_env();
    c.state_dir = base.join("state");
    c.sync_root = base.join("home").join("Arborclone");
    let tag = base.file_name().unwrap().to_string_lossy();
    c.socket = if cfg!(windows) {
        format!(r"\\.\pipe\arborclone-{tag}")
    } else {
        base.join("d.sock").display().to_string()
    };
    c.rclone_config = Some(base.join("rclone.conf"));
    c.rclone = Some(arborclone_rclone::locate::find_rclone().expect("rclone: run scripts/fetch-rclone"));
    c.rclone_args = Vec::new();
    c.provider = ProviderKind::Stub;
    c.sync_root_account = "test-unused".into();
    c.settings.only_remotes = None;
    c.first_run = false;
    c.update_url = update_url;
    c
}

async fn call(d: &Arc<Daemon>, m: &str, p: Value) -> anyhow::Result<Value> {
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    d.dispatch(m, p, tx).await
}

/// A test or development build has no address to ask unless a test names
/// one: no test ever asks the real GitHub.
#[test]
fn only_a_distribution_build_asks_github_by_itself() {
    if !arborclone_core::DISTRIBUTION && std::env::var_os("ARBORCLONE_UPDATE_URL").is_none() {
        assert_eq!(Config::from_env().update_url, None);
    }
}

/// The service's calls: the switch, Check for updates, and the notice
/// given once.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_service_checks_when_asked_and_gives_the_notice_once() {
    let base = arborclone_testdir::removed_at_the_end(
        std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("update-{}", std::process::id())),
    );
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    std::fs::write(base.join("rclone.conf"), "").unwrap();
    let body = Arc::new(Mutex::new(releases(&["v0.1.0-alpha.3"])));
    let (url, seen) = github(200, body.clone()).await;
    let d = Daemon::start(config(&base, Some(url))).await.unwrap();
    assert_eq!(
        call(&d, "settings.get", json!({})).await.unwrap()["update_check"],
        json!(true)
    );
    // Check for updates in About: the latest already.
    let r = call(&d, "update.check", json!({})).await.unwrap();
    assert_eq!(r, json!({ "latest": true, "version": null, "url": null }));
    assert_eq!(
        call(&d, "status", json!({})).await.unwrap()["update_notice"],
        Value::Null
    );
    // A newer one: named, and the notice comes once.
    *body.lock().unwrap() = releases(&["v99.0.0-alpha.1", "v0.1.0-alpha.3"]);
    let r = call(&d, "update.check", json!({})).await.unwrap();
    assert_eq!(r["latest"], json!(false));
    assert_eq!(r["version"], "99.0.0-alpha.1");
    assert_eq!(
        r["url"],
        "https://github.com/seantoler/Arborclone/releases/tag/v99.0.0-alpha.1"
    );
    let n = call(&d, "status", json!({})).await.unwrap()["update_notice"].clone();
    assert_eq!(n["version"], "99.0.0-alpha.1");
    call(&d, "update.noted", json!({ "version": "99.0.0-alpha.1" }))
        .await
        .unwrap();
    assert_eq!(
        call(&d, "status", json!({})).await.unwrap()["update_notice"],
        Value::Null
    );
    // The switch off: no notice, and no request by itself.
    call(&d, "settings.set", json!({ "update_check": false }))
        .await
        .unwrap();
    assert_eq!(
        call(&d, "settings.get", json!({})).await.unwrap()["update_check"],
        json!(false)
    );
    assert_eq!(seen.lock().unwrap().len(), 2, "only the two asked for");
    d.shutdown();
    let _ = std::fs::remove_dir_all(&base);
}

/// A build with no address says so when asked; it never guesses one.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_build_with_no_address_says_so() {
    let base = arborclone_testdir::removed_at_the_end(
        std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("update-none-{}", std::process::id())),
    );
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    std::fs::write(base.join("rclone.conf"), "").unwrap();
    let d = Daemon::start(config(&base, None)).await.unwrap();
    let e = call(&d, "update.check", json!({})).await.unwrap_err();
    assert!(format!("{e:#}").contains("this build"), "{e:#}");
    d.shutdown();
    let _ = std::fs::remove_dir_all(&base);
}

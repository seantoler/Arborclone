//! Integration tests against a real `rclone rcd` (layer 2).
//! Requires `scripts/fetch-rclone` to have been run (or ARBORCLONE_RCLONE set).

use std::time::Duration;

use arborclone_rclone::config_flow::{create_remote, Answer, FlowSettings};
use arborclone_rclone::locate::find_rclone;
use arborclone_rclone::*;
use serde_json::{Map, Value};

fn rclone() -> std::path::PathBuf {
    find_rclone().expect("rclone not found: run scripts/fetch-rclone or set ARBORCLONE_RCLONE")
}

/// rclone's sign-in listener always uses port 53682: tests that start it
/// take turns.
static SIGN_IN_PORT: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn start(dir: &arborclone_testdir::TempDir) -> std::sync::Arc<RcloneDaemon> {
    start_with(dir, false).await
}

/// `detailed`: rclone's log says every step, to the microsecond.
async fn start_with(dir: &arborclone_testdir::TempDir, detailed: bool) -> std::sync::Arc<RcloneDaemon> {
    let mut cfg = DaemonConfig::new(rclone());
    // Data safety: never touch the user's real rclone config.
    let conf = dir.path().join("rclone.conf");
    std::fs::write(&conf, "").unwrap();
    cfg.config_file = Some(conf);
    cfg.log_file = Some(dir.path().join("rclone.log"));
    if detailed {
        cfg.detailed.store(true, std::sync::atomic::Ordering::SeqCst);
        cfg.extra_args = vec!["--log-format".into(), "date,time,microseconds".into()];
    }
    RcloneDaemon::start(cfg).await.expect("rclone rcd starts")
}

#[tokio::test]
async fn version_is_at_least_1_73() {
    let dir = arborclone_testdir::tempdir().unwrap();
    let d = start(&dir).await;
    let v = d.client().version().await.unwrap();
    assert!(v.at_least(1, 73), "rclone {} is too old", v.version);
    d.shutdown().await;
}

#[tokio::test]
async fn rc_is_unreachable_without_credentials() {
    let dir = arborclone_testdir::tempdir().unwrap();
    let d = start(&dir).await;
    let ep = d.endpoint().clone();
    assert!(ep.url.starts_with("http://127.0.0.1:"));
    let http = reqwest::Client::builder().no_proxy().build().unwrap();
    // No login.
    let r = http
        .post(format!("{}/core/version", ep.url))
        .json(&serde_json::json!({}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 401);
    // Wrong password.
    let r = http
        .post(format!("{}/core/version", ep.url))
        .basic_auth(&ep.user, Some("wrong"))
        .json(&serde_json::json!({}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 401);
    // core/command (which runs OS commands) is protected too.
    let r = http
        .post(format!("{}/core/command", ep.url))
        .json(&serde_json::json!({"command": "version"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 401);
    // The object server (--rc-serve) too.
    let r = http.get(format!("{}/%5Bx:%5D/a", ep.url)).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 401);
    // And the right login works.
    let wrong = RcClient::new(Endpoint {
        pass: "nope".into(),
        ..ep.clone()
    });
    assert_eq!(wrong.version().await.unwrap_err().kind, ErrorKind::Unauthorized);
    d.shutdown().await;
}

/// Kill rclone and wait until it has really been restarted: another process
/// ID, and it answers. Right after the kill the supervisor still says
/// "running" (it looks every 200 ms), so `wait_running` alone returns before
/// anything was restarted (CI on Ubuntu, 21 Dec).
async fn kill_and_wait_for_a_new_rclone(d: &RcloneDaemon) {
    let old = d.pid().await.expect("rclone runs before the kill");
    d.kill_for_test().await;
    let t = std::time::Instant::now();
    loop {
        let new = d.pid().await.filter(|p| *p != old);
        if new.is_some() && d.client().version().await.is_ok() {
            return;
        }
        assert!(
            t.elapsed() < Duration::from_secs(30),
            "no new rclone that answers: it was process {old}, now {new:?}, {:?}",
            d.state()
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test]
async fn restarts_after_crash_and_shuts_down_cleanly() {
    let dir = arborclone_testdir::tempdir().unwrap();
    let d = start(&dir).await;
    let pid1 = d.pid().await.unwrap();
    d.kill_for_test().await;
    // The supervisor notices and restarts on the same port and login.
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert!(d.wait_running(Duration::from_secs(20)).await, "restarted");
    let mut ok = false;
    for _ in 0..100 {
        if d.client().version().await.is_ok() {
            ok = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(ok, "rc answers after restart");
    let pid2 = d.pid().await.unwrap();
    assert_ne!(pid1, pid2);
    d.shutdown().await;
    assert_eq!(d.state(), DaemonState::Stopped);
    assert!(d.client().version().await.is_err(), "rc is gone after shutdown");
}

#[tokio::test]
async fn file_operations_on_local_and_memory_backends() {
    let dir = arborclone_testdir::tempdir().unwrap();
    let d = start(&dir).await;
    let c = d.client();
    let data = dir.path().join("data");
    std::fs::create_dir_all(data.join("sub")).unwrap();
    std::fs::write(data.join("sub/a.txt"), b"hello").unwrap();

    let mut p = Map::new();
    p.insert("remote".into(), Value::String(data.display().to_string()));
    c.config_create(
        "loc",
        "alias",
        p,
        &ConfigOpts {
            non_interactive: true,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    c.config_create(
        "mem",
        "memory",
        Map::new(),
        &ConfigOpts {
            non_interactive: true,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let mut remotes = c.list_remotes().await.unwrap();
    remotes.sort();
    assert_eq!(remotes, vec!["loc", "mem"]);

    let all = c
        .list(
            "loc:",
            "",
            &ListOpts {
                recurse: true,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    let mut paths: Vec<_> = all.iter().map(|e| e.path.clone()).collect();
    paths.sort();
    assert_eq!(paths, vec!["sub", "sub/a.txt"]);

    // Upload from a local directory to memory, then read back.
    c.copyfile(&data.display().to_string(), "sub/a.txt", "mem:", "x/y/a.txt")
        .await
        .unwrap();
    let st = c
        .stat(
            "mem:",
            "x/y/a.txt",
            &ListOpts {
                hash_types: vec!["md5".into()],
                ..Default::default()
            },
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(st.size, 5);
    assert_eq!(st.hash("md5"), Some("5d41402abc4b2a76b9719d911017c592"));
    assert!(c.stat("mem:", "nope", &ListOpts::default()).await.unwrap().is_none());
    assert!(c
        .stat("mem:", "no/such/dir/file", &ListOpts::default())
        .await
        .unwrap()
        .is_none());

    // Download.
    let dl = dir.path().join("dl");
    std::fs::create_dir_all(&dl).unwrap();
    c.copyfile("mem:", "x/y/a.txt", &dl.display().to_string(), "got.txt")
        .await
        .unwrap();
    assert_eq!(std::fs::read(dl.join("got.txt")).unwrap(), b"hello");

    // Move, delete, errors.
    c.movefile("mem:", "x/y/a.txt", "mem:", "x/b.txt").await.unwrap();
    assert!(c
        .stat("mem:", "x/y/a.txt", &ListOpts::default())
        .await
        .unwrap()
        .is_none());
    c.deletefile("mem:", "x/b.txt").await.unwrap();
    let e = c.deletefile("mem:", "x/b.txt").await.unwrap_err();
    assert!(e.is_not_found(), "{e}");
    c.mkdir("loc:", "newdir").await.unwrap();
    assert!(data.join("newdir").is_dir());
    c.rmdir("loc:", "newdir").await.unwrap();
    assert!(!data.join("newdir").exists());

    let info = c.fsinfo("mem:").await.unwrap();
    assert!(info.hashes.iter().any(|h| h == "md5"));
    let info = c.fsinfo("loc:").await.unwrap();
    assert!(info.feature("SlowHash"));
    assert_eq!(info.preferred_hash(), None);

    let provs = c.config_providers().await.unwrap();
    assert!(provs.iter().any(|p| p.name == "drime"), "Drime needs rclone >= 1.73");
    assert!(provs.iter().any(|p| p.name == "drive"));
    assert!(provs.iter().any(|p| p.name == "onedrive"));

    c.config_delete("mem").await.unwrap();
    assert_eq!(c.list_remotes().await.unwrap(), vec!["loc"]);
    let conf = std::fs::read_to_string(dir.path().join("rclone.conf")).unwrap();
    assert!(conf.contains("[loc]") && !conf.contains("[mem]"));
    d.shutdown().await;
}

#[tokio::test]
async fn config_flow_against_real_rclone() {
    let dir = arborclone_testdir::tempdir().unwrap();
    let d = start(&dir).await;
    let c = d.client();
    let mut ask = |_: &ConfigQuestion| Answer::Cancel;
    let mut ev = |_e: config_flow::FlowEvent| {};
    create_remote(
        c.as_ref(),
        "m",
        "memory",
        Map::new(),
        &mut ask,
        &mut ev,
        &FlowSettings::default(),
    )
    .await
    .unwrap();
    assert_eq!(c.list_remotes().await.unwrap(), vec!["m"]);
    // Refused before rclone is asked: would delete permanently.
    let mut bad = Map::new();
    bad.insert("hard_delete".into(), Value::String("true".into()));
    bad.insert("access_token".into(), Value::String("x".into()));
    assert!(create_remote(
        c.as_ref(),
        "dr",
        "drime",
        bad,
        &mut ask,
        &mut ev,
        &FlowSettings::default()
    )
    .await
    .is_err());
    assert_eq!(c.list_remotes().await.unwrap(), vec!["m"]);
    d.shutdown().await;
}

#[tokio::test]
async fn oauth_flow_starts_browser_server_and_can_be_cancelled() {
    // Drive's config asks config_is_local; answering true starts rclone's
    // local OAuth server. We read the URL, then cancel as a user would.
    let _port = SIGN_IN_PORT.lock().await;
    let dir = arborclone_testdir::tempdir().unwrap();
    let d = start(&dir).await;
    let c = d.client();
    let c2 = c.clone();
    let canceller = tokio::spawn(async move {
        for _ in 0..200 {
            if let Ok(st) = c2.oauth_status().await {
                if st.is_running() {
                    let _ = c2.oauth_stop().await;
                    return st.auth_url;
                }
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        None
    });
    let mut ask = |_: &ConfigQuestion| Answer::Cancel;
    let mut urls = Vec::new();
    let mut ev = |e: config_flow::FlowEvent| {
        if let config_flow::FlowEvent::OpenBrowser(u) = e {
            urls.push(u);
        }
    };
    let settings = FlowSettings {
        poll_interval: Duration::from_millis(20),
        ..Default::default()
    };
    let res = create_remote(c.as_ref(), "gd", "drive", Map::new(), &mut ask, &mut ev, &settings).await;
    let url = canceller.await.unwrap().expect("OAuth server started");
    assert!(url.starts_with("http://127.0.0.1:53682/auth"), "{url}");
    assert!(res.is_err(), "cancelled sign-in fails");
    assert!(c.list_remotes().await.unwrap().is_empty(), "half-made remote removed");
    d.shutdown().await;
}

/// What happened when, in one test. Printed only if the test fails, with
/// rclone's own log beside it: on the Mac the last page of a sign-in
/// sometimes comes back cut off (`IncompleteMessage`), and which side ended
/// first is what tells why.
#[derive(Clone)]
struct Order {
    log: std::path::PathBuf,
    seen: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
}

impl Order {
    fn new(log: std::path::PathBuf) -> Self {
        Order {
            log,
            seen: Default::default(),
        }
    }
    fn note(&self, what: impl std::fmt::Display) {
        let at = chrono::Local::now().format("%H:%M:%S%.6f");
        self.seen.lock().unwrap().push(format!("{at}  {what}"));
    }
}

/// Prints an [`Order`] when the test that holds it panics.
struct PrintIfItFails(Order);

impl Drop for PrintIfItFails {
    fn drop(&mut self) {
        if std::thread::panicking() {
            let seen = self.0.seen.lock().map(|s| s.join("\n")).unwrap_or_default();
            let log = std::fs::read_to_string(&self.0.log).unwrap_or_else(|e| format!("(not read: {e})"));
            eprintln!("The order of events:\n{seen}\nrclone's log:\n{log}");
        }
    }
}

/// Finding 5 of the 4 Dec retest: adding OneDrive opened two browser tabs.
/// rclone opened the sign-in page itself, and Arborclone opened it too; the
/// second tab came back after rclone's listener had closed ("localhost
/// refused to connect"). rclone must leave the browser to Arborclone, and its
/// page after signing in must send the person back to Arborclone.
#[tokio::test]
async fn sign_in_opens_the_page_once_and_ends_on_a_arborclone_page() {
    let _port = SIGN_IN_PORT.lock().await;
    let dir = arborclone_testdir::tempdir().unwrap();
    let order = Order::new(dir.path().join("rclone.log"));
    let _print = PrintIfItFails(order.clone());
    let d = start_with(&dir, true).await;
    let c = d.client();
    let c2 = c.clone();
    // Set when Arborclone offers the page: a person can only open it then.
    // (CI once had this browser sign in before Arborclone's poll saw the
    // page, so the job ended with the page never offered.)
    let offered = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let offered2 = offered.clone();
    let seen = order.clone();
    let browser = tokio::spawn(async move {
        // The person's browser: open the page Arborclone was given, sign in
        // (here: come straight back with a made-up code), read the result.
        for _ in 0..400 {
            if !offered2.load(std::sync::atomic::Ordering::SeqCst) {
                tokio::time::sleep(Duration::from_millis(50)).await;
                continue;
            }
            if let Ok(st) = c2.oauth_status().await {
                if let (true, Some(url)) = (st.is_running(), st.auth_url) {
                    let state = url.split("state=").nth(1).unwrap_or("").to_string();
                    let http = reqwest::Client::builder()
                        .no_proxy()
                        .redirect(reqwest::redirect::Policy::none())
                        .build()
                        .unwrap();
                    seen.note("the browser opens the sign-in page");
                    let r = http.get(&url).send().await;
                    seen.note(format!(
                        "the sign-in page answered: {:?}",
                        r.as_ref().map(|r| r.status())
                    ));
                    let r = r.unwrap();
                    assert!(r.status().is_redirection(), "{}", r.status());
                    seen.note("the browser comes back with the code");
                    let r = http
                        .get(format!("http://127.0.0.1:53682/?state={state}&code=made-up"))
                        .send()
                        .await;
                    seen.note(format!("the last page began: {:?}", r.as_ref().map(|r| r.status())));
                    let page = r.unwrap().text().await;
                    seen.note(format!("the last page ended: {:?}", page.as_ref().map(|p| p.len())));
                    let page = page.unwrap();
                    return Some(page);
                }
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        None
    });
    let mut ask = |_: &ConfigQuestion| Answer::Cancel;
    let mut opened = 0;
    let mut ev = |e: config_flow::FlowEvent| {
        if let config_flow::FlowEvent::OpenBrowser(_) = e {
            opened += 1;
            order.note("Arborclone offers the sign-in page");
            offered.store(true, std::sync::atomic::Ordering::SeqCst);
        }
    };
    let settings = FlowSettings {
        poll_interval: Duration::from_millis(20),
        oauth_timeout: Duration::from_secs(60),
        ..Default::default()
    };
    // The made-up code is refused by Google (or there is no network): the
    // sign-in fails and the half-made remote is removed. What matters here
    // is how it went up to that point.
    let ended = tokio::time::timeout(
        Duration::from_secs(90),
        create_remote(c.as_ref(), "od", "onedrive", Map::new(), &mut ask, &mut ev, &settings),
    )
    .await;
    order.note(format!(
        "the sign-in is over for Arborclone: {:?}",
        ended.map(|r| r.map(|_| ()).map_err(|e| e.kind))
    ));
    let page = browser.await.unwrap().expect("the sign-in page was offered");
    assert_eq!(opened, 1, "Arborclone opens the sign-in page exactly once");
    let log = std::fs::read_to_string(dir.path().join("rclone.log")).unwrap();
    assert!(
        !log.contains("If your browser doesn't open automatically"),
        "rclone opened a browser tab of its own:\n{log}"
    );
    assert!(page.contains("Arborclone"), "{page}");
    assert!(!arborclone_name::without_app_name(&page).contains("rclone"), "{page}");
    let conf = std::fs::read_to_string(dir.path().join("rclone.conf")).unwrap();
    assert!(
        !conf.contains("config_template") && !conf.contains("config_auth"),
        "{conf}"
    );
    d.shutdown().await;
}

/// Hydration on Windows streams objects through `--rc-serve` with Range
/// requests (D-003, D-021): whole reads, reads from an offset, names that
/// need percent-encoding, and a clean error for a missing object.
#[tokio::test]
async fn open_read_streams_objects_with_ranges() {
    let dir = arborclone_testdir::tempdir().unwrap();
    let d = start(&dir).await;
    let c = d.client();
    let data = dir.path().join("data");
    std::fs::create_dir_all(data.join("a dir")).unwrap();
    let body: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
    std::fs::write(data.join("a dir/f #1 [x] ü%.bin"), &body).unwrap();
    let mut p = Map::new();
    p.insert("remote".into(), Value::String(data.display().to_string()));
    let opts = ConfigOpts {
        non_interactive: true,
        ..Default::default()
    };
    c.config_create("loc", "alias", p, &opts).await.unwrap();

    async fn read_all(mut r: client::ObjectReader) -> Vec<u8> {
        let mut out = Vec::new();
        while let Some(b) = r.chunk().await.unwrap() {
            out.extend_from_slice(&b);
        }
        out
    }
    let name = "a dir/f #1 [x] ü%.bin";
    let r = c.open_read("loc:", name, 0).await.unwrap();
    assert_eq!(r.total, body.len() as u64);
    assert!(r.last_modified.is_some());
    assert_eq!(read_all(r).await, body);

    let r = c.open_read("loc:", name, 123_457).await.unwrap();
    assert_eq!(r.total, body.len() as u64);
    assert_eq!(r.offset, 123_457);
    assert_eq!(read_all(r).await, &body[123_457..]);

    let e = c
        .open_read("loc:", "a dir/missing", 0)
        .await
        .err()
        .expect("missing object fails");
    assert_eq!(e.kind, ErrorKind::NotFound, "{e}");
    d.shutdown().await;
}

/// Arborclone decides when a file is uploaded; rclone must then send it. Left
/// to its own check it skips a copy whose destination has the same size and
/// modification time, whatever the bytes are (seen in the 5 Dec retest's
/// rclone log, where it happened to keep zeros out of the cloud; on a
/// service that keeps no times it would also drop an edit that keeps the
/// size).
#[tokio::test]
async fn copyfile_sends_the_file_even_when_size_and_time_match() {
    let dir = arborclone_testdir::tempdir().unwrap();
    let d = start(&dir).await;
    let (src, dst) = (dir.path().join("src"), dir.path().join("dst"));
    std::fs::create_dir_all(&src).unwrap();
    std::fs::create_dir_all(&dst).unwrap();
    std::fs::write(src.join("a.txt"), b"the edited text!").unwrap();
    std::fs::write(dst.join("a.txt"), b"the earlier text").unwrap();
    let t = std::time::SystemTime::now() - Duration::from_secs(3600);
    for f in [src.join("a.txt"), dst.join("a.txt")] {
        std::fs::OpenOptions::new()
            .write(true)
            .open(f)
            .unwrap()
            .set_modified(t)
            .unwrap();
    }
    d.client()
        .copyfile(&src.display().to_string(), "a.txt", &dst.display().to_string(), "a.txt")
        .await
        .unwrap();
    assert_eq!(std::fs::read(dst.join("a.txt")).unwrap(), b"the edited text!");
    d.shutdown().await;
}

/// UI batch 2: Settings > Network has an upload and a download speed. They
/// go to rclone together as "UP:DOWN", either side "off" (VERIFY, D-089):
/// the real rclone keeps the two apart.
#[tokio::test]
async fn upload_and_download_limits_go_as_one_pair() {
    let dir = arborclone_testdir::tempdir().unwrap();
    let d = start(&dir).await;
    let c = d.client();
    let mib = 1024 * 1024;
    for (rate, tx, rx) in [
        ("4M:off", 4 * mib, -1),
        ("off:2M", -1, 2 * mib),
        ("1M:8M", mib, 8 * mib),
        ("off", -1, -1),
    ] {
        c.bwlimit(rate).await.unwrap_or_else(|e| panic!("{rate}: {e}"));
        let now = c.call("core/bwlimit", serde_json::json!({})).await.unwrap();
        assert_eq!(
            (now["bytesPerSecondTx"].as_i64(), now["bytesPerSecondRx"].as_i64()),
            (Some(tx), Some(rx)),
            "{rate}: {now}"
        );
    }
    d.shutdown().await;
}

/// Detailed logging (SERVICE-BATCH.md 1.6): rclone takes the level without
/// a restart, its lines reach the service's own log through the sink (so
/// the service can keep them in daily files), and a restart after a crash
/// starts at the level then in force.
#[tokio::test]
async fn log_level_changes_live_and_lines_reach_the_sink() {
    use std::sync::atomic::Ordering;
    use std::sync::{Arc, Mutex};
    let dir = arborclone_testdir::tempdir().unwrap();
    let conf = dir.path().join("rclone.conf");
    std::fs::write(&conf, "").unwrap();
    let data = dir.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join("a.txt"), b"a").unwrap();
    let lines: Arc<Mutex<Vec<String>>> = Default::default();
    let mut cfg = DaemonConfig::new(rclone());
    cfg.config_file = Some(conf);
    let got = lines.clone();
    cfg.log_sink = Some(LogSink::new(move |l: &str| got.lock().unwrap().push(l.to_string())));
    let detailed = cfg.detailed.clone();
    let d = RcloneDaemon::start(cfg).await.expect("rclone rcd starts");
    let c = d.client();
    let fs = data.display().to_string();
    let debug_lines = || lines.lock().unwrap().iter().filter(|l| l.contains("DEBUG")).count();
    c.list(&fs, "", &ListOpts::default()).await.unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(debug_lines(), 0, "INFO at first: {:?}", lines.lock().unwrap());
    c.set_log_level("DEBUG").await.unwrap();
    detailed.store(true, Ordering::SeqCst);
    c.list(&fs, "", &ListOpts::default()).await.unwrap();
    let t = std::time::Instant::now();
    while debug_lines() == 0 && t.elapsed() < Duration::from_secs(10) {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(
        debug_lines() > 0,
        "DEBUG lines after the change: {:?}",
        lines.lock().unwrap()
    );
    // A crash: the restarted rclone starts at DEBUG.
    kill_and_wait_for_a_new_rclone(&d).await;
    let before = debug_lines();
    c.list(&fs, "", &ListOpts::default()).await.unwrap();
    let t = std::time::Instant::now();
    while debug_lines() == before && t.elapsed() < Duration::from_secs(10) {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(debug_lines() > before, "DEBUG after the restart");
    // And back.
    c.set_log_level("INFO").await.unwrap();
    detailed.store(false, Ordering::SeqCst);
    tokio::time::sleep(Duration::from_millis(300)).await;
    let before = debug_lines();
    c.list(&fs, "", &ListOpts::default()).await.unwrap();
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert_eq!(debug_lines(), before, "INFO again");
    d.shutdown().await;
}

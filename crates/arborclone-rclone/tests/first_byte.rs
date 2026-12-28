//! A download that gets no first byte is stopped and asked for again
//! (D-132), against a real rclone and a small web server that says nothing,
//! or little, when it is asked. In the round of 28 December a file of 25
//! bytes got nothing for 70 seconds, and Windows gave up on it (check D3).

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use arborclone_rclone::client::RcClient;
use arborclone_rclone::locate::find_rclone;
use arborclone_rclone::*;
use serde_json::{Map, Value};

/// Long enough for a busy test machine, and the tests stay short.
const LIMIT: Duration = Duration::from_secs(2);

/// How the server answers one GET.
#[derive(Clone, Copy)]
enum Get {
    /// Takes the request and says nothing.
    Silent,
    /// The head of the answer, and then nothing.
    HeadOnly,
    /// All of it at once.
    Whole,
    /// "Not found".
    Gone,
    /// Nothing for this long, and then the line is cut.
    StopsAndHangsUp(Duration),
    /// These bytes at first and then nothing for a while; then the rest.
    StopsAfter(usize, Duration),
    /// A byte at a time, with this pause before each.
    Trickle(Duration),
}

struct Web {
    port: u16,
    gets: Arc<AtomicUsize>,
    /// Requests that were given up by the one who asked.
    given_up: Arc<AtomicUsize>,
    stop: Arc<std::sync::atomic::AtomicBool>,
}

impl Web {
    /// `answers`: for the first GETs; the last one for all that follow.
    fn new(body: Vec<u8>, answers: Vec<Get>) -> Web {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let w = Web {
            port: l.local_addr().unwrap().port(),
            gets: Default::default(),
            given_up: Default::default(),
            stop: Default::default(),
        };
        let (gets, given_up, stop) = (w.gets.clone(), w.given_up.clone(), w.stop.clone());
        let (body, answers) = (Arc::new(body), Arc::new(answers));
        std::thread::spawn(move || {
            for c in l.incoming() {
                if stop.load(Ordering::SeqCst) {
                    return;
                }
                let (gets, given_up, body, answers) = (gets.clone(), given_up.clone(), body.clone(), answers.clone());
                std::thread::spawn(move || {
                    let _ = serve(c.unwrap(), &body, &answers, &gets, &given_up);
                });
            }
        });
        w
    }
}

impl Drop for Web {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(("127.0.0.1", self.port));
    }
}

fn serve(
    mut c: TcpStream,
    body: &[u8],
    answers: &[Get],
    gets: &AtomicUsize,
    given_up: &AtomicUsize,
) -> std::io::Result<()> {
    let mut asked = Vec::new();
    let mut b = [0u8; 1];
    while !asked.ends_with(b"\r\n\r\n") {
        c.read_exact(&mut b)?;
        asked.push(b[0]);
    }
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nLast-Modified: Mon, 28 Dec 2026 10:00:00 GMT\r\nConnection: close\r\n\r\n",
        body.len()
    );
    if !asked.starts_with(b"GET") {
        return c.write_all(head.as_bytes());
    }
    let n = gets.fetch_add(1, Ordering::SeqCst);
    // Until the other side hangs up.
    let silence = |c: &mut TcpStream| {
        let _ = c.read(&mut [0u8; 1]);
        given_up.fetch_add(1, Ordering::SeqCst);
    };
    match answers[n.min(answers.len() - 1)] {
        Get::Silent => silence(&mut c),
        Get::HeadOnly => {
            c.write_all(head.as_bytes())?;
            silence(&mut c);
        }
        Get::Whole => {
            c.write_all(head.as_bytes())?;
            c.write_all(body)?;
        }
        Get::Gone => c.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?,
        Get::StopsAndHangsUp(wait) => std::thread::sleep(wait),
        Get::StopsAfter(n, wait) => {
            c.write_all(head.as_bytes())?;
            c.write_all(&body[..n])?;
            std::thread::sleep(wait);
            c.write_all(&body[n..])?;
        }
        Get::Trickle(wait) => {
            c.write_all(head.as_bytes())?;
            for b in body {
                std::thread::sleep(wait);
                c.write_all(&[*b])?;
            }
        }
    }
    Ok(())
}

struct T {
    dir: arborclone_testdir::TempDir,
    rclone: Arc<RcloneDaemon>,
    client: RcClient,
    web: Web,
    body: Vec<u8>,
}

impl T {
    async fn new(size: usize, answers: Vec<Get>) -> T {
        let dir = arborclone_testdir::tempdir().unwrap();
        let mut cfg = DaemonConfig::new(find_rclone().expect("rclone not found: run scripts/fetch-rclone"));
        // Data safety: never touch the user's real rclone config.
        let conf = dir.path().join("rclone.conf");
        std::fs::write(&conf, "").unwrap();
        cfg.config_file = Some(conf);
        cfg.log_file = Some(dir.path().join("rclone.log"));
        let rclone = RcloneDaemon::start(cfg).await.expect("rclone rcd starts");
        let mut client = RcClient::new(rclone.endpoint().clone());
        client.first_byte = LIMIT;
        let body: Vec<u8> = (0..size as u32).map(|i| (i % 251) as u8).collect();
        let web = Web::new(body.clone(), answers);
        let mut p = Map::new();
        p.insert("url".into(), Value::String(format!("http://127.0.0.1:{}/", web.port)));
        let opts = ConfigOpts {
            non_interactive: true,
            ..Default::default()
        };
        client.config_create("web", "http", p, &opts).await.unwrap();
        T {
            dir,
            rclone,
            client,
            web,
            body,
        }
    }

    /// As Windows gets a file that is opened.
    async fn read(&self) -> Result<Vec<u8>, RcloneError> {
        let mut r = self.client.open_read("web:", "a file.bin", 0).await?;
        assert_eq!(r.total, self.body.len() as u64);
        let mut out = Vec::new();
        while let Some(b) = r.chunk().await? {
            out.extend_from_slice(&b);
        }
        assert_eq!(r.offset, out.len() as u64);
        Ok(out)
    }

    /// As Arborclone downloads a file by itself.
    async fn copy(&self) -> Result<Vec<u8>, RcloneError> {
        let to = self.dir.path().join("staged");
        std::fs::create_dir_all(&to).unwrap();
        let said = Mutex::new(0);
        self.client
            .copyfile_watched("web:", "a file.bin", &to.display().to_string(), "x.partial", &|n, _| {
                *said.lock().unwrap() = n
            })
            .await?;
        Ok(std::fs::read(to.join("x.partial")).unwrap())
    }

    /// What a failed download left in the folder it goes to.
    fn left(&self) -> Vec<String> {
        std::fs::read_dir(self.dir.path().join("staged"))
            .into_iter()
            .flatten()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect()
    }

    fn gets(&self) -> usize {
        self.web.gets.load(Ordering::SeqCst)
    }

    async fn all_given_up(&self, n: usize) {
        let t = Instant::now();
        while self.web.given_up.load(Ordering::SeqCst) < n {
            assert!(t.elapsed() < Duration::from_secs(5), "rclone still waits for the cloud");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
}

/// `true`: as Windows gets it; `false`: Arborclone's own download.
async fn get(t: &T, windows: bool) -> Result<Vec<u8>, RcloneError> {
    let got = tokio::time::timeout(Duration::from_secs(30), async {
        match windows {
            true => t.read().await,
            false => t.copy().await,
        }
    });
    got.await.expect("the download waits for a cloud that says nothing")
}

#[tokio::test]
async fn a_silent_download_is_asked_for_again_for_windows() {
    for first in [Get::Silent, Get::HeadOnly] {
        let t = T::new(25, vec![first, Get::Whole]).await;
        let since = Instant::now();
        assert_eq!(get(&t, true).await.unwrap(), t.body);
        assert!(since.elapsed() >= LIMIT, "{:?}", since.elapsed());
        assert_eq!(t.gets(), 2);
        t.all_given_up(1).await;
        t.rclone.shutdown().await;
    }
}

/// rclone doesn't say whether the first one gets anything, so the second is
/// asked for beside it. The one that is whole becomes the file.
#[tokio::test]
async fn a_silent_download_is_asked_for_again_by_arborclone() {
    let drops = Get::Trickle(Duration::from_millis(100));
    for answers in [
        vec![Get::Silent, Get::Whole],
        vec![Get::HeadOnly, Get::Whole],
        vec![Get::Silent, Get::Silent, Get::Whole],
        vec![Get::Silent, drops, Get::Silent],
    ] {
        let t = T::new(25, answers).await;
        let since = Instant::now();
        assert_eq!(get(&t, false).await.unwrap(), t.body);
        assert!(since.elapsed() >= LIMIT, "{:?}", since.elapsed());
        t.all_given_up(t.gets() - 1).await;
        assert_eq!(t.left(), ["x.partial"]);
        t.rclone.shutdown().await;
    }
}

/// It says nothing each time: an error, in good time.
#[tokio::test]
async fn after_the_last_try_windows_gets_an_error() {
    let t = T::new(25, vec![Get::Silent]).await;
    let since = Instant::now();
    let e = get(&t, true).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::Network, "{e}");
    assert!(e.is_retryable());
    assert_eq!(t.gets(), client::FIRST_BYTE_TRIES);
    assert!(since.elapsed() < LIMIT * client::FIRST_BYTE_TRIES as u32 + Duration::from_secs(5));
    t.all_given_up(client::FIRST_BYTE_TRIES).await;
    t.rclone.shutdown().await;
}

/// The cloud refuses the file while another try is under way, or at once:
/// an error, and nothing is left.
#[tokio::test]
async fn a_refused_download_fails_and_leaves_nothing() {
    for answers in [vec![Get::Gone], vec![Get::StopsAndHangsUp(LIMIT * 2), Get::Gone]] {
        let t = T::new(25, answers).await;
        let e = get(&t, false).await.unwrap_err();
        assert_eq!(t.left(), Vec::<String>::new(), "{e}");
        t.rclone.shutdown().await;
    }
}

/// A download that gets something is never stopped, however slow it is.
#[tokio::test]
async fn one_that_gets_something_is_never_stopped_for_windows() {
    let long = LIMIT * 2;
    let drops = Get::Trickle(Duration::from_millis(400));
    for (size, how) in [(12, drops), (300_000, Get::StopsAfter(100_000, long))] {
        let t = T::new(size, vec![how]).await;
        let since = Instant::now();
        assert_eq!(get(&t, true).await.unwrap(), t.body);
        assert!(since.elapsed() >= long, "{:?}", since.elapsed());
        assert_eq!(t.gets(), 1);
        t.rclone.shutdown().await;
    }
}

/// The later ones get nothing: only the slow first one can bring the file.
#[tokio::test]
async fn one_that_gets_something_is_never_stopped_by_arborclone() {
    let long = LIMIT * 2;
    let drops = Get::Trickle(Duration::from_millis(400));
    for (size, how, gets) in [
        (12, drops, 2..=3),
        (300_000, Get::StopsAfter(100_000, long), 1..=1),
        // Less than rclone's first block of 32 KB.
        (40_000, Get::StopsAfter(20_000, long), 2..=3),
    ] {
        let t = T::new(size, vec![how, Get::Silent]).await;
        let since = Instant::now();
        assert_eq!(get(&t, false).await.unwrap(), t.body);
        assert!(since.elapsed() >= long, "{:?}", since.elapsed());
        assert!(gets.contains(&t.gets()), "{}", t.gets());
        t.all_given_up(t.gets() - 1).await;
        assert_eq!(t.left(), ["x.partial"]);
        t.rclone.shutdown().await;
    }
}

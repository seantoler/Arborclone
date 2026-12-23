//! The service keeps answering while a large file is uploaded to a cloud
//! where the content decides (Drime's kind: no hash and no kept file
//! times), where Arborclone reads the whole file for its SHA-256 (D-047).
//!
//! Round of 10 Dec, check 12 on Drime: once in five runs of a 4097 MB
//! file, the kit could not connect to the service for 5 s ("Arborclone's
//! service does not answer"). The digest was computed on the service's
//! async runtime, so a worker read the whole file and answered nothing
//! else meanwhile; with no other worker free (a 4-processor machine busy
//! writing, scanning and uploading the same file), nothing accepted the
//! next connection. Here the runtime has one worker, as such a moment
//! leaves it, and the service runs as `Arborclone --service` runs it: on
//! the main thread, with `block_on`. Another thread asks for `status`
//! through the real pipe (or socket) the whole time.
//!
//! A small file is uploaded first, the same way, and is not measured
//! against the limit. The first time a program runs a piece of its own
//! code, Windows reads that piece from the disk, and here the disk is busy
//! with the 1 GB file. A CI machine runs each freshly built test program
//! once, so it always met that: with nothing wrong in the service, 5 of 9
//! first runs there took 0.27 to 4.3 s to answer, and none of the 69 later
//! ones took over 0.06 s (22 Dec, D-095). After the small file the code is
//! in memory, and what is measured is whether the service lets anything
//! hold it up. The small file's slowest answer is printed as well.
//!
//! The stub provider and real rclone, all in a temp folder; the user's
//! rclone config is never read.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use arborclone_core::{Drive, ProviderEvent, RelPath};
use arborclone_daemon::{Config, Daemon, ProviderKind};

fn config(base: &Path) -> Config {
    let mut c = Config::from_env();
    c.state_dir = base.join("state");
    c.sync_root = base.join("home").join("Arborclone");
    c.socket = if cfg!(windows) {
        let tag = base.file_name().unwrap().to_string_lossy();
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
    c
}

struct Tmp(std::path::PathBuf);
impl Tmp {
    fn new(name: &str) -> Self {
        let p = arborclone_testdir::removed_at_the_end(
            std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
                .join(format!("large-answers-{}-{name}", std::process::id())),
        );
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Tmp(p)
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// One `status` request through the service's own pipe or socket, as the
/// tray and the kit send it: a new connection each time. The time it took,
/// or `None` if the service was not reached in `limit`.
fn ask_status(socket: &str, limit: Duration) -> Option<Duration> {
    let t = Instant::now();
    #[cfg(windows)]
    let conn = loop {
        // While no instance of the pipe is waiting, opening it fails
        // (busy, or not there yet): try again until the limit, as
        // `Connect(5000)` does.
        match std::fs::OpenOptions::new().read(true).write(true).open(socket) {
            Ok(f) => break f,
            Err(_) if t.elapsed() < limit => std::thread::sleep(Duration::from_millis(10)),
            Err(_) => return None,
        }
    };
    #[cfg(unix)]
    let conn = loop {
        match std::os::unix::net::UnixStream::connect(socket) {
            Ok(s) => break s,
            Err(_) if t.elapsed() < limit => std::thread::sleep(Duration::from_millis(10)),
            Err(_) => return None,
        }
    };
    let mut w = conn.try_clone().ok()?;
    w.write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"status\",\"params\":{}}\n")
        .ok()?;
    let mut r = BufReader::new(conn);
    loop {
        let mut line = String::new();
        if r.read_line(&mut line).ok()? == 0 {
            return None;
        }
        if line.contains("\"result\"") {
            return Some(t.elapsed());
        }
    }
}

/// Over half a second of SHA-256 on a fast PC, seconds on CI's runners and
/// on the test machine.
const SIZE: usize = 1 << 30;
/// The file uploaded first, so that the code is in memory.
const WARM_UP: usize = 1 << 20;
/// What a person, or the tray, would take for a service that hangs is far
/// longer; a connection is normally accepted in milliseconds.
const SLOWEST: Duration = Duration::from_millis(250);

/// How `status` was answered during one upload.
#[derive(Debug, Default, Clone, Copy)]
struct Answers {
    slowest: Duration,
    asked: usize,
    unanswered: usize,
    /// The file's digest was kept, so the file was read whole.
    digest: bool,
}

/// Write a file of `size` bytes (a multiple of 1 MB) into the drive's
/// folder, let it upload, and ask for `status` again and again until the
/// upload is recorded.
fn upload_and_ask(d: &Daemon, dr: &Drive, socket: &str, name: &str, size: usize) -> Answers {
    let p = RelPath::new(name).unwrap();
    let file = d.folder(dr).join(name);
    {
        let mut f = std::io::BufWriter::new(std::fs::File::create(&file).unwrap());
        let block: Vec<u8> = (0..(1 << 20)).map(|i| (i * 7 % 251) as u8).collect();
        for _ in 0..(size >> 20) {
            f.write_all(&block).unwrap();
        }
    }
    d.engine
        .handle_event(ProviderEvent::LocalCreated {
            drive: dr.id,
            path: p.clone(),
        })
        .unwrap();
    let mut a = Answers::default();
    let t = Instant::now();
    loop {
        let took = ask_status(socket, Duration::from_secs(10));
        a.asked += 1;
        if took.is_none() {
            a.unanswered += 1;
        }
        a.slowest = a.slowest.max(took.unwrap_or(Duration::from_secs(10)));
        let it = d.engine.db.item(dr.id, &p).unwrap();
        if let Some(it) = it.filter(|i| i.synced.is_some()) {
            a.digest = it.synced_sum.is_some();
            return a;
        }
        assert!(t.elapsed() < Duration::from_secs(300), "the upload never finished");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn the_service_answers_while_a_large_file_is_read_for_its_digest() {
    let tmp = Tmp::new("drime-kind");
    let base = tmp.0.clone();
    let cloud = base.join("cloud");
    std::fs::create_dir_all(&cloud).unwrap();
    std::fs::write(
        base.join("rclone.conf"),
        format!("[drimelike]\ntype = alias\nremote = {}\n", cloud.display()),
    )
    .unwrap();
    let cfg = config(&base);
    let socket = cfg.socket.clone();

    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let d = rt.block_on(Daemon::start(cfg)).unwrap();

    let answers = Arc::new(Mutex::new(None));
    let controller = {
        let d = d.clone();
        let answers = answers.clone();
        let socket = socket.clone();
        std::thread::spawn(move || {
            // The service is up and the drive is there.
            let t = Instant::now();
            while ask_status(&socket, Duration::from_secs(1)).is_none() {
                assert!(t.elapsed() < Duration::from_secs(30), "the service never answered");
            }
            let drive = loop {
                if let Some(x) = d.engine.drives().unwrap().into_iter().next() {
                    break x;
                }
                assert!(t.elapsed() < Duration::from_secs(30), "no drive");
                std::thread::sleep(Duration::from_millis(100));
            };
            // Drime's kind: neither a hash nor kept file times, so the
            // content decides and its digest is kept at each sync.
            let mut dr = drive.clone();
            dr.hash_type = None;
            dr.keeps_mod_times = false;
            d.engine.db.update_drive(&dr).unwrap();
            assert!(matches!(
                d.engine.compare_method(&dr),
                arborclone_core::compare::CompareMethod::ContentWhenInDoubt { .. }
            ));

            let small = upload_and_ask(&d, &dr, &socket, "small.bin", WARM_UP);
            eprintln!("warm-up (a small file, not measured): {small:?}");
            let large = upload_and_ask(&d, &dr, &socket, "large.bin", SIZE);
            *answers.lock().unwrap() = Some(large);
            d.shutdown();
        })
    };
    // As `Arborclone --service`: the service on the main thread.
    let r = rt.block_on(d.clone().run());
    controller.join().unwrap();
    r.unwrap();
    let large = answers.lock().unwrap().expect("the large file was uploaded");
    assert!(
        large.digest,
        "the file's digest was kept, so it was read whole during the upload"
    );
    assert_eq!(std::fs::metadata(cloud.join("large.bin")).unwrap().len() as usize, SIZE);
    let Answers {
        slowest,
        asked,
        unanswered,
        ..
    } = large;
    eprintln!("slowest answer {slowest:?} of {asked} asked, {unanswered} not reached");
    assert!(
        unanswered == 0 && slowest < SLOWEST,
        "while the file was read for its digest, the service took up to {slowest:?} to answer \
         (asked {asked} times, not reached {unanswered} times)"
    );
}

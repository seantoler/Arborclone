//! Taking over from the previous name on Windows (D-078), on places of the
//! test's own: registry keys under `HKCU\Software\ArborcloneTest-<pid>`,
//! folders in a temp folder, a pipe of its own. The "previous version"
//! running here is a copy of the bundled rclone named `Synclone.exe`,
//! serving nothing on a temp config. Nothing of a real Synclone on this
//! computer is looked at or touched.
#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::Duration;

use arborclone_daemon::take_over::take_over_with;
use arborclone_provider_windows::previous_install::Places;

struct Setup {
    _tmp: arborclone_testdir::TempDir,
    base: PathBuf,
    key: String,
    places: Places,
    data_parent: PathBuf,
    program: PathBuf,
}

impl Drop for Setup {
    fn drop(&mut self) {
        let _ = Command::new("reg")
            .args(["delete", &format!(r"HKCU\{}", self.key), "/f"])
            .output();
    }
}

fn reg(args: &[&str]) {
    let out = Command::new("reg").args(args).output().unwrap();
    assert!(
        out.status.success(),
        "reg {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn reg_query(key: &str, value: &str) -> Option<String> {
    let out = Command::new("reg")
        .args(["query", &format!(r"HKCU\{key}"), "/v", value])
        .output()
        .unwrap();
    out.status.success().then(|| {
        let s = String::from_utf8_lossy(&out.stdout).to_string();
        s.lines()
            .find(|l| l.trim_start().starts_with(value))
            .map(|l| l.split_whitespace().skip(2).collect::<Vec<_>>().join(" "))
            .unwrap_or_default()
    })
}

fn setup(installed: bool) -> Setup {
    let tmp = arborclone_testdir::tempdir().unwrap();
    let base = tmp.path().to_path_buf();
    let key = format!(r"Software\ArborcloneTest-{}-{}", std::process::id(), rand_tag());
    let program = base.join("Programs").join("Synclone");
    let data_parent = base.join("AppData");
    std::fs::create_dir_all(&data_parent).unwrap();
    let places = Places {
        run_key: format!(r"{key}\Run"),
        startup_approved_key: format!(r"{key}\StartupApproved\Run"),
        uninstall_key: format!(r"{key}\Uninstall"),
        publisher_key: format!(r"{key}\Synclone contributors"),
        machine_too: false,
        program_dirs: vec![program.clone()],
        data_dir: Some(data_parent.join("Synclone")),
        shortcut_dirs: vec![base.join("Start Menu"), base.join("Desktop")],
    };
    if installed {
        std::fs::create_dir_all(&program).unwrap();
        let rclone = arborclone_rclone::locate::find_rclone().expect("rclone: run scripts/fetch-rclone");
        std::fs::copy(&rclone, program.join("Synclone.exe")).unwrap();
        std::fs::copy(&rclone, program.join("rclone.exe")).unwrap();
        std::fs::write(program.join("uninstall.exe"), b"MZ").unwrap();
        std::fs::write(program.join("LICENSE"), b"text").unwrap();
        let un = format!(r"HKCU\{key}\Uninstall\Synclone");
        reg(&[
            "add",
            &un,
            "/v",
            "UninstallString",
            "/d",
            &format!("\"{}\"", program.join("uninstall.exe").display()),
            "/f",
        ]);
        reg(&[
            "add",
            &un,
            "/v",
            "InstallLocation",
            "/d",
            &format!("\"{}\"", program.display()),
            "/f",
        ]);
        reg(&["add", &un, "/v", "DisplayName", "/d", "Synclone", "/f"]);
        reg(&[
            "add",
            &format!(r"HKCU\{key}\Synclone contributors\Synclone"),
            "/ve",
            "/d",
            &program.display().to_string(),
            "/f",
        ]);
        for d in [base.join("Start Menu"), base.join("Desktop")] {
            std::fs::create_dir_all(&d).unwrap();
            shortcut(&d.join("Synclone.lnk"), &program.join("Synclone.exe"));
        }
    }
    Setup {
        _tmp: tmp,
        base,
        key,
        places,
        data_parent,
        program,
    }
}

fn rand_tag() -> u32 {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    N.fetch_add(1, Ordering::Relaxed)
}

fn shortcut(lnk: &Path, target: &Path) {
    let script = format!(
        "$s = (New-Object -ComObject WScript.Shell).CreateShortcut('{}'); $s.TargetPath = '{}'; $s.Save()",
        lnk.display(),
        target.display()
    );
    let out = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
        .unwrap();
    assert!(
        out.status.success() && lnk.is_file(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// The previous version, running: rclone under its name, on a temp config.
fn run_previous(s: &Setup) -> Child {
    let conf = s.base.join("rclone.conf");
    std::fs::write(&conf, "").unwrap();
    let c = Command::new(s.program.join("Synclone.exe"))
        .args(["rcd", "--rc-addr", "127.0.0.1:0", "--rc-no-auth"])
        .env("RCLONE_CONFIG", &conf)
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_secs(1));
    c
}

/// A data folder as the previous version leaves it (a real database).
fn previous_data(s: &Setup) -> PathBuf {
    let d = s.data_parent.join("Synclone");
    std::fs::create_dir_all(d.join("logs")).unwrap();
    drop(arborclone_core::db::Db::open(&d.join("state.db")).unwrap());
    std::fs::write(d.join("folder.txt"), r"D:\Synclone").unwrap();
    d
}

fn pipe() -> String {
    format!(
        r"\\.\pipe\arborclone-take-over-test-{}-{}",
        std::process::id(),
        rand_tag()
    )
}

const COMMAND: &str = r"C:\Program Files\Arborclone\Arborclone.exe --background";

#[tokio::test]
async fn a_running_previous_version_is_stopped_first_and_nothing_of_it_is_left_to_start() {
    let s = setup(true);
    reg(&[
        "add",
        &format!(r"HKCU\{}\Run", s.key),
        "/v",
        "Synclone",
        "/d",
        &format!("{} --background", s.program.join("Synclone.exe").display()),
        "/f",
    ]);
    let old = previous_data(&s);
    let mut running = run_previous(&s);
    assert!(running.try_wait().unwrap().is_none(), "the stand-in runs");

    let r = take_over_with(&s.data_parent, &pipe(), Some(&s.places), Some(COMMAND))
        .await
        .unwrap();
    println!("{:#?}", r.lines);

    // Stopped, and stopped before the data moved.
    let exit = running.try_wait().unwrap();
    assert!(exit.is_some(), "the previous version still runs");
    let stopped = r
        .lines
        .iter()
        .position(|l| l.starts_with("stopped "))
        .expect("a 'stopped' line");
    let moved = r
        .lines
        .iter()
        .position(|l| l.starts_with("moved its settings"))
        .expect("a 'moved' line");
    assert!(stopped < moved, "{:?}", r.lines);
    // The startup entry is this product's now.
    assert_eq!(reg_query(&format!(r"{}\Run", s.key), "Synclone"), None);
    assert_eq!(
        reg_query(&format!(r"{}\Run", s.key), "Arborclone").as_deref(),
        Some(COMMAND)
    );
    // The data moved, the original kept.
    assert!(!old.exists());
    assert!(s.data_parent.join("Arborclone").join("state.db").is_file());
    assert!(s
        .data_parent
        .join("Synclone (kept after the move to Arborclone)")
        .join("state.db")
        .is_file());
    assert!(s
        .data_parent
        .join("Arborclone")
        .join("logs")
        .join("take-over.log")
        .is_file());
    // Nothing of the previous install is left to start, or to see.
    assert!(!s.program.exists(), "its program files are gone");
    assert!(!s.base.join("Start Menu").join("Synclone.lnk").exists());
    assert!(!s.base.join("Desktop").join("Synclone.lnk").exists());
    assert_eq!(
        reg_query(&format!(r"{}\Uninstall\Synclone", s.key), "UninstallString"),
        None
    );
    assert_eq!(
        reg_query(&format!(r"{}\Synclone contributors\Synclone", s.key), ""),
        None
    );
    assert!(!s.places.previous_installed());

    // A second run finds nothing to do.
    let again = take_over_with(&s.data_parent, &pipe(), Some(&s.places), Some(COMMAND))
        .await
        .unwrap();
    assert!(!again.did_something(), "{:?}", again.lines);
    assert_eq!(
        reg_query(&format!(r"{}\Run", s.key), "Arborclone").as_deref(),
        Some(COMMAND)
    );
}

#[tokio::test]
async fn a_startup_entry_turned_off_in_task_manager_stays_off() {
    let s = setup(true);
    reg(&[
        "add",
        &format!(r"HKCU\{}\Run", s.key),
        "/v",
        "Synclone",
        "/d",
        "x --background",
        "/f",
    ]);
    // What Task Manager writes when it turns an entry off: 03 00 00 00 and
    // the time, in the last eight bytes.
    let off = "030000001122334455667788";
    reg(&[
        "add",
        &format!(r"HKCU\{}\StartupApproved\Run", s.key),
        "/v",
        "Synclone",
        "/t",
        "REG_BINARY",
        "/d",
        off,
        "/f",
    ]);
    let r = take_over_with(&s.data_parent, &pipe(), Some(&s.places), Some(COMMAND))
        .await
        .unwrap();
    assert!(r.lines.iter().any(|l| l.contains("off, as it was")), "{:?}", r.lines);
    assert_eq!(
        reg_query(&format!(r"{}\Run", s.key), "Arborclone").as_deref(),
        Some(COMMAND)
    );
    assert_eq!(
        reg_query(&format!(r"{}\StartupApproved\Run", s.key), "Arborclone").as_deref(),
        Some(off.to_uppercase().as_str())
    );
    assert_eq!(reg_query(&format!(r"{}\StartupApproved\Run", s.key), "Synclone"), None);
}

#[tokio::test]
async fn without_a_startup_entry_none_is_made() {
    let s = setup(true);
    take_over_with(&s.data_parent, &pipe(), Some(&s.places), Some(COMMAND))
        .await
        .unwrap();
    assert_eq!(reg_query(&format!(r"{}\Run", s.key), "Arborclone"), None);
}

#[tokio::test]
async fn with_nothing_of_the_previous_version_nothing_is_touched() {
    let s = setup(false);
    let r = take_over_with(&s.data_parent, &pipe(), Some(&s.places), Some(COMMAND))
        .await
        .unwrap();
    assert!(!r.did_something(), "{:?}", r.lines);
    assert_eq!(std::fs::read_dir(&s.data_parent).unwrap().count(), 0, "no folder made");
    assert_eq!(reg_query(&format!(r"{}\Run", s.key), "Arborclone"), None);
}

#[tokio::test]
async fn a_folder_that_is_not_plainly_its_install_is_left_alone() {
    let s = setup(true);
    std::fs::remove_file(s.program.join("uninstall.exe")).unwrap();
    let r = take_over_with(&s.data_parent, &pipe(), Some(&s.places), Some(COMMAND))
        .await
        .unwrap();
    assert!(s.program.join("Synclone.exe").is_file(), "left as it is");
    assert!(s.program.join("LICENSE").is_file());
    assert!(r.lines.iter().any(|l| l.contains("no uninstall.exe")), "{:?}", r.lines);
    // Its entry in Installed apps is kept with its files: a way back.
    assert!(reg_query(&format!(r"{}\Uninstall\Synclone", s.key), "UninstallString").is_some());
}

/// The previous service is asked to stop over its own pipe before
/// anything is ended.
#[tokio::test]
async fn the_previous_service_is_asked_to_stop_first() {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let s = setup(false);
    let name = pipe();
    let server = tokio::net::windows::named_pipe::ServerOptions::new()
        .first_pipe_instance(true)
        .create(&name)
        .unwrap();
    let asked = tokio::spawn(async move {
        server.connect().await.unwrap();
        let (r, mut w) = tokio::io::split(server);
        let mut line = String::new();
        BufReader::new(r).read_line(&mut line).await.unwrap();
        w.write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":null}\n")
            .await
            .unwrap();
        w.flush().await.unwrap();
        line
    });
    let r = take_over_with(&s.data_parent, &name, Some(&s.places), Some(COMMAND))
        .await
        .unwrap();
    let line = asked.await.unwrap();
    assert!(line.contains("\"shutdown\""), "{line}");
    assert_eq!(r.lines.first().map(String::as_str), Some("asked its service to stop"));
}

//! What Windows does to a registered sync folder that is renamed, released
//! or registered elsewhere: experiments E1 to E6 of
//! `docs/design/MOVE-FOLDER.md`. For the test machine only: it registers
//! its own sync roots (`test-<pid>-<n>`), in throwaway folders, with content
//! made here. No cloud, no rclone, no Arborclone data.
//!
//! `move_experiments <e1|e2|e3|e5|e6|copy> <base folder> [<base on another volume>]`

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() < 2 {
        eprintln!("move_experiments <e1|e2|e3|e5|e6|copy> <base folder> [<base on another volume>]");
        std::process::exit(2);
    }
    let other = a.get(2).map(std::path::PathBuf::from);
    x::run(&a[0], std::path::Path::new(&a[1]), other.as_deref());
}

#[cfg(windows)]
mod x {
    use std::io::Write;
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;
    use std::time::Instant;

    use cloud_filter::error::{CResult, CloudErrorKind};
    use cloud_filter::ext::FileExt;
    use cloud_filter::filter::{info, ticket, Request, SyncFilter};
    use cloud_filter::metadata::Metadata;
    use cloud_filter::placeholder::{ConvertOptions, PinOptions, PinState, Placeholder};
    use cloud_filter::placeholder_create_info::{BatchCreate, PlaceholderCreateInfo};
    use cloud_filter::root::{
        Connection, HydrationPolicy, HydrationType, PopulationType, ProtectionMode, SecurityId, Session, SyncRootId,
        SyncRootIdBuilder, SyncRootInfo,
    };
    use cloud_filter::utility::WriteAt;

    const SIZE: u64 = 10_000;
    const NO_RECALL: u32 = 0x0010_0000 | 0x0200_0000;

    #[derive(Default)]
    struct Counts {
        fetched: AtomicU32,
        listed: AtomicU32,
        renames: AtomicU32,
        deletes: AtomicU32,
    }

    struct F {
        c: Arc<Counts>,
        fill: usize,
    }

    impl SyncFilter for F {
        fn fetch_data(&self, req: Request, t: ticket::FetchData, _i: info::FetchData) -> CResult<()> {
            self.c.fetched.fetch_add(1, Ordering::SeqCst);
            let b = vec![b'c'; req.file_size() as usize];
            t.write_at(&b, 0).map_err(|_| CloudErrorKind::Unsuccessful)
        }
        fn fetch_placeholders(
            &self,
            req: Request,
            t: ticket::FetchPlaceholders,
            _i: info::FetchPlaceholders,
        ) -> CResult<()> {
            self.c.listed.fetch_add(1, Ordering::SeqCst);
            let ondemand = req
                .path()
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("ondemand"));
            let mut v: Vec<_> = (0..if ondemand { self.fill } else { 0 })
                .map(|n| ph(&format!("listed-{n:06}.bin"), SIZE))
                .collect();
            let _ = t.pass_with_placeholders(&mut v);
            Ok(())
        }
        fn rename(&self, _r: Request, t: ticket::Rename, _i: info::Rename) -> CResult<()> {
            self.c.renames.fetch_add(1, Ordering::SeqCst);
            t.pass().map_err(|_| CloudErrorKind::Unsuccessful)
        }
        fn delete(&self, _r: Request, t: ticket::Delete, _i: info::Delete) -> CResult<()> {
            self.c.deletes.fetch_add(1, Ordering::SeqCst);
            t.pass().map_err(|_| CloudErrorKind::Unsuccessful)
        }
    }

    fn ph(name: &str, size: u64) -> PlaceholderCreateInfo {
        PlaceholderCreateInfo::new(name)
            .metadata(Metadata::file().size(size))
            .mark_in_sync()
            .blob(name.as_bytes().to_vec())
    }
    fn phdir(name: &str) -> PlaceholderCreateInfo {
        PlaceholderCreateInfo::new(name)
            .metadata(Metadata::directory())
            .mark_in_sync()
            .blob(name.as_bytes().to_vec())
    }

    fn id(n: &str) -> SyncRootId {
        SyncRootIdBuilder::new("Synclone")
            .user_security_id(SecurityId::current_user().unwrap())
            .account_name(format!("test-{}-{n}", std::process::id()))
            .build()
    }

    fn register(id: &SyncRootId, root: &Path) -> Result<(), String> {
        let i = SyncRootInfo::default()
            .with_display_name("Move test")
            .with_icon(r"%SystemRoot%\system32\imageres.dll,197")
            .with_version("1")
            .with_hydration_type(HydrationType::Full)
            .with_hydration_policy(flagset::FlagSet::<HydrationPolicy>::default())
            .with_population_type(PopulationType::Full)
            .with_protection_mode(ProtectionMode::Personal)
            .with_allow_pinning(true)
            .with_path(root)
            .map_err(|e| e.to_string())?;
        id.register(i).map_err(|e| e.to_string())
    }

    fn connect(root: &Path, c: &Arc<Counts>, fill: usize) -> Result<Connection<F>, String> {
        Session::new()
            .connect(root, F { c: c.clone(), fill })
            .map_err(|e| e.to_string())
    }

    fn say(s: impl AsRef<str>) {
        println!("{}", s.as_ref());
        let _ = std::io::stdout().flush();
    }

    fn done<T, E: std::fmt::Display>(what: &str, r: Result<T, E>) -> bool {
        match &r {
            Ok(_) => say(format!("  {what}: OK")),
            Err(e) => say(format!("  {what}: REFUSED: {e}")),
        }
        r.is_ok()
    }

    /// Rename as another program would (its own process).
    fn rename_elsewhere(from: &Path, to: &Path) -> Result<(), String> {
        let o = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command"])
            .arg(format!(
                "try {{ [IO.Directory]::Move('{}','{}') }} catch {{ $_.Exception.InnerException.Message + ' ' + ('{{0:X8}}' -f $_.Exception.InnerException.HResult); exit 1 }}",
                from.display(),
                to.display()
            ))
            .output()
            .map_err(|e| e.to_string())?;
        if o.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&o.stdout).trim().to_string())
        }
    }

    /// Read as another program would; the first bytes or the error.
    fn read_elsewhere(p: &Path) -> String {
        let o = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command"])
            .arg(format!(
                "try {{ $b=[IO.File]::ReadAllBytes('{}'); \"read $($b.Length) bytes, first '$([char]$b[0])'\" }} catch {{ 'NOT READ: ' + $_.Exception.InnerException.Message }}",
                p.display()
            ))
            .output();
        o.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_else(|e| e.to_string())
    }

    fn state(p: &Path) -> String {
        let m = match std::fs::symlink_metadata(p) {
            Ok(m) => m,
            Err(e) => return format!("GONE ({:?})", e.raw_os_error()),
        };
        let a = m.file_attributes();
        let mut f = Vec::new();
        for (bit, n) in [
            (0x1, "readonly"),
            (0x2, "hidden"),
            (0x400, "reparse"),
            (0x1000, "offline"),
            (0x80000, "PINNED"),
            (0x100000, "UNPINNED"),
            (0x400000, "recall"),
        ] {
            if a & bit != 0 {
                f.push(n);
            }
        }
        // Asked without recalling anything.
        let info = std::fs::OpenOptions::new()
            .access_mode(0)
            .share_mode(7)
            .custom_flags(NO_RECALL)
            .open(p)
            .map(Placeholder::from)
            .map(|h| match h.info() {
                Ok(Some(i)) => format!(
                    "placeholder(in_sync={}, on_disk={}, identity={:?}, pin={:?})",
                    i.is_in_sync(),
                    i.on_disk_data_size(),
                    String::from_utf8_lossy(i.blob()),
                    i.pin_state()
                ),
                Ok(None) => "ordinary".into(),
                Err(e) => format!("info error {e}"),
            })
            .unwrap_or_else(|e| format!("not opened: {e}"));
        format!("size={} attr={a:#x}[{}] {info}", m.len(), f.join(","))
    }

    fn show(title: &str, drive: &Path) {
        say(format!("  -- {title}"));
        for n in KINDS {
            say(format!("     {n:<24} {}", state(&drive.join(n))));
        }
    }

    const KINDS: &[&str] = &[
        "",
        "cloud-only.bin",
        "downloaded.bin",
        "always-keep.bin",
        "freed.bin",
        "edited.bin",
        "ordinary.txt",
        "hidden-readonly.txt",
        "opened",
        "opened/cloud-only.bin",
        "opened/downloaded.bin",
        "ondemand",
        "made-here",
        "made-here/ordinary.txt",
        "made-here-synced",
    ];

    fn pin(p: &Path, s: PinState) {
        Placeholder::open(p)
            .unwrap()
            .mark_pin(s, PinOptions::default())
            .unwrap();
    }

    /// One of each kind of file in `root\Drive`.
    fn fill(root: &Path) -> PathBuf {
        phdir("Drive").create(root).unwrap();
        let d = root.join("Drive");
        // Opened once, so it counts as listed.
        let _ = Command::new("cmd").args(["/c", "dir"]).arg(&d).output();
        for n in [
            "cloud-only.bin",
            "downloaded.bin",
            "always-keep.bin",
            "freed.bin",
            "edited.bin",
        ] {
            ph(n, SIZE).create(&d).unwrap();
        }
        phdir("opened").has_no_children().create(&d).unwrap();
        phdir("ondemand").create(&d).unwrap();
        for n in ["cloud-only.bin", "downloaded.bin"] {
            ph(n, SIZE).create(d.join("opened")).unwrap();
        }
        for n in [
            "downloaded.bin",
            "always-keep.bin",
            "edited.bin",
            "opened/downloaded.bin",
        ] {
            Placeholder::open(d.join(n)).unwrap().hydrate(..).unwrap();
        }
        pin(&d.join("always-keep.bin"), PinState::Pinned);
        pin(&d.join("freed.bin"), PinState::Unpinned);
        std::fs::OpenOptions::new()
            .append(true)
            .open(d.join("edited.bin"))
            .unwrap()
            .write_all(b"edited")
            .unwrap();
        std::fs::write(d.join("ordinary.txt"), "ordinary").unwrap();
        std::fs::write(d.join("hidden-readonly.txt"), "ordinary").unwrap();
        let _ = Command::new("attrib")
            .args(["+h", "+r"])
            .arg(d.join("hidden-readonly.txt"))
            .output();
        std::fs::create_dir(d.join("made-here")).unwrap();
        std::fs::write(d.join("made-here/ordinary.txt"), "ordinary").unwrap();
        std::fs::create_dir(d.join("made-here-synced")).unwrap();
        let mut h = Placeholder::from(
            std::fs::OpenOptions::new()
                .access_mode(0)
                .share_mode(7)
                .custom_flags(NO_RECALL)
                .open(d.join("made-here-synced"))
                .unwrap(),
        );
        h.convert_to_placeholder(ConvertOptions::default().mark_in_sync(), None)
            .unwrap();
        d
    }

    fn windows_says(id: &SyncRootId, paths: &[&Path]) {
        say(format!(
            "  Windows' record: registered={:?}, path={:?}",
            id.is_registered().map_err(|e| e.to_string()),
            id.info().map(|i| i.path()).map_err(|e| e.to_string())
        ));
        for p in paths {
            say(format!(
                "  the folder's own mark at {}: {}",
                p.display(),
                match std::fs::OpenOptions::new()
                    .access_mode(0x80)
                    .share_mode(7)
                    .custom_flags(NO_RECALL)
                    .open(p)
                    .map_err(|e| e.to_string())
                    .and_then(|f| f.sync_root_info().map_err(|e| e.to_string()))
                {
                    Ok(None) => "not a sync root".into(),
                    Ok(Some(i)) => format!(
                        "sync root of {:?}, file id {:#x}",
                        i.provider_name().to_string_lossy(),
                        i.file_id()
                    ),
                    Err(e) => format!("none ({e})"),
                }
            ));
        }
    }

    pub fn run(what: &str, base: &Path, other: Option<&Path>) {
        std::fs::create_dir_all(base).unwrap();
        let t = Instant::now();
        say(format!("=== {what} in {}", base.display()));
        match what {
            "e1" => e1(base),
            "e2" => e2(base, other),
            "e3" => e3(base),
            "e5" => e5(base),
            "e6" => e6(base),
            "copy" => copy(base, other.expect("another volume")),
            _ => panic!("unknown experiment {what}"),
        }
        say(format!("=== {what} ended after {:.1} s", t.elapsed().as_secs_f32()));
    }

    fn e1(base: &Path) {
        let c = Arc::new(Counts::default());
        for connected in [true, false] {
            let n = if connected { "running" } else { "stopped" };
            say(format!("E1 rename the registered folder, service {n}"));
            let (a, b) = (base.join(format!("e1-{n}-A")), base.join(format!("e1-{n}-B")));
            std::fs::create_dir_all(&a).unwrap();
            let id = id(&format!("e1{n}"));
            register(&id, &a).unwrap();
            let mut conn = Some(connect(&a, &c, 3).unwrap());
            fill(&a);
            show("before", &a.join("Drive"));
            if !connected {
                conn.take();
            }
            let moved = done("rename by another program", rename_elsewhere(&a, &b))
                || done("rename by the service's own process", std::fs::rename(&a, &b));
            windows_says(&id, &[&a, &b]);
            if moved {
                show("after the rename", &b.join("Drive"));
                say(format!(
                    "  open cloud-only.bin at the new path: {}",
                    read_elsewhere(&b.join("Drive/cloud-only.bin"))
                ));
                conn.take();
                match connect(&b, &c, 3) {
                    Ok(k) => {
                        say("  connecting at the new path without registering: OK");
                        say(format!(
                            "  open freed.bin: {}",
                            read_elsewhere(&b.join("Drive/freed.bin"))
                        ));
                        say(format!(
                            "  open ondemand/: {}",
                            read_elsewhere(&b.join("Drive/ondemand/listed-000000.bin"))
                        ));
                        drop(k);
                    }
                    Err(e) => say(format!(
                        "  connecting at the new path without registering: REFUSED: {e}"
                    )),
                }
                done(
                    "register the same ID at the new path, over the old record",
                    register(&id, &b),
                );
                windows_says(&id, &[&a, &b]);
                show("after registering at the new path", &b.join("Drive"));
                match connect(&b, &c, 3) {
                    Ok(k) => {
                        say(format!(
                            "  open opened/cloud-only.bin: {}",
                            read_elsewhere(&b.join("Drive/opened/cloud-only.bin"))
                        ));
                        show("after opening one", &b.join("Drive"));
                        drop(k);
                    }
                    Err(e) => say(format!("  connecting: REFUSED: {e}")),
                }
                // Something else at the old path: is it taken for the folder?
                std::fs::create_dir_all(&a).unwrap();
                windows_says(&id, &[&a, &b]);
            }
            drop(conn);
            done("unregister", id.unregister());
        }
        say("E1b an empty folder where the registered one was deleted");
        let a = base.join("e1-empty");
        std::fs::create_dir_all(&a).unwrap();
        let id = id("e1empty");
        register(&id, &a).unwrap();
        windows_says(&id, &[&a]);
        done("delete it", std::fs::remove_dir_all(&a));
        windows_says(&id, &[&a]);
        std::fs::create_dir_all(&a).unwrap();
        windows_says(&id, &[&a]);
        done("connect to the empty one", connect(&a, &c, 0).map(drop));
        done("unregister", id.unregister());
    }

    fn e2(base: &Path, other: Option<&Path>) {
        let c = Arc::new(Counts::default());
        say("E2a register the same ID elsewhere while the old folder is registered (service stopped)");
        let (a, b) = (base.join("e2-A"), base.join("e2-B"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let i = id("e2");
        register(&i, &a).unwrap();
        let conn = connect(&a, &c, 3).unwrap();
        fill(&a);
        drop(conn);
        done("register at B without unregistering A", register(&i, &b));
        windows_says(&i, &[&a, &b]);
        show("the old folder", &a.join("Drive"));
        say("E2b move the drive's folder from A into B, both sync roots of ours, neither released");
        let i2 = id("e2second");
        let (a2, b2) = (base.join("e2b-A"), base.join("e2b-B"));
        std::fs::create_dir_all(&a2).unwrap();
        std::fs::create_dir_all(&b2).unwrap();
        register(&i2, &a2).unwrap();
        let conn = connect(&a2, &c, 3).unwrap();
        fill(&a2);
        drop(conn);
        let i3 = id("e2third");
        register(&i3, &b2).unwrap();
        for service in ["stopped", "running at B"] {
            let k = (service != "stopped").then(|| connect(&b2, &c, 3).unwrap());
            if done(
                &format!("rename the drive's folder, service {service}"),
                std::fs::rename(a2.join("Drive"), b2.join("Drive")),
            ) {
                show("in B", &b2.join("Drive"));
                let k = k.or_else(|| connect(&b2, &c, 3).ok());
                say(format!(
                    "  open cloud-only.bin in B: {}",
                    read_elsewhere(&b2.join("Drive/cloud-only.bin"))
                ));
                say(format!(
                    "  open ondemand/ in B: {}",
                    read_elsewhere(&b2.join("Drive/ondemand/listed-000000.bin"))
                ));
                show("in B after opening", &b2.join("Drive"));
                drop(k);
                break;
            }
        }
        for i in [&i, &i2, &i3] {
            done("unregister", i.unregister());
        }
        if let Some(o) = other {
            say("E2c rename and copy a cloud-only file to another volume, service running, then stopped");
            std::fs::create_dir_all(o).unwrap();
            let a = base.join("e2c-A");
            std::fs::create_dir_all(&a).unwrap();
            let i = id("e2c");
            register(&i, &a).unwrap();
            let k = connect(&a, &c, 3).unwrap();
            let d = fill(&a);
            let before = c.fetched.load(Ordering::SeqCst);
            done(
                "rename to the other volume",
                std::fs::rename(d.join("cloud-only.bin"), o.join("cloud-only.bin")),
            );
            done(
                "copy a cloud-only file to the other volume",
                std::fs::copy(d.join("cloud-only.bin"), o.join("copied.bin")),
            );
            say(format!(
                "  downloads this caused: {}",
                c.fetched.load(Ordering::SeqCst) - before
            ));
            say(format!("  the copy: {}", state(&o.join("copied.bin"))));
            drop(k);
            done(
                "copy a cloud-only file with the service stopped",
                std::fs::copy(d.join("opened/cloud-only.bin"), o.join("stopped.bin")),
            );
            done("unregister", i.unregister());
        }
    }

    fn e3(base: &Path) {
        let c = Arc::new(Counts::default());
        for (n, title) in [
            (
                "winrt",
                "E3a unregister as Arborclone does (WinRT), folder not walked first",
            ),
            ("cfapi", "E3b CfUnregisterSyncRoot"),
            ("connected", "E3c unregister while connected"),
        ] {
            say(title);
            let a = base.join(format!("e3-{n}"));
            std::fs::create_dir_all(&a).unwrap();
            let i = id(&format!("e3{n}"));
            register(&i, &a).unwrap();
            let mut k = Some(connect(&a, &c, 3).unwrap());
            let d = fill(&a);
            show("before", &d);
            if n != "connected" {
                k.take();
                show("service stopped", &d);
            }
            if n == "cfapi" {
                done("CfUnregisterSyncRoot", unsafe {
                    windows::Win32::Storage::CloudFilters::CfUnregisterSyncRoot(&windows::core::HSTRING::from(
                        a.as_os_str(),
                    ))
                });
            } else {
                done("unregister", i.unregister());
            }
            show("after", &d);
            for f in [
                "cloud-only.bin",
                "downloaded.bin",
                "edited.bin",
                "opened/downloaded.bin",
            ] {
                if d.join(f).exists() {
                    say(format!("  open {f}: {}", read_elsewhere(&d.join(f))));
                }
            }
            windows_says(&i, &[&a]);
            drop(k);
            let _ = i.unregister();
        }
    }

    fn e5(base: &Path) {
        let c = Arc::new(Counts::default());
        let a = base.join("e5");
        std::fs::create_dir_all(&a).unwrap();
        let i = id("e5");
        register(&i, &a).unwrap();
        let k = connect(&a, &c, 10_000).unwrap();
        let t = Instant::now();
        for d in 0..100 {
            let name = format!("d{d:03}");
            phdir(&name).has_no_children().create(&a).unwrap();
            let mut v: Vec<_> = (0..1000).map(|n| ph(&format!("f{n:04}.bin"), SIZE)).collect();
            v.create(a.join(&name)).unwrap();
        }
        say(format!(
            "  100,000 cloud-only files in 100 folders, all made at once: {:.1} s",
            t.elapsed().as_secs_f32()
        ));
        let t = Instant::now();
        for d in 0..1000 {
            phdir(&format!("ondemand{d:04}")).create(&a).unwrap();
        }
        say(format!(
            "  1,000 folders that fill when opened: {:.2} s",
            t.elapsed().as_secs_f32()
        ));
        let t = Instant::now();
        let o = Command::new("cmd")
            .args(["/c", "dir /b"])
            .arg(a.join("ondemand0000"))
            .output()
            .unwrap();
        say(format!(
            "  opening one with 10,000 files: {:.1} s, {} shown",
            t.elapsed().as_secs_f32(),
            String::from_utf8_lossy(&o.stdout).lines().count()
        ));
        drop(k);
        let t = Instant::now();
        done("unregister with 110,000 cloud-only files", i.unregister());
        say(format!("  that took {:.1} s", t.elapsed().as_secs_f32()));
        let left: usize = (0..100)
            .map(|d| {
                std::fs::read_dir(a.join(format!("d{d:03}")))
                    .map(|r| r.count())
                    .unwrap_or(0)
            })
            .sum();
        say(format!("  cloud-only files left in the 100 folders: {left}"));
    }

    /// Registers at A, waits for a line, moves the registration to B, waits,
    /// unregisters: a script looks at Explorer in between.
    fn e6(base: &Path) {
        let (a, b) = (base.join("e6-A"), base.join("e6-B"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let wait = |n: &str| {
            say(format!("READY {n}"));
            std::fs::write(base.join(format!("ready-{n}")), "").unwrap();
            let go = base.join(format!("go-{n}"));
            let t = Instant::now();
            while !go.exists() && t.elapsed().as_secs() < 120 {
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
        };
        let i = id("e6");
        register(&i, &a).unwrap();
        say(format!("ID {}", i.to_os_string().to_string_lossy()));
        wait("A");
        done("unregister", i.unregister());
        done("register at B", register(&i, &b));
        wait("B");
        done("unregister", i.unregister());
        wait("end");
    }

    /// File times on a copy to another volume, and who may open a new
    /// folder there.
    fn copy(base: &Path, other: &Path) {
        std::fs::create_dir_all(other).unwrap();
        let ns = |p: &Path| std::fs::metadata(p).unwrap().last_write_time();
        let mut same = (0, 0);
        for n in 0..200u64 {
            let f = base.join(format!("time-{n}.txt"));
            std::fs::write(&f, "x").unwrap();
            let t = std::time::UNIX_EPOCH + std::time::Duration::from_nanos(1_700_000_000_123_456_700 + n * 100);
            std::fs::OpenOptions::new()
                .write(true)
                .open(&f)
                .unwrap()
                .set_modified(t)
                .unwrap();
            let g = other.join(format!("time-{n}.txt"));
            std::fs::copy(&f, &g).unwrap();
            same.0 += u32::from(ns(&f) == ns(&g));
            // As the move would: written by us, flushed, the time set.
            let h = other.join(format!("own-{n}.txt"));
            let mut w = std::fs::File::create(&h).unwrap();
            w.write_all(&std::fs::read(&f).unwrap()).unwrap();
            w.set_modified(std::fs::metadata(&f).unwrap().modified().unwrap())
                .unwrap();
            w.sync_all().unwrap();
            drop(w);
            same.1 += u32::from(ns(&f) == ns(&h));
        }
        say(format!(
            "  modified time exactly kept: CopyFile {}/200, own copy {}/200",
            same.0, same.1
        ));
        for p in [base, other] {
            let o = Command::new("icacls").arg(p).output().unwrap();
            say(format!("  rights:\n{}", String::from_utf8_lossy(&o.stdout).trim_end()));
        }
    }
}

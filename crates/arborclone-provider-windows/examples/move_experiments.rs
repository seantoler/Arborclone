//! What Windows does to a registered sync folder that is renamed, released
//! or registered elsewhere: experiments E1 to E10 of
//! `docs/design/MOVE-FOLDER.md`. For the test machine only: it registers
//! its own sync roots (`test-<pid>-<n>`), in throwaway folders, with content
//! made here. No cloud, no rclone, no Arborclone data.
//!
//! `move_experiments <e1|e2|e3|e5|e6|e7|e8run|e8check|e9|e10serve|e10break|copy> <base folder> [<base on another volume>]`

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() < 2 {
        eprintln!(
            "move_experiments <e1|e2|e3|e5|e6|e7|e8run|e8check|e9|e10serve|e10break|copy> <base folder> [<base on another volume>]"
        );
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
            "e7" => e7(base),
            "e8run" => e8run(base),
            "e8check" => e8check(base),
            "e9" => e9(base, other.expect("another volume")),
            "e10serve" => e10serve(base),
            "e10break" => e10break(base),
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

    /// The move's own rename: never over anything that is there.
    fn move_no_overwrite(from: &Path, to: &Path) -> Result<(), String> {
        use windows::core::HSTRING;
        use windows::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_WRITE_THROUGH};
        unsafe {
            MoveFileExW(
                &HSTRING::from(from.as_os_str()),
                &HSTRING::from(to.as_os_str()),
                MOVEFILE_WRITE_THROUGH,
            )
        }
        .map_err(|e| e.to_string())
    }

    fn states(drive: &Path) -> Vec<(String, String)> {
        KINDS.iter().map(|n| (n.to_string(), state(&drive.join(n)))).collect()
    }

    fn differences(before: &[(String, String)], after: &[(String, String)]) -> bool {
        let mut same = true;
        for (b, a) in before.iter().zip(after) {
            if a != b {
                same = false;
                say(format!("     CHANGED {}: {}  ->  {}", b.0, b.1, a.1));
            }
        }
        if same {
            say("     every kind of file exactly as before");
        }
        same
    }

    fn where_is(a: &Path, b: &Path) -> String {
        match (a.exists(), b.exists()) {
            (true, false) => "the old place only".into(),
            (false, true) => "the new place only".into(),
            (true, true) => "BOTH PLACES".into(),
            (false, false) => "NEITHER PLACE".into(),
        }
    }

    /// The registered folder into another parent folder, with things open.
    fn e7(base: &Path) {
        let c = Arc::new(Counts::default());
        let cases = [
            "nothing open",
            "a file open, all sharing",
            "a file open for reading, no delete sharing",
            "a file open for writing",
            "a console standing in a folder",
            "an Explorer window",
        ];
        for connected in [true, false] {
            for (n, case) in cases.iter().enumerate() {
                let service = if connected { "running" } else { "stopped" };
                say(format!("E7 into another parent, service {service}, {case}"));
                let own = base.join(format!("e7-{service}-{n}"));
                let (a, b) = (own.join("p1/A"), own.join("p2/deeper/A"));
                std::fs::create_dir_all(&a).unwrap();
                std::fs::create_dir_all(b.parent().unwrap()).unwrap();
                let i = id(&format!("e7{service}{n}"));
                register(&i, &a).unwrap();
                let mut k = Some(connect(&a, &c, 3).unwrap());
                let d = fill(&a);
                let before = states(&d);
                if !connected {
                    k.take();
                }
                let f = d.join("downloaded.bin");
                let mut file = None;
                let mut program = None;
                match n {
                    1 => file = Some(std::fs::OpenOptions::new().read(true).share_mode(7).open(&f).unwrap()),
                    2 => file = Some(std::fs::OpenOptions::new().read(true).share_mode(1).open(&f).unwrap()),
                    3 => file = Some(std::fs::OpenOptions::new().append(true).share_mode(1).open(&f).unwrap()),
                    4 => {
                        program = Some(
                            Command::new("ping.exe")
                                .args(["-n", "60", "127.0.0.1"])
                                .current_dir(d.join("made-here"))
                                .stdout(std::process::Stdio::null())
                                .spawn()
                                .unwrap(),
                        )
                    }
                    5 => {
                        let _ = Command::new("explorer.exe").arg(d.join("made-here")).status();
                        std::thread::sleep(std::time::Duration::from_secs(4));
                    }
                    _ => {}
                }
                let ok = done("rename", move_no_overwrite(&a, &b));
                say(format!("  the folder is in {}", where_is(&a, &b)));
                if !ok {
                    differences(&before, &states(&d));
                    drop(file.take());
                    if let Some(mut p) = program.take() {
                        let _ = p.kill();
                        let _ = p.wait();
                    }
                    if n == 5 {
                        close_explorer_windows();
                    }
                    std::thread::sleep(std::time::Duration::from_millis(500));
                    done("rename again, nothing open now", move_no_overwrite(&a, &b));
                    say(format!("  the folder is in {}", where_is(&a, &b)));
                }
                if b.exists() {
                    differences(&before, &states(&b.join("Drive")));
                    k.take();
                    done("register at the new place", register(&i, &b));
                    match connect(&b, &c, 3) {
                        Ok(k2) => {
                            for f in ["cloud-only.bin", "edited.bin", "opened/cloud-only.bin"] {
                                say(format!("  open {f}: {}", read_elsewhere(&b.join("Drive").join(f))));
                            }
                            say(format!(
                                "  open ondemand/: {}",
                                read_elsewhere(&b.join("Drive/ondemand/listed-000000.bin"))
                            ));
                            drop(k2);
                        }
                        Err(e) => say(format!("  connecting: REFUSED: {e}")),
                    }
                }
                drop(file);
                if let Some(mut p) = program {
                    let _ = p.kill();
                    let _ = p.wait();
                }
                if n == 5 {
                    close_explorer_windows();
                }
                drop(k);
                done("unregister", i.unregister());
            }
        }
        // Something in the way: never overwritten.
        let (a, b) = (base.join("e7-way/A"), base.join("e7-way/B"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        done("rename onto an empty folder", move_no_overwrite(&a, &b));
    }

    fn close_explorer_windows() {
        let _ = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command"])
            .arg("(New-Object -ComObject Shell.Application).Windows() | ForEach-Object { $_.Quit() }")
            .output();
    }

    /// A small file written so that it is there after a power loss.
    fn write_safely(p: &Path, text: &str) {
        let t = p.with_extension("new");
        let mut f = std::fs::File::create(&t).unwrap();
        f.write_all(text.as_bytes()).unwrap();
        f.sync_all().unwrap();
        drop(f);
        std::fs::rename(&t, p).unwrap();
        std::fs::OpenOptions::new()
            .write(true)
            .open(p)
            .unwrap()
            .sync_all()
            .unwrap();
    }

    fn e8_id() -> SyncRootId {
        SyncRootIdBuilder::new("Synclone")
            .user_security_id(SecurityId::current_user().unwrap())
            .account_name("test-1-e8")
            .build()
    }

    fn many(d: &Path) -> PathBuf {
        d.join("made-here")
    }

    /// Moves the folder there and back without end, each rename written down
    /// before and after, as the move will do it. The host cuts the power.
    fn e8run(base: &Path) {
        let c = Arc::new(Counts::default());
        let (a, b) = (base.join("p1/A"), base.join("p2/deeper/A"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(b.parent().unwrap()).unwrap();
        let i = e8_id();
        register(&i, &a).unwrap();
        let mut k = connect(&a, &c, 3).unwrap();
        let d = fill(&a);
        for n in 0..500 {
            let mut f = std::fs::File::create(many(&d).join(format!("m{n:03}.txt"))).unwrap();
            f.write_all(format!("content of {n}").as_bytes()).unwrap();
            f.sync_all().unwrap();
        }
        let list: String = states(&d).iter().map(|(n, s)| format!("{n}\t{s}\n")).collect();
        write_safely(&base.join("expect.txt"), &list);
        say("READY");
        std::fs::write(base.join("ready"), "").unwrap();
        while !base.join("go").exists() {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let mut n = 0u32;
        loop {
            n += 1;
            let (from, to) = if n % 2 == 1 { (&a, &b) } else { (&b, &a) };
            write_safely(&base.join("before.txt"), &format!("{n}"));
            move_no_overwrite(from, to).unwrap();
            drop(k);
            register(&i, to).unwrap();
            k = connect(to, &c, 3).unwrap();
            write_safely(&base.join("after.txt"), &format!("{n}"));
        }
    }

    /// After the power loss: is the folder in exactly one place, the one the
    /// record allows, and whole?
    fn e8check(base: &Path) {
        let (a, b) = (base.join("p1/A"), base.join("p2/deeper/A"));
        let num = |n: &str| {
            std::fs::read_to_string(base.join(n))
                .ok()
                .and_then(|t| t.trim().parse::<u32>().ok())
        };
        // The control: the power was cut with no rename ever begun.
        let control = base.ends_with("e8-0");
        let (mut before, mut after) = (num("before.txt"), num("after.txt"));
        say(format!("  written down: started {before:?}, finished {after:?}"));
        if control {
            before = before.or(Some(0));
            after = after.or(Some(0));
        }
        // `exists` calls every error "not there": say which one it is.
        for p in [&a, &b] {
            say(format!(
                "  {}: {:?}",
                p.display(),
                std::fs::symlink_metadata(p).map(|m| m.file_attributes())
            ));
        }
        say(format!("  the folder is in {}", where_is(&a, &b)));
        let (Some(before), true) = (before, a.exists() != b.exists()) else {
            say("  RESULT: BAD");
            return;
        };
        let at = if b.exists() { &b } else { &a };
        // Odd renames end at B, even ones at A.
        let fits = |n: u32| (n % 2 == 1) == b.exists();
        let mut good = if after == Some(before) {
            fits(before)
        } else {
            after.unwrap_or(0) + 1 == before
        };
        say(format!("  the record fits: {good}"));
        let want: Vec<(String, String)> = std::fs::read_to_string(base.join("expect.txt"))
            .unwrap()
            .lines()
            .filter_map(|l| l.split_once('\t').map(|(n, s)| (n.to_string(), s.to_string())))
            .collect();
        let d = at.join("Drive");
        // Everything as it was, and every small file with its content?
        let look = |when: &str| {
            say(format!("  -- {when}"));
            let same = differences(&want, &states(&d));
            let mut whole = 0;
            let mut errors = std::collections::BTreeMap::<String, u32>::new();
            for n in 0..500 {
                match std::fs::read_to_string(many(&d).join(format!("m{n:03}.txt"))) {
                    Ok(t) if t == format!("content of {n}") => whole += 1,
                    Ok(_) => *errors.entry("OTHER CONTENT".into()).or_default() += 1,
                    Err(e) => *errors.entry(e.to_string()).or_default() += 1,
                }
            }
            say(format!("  small files with their content: {whole} of 500 {errors:?}"));
            say(format!(
                "  LOOK {when}: {}",
                if same && whole == 500 { "ALL THERE" } else { "NOT ALL" }
            ));
            same && whole == 500
        };
        let i = e8_id();
        windows_says(&i, &[&a, &b]);
        if !look("at once, nothing registered or connected") {
            say(format!(
                "  another program reads ordinary.txt: {}",
                read_elsewhere(&d.join("ordinary.txt"))
            ));
            std::thread::sleep(std::time::Duration::from_secs(30));
            look("30 s later, still nothing done");
        }
        let c = Arc::new(Counts::default());
        good &= done("register where it was found", register(&i, at));
        look("registered, not connected");
        match connect(at, &c, 3) {
            Ok(k) => {
                // What counts: this is how the service will see it.
                good &= look("registered and connected");
                for f in [
                    "cloud-only.bin",
                    "freed.bin",
                    "edited.bin",
                    "ondemand/listed-000000.bin",
                ] {
                    let r = read_elsewhere(&d.join(f));
                    good &= r.starts_with("read ");
                    say(format!("  open {f}: {r}"));
                }
                drop(k);
            }
            Err(e) => {
                good = false;
                say(format!("  connecting: REFUSED: {e}"));
            }
        }
        done("unregister", i.unregister());
        say(format!("  RESULT: {}", if good { "GOOD" } else { "BAD" }));
    }

    /// Another sync program, with its own registered folder, that serves its
    /// files until `stop` is there: 60 folders nobody has opened, each with
    /// cloud-only files. Started again after a power cut it goes on.
    fn e10serve(base: &Path) {
        let root = base.join("Other sync program");
        let new = !root.exists();
        std::fs::create_dir_all(&root).unwrap();
        let i = SyncRootIdBuilder::new("OtherSyncProgram")
            .user_security_id(SecurityId::current_user().unwrap())
            .account_name("test-1-e10")
            .build();
        if new {
            register(&i, &root).unwrap();
        }
        let c = Arc::new(Counts::default());
        let k = connect(&root, &c, 2).unwrap();
        if new {
            for n in 0..60 {
                phdir(&format!("ondemand-{n:02}")).create(&root).unwrap();
            }
        }
        say("READY");
        std::fs::write(base.join("ready"), "").unwrap();
        while !base.join("stop").exists() {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        say(format!(
            "  asked for {} folders and {} files",
            c.listed.load(Ordering::SeqCst),
            c.fetched.load(Ordering::SeqCst)
        ));
        drop(k);
    }

    /// The control: a folder renamed to a longer path and connected without
    /// the short connection before it, which is what must not happen.
    fn e10break(base: &Path) {
        let c = Arc::new(Counts::default());
        let (a, b) = (base.join("A"), base.join("a longer path/A"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(b.parent().unwrap()).unwrap();
        let i = id("e10");
        register(&i, &a).unwrap();
        let k = connect(&a, &c, 3).unwrap();
        fill(&a);
        drop(k);
        move_no_overwrite(&a, &b).unwrap();
        register(&i, &b).unwrap();
        let k = connect(&b, &c, 3).unwrap();
        say("READY");
        std::fs::write(base.join("ready"), "").unwrap();
        while !base.join("stop").exists() {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        drop(k);
        done("unregister", i.unregister());
    }

    /// The move to another disk: the same ID registered there while the old
    /// folder is whole; can the old one then be released by its path, and
    /// does the new one stay as it is?
    fn e9(base: &Path, other: &Path) {
        for old_running in [false, true] {
            let c = Arc::new(Counts::default());
            let n = if old_running { "running" } else { "stopped" };
            say(format!("E9 the new place registered with the old service {n}"));
            let (a, b) = (base.join(format!("e9-{n}")), other.join(format!("e9-{n}")));
            std::fs::create_dir_all(&a).unwrap();
            std::fs::create_dir_all(&b).unwrap();
            let i = id(&format!("e9{n}"));
            register(&i, &a).unwrap();
            let mut old = Some(connect(&a, &c, 3).unwrap());
            let d = fill(&a);
            let before = states(&d);
            if !old_running {
                old.take();
            }
            if !done("register the same ID on the other disk", register(&i, &b)) {
                let _ = i.unregister();
                continue;
            }
            windows_says(&i, &[&a, &b]);
            let new = connect(&b, &c, 3);
            say(format!(
                "  connect to the new one: {}",
                new.as_ref()
                    .map(|_| "OK".to_string())
                    .unwrap_or_else(|e| format!("REFUSED: {e}"))
            ));
            phdir("Drive").has_no_children().create(&b).unwrap();
            ph("cloud-only.bin", SIZE).create(b.join("Drive")).unwrap();
            ph("second.bin", SIZE).create(b.join("Drive")).unwrap();
            say("  the old folder meanwhile:");
            differences(&before, &states(&d));
            if old_running {
                say(format!(
                    "  open a cloud-only file in the old one: {}",
                    read_elsewhere(&d.join("cloud-only.bin"))
                ));
                old.take();
            } else {
                // Going back: the old one can be served again as it is.
                match connect(&a, &c, 3) {
                    Ok(k) => {
                        say(format!(
                            "  going back, open a cloud-only file in the old one: {}",
                            read_elsewhere(&d.join("cloud-only.bin"))
                        ));
                        drop(k);
                    }
                    Err(e) => say(format!("  going back: connecting to the old one REFUSED: {e}")),
                }
            }
            done("release the old one by its path (CfUnregisterSyncRoot)", unsafe {
                windows::Win32::Storage::CloudFilters::CfUnregisterSyncRoot(&windows::core::HSTRING::from(
                    a.as_os_str(),
                ))
            });
            show("the old folder now", &d);
            windows_says(&i, &[&a, &b]);
            say(format!(
                "  open a cloud-only file in the new one: {}",
                read_elsewhere(&b.join("Drive/cloud-only.bin"))
            ));
            drop(new);
            match connect(&b, &c, 3) {
                Ok(k) => {
                    say(format!(
                        "  connected to the new one again; open another: {}",
                        read_elsewhere(&b.join("Drive/second.bin"))
                    ));
                    drop(k);
                }
                Err(e) => say(format!("  connecting to the new one again: REFUSED: {e}")),
            }
            done("unregister", i.unregister());
        }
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

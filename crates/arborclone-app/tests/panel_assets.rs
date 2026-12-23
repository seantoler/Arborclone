//! What the tray panel bundles (D-087): the design tokens, the two fonts
//! with their licences, the logo's leaf, and the cloud services' logos with
//! their manifest (source, brand guidelines, hash) for the weekly check.

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

fn app() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

fn repo() -> PathBuf {
    app().join("../..")
}

fn read(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn sha256(p: &Path) -> String {
    let bytes = std::fs::read(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// `--name:value` declarations of a CSS block, in order.
fn declarations(block: &str) -> Vec<String> {
    block
        .split(';')
        .map(|d| d.trim().trim_matches(['{', '}']).trim().to_string())
        .filter(|d| d.starts_with("--"))
        .collect()
}

fn blocks(css: &str) -> (Vec<String>, Vec<String>) {
    let light = &css[css.find(":root{").expect(":root")..];
    let light = &light[..light.find('}').unwrap()];
    let dark = &css[css.find("[data-theme=\"dark\"]{").expect("dark block")..];
    let dark = &dark[..dark.find('}').unwrap()];
    (declarations(light), declarations(dark))
}

/// The tokens ship as the canvas exported them, less the two mockup-only
/// families tokens.css itself says not to ship.
#[test]
fn the_tokens_are_the_designs_less_the_mockup_only_ones() {
    let design = read(&repo().join("docs/design/tokens.css"));
    let shipped = read(&app().join("ui/tokens.css"));
    let mockup = |d: &String| d.starts_with("--color-logo-") || d.starts_with("--color-taskbar");
    let (dl, dd) = blocks(&design);
    let (sl, sd) = blocks(&shipped);
    assert_eq!(
        sl,
        dl.iter().filter(|d| !mockup(d)).cloned().collect::<Vec<_>>(),
        "light"
    );
    assert_eq!(
        sd,
        dd.iter().filter(|d| !mockup(d)).cloned().collect::<Vec<_>>(),
        "dark"
    );
    assert!(sl.iter().any(|d| d == "--color-accent:#2A4E1C"));
    assert!(sd.iter().any(|d| d == "--color-accent:#B9F4CE"));
    assert!(!shipped.contains("--color-logo-") && !shipped.contains("--color-taskbar"));
}

#[test]
fn figtree_and_besley_are_bundled_with_their_licences() {
    let css = read(&app().join("ui/kit.css"));
    for (file, family, weight) in [
        ("Figtree-Regular.woff2", "Figtree", 400),
        ("Figtree-Medium.woff2", "Figtree", 500),
        ("Figtree-SemiBold.woff2", "Figtree", 600),
        ("Figtree-Bold.woff2", "Figtree", 700),
        // The real 600, never a synthesized bold (DESIGN.md section 5).
        ("Besley-SemiBold.woff2", "Besley", 600),
    ] {
        let bytes = std::fs::read(app().join("ui/fonts").join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
        assert_eq!(&bytes[..4], b"wOF2", "{file} is WOFF2");
        let face = css
            .split("@font-face")
            .find(|f| f.contains(&format!("fonts/{file}")))
            .unwrap_or_else(|| panic!("no @font-face for {file}"));
        assert!(face.contains(&format!("font-family: \"{family}\"")), "{file}");
        assert!(face.contains(&format!("font-weight: {weight}")), "{file}");
    }
    assert!(css.contains("font-synthesis: none"), "no synthesized weights");
    for f in ["Figtree-OFL.txt", "Besley-OFL.txt"] {
        assert!(
            read(&repo().join("licenses").join(f)).contains("SIL OPEN FONT LICENSE Version 1.1"),
            "{f}"
        );
    }
    let notices = read(&repo().join("THIRD-PARTY-NOTICES.md"));
    assert!(notices.contains("licenses/Figtree-OFL.txt") && notices.contains("licenses/Besley-OFL.txt"));
}

#[test]
fn the_first_run_card_uses_the_logos_own_leaf() {
    assert_eq!(
        std::fs::read(app().join("ui/img/arborclone-leaf.svg")).unwrap(),
        std::fs::read(repo().join("docs/design/arborclone-leaf.svg")).unwrap(),
        "the owner's file, unchanged"
    );
}

#[derive(serde::Deserialize)]
struct Logo {
    service: String,
    rclone_type: String,
    #[serde(default)]
    s3_provider: Option<String>,
    file: String,
    sha256: String,
    source_url: String,
    guidelines_url: String,
    retrieved: String,
}

fn manifest() -> Vec<Logo> {
    serde_json::from_str(&read(&app().join("ui/logos/manifest.json"))).expect("manifest.json")
}

#[test]
fn every_bundled_logo_is_in_the_manifest_with_its_source_and_hash() {
    let m = manifest();
    let services: Vec<&str> = m.iter().map(|l| l.service.as_str()).collect();
    assert_eq!(
        services,
        vec![
            "Drime",
            "OneDrive",
            "Google Drive",
            "Dropbox",
            "Box",
            "pCloud",
            "MEGA",
            "Proton Drive",
            "Koofr",
            "Amazon S3",
            "Backblaze B2"
        ]
    );
    for l in &m {
        let f = app().join("ui/logos").join(&l.file);
        assert_eq!(
            sha256(&f),
            l.sha256,
            "{}: the bundled file is the one recorded",
            l.service
        );
        assert!(l.source_url.starts_with("https://"), "{}", l.service);
        assert!(l.guidelines_url.starts_with("https://"), "{}", l.service);
        assert_eq!(l.retrieved.len(), 10, "{}: a date", l.service);
    }
    // Nothing in the folder that the manifest does not list.
    let mut files: Vec<String> = std::fs::read_dir(app().join("ui/logos"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| n != "manifest.json")
        .collect();
    files.sort();
    let mut listed: Vec<String> = m.iter().map(|l| l.file.clone()).collect();
    listed.sort();
    assert_eq!(files, listed);
}

#[test]
fn the_panel_picks_logos_as_the_manifest_says() {
    for l in manifest() {
        if l.s3_provider.is_some() {
            // Waits for the service to say which S3 provider a drive uses.
            assert_eq!(arborclone_app::panel::logo_for(&l.rclone_type), None, "{}", l.service);
        } else {
            assert_eq!(
                arborclone_app::panel::logo_for(&l.rclone_type),
                Some(l.file.as_str()),
                "{}",
                l.service
            );
        }
    }
}

#[test]
fn the_notices_say_the_logos_are_their_owners_trademarks() {
    let notices = read(&repo().join("THIRD-PARTY-NOTICES.md"));
    assert!(notices.contains("ui/logos/manifest.json"));
    assert!(notices.to_lowercase().contains("trademarks of their owners"));
}

/// Settings > About > Licenses and credits shows each license from a copy
/// bundled with the app (UI batch 2): the same text as `licenses/`.
#[test]
fn the_licenses_the_app_shows_are_the_repositorys() {
    for f in [
        "rclone-COPYING.txt",
        "Tauri-LICENSE-MIT.txt",
        "Tauri-LICENSE-APACHE-2.0.txt",
        "Figtree-OFL.txt",
        "Besley-OFL.txt",
        "OpenCfDrive-LICENSE.txt",
    ] {
        assert_eq!(
            read(&app().join("ui/licenses").join(f)),
            read(&repo().join("licenses").join(f)),
            "{f}"
        );
    }
    let notices = read(&repo().join("THIRD-PARTY-NOTICES.md"));
    assert!(notices.contains("licenses/Tauri-LICENSE-MIT.txt"));
}

/// About shows the app's own icon, the drawing of icons/app, not the old
/// placeholder (the owner's sheet review, 19 Dec).
#[test]
fn about_shows_the_app_icon() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let shown = std::fs::read(dir.join("ui/img/app-icon.png")).unwrap();
    let icon = std::fs::read(dir.join("icons/app/arborclone-app-256.png")).unwrap();
    assert!(
        shown == icon,
        "ui/img/app-icon.png is not icons/app/arborclone-app-256.png"
    );
}

/// All set shows the drawing for the exact number of drives (alpha.4): the
/// owner's 24 files, unchanged, each with as many leaves as drives.
#[test]
fn an_arbor_for_every_count_from_1_to_24() {
    let (ours, design) = (app().join("ui/img/arbor"), repo().join("docs/design/arbor"));
    for n in 1..=24 {
        let f = format!("arbor-{n}.svg");
        let svg = std::fs::read(ours.join(&f)).unwrap_or_else(|e| panic!("{f}: {e}"));
        assert_eq!(svg, std::fs::read(design.join(&f)).unwrap(), "{f} is the design's");
        let svg = String::from_utf8(svg).unwrap();
        assert_eq!(svg.matches("class=\"blade").count(), n, "{f}: one leaf for each drive");
        assert_eq!(svg.matches("bladenew").count(), 1, "{f}: one of them the newest");
    }
    assert_eq!(std::fs::read_dir(&ours).unwrap().count(), 24, "and no other drawing");
    // Where the badge goes, as the design has it.
    let js = read(&app().join("ui/addflow.js"));
    let table = js.split("const ARBOR_BADGE = ").nth(1).expect("the badge's places");
    let table: serde_json::Value = serde_json::from_str(table.split(';').next().unwrap()).unwrap();
    let want: serde_json::Value = serde_json::from_str(&read(&design.join("badge.json"))).unwrap();
    assert_eq!(table, want);
}

/// "All other open-source libraries" (alpha.4): every entry has all the
/// window shows. That the list is what is built in is checked in CI by
/// `scripts/third-party-licenses.py --check`.
#[test]
fn every_open_source_library_has_its_version_license_and_text() {
    let list: serde_json::Value = serde_json::from_str(&read(&app().join("ui/licenses/open-source.json"))).unwrap();
    let texts = list["texts"].as_array().unwrap();
    let libraries = list["libraries"].as_array().unwrap();
    for x in libraries {
        for k in ["name", "version", "license", "url"] {
            assert!(!x[k].as_str().unwrap().is_empty(), "{x}: {k}");
        }
        let of = x["texts"].as_array().unwrap();
        assert!(!of.is_empty(), "{x}");
        // One of them at least is a license, not only a line naming one.
        let len = |i: &serde_json::Value| texts[i.as_u64().unwrap() as usize].as_str().unwrap().len();
        assert!(of.iter().any(|i| len(i) > 200), "{x}");
    }
    for (program, name) in [
        ("app", "tauri"),
        ("app", "cloud-filter"),
        ("app", "SQLite"),
        ("rclone", "Go standard library"),
        ("rclone", "golang.org/x/crypto"),
    ] {
        assert!(
            libraries.iter().any(|x| x["program"] == program && x["name"] == name),
            "{name} in {program}"
        );
    }
}

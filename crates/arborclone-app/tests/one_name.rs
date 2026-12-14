//! The product's name is defined once, in Rust (`arborclone_name`, D-078),
//! so that a later rename changes as little as possible. Everything else
//! takes it from there or is checked against it here.

use std::path::{Path, PathBuf};

use arborclone_core::{APP_ID, APP_NAME, PREVIOUS_APP_NAME};

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

fn files(sub: &str, exts: &[&str]) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir().join(sub))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| exts.iter().any(|x| e == *x)))
        .collect();
    v.sort();
    assert!(!v.is_empty(), "{sub}");
    v
}

#[test]
fn the_windows_take_the_name_from_the_app() {
    for p in files("ui", &["html", "js", "css"]) {
        let s = std::fs::read_to_string(&p).unwrap();
        for name in [APP_NAME, PREVIOUS_APP_NAME] {
            assert!(!s.contains(name), "{} writes {name}; use {{app}} or APP", p.display());
        }
    }
    let common = std::fs::read_to_string(dir().join("ui").join("common.js")).unwrap();
    assert!(
        common.contains("window.__APP_NAME__"),
        "common.js reads the name the app gives"
    );
}

#[test]
fn the_installer_takes_the_name_from_the_build() {
    for p in files("windows", &["nsi", "nsh"]) {
        let s = std::fs::read_to_string(&p).unwrap();
        for (i, line) in s.lines().enumerate() {
            let code = line.split(';').next().unwrap_or("");
            assert!(
                !code.contains(APP_NAME),
                "{}:{}: write ${{PRODUCTNAME}}, not the name: {line}",
                p.display(),
                i + 1
            );
        }
    }
    let nsi = std::fs::read_to_string(dir().join("windows").join("installer.nsi")).unwrap();
    assert!(
        nsi.contains(&format!("!define PREVIOUSNAME \"{PREVIOUS_APP_NAME}\"")),
        "the installer's previous name is the code's"
    );
}

#[test]
fn the_tauri_settings_name_the_product_as_the_code_does() {
    let conf: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir().join("tauri.conf.json")).unwrap()).unwrap();
    assert_eq!(conf["productName"], APP_NAME);
    assert_eq!(conf["identifier"], format!("app.{APP_ID}.desktop"));
    assert_eq!(
        conf["version"],
        arborclone_core::VERSION,
        "the installer's version is the code's"
    );
    let cargo = std::fs::read_to_string(dir().join("Cargo.toml")).unwrap();
    assert!(
        cargo.contains(&format!("name = \"{APP_NAME}\"")),
        "the program file is {APP_NAME}.exe"
    );
}

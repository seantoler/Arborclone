//! The updater's check of a real signature (docs/plans/updater.md), with
//! real files: no test certificate is made, trusted or installed.
#![cfg(windows)]

use std::path::{Path, PathBuf};

use arborclone_daemon::update::windows::{check_product, check_publisher, detail, hold, signer, Publisher};

/// A program with Microsoft's signature inside that every Windows 11 has.
fn microsofts() -> PathBuf {
    let base = Path::new(r"C:\Program Files (x86)\Microsoft\EdgeWebView\Application");
    std::fs::read_dir(base)
        .expect("WebView2 is part of Windows 11")
        .flatten()
        .map(|e| e.path().join("msedgewebview2.exe"))
        .find(|p| p.is_file())
        .expect("msedgewebview2.exe")
}

/// The publisher of that file, as the updater would expect it.
fn microsoft(p: &Path) -> Publisher {
    let s = signer(&hold(p).unwrap(), p).unwrap();
    Publisher {
        // Not "code signing", which every publisher's certificate has.
        identity: s.uses.iter().find(|u| *u != "1.3.6.1.5.5.7.3.3").unwrap().clone(),
        root: s.root,
    }
}

fn checked(p: &Path, want: &Publisher) -> Result<(), String> {
    check_publisher(&hold(p).unwrap(), p, want).map_err(|e| format!("{e:#}"))
}

#[test]
fn a_valid_signature_counts_only_from_the_wanted_publisher() {
    let p = microsofts();
    let ms = microsoft(&p);
    assert_eq!(checked(&p, &ms), Ok(()));
    let e = checked(&p, &Publisher::ours()).unwrap_err();
    assert!(e.contains("another publisher"), "{e}");
    // The number alone isn't enough either: anybody can make a root that
    // gives out certificates with our number.
    let e = checked(
        &p,
        &Publisher {
            identity: ms.identity.clone(),
            root: Publisher::ours().root,
        },
    )
    .unwrap_err();
    assert!(e.contains("another root"), "{e}");
}

#[test]
fn an_unsigned_or_changed_program_is_refused() {
    // This test itself was never signed.
    let own = std::env::current_exe().unwrap();
    let e = checked(&own, &Publisher::ours()).unwrap_err();
    assert!(e.contains("does not accept the signature"), "{e}");
    // One byte of a signed program changed.
    let p = microsofts();
    let ms = microsoft(&p);
    let mut bytes = std::fs::read(&p).unwrap();
    let mid = bytes.len() / 2;
    bytes[mid] ^= 1;
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("changed-{}", std::process::id()));
    let _end = arborclone_testdir::removed_at_the_end(dir.clone());
    std::fs::create_dir_all(&dir).unwrap();
    let changed = dir.join("changed.exe");
    std::fs::write(&changed, &bytes).unwrap();
    let e = checked(&changed, &ms).unwrap_err();
    assert!(e.contains("does not accept the signature"), "{e}");
    // The same bytes unchanged pass, so it is that byte.
    bytes[mid] ^= 1;
    std::fs::write(&changed, &bytes).unwrap();
    assert_eq!(checked(&changed, &ms), Ok(()));
    // While it is held, nobody swaps it for something else.
    let held = hold(&changed).unwrap();
    assert!(std::fs::write(&changed, b"other").is_err());
    assert!(std::fs::remove_file(&changed).is_err());
    assert!(std::fs::rename(&changed, dir.join("away.exe")).is_err());
    assert!(std::fs::rename(&dir, dir.with_extension("away")).is_err());
    drop(held);
}

#[test]
fn another_product_is_refused_by_its_own_details() {
    let p = microsofts();
    let version = detail(&p, "ProductVersion").unwrap();
    let e = check_product(&p, &version).unwrap_err();
    assert!(e.to_string().contains("is not Arborclone"), "{e}");
}

/// Our own published installers: `ARBORCLONE_PUBLISHED` is a folder with
/// `Arborclone-<version>-windows-x64-setup.exe` files. The release workflow
/// runs this on each installer it has signed, before it is published.
#[test]
#[ignore = "needs ARBORCLONE_PUBLISHED, a folder with signed installers"]
fn our_published_installers_pass() {
    let dir = std::env::var("ARBORCLONE_PUBLISHED").expect("ARBORCLONE_PUBLISHED");
    let mut n = 0;
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let Some(version) = name
            .strip_prefix("Arborclone-")
            .and_then(|r| r.strip_suffix("-windows-x64-setup.exe"))
        else {
            continue;
        };
        assert_eq!(checked(&e.path(), &Publisher::ours()), Ok(()), "{name}");
        check_product(&e.path(), version).unwrap();
        // The right publisher, but not the version that was asked for.
        let e = check_product(&e.path(), "99.0.0").unwrap_err();
        assert!(e.to_string().contains("not 99.0.0"), "{e}");
        n += 1;
    }
    assert!(n > 0, "no installer there");
    println!("{n} installer(s) of ours");
}

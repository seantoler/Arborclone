//! The tray's picture (D-083): which state it shows, in the order the
//! status line uses, and which drawn size at each display scaling.

use arborclone_app::tray_icons::{drawn_px_for, png, tooltip, tray_px_for_dpi, TrayState, SIZES};
use arborclone_core::APP_NAME;
use arborclone_daemon::headline_state;
use TrayState::*;

#[test]
fn each_status_line_has_its_picture() {
    assert_eq!(TrayState::for_service(Some("Not set up yet")), NotSetUp);
    assert_eq!(TrayState::for_service(Some("Attention needed")), Attention);
    assert_eq!(TrayState::for_service(Some("Paused")), Paused);
    assert_eq!(TrayState::for_service(Some("Syncing")), Syncing);
    assert_eq!(TrayState::for_service(Some("Up to date")), UpToDate);
    // A service that refuses an account for now (D-055) is work still to
    // do, not something for the user: not "Up to date", not "Attention".
    assert_eq!(TrayState::for_service(Some("Waiting for OneDrive")), Syncing);
    assert_eq!(TrayState::for_service(Some("Waiting for cloud services")), Syncing);
    // The service not answering is a problem: "attention" (no red).
    assert_eq!(TrayState::for_service(None), Attention);
    // Something this version does not know is never "Up to date".
    assert_eq!(TrayState::for_service(Some("Something new")), Attention);
    // Before the first answer: grey, never "Up to date".
    assert_eq!(TrayState::STARTING, NotSetUp);
}

/// Point 3 of the request of 15 Dec: notsetup, attention, paused, syncing,
/// up to date. The tray takes the service's status line, so the order is
/// the status line's own; every combination is checked through it.
#[test]
fn several_states_at_once_follow_one_order() {
    let order = [NotSetUp, Attention, Paused, Syncing, UpToDate];
    for bits in 0..32u32 {
        let not_set_up = bits & 1 != 0;
        let attention = bits & 2 != 0;
        let paused = bits & 4 != 0;
        let syncing = bits & 8 != 0;
        let waiting: &[&str] = if bits & 16 != 0 { &["OneDrive"] } else { &[] };
        let line = headline_state(not_set_up, attention, paused, waiting, usize::from(syncing) * 3);
        let shown = TrayState::for_service(Some(&line));
        let expected = if not_set_up {
            NotSetUp
        } else if attention {
            Attention
        } else if paused {
            Paused
        } else if syncing || !waiting.is_empty() {
            Syncing
        } else {
            UpToDate
        };
        assert_eq!(shown, expected, "not set up {not_set_up}, attention {attention}, paused {paused}, syncing {syncing}, waiting {waiting:?}: '{line}'");
        // And never a state later in the order than one that applies.
        let pos = order.iter().position(|s| *s == shown).unwrap();
        let applies = [not_set_up, attention, paused, syncing || !waiting.is_empty(), true];
        assert!(
            applies[..pos].iter().all(|a| !a),
            "{line}: {shown:?} shown before an earlier state"
        );
    }
}

#[test]
fn up_to_date_never_shows_before_setup_is_finished() {
    for bits in 0..16u32 {
        let line = headline_state::<&str>(true, bits & 1 != 0, bits & 2 != 0, &[], (bits >> 2) as usize);
        assert_eq!(TrayState::for_service(Some(&line)), NotSetUp, "{line}");
    }
}

/// Point 4: the drawn size at each scaling Windows offers, 100 % to 500 %.
/// Exact where one is drawn; otherwise the next larger, never a smaller one.
#[test]
fn the_size_shown_at_each_scaling() {
    let cases = [
        (100, 16, 16),
        (125, 20, 20),
        (150, 24, 24),
        (175, 28, 28),
        (200, 32, 32),
        (225, 36, 40),
        (250, 40, 40),
        (300, 48, 48),
        (350, 56, 64),
        (400, 64, 64),
        // Larger than anything drawn: the largest (Windows enlarges it).
        (450, 72, 64),
        (500, 80, 64),
    ];
    for (percent, tray, drawn) in cases {
        let dpi = 96 * percent / 100;
        assert_eq!(tray_px_for_dpi(dpi), tray, "{percent} %");
        assert_eq!(drawn_px_for(tray), drawn, "{percent} %");
        assert!(drawn >= tray || drawn == 64, "{percent} %: never a smaller one");
    }
    // The sizes drawn (28 px, for 175 %, added 17 Dec).
    assert_eq!(SIZES.as_slice(), [16, 20, 24, 28, 32, 40, 48, 64].as_slice());
    // Every drawn size is shown as itself.
    for px in SIZES {
        assert_eq!(drawn_px_for(px), px);
    }
}

/// Windows' own answer agrees with the table above, so the size the tray
/// app asks Windows for at run time is the one tested.
#[cfg(windows)]
#[test]
fn windows_reports_the_same_tray_sizes() {
    use windows::Win32::UI::HiDpi::GetSystemMetricsForDpi;
    use windows::Win32::UI::WindowsAndMessaging::SM_CXSMICON;
    for percent in [100u32, 125, 150, 175, 200, 225, 250, 300, 350, 400, 450, 500] {
        let dpi = 96 * percent / 100;
        let windows_px = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, dpi) } as u32;
        assert_eq!(windows_px, tray_px_for_dpi(dpi), "{percent} %");
    }
}

/// The pictures are the drawn files, each its own size: a PNG of exactly
/// that size, never an .ico (whose decoder keeps only its largest picture).
#[test]
fn every_picture_is_the_drawn_file_at_its_own_size() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("icons")
        .join("tray");
    for state in TrayState::ALL {
        for px in SIZES {
            let bytes = png(state, px);
            let file = dir.join(format!("arborclone-tray-{}-{px}.png", state.name()));
            assert_eq!(bytes, std::fs::read(&file).unwrap().as_slice(), "{}", file.display());
            assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "{}", file.display());
            // IHDR: width and height, big-endian, at bytes 16..24.
            let w = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
            let h = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
            assert_eq!((w, h), (px, px), "{}", file.display());
        }
    }
}

/// Each state's `.ico` holds exactly the drawn sizes, and each picture in it
/// is the PNG of that size pixel for pixel. The tray does not read the
/// `.ico` files (see `tray_icons.rs`), but they are the owner's set as it
/// was handed over, so they must agree with the PNGs the tray does use.
#[cfg(any(windows, target_os = "macos"))]
#[test]
fn every_size_in_each_ico_is_the_drawn_png() {
    fn rgba_of_png(bytes: &[u8]) -> (u32, u32, Vec<u8>) {
        let img = tauri::image::Image::from_bytes(bytes).expect("a PNG");
        (img.width(), img.height(), img.rgba().to_vec())
    }
    let u16_at = |b: &[u8], i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
    let u32_at = |b: &[u8], i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("icons")
        .join("tray");
    for state in TrayState::ALL {
        let p = dir.join(format!("arborclone-tray-{}.ico", state.name()));
        let file = std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        assert_eq!(u16_at(&file, 2), 1, "{}: not an icon file", p.display());
        let n = u16_at(&file, 4) as usize;
        let mut sizes = Vec::new();
        for i in 0..n {
            let e = 6 + i * 16;
            let size = if file[e] == 0 { 256 } else { file[e] as u32 };
            let len = u32_at(&file, e + 8) as usize;
            let off = u32_at(&file, e + 12) as usize;
            let b = &file[off..off + len];
            // A PNG entry, or a 32-bit bitmap: bottom-up BGRA, then the mask.
            let (w, h, rgba) = if b.starts_with(b"\x89PNG") {
                rgba_of_png(b)
            } else {
                let header = u32_at(b, 0) as usize;
                let (w, h) = (u32_at(b, 4), u32_at(b, 8) / 2);
                assert_eq!(
                    u16_at(b, 14),
                    32,
                    "{}: the {size} px picture is not 32-bit",
                    p.display()
                );
                let mut rgba = vec![0u8; (w * h * 4) as usize];
                for y in 0..h {
                    for x in 0..w {
                        let s = header + (((h - 1 - y) * w + x) * 4) as usize;
                        let d = ((y * w + x) * 4) as usize;
                        rgba[d..d + 4].copy_from_slice(&[b[s + 2], b[s + 1], b[s], b[s + 3]]);
                    }
                }
                (w, h, rgba)
            };
            assert_eq!((w, h), (size, size), "{}: the {size} px entry's own size", p.display());
            let (_, _, want) = rgba_of_png(png(state, size));
            let differ = rgba.chunks(4).zip(want.chunks(4)).filter(|(a, b)| a != b).count();
            assert_eq!(
                differ,
                0,
                "{}: the {size} px picture differs from the {size} px PNG in {differ} of {} pixels",
                p.display(),
                size * size
            );
            sizes.push(size);
        }
        sizes.sort_unstable();
        assert_eq!(sizes.as_slice(), SIZES.as_slice(), "{}: the sizes inside", p.display());
    }
}

/// What the tray hands Windows is that PNG decoded as it is: same size.
#[cfg(any(windows, target_os = "macos"))]
#[test]
fn the_tray_gets_each_picture_unscaled() {
    for state in TrayState::ALL {
        for px in SIZES {
            let img = tauri::image::Image::from_bytes(png(state, px)).unwrap();
            assert_eq!((img.width(), img.height()), (px, px), "{state:?} {px}");
        }
    }
}

/// Point 5: the tooltip says the status in words, so colour is never the
/// only signal; Windows keeps 127 characters of it.
#[test]
fn the_tooltip_says_the_status_in_words() {
    for words in [
        "Not set up yet",
        "Attention needed",
        "Paused",
        "Syncing 3 items…",
        "Up to date",
        "Waiting for OneDrive",
    ] {
        let t = tooltip(&format!("{APP_NAME} — {words}"));
        assert!(t.contains(words), "{t}");
        assert!(t.starts_with(APP_NAME), "{t}");
    }
    let long = format!(
        "{APP_NAME} — Uploading {}.txt (40 %)",
        "a very long file name ".repeat(10)
    );
    let t = tooltip(&long);
    assert!(
        t.encode_utf16().count() <= 127,
        "{} characters",
        t.encode_utf16().count()
    );
    assert!(t.ends_with('…'), "{t}");
    assert!(t.starts_with(&format!("{APP_NAME} — Uploading")), "{t}");
}

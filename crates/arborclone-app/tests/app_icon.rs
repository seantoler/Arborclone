//! The Windows app icon (D-085): the owner's drawings, each size its own,
//! used as they are. Every picture inside `icons/app/arborclone.ico`, and
//! inside the built `Arborclone.exe`'s icon (what Explorer, the Start menu,
//! the Apps list, the navigation pane and the windows show), must be the
//! drawn `arborclone-app-<px>.png` of that size, pixel for pixel; and the
//! settings must name that file for the .exe, the installer and the
//! uninstaller.
#![cfg(any(windows, target_os = "macos"))]

use std::path::{Path, PathBuf};

/// The sizes the owner drew into `arborclone.ico` (30, 36, 60, 72 and 80
/// added 16 Dec; 28, 56 and 84, the sizes Windows uses at 175 %, on 17 Dec).
const ICO_SIZES: [u32; 18] = [
    16, 20, 24, 28, 30, 32, 36, 40, 48, 56, 60, 64, 72, 80, 84, 96, 128, 256,
];
/// The settings' path of the icon, relative to the app crate.
const ICO: &str = "icons/app/arborclone.ico";

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A picture as straight RGBA, row by row from the top.
#[derive(PartialEq)]
struct Pixels {
    w: u32,
    h: u32,
    rgba: Vec<u8>,
}

impl std::fmt::Debug for Pixels {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} x {} picture", self.w, self.h)
    }
}

fn from_png(bytes: &[u8]) -> Pixels {
    let img = tauri::image::Image::from_bytes(bytes).expect("a PNG");
    Pixels {
        w: img.width(),
        h: img.height(),
        rgba: img.rgba().to_vec(),
    }
}

fn drawn(px: u32) -> Pixels {
    let p = dir().join(format!("icons/app/arborclone-app-{px}.png"));
    from_png(&std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display())))
}

fn u16_at(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}
fn u32_at(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

/// One icon image as stored in an .ico or an RT_ICON resource: a PNG, or a
/// 32-bit bitmap (BITMAPINFOHEADER, bottom-up BGRA, then the AND mask).
fn from_icon_image(b: &[u8]) -> Pixels {
    if b.starts_with(b"\x89PNG") {
        return from_png(b);
    }
    let header = u32_at(b, 0) as usize;
    let w = u32_at(b, 4);
    let h = u32_at(b, 8) / 2; // the bitmap's height counts the mask too
    let bits = u16_at(b, 14);
    assert_eq!(
        bits, 32,
        "a {w} px picture is stored with {bits} bits, not 32 with transparency"
    );
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let s = header + (((h - 1 - y) * w + x) * 4) as usize;
            let d = ((y * w + x) * 4) as usize;
            rgba[d] = b[s + 2];
            rgba[d + 1] = b[s + 1];
            rgba[d + 2] = b[s];
            rgba[d + 3] = b[s + 3];
        }
    }
    Pixels { w, h, rgba }
}

/// The pictures of an .ico file, with the size each entry claims.
fn ico_pictures(file: &[u8]) -> Vec<(u32, Pixels)> {
    assert_eq!(u16_at(file, 2), 1, "not an icon file");
    let n = u16_at(file, 4) as usize;
    (0..n)
        .map(|i| {
            let e = 6 + i * 16;
            let size = if file[e] == 0 { 256 } else { file[e] as u32 };
            let len = u32_at(file, e + 8) as usize;
            let off = u32_at(file, e + 12) as usize;
            (size, from_icon_image(&file[off..off + len]))
        })
        .collect()
}

/// Every picture must be the drawn PNG of its size, and the sizes those drawn.
fn assert_drawn(what: &str, pics: &[(u32, Pixels)]) {
    let mut sizes: Vec<u32> = pics.iter().map(|(s, _)| *s).collect();
    sizes.sort_unstable();
    assert_eq!(sizes, ICO_SIZES, "{what}: the sizes inside");
    for (size, p) in pics {
        assert_eq!((p.w, p.h), (*size, *size), "{what}: the {size} px entry's own size");
        let want = drawn(*size);
        if *p != want {
            let differ = p
                .rgba
                .chunks(4)
                .zip(want.rgba.chunks(4))
                .filter(|(a, b)| a != b)
                .count();
            panic!(
                "{what}: the {size} px picture differs from arborclone-app-{size}.png in {differ} of {} pixels",
                size * size
            );
        }
    }
}

#[test]
fn every_size_in_the_ico_is_the_drawn_png() {
    let p = dir().join(ICO);
    let file = std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    assert_drawn("arborclone.ico", &ico_pictures(&file));
}

fn json(name: &str) -> serde_json::Value {
    let p = dir().join(name);
    serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap()
}

#[test]
fn the_settings_name_the_drawn_ico_for_the_exe_the_installer_and_the_uninstaller() {
    let base = json("tauri.conf.json");
    // tauri-build embeds the first .ico of this list in the .exe.
    let icos: Vec<&str> = base["bundle"]["icon"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v.as_str())
        .filter(|s| s.ends_with(".ico"))
        .collect();
    assert_eq!(icos, [ICO], "the .ico named for the .exe");
    let nsis = &json("tauri.release.conf.json")["bundle"]["windows"]["nsis"];
    assert_eq!(nsis["installerIcon"], ICO, "the installer's icon");
    assert_eq!(nsis["uninstallerIcon"], ICO, "the uninstaller's icon");
    // No placeholder left for anything to pick up by mistake.
    assert!(
        !Path::new(&dir().join("icons/icon.ico")).exists(),
        "the placeholder icons/icon.ico is still there"
    );
}

/// The windows' icons: at 100, 125, 150, 175 and 200 % the title bar's small
/// icon and the large icon are drawn sizes, and the picture Windows loads
/// from the built exe at each is that drawing exactly (not one it scaled).
#[cfg(windows)]
#[test]
fn each_window_gets_the_drawn_icon_of_its_size() {
    use arborclone_app::window_icon::{load_from, sizes_for_dpi};
    use windows::core::HSTRING;
    use windows::Win32::Foundation::FreeLibrary;
    use windows::Win32::Graphics::Gdi::{
        DeleteObject, GetDC, GetDIBits, ReleaseDC, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    };
    use windows::Win32::System::LibraryLoader::{
        LoadLibraryExW, LOAD_LIBRARY_AS_DATAFILE, LOAD_LIBRARY_AS_IMAGE_RESOURCE,
    };
    use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};

    let want = [
        (96, (16, 32)),
        (120, (20, 40)),
        (144, (24, 48)),
        (168, (28, 56)),
        (192, (32, 64)),
    ];
    for (dpi, sizes) in want {
        assert_eq!(sizes_for_dpi(dpi), sizes, "the small and large icon sizes at {dpi} dpi");
    }
    let exe = env!("CARGO_BIN_EXE_Arborclone");
    unsafe {
        let m = LoadLibraryExW(
            &HSTRING::from(exe),
            None,
            LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_AS_IMAGE_RESOURCE,
        )
        .unwrap();
        for (_, (small, large)) in want {
            for px in [small, large] {
                let h = load_from(m.0 as isize, px).unwrap_or_else(|| panic!("no {px} px icon loaded"));
                let icon = HICON(h as *mut _);
                let mut info = ICONINFO::default();
                GetIconInfo(icon, &mut info).unwrap();
                let mut bi = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: px as i32,
                        biHeight: -(px as i32),
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB.0,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let mut bgra = vec![0u8; (px * px * 4) as usize];
                let dc = GetDC(None);
                let rows = GetDIBits(
                    dc,
                    info.hbmColor,
                    0,
                    px,
                    Some(bgra.as_mut_ptr() as *mut _),
                    &mut bi,
                    DIB_RGB_COLORS,
                );
                ReleaseDC(None, dc);
                let _ = DeleteObject(info.hbmColor.into());
                let _ = DeleteObject(info.hbmMask.into());
                let _ = DestroyIcon(icon);
                assert_eq!(rows, px as i32, "the {px} px icon's pixels could not be read");
                let rgba: Vec<u8> = bgra.chunks(4).flat_map(|c| [c[2], c[1], c[0], c[3]]).collect();
                let got = Pixels { w: px, h: px, rgba };
                let drawn = drawn(px);
                if got != drawn {
                    let differ = got
                        .rgba
                        .chunks(4)
                        .zip(drawn.rgba.chunks(4))
                        .filter(|(a, b)| a != b)
                        .count();
                    panic!(
                        "the {px} px window icon differs from arborclone-app-{px}.png in {differ} of {} pixels",
                        px * px
                    );
                }
            }
        }
        let _ = FreeLibrary(m);
    }
}

/// The built `Arborclone.exe`: its first icon group (the one ",0" and the
/// shell use) is the app icon, with every drawn size, each the drawn PNG.
#[cfg(windows)]
#[test]
fn every_size_in_the_exe_is_the_drawn_png() {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Foundation::FreeLibrary;
    use windows::Win32::System::LibraryLoader::{
        EnumResourceNamesW, FindResourceW, LoadLibraryExW, LoadResource, LockResource, SizeofResource,
        LOAD_LIBRARY_AS_DATAFILE, LOAD_LIBRARY_AS_IMAGE_RESOURCE,
    };
    use windows::Win32::UI::WindowsAndMessaging::{RT_GROUP_ICON, RT_ICON};

    let exe = env!("CARGO_BIN_EXE_Arborclone");
    unsafe {
        let m = LoadLibraryExW(
            &HSTRING::from(exe),
            None,
            LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_AS_IMAGE_RESOURCE,
        )
        .expect("the built exe");
        let bytes = |kind: PCWSTR, id: PCWSTR| -> Vec<u8> {
            let r = FindResourceW(Some(m), id, kind);
            assert!(!r.is_invalid(), "a resource named in the icon group is missing");
            let g = LoadResource(Some(m), r).unwrap();
            std::slice::from_raw_parts(LockResource(g) as *const u8, SizeofResource(Some(m), r) as usize).to_vec()
        };
        // The groups in the order the shell counts them ("<exe>,0" is the first).
        unsafe extern "system" fn add(
            _: windows::Win32::Foundation::HMODULE,
            _: PCWSTR,
            name: PCWSTR,
            l: isize,
        ) -> windows::core::BOOL {
            let v = &mut *(l as *mut Vec<usize>);
            v.push(name.0 as usize);
            true.into()
        }
        let mut groups: Vec<usize> = Vec::new();
        let _ = EnumResourceNamesW(Some(m), RT_GROUP_ICON, Some(add), &mut groups as *mut _ as isize);
        assert!(!groups.is_empty(), "the exe has no icon");
        assert_eq!(
            groups[0], 32512,
            "the first icon group is not the app icon (Tauri's resource 32512)"
        );
        let dir = bytes(RT_GROUP_ICON, PCWSTR(groups[0] as *const u16));
        let n = u16_at(&dir, 4) as usize;
        let pics: Vec<(u32, Pixels)> = (0..n)
            .map(|i| {
                let e = 6 + i * 14;
                let size = if dir[e] == 0 { 256 } else { dir[e] as u32 };
                let id = u16_at(&dir, e + 12) as usize;
                (size, from_icon_image(&bytes(RT_ICON, PCWSTR(id as *const u16))))
            })
            .collect();
        let _ = FreeLibrary(m);
        assert_drawn("Arborclone.exe", &pics);
    }
}

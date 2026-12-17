//! The windows' own icons on Windows (D-085): the title bar's small icon
//! and the large one (taskbar, Alt+Tab), each the drawn picture of the
//! size Windows uses at the window's scaling, taken from the app icon in
//! the .exe. Tauri gives a window one picture, the large icon's size at
//! the scaling Windows started with, and Windows shrinks that for the
//! title bar; this sets both sizes, and again when the scaling changes.
#![cfg(windows)]

use std::collections::HashMap;
use std::sync::Mutex;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::WindowsAndMessaging::{
    LoadImageW, SendMessageW, ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_DEFAULTCOLOR, SM_CXICON, SM_CXSMICON, WM_SETICON,
};

/// tauri-build's resource id for the app icon (tauri-utils'
/// `WINDOWS_APP_ICON_RESOURCE_ID`).
const APP_ICON: u16 = 32512;

/// Small (title bar) and large icon sizes, in pixels, at `dpi`.
pub fn sizes_for_dpi(dpi: u32) -> (u32, u32) {
    let m = |i| unsafe { GetSystemMetricsForDpi(i, dpi) }.max(1) as u32;
    (m(SM_CXSMICON), m(SM_CXICON))
}

/// The app icon of `module` (resource 32512, as tauri-build embeds it) at
/// `px` by `px`, as Windows picks it from the icon's sizes: the drawing of
/// that size where there is one. `None` if it could not be loaded.
pub fn load_from(module: isize, px: u32) -> Option<isize> {
    let h = unsafe {
        LoadImageW(
            Some(HINSTANCE(module as *mut _)),
            PCWSTR(APP_ICON as usize as *const u16),
            IMAGE_ICON,
            px as i32,
            px as i32,
            LR_DEFAULTCOLOR,
        )
    }
    .ok()?;
    Some(h.0 as isize)
}

/// This program's icon at `px`, loaded once per size and kept: a window's
/// icon must stay valid while the window shows it.
fn own(px: u32) -> Option<isize> {
    static ICONS: Mutex<Option<HashMap<u32, isize>>> = Mutex::new(None);
    let mut icons = ICONS.lock().ok()?;
    let icons = icons.get_or_insert_with(HashMap::new);
    if let Some(h) = icons.get(&px) {
        return Some(*h);
    }
    let module = unsafe { GetModuleHandleW(None) }.ok()?;
    let h = load_from(module.0 as isize, px)?;
    icons.insert(px, h);
    Some(h)
}

/// Sets the window's small and large icons for its scaling now.
pub fn apply(hwnd: isize) {
    let hwnd = HWND(hwnd as *mut _);
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    let (small, large) = sizes_for_dpi(if dpi == 0 { 96 } else { dpi });
    for (kind, px) in [(ICON_SMALL, small), (ICON_BIG, large)] {
        if let Some(h) = own(px) {
            unsafe { SendMessageW(hwnd, WM_SETICON, Some(WPARAM(kind as usize)), Some(LPARAM(h))) };
        }
    }
}

//! Layer 3 (SERVICE-BATCH 3.3): Windows hands a notification click to the
//! class Arborclone serves, through `INotificationActivationCallback`, with
//! no click needed; only the page words reach the app. Each test has its own
//! class and app ID (they run at the same time, and one removes its keys),
//! never Arborclone's, so an installed copy is not touched.
#![cfg(windows)]

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use arborclone_app::toast::{self, Target};
use windows::core::{GUID, HSTRING, PCWSTR};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_LOCAL_SERVER, COINIT_MULTITHREADED};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
use windows::Win32::UI::Notifications::INotificationActivationCallback;

/// The served class, made for the click test.
const CLICK_CLSID: u128 = 0x5b1f0c3e_2a47_4d6b_9e2f_7c0d81a4b6e9;
const CLICK_AUMID: &str = "app.arborclone.test.toast-activation";

/// The registered and removed class, made for the registration test.
const REGISTER_CLSID_TEXT: &str = "{C4E7A9D2-6B18-4F35-8D90-2E5B7A13F6C8}";
const REGISTER_AUMID: &str = "app.arborclone.test.toast-registration";

#[test]
fn windows_hands_a_click_to_the_class_and_only_page_words_pass() {
    let got: Arc<Mutex<Vec<Target>>> = Default::default();
    let g = got.clone();
    toast::serve(CLICK_CLSID, move |t| g.lock().unwrap().push(t)).expect("the class is served");

    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok().unwrap();
    // Through COM's class table, as Windows does for a click.
    let cb: INotificationActivationCallback =
        unsafe { CoCreateInstance(&GUID::from_u128(CLICK_CLSID), None, CLSCTX_LOCAL_SERVER) }
            .expect("Windows finds the class");
    let aumid = HSTRING::from(CLICK_AUMID);
    for words in [
        "attention",
        "trash",
        "activity",
        "home",
        "about",
        "",
        "https://example.com/",
        "trash&delete=all",
        r"C:\Windows\System32\cmd.exe",
    ] {
        let w = HSTRING::from(words);
        unsafe { cb.Activate(PCWSTR(aumid.as_ptr()), PCWSTR(w.as_ptr()), &[]) }.expect("Activate answers");
    }
    let t = Instant::now();
    while got.lock().unwrap().len() < 5 && t.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(
        *got.lock().unwrap(),
        [
            Target::Attention,
            Target::Trash,
            Target::Activity,
            Target::Home,
            Target::About
        ],
        "each page word once; anything else ignored"
    );
}

fn read(key: &str, name: &str) -> Option<String> {
    let mut buf = vec![0u16; 1024];
    let mut len = (buf.len() * 2) as u32;
    let name = HSTRING::from(name);
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(key),
            if name.is_empty() {
                PCWSTR::null()
            } else {
                PCWSTR(name.as_ptr())
            },
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut len),
        )
    };
    r.is_ok()
        .then(|| String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)]))
}

#[test]
fn the_registration_is_written_for_the_person_and_removed_whole() {
    let exe = std::env::current_exe().unwrap();
    let _ = toast::unregister(REGISTER_CLSID_TEXT, REGISTER_AUMID);
    toast::register(REGISTER_CLSID_TEXT, &exe, REGISTER_AUMID).unwrap();
    let class = format!(r"Software\Classes\CLSID\{REGISTER_CLSID_TEXT}");
    let app = format!(r"Software\Classes\AppUserModelId\{REGISTER_AUMID}");
    assert_eq!(
        read(&format!(r"{class}\LocalServer32"), ""),
        Some(format!("\"{}\"", exe.display()))
    );
    assert_eq!(read(&app, "CustomActivator").as_deref(), Some(REGISTER_CLSID_TEXT));
    assert_eq!(read(&app, "DisplayName").as_deref(), Some("Arborclone"));
    // Again (each start) is the same.
    toast::register(REGISTER_CLSID_TEXT, &exe, REGISTER_AUMID).unwrap();
    toast::unregister(REGISTER_CLSID_TEXT, REGISTER_AUMID).unwrap();
    assert_eq!(read(&format!(r"{class}\LocalServer32"), ""), None);
    assert_eq!(read(&app, "CustomActivator"), None);
    // Nothing there: not an error (an uninstall after a failed install).
    toast::unregister(REGISTER_CLSID_TEXT, REGISTER_AUMID).unwrap();
}

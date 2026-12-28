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
use windows::UI::Notifications::ToastNotificationManager;

/// The served class, made for the click test.
const CLICK_CLSID: u128 = 0x5b1f0c3e_2a47_4d6b_9e2f_7c0d81a4b6e9;
const CLICK_AUMID: &str = "app.arborclone.test.toast-activation";

/// Two apps of the test that shows notifications.
const SHOW_CLSID_TEXT: &str = "{9D3A6C51-0E7B-4B62-A1F4-6C28D5E0937B}";
const SHOW_AUMID: &str = "app.arborclone.test.toast-shown";
const OTHER_CLSID_TEXT: &str = "{E2B7F046-83D9-4C1A-B5E8-1F90A4C6D273}";
const OTHER_AUMID: &str = "app.arborclone.test.toast-other";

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

/// The texts of the notifications Windows holds for `aumid`.
fn held(aumid: &str) -> Vec<String> {
    let all = ToastNotificationManager::History()
        .and_then(|h| h.GetHistoryWithId(&HSTRING::from(aumid)))
        .expect("Windows lists the notifications");
    let mut texts: Vec<String> = (0..all.Size().unwrap())
        .map(|i| {
            let xml = all.GetAt(i).unwrap().Content().unwrap().GetXml().unwrap().to_string();
            let body = xml.split("<text>").nth(2).unwrap_or(&xml);
            body.split("</text>").next().unwrap_or(body).to_string()
        })
        .collect();
    texts.sort();
    texts
}

fn wait_held(aumid: &str, want: &[&str], what: &str) {
    let t = Instant::now();
    while held(aumid) != want && t.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(held(aumid), want, "{what}");
}

/// Windows shows one notification after another and may keep one for minutes:
/// one that matters more takes "Moved to Arborclone's Trash" away, and nothing
/// else: not Arborclone's other ones, and never another program's, even with
/// the same tag (D-122).
#[test]
#[ignore = "shows notifications under two test IDs: ARBORCLONE_SHOW_TOASTS=1 and --include-ignored"]
fn what_matters_more_takes_only_moved_to_trash_off_the_screen() {
    if !arborclone_testdir::switched_on("ARBORCLONE_SHOW_TOASTS", "to show notifications under two test IDs") {
        return;
    }
    let exe = std::env::current_exe().unwrap();
    let apps = [(SHOW_CLSID_TEXT, SHOW_AUMID), (OTHER_CLSID_TEXT, OTHER_AUMID)];
    struct Clean([(&'static str, &'static str); 2]);
    impl Drop for Clean {
        fn drop(&mut self) {
            for (clsid, aumid) in self.0 {
                if let Ok(h) = ToastNotificationManager::History() {
                    let _ = h.ClearWithId(&HSTRING::from(aumid));
                }
                let _ = toast::unregister(clsid, aumid);
            }
        }
    }
    let _clean = Clean(apps);
    for (clsid, aumid) in apps {
        toast::register(clsid, &exe, aumid).unwrap();
        ToastNotificationManager::History()
            .unwrap()
            .ClearWithId(&HSTRING::from(aumid))
            .unwrap();
    }
    let show = |aumid: &str, body: &str, t: Target| {
        toast::show(aumid, &toast::toast_xml(body, t, None), t).expect("Windows takes the notification")
    };
    show(OTHER_AUMID, "another program", Target::Trash);
    wait_held(OTHER_AUMID, &["another program"], "the other program's is there");
    show(SHOW_AUMID, "moved 1", Target::Trash);
    show(SHOW_AUMID, "uploaded", Target::Activity);
    show(SHOW_AUMID, "version", Target::About);
    wait_held(
        SHOW_AUMID,
        &["moved 1", "uploaded", "version"],
        "less important ones take nothing back",
    );
    show(SHOW_AUMID, "many files", Target::Attention);
    wait_held(
        SHOW_AUMID,
        &["many files", "uploaded", "version"],
        "only Moved to Trash went",
    );
    show(SHOW_AUMID, "moved 2", Target::Trash);
    wait_held(
        SHOW_AUMID,
        &["many files", "moved 2", "uploaded", "version"],
        "a later one is shown again",
    );
    show(SHOW_AUMID, "the folder stays", Target::Home);
    wait_held(
        SHOW_AUMID,
        &["many files", "the folder stays", "uploaded", "version"],
        "and taken back again",
    );
    show(SHOW_AUMID, "nothing to take back", Target::Attention);
    wait_held(
        SHOW_AUMID,
        &[
            "many files",
            "nothing to take back",
            "the folder stays",
            "uploaded",
            "version",
        ],
        "with none there, the important one is shown all the same",
    );
    assert_eq!(held(OTHER_AUMID), ["another program"], "never another program's");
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

//! Notifications, and what a click on one opens (SERVICE-BATCH 3.3).
//!
//! Each notification carries one word, its page: `attention`, `trash`,
//! `activity`, `home` (the panel) or `about` (a new version). A click hands
//! that word to Arborclone, whether it is running or not: Windows starts it
//! through a COM class registered for the person (under HKCU) and named as
//! the app's notification activator. Only those words are accepted.

use std::path::Path;

use arborclone_core::APP_NAME;

/// Where a click on a notification goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// The panel at home.
    Home,
    /// The panel's Needs attention page.
    Attention,
    /// The panel's Trash tab.
    Trash,
    /// The panel's All activity tab.
    Activity,
    /// Settings > About (a new version).
    About,
}

impl Target {
    pub const ALL: [Target; 5] = [
        Target::Home,
        Target::Attention,
        Target::Trash,
        Target::Activity,
        Target::About,
    ];

    /// The word the notification carries.
    pub fn word(self) -> &'static str {
        match self {
            Target::Home => "home",
            Target::Attention => "attention",
            Target::Trash => "trash",
            Target::Activity => "activity",
            Target::About => "about",
        }
    }
}

/// The page a click's word names; anything else is ignored.
pub fn target_for(args: &str) -> Option<Target> {
    Target::ALL.into_iter().find(|t| t.word() == args)
}

/// The installed app's ID for Windows (its `identifier`, which Tauri's
/// installer puts on the Start menu shortcut); notifications are shown as it.
pub const APP_USER_MODEL_ID: &str = "app.arborclone.desktop";

/// Arborclone's notification activator (the COM class Windows starts or
/// calls with a click's word).
pub const ACTIVATOR_CLSID: u128 = 0x41c1ede5_8dfe_4557_99a1_e00e8055a33c;

/// The class as the registry writes it.
pub fn clsid_text() -> String {
    "{41C1EDE5-8DFE-4557-99A1-E00E8055A33C}".to_string()
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// The notification as Windows reads it: Arborclone's name, the text, the
/// click's word, and Windows' sound (`Default`) or none.
pub fn toast_xml(body: &str, target: Target, sound: Option<&str>) -> String {
    let audio = match sound {
        Some(s) => format!(r#"<audio src="ms-winsoundevent:Notification.{}"/>"#, esc(s)),
        None => r#"<audio silent="true"/>"#.to_string(),
    };
    format!(
        r#"<toast launch="{}" activationType="foreground" duration="short"><visual><binding template="ToastGeneric"><text>{}</text><text>{}</text></binding></visual>{audio}</toast>"#,
        target.word(),
        esc(APP_NAME),
        esc(body)
    )
}

/// The tag of the notification that a click on `target` belongs to, for the
/// one notification Arborclone may take back: "Moved to Arborclone's Trash".
pub fn tag(target: Target) -> Option<&'static str> {
    (target == Target::Trash).then_some("moved-to-trash")
}

/// Whether a notification for `target` takes "Moved to Arborclone's Trash"
/// off the screen (D-122): Windows shows one after another and sometimes
/// keeps one for minutes, and one that asks for something, or says why a
/// drive's folder stayed, must not wait behind it.
pub fn takes_back(target: Target) -> bool {
    matches!(target, Target::Attention | Target::Home)
}

/// What is written under HKCU for clicks to reach Arborclone (key, value
/// name, "" for the key's default, and data): the class and the program
/// that serves it, and the app's ID naming the class as its activator.
pub fn registry_values(exe: &Path, aumid: &str) -> Vec<(String, String, String)> {
    registry_values_for(&clsid_text(), exe, aumid)
}

/// [`registry_values`] for another class (the layer 3 test registers its
/// own, never Arborclone's).
pub fn registry_values_for(clsid: &str, exe: &Path, aumid: &str) -> Vec<(String, String, String)> {
    let [class, app] = registry_keys_for(clsid, aumid);
    vec![
        (class.clone(), String::new(), format!("{APP_NAME} notifications")),
        (
            format!(r"{class}\LocalServer32"),
            String::new(),
            format!("\"{}\"", exe.display()),
        ),
        (app.clone(), "CustomActivator".into(), clsid.into()),
        (app, "DisplayName".into(), APP_NAME.into()),
    ]
}

/// The keys [`registry_values`] makes, to remove (the uninstaller).
pub fn registry_keys(aumid: &str) -> [String; 2] {
    registry_keys_for(&clsid_text(), aumid)
}

fn registry_keys_for(clsid: &str, aumid: &str) -> [String; 2] {
    [
        format!(r"Software\Classes\CLSID\{clsid}"),
        format!(r"Software\Classes\AppUserModelId\{aumid}"),
    ]
}

#[cfg(windows)]
pub use win::{register, serve, set_shortcut_activator, show, unregister};

/// Windows' side: the notification shown, the class that takes its click,
/// and their registration.
#[cfg(windows)]
mod win {
    use std::path::Path;
    use std::sync::Arc;

    use anyhow::{anyhow, Context, Result};
    use windows::core::{implement, Interface, Ref, GUID, HSTRING, PCWSTR};
    use windows::Data::Xml::Dom::XmlDocument;
    use windows::Win32::Foundation::{CLASS_E_NOAGGREGATION, ERROR_FILE_NOT_FOUND, E_NOINTERFACE};
    use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ToastActivatorCLSID;
    use windows::Win32::System::Com::StructuredStorage::InitPropVariantFromCLSID;
    use windows::Win32::System::Com::{
        CoInitializeEx, CoRegisterClassObject, IClassFactory, IClassFactory_Impl, CLSCTX_LOCAL_SERVER,
        COINIT_MULTITHREADED, REGCLS_MULTIPLEUSE,
    };
    use windows::Win32::System::Registry::{RegDeleteTreeW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ};
    use windows::Win32::UI::Notifications::{
        INotificationActivationCallback, INotificationActivationCallback_Impl, NOTIFICATION_USER_INPUT_DATA,
    };
    use windows::Win32::UI::Shell::PropertiesSystem::{
        IPropertyStore, SHGetPropertyStoreFromParsingName, GPS_READWRITE,
    };
    use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};

    use arborclone_core::APP_ID;

    use super::{registry_keys_for, registry_values_for, tag, takes_back, target_for, Target};

    type Handler = Arc<dyn Fn(Target) + Send + Sync>;

    /// Show a notification (see [`super::toast_xml`]) as the app `aumid`.
    /// One that matters more first takes "Moved to Arborclone's Trash" off the
    /// screen, by its tag and under `aumid` only, so never another program's.
    pub fn show(aumid: &str, xml: &str, target: Target) -> Result<()> {
        let doc = XmlDocument::new()?;
        doc.LoadXml(&HSTRING::from(xml))?;
        let toast = ToastNotification::CreateToastNotification(&doc)?;
        if let Some(tag) = tag(target) {
            toast.SetTag(&HSTRING::from(tag))?;
            toast.SetGroup(&HSTRING::from(APP_ID))?;
        }
        if takes_back(target) {
            if let Err(e) = take_back(aumid) {
                // The other one is shown all the same.
                tracing::warn!("taking a notification back: {e:?}");
            }
        }
        ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(aumid))?.Show(&toast)?;
        Ok(())
    }

    fn take_back(aumid: &str) -> windows::core::Result<()> {
        let Some(tag) = tag(Target::Trash) else { return Ok(()) };
        ToastNotificationManager::History()?.RemoveGroupedTagWithId(
            &HSTRING::from(tag),
            &HSTRING::from(APP_ID),
            &HSTRING::from(aumid),
        )
    }

    #[implement(INotificationActivationCallback)]
    struct Activator(Handler);

    impl INotificationActivationCallback_Impl for Activator_Impl {
        fn Activate(
            &self,
            _aumid: &PCWSTR,
            args: &PCWSTR,
            _data: *const NOTIFICATION_USER_INPUT_DATA,
            _count: u32,
        ) -> windows::core::Result<()> {
            let args = if args.is_null() {
                String::new()
            } else {
                unsafe { args.to_string() }.unwrap_or_default()
            };
            match target_for(&args) {
                Some(t) => (self.0)(t),
                None => tracing::warn!("a notification click with words that name no page; ignored"),
            }
            Ok(())
        }
    }

    #[implement(IClassFactory)]
    struct Factory(Handler);

    impl IClassFactory_Impl for Factory_Impl {
        fn CreateInstance(
            &self,
            outer: Ref<windows::core::IUnknown>,
            iid: *const GUID,
            out: *mut *mut core::ffi::c_void,
        ) -> windows::core::Result<()> {
            unsafe { *out = std::ptr::null_mut() };
            if outer.is_some() {
                return Err(CLASS_E_NOAGGREGATION.into());
            }
            let cb: INotificationActivationCallback = Activator(self.0.clone()).into();
            let iid = unsafe { &*iid };
            if *iid != INotificationActivationCallback::IID && *iid != windows::core::IUnknown::IID {
                return Err(E_NOINTERFACE.into());
            }
            unsafe { cb.query(iid, out).ok() }
        }

        fn LockServer(&self, _lock: windows::core::BOOL) -> windows::core::Result<()> {
            Ok(())
        }
    }

    /// Take clicks for the class `clsid` in this process, for as long as it
    /// runs: Windows calls it when the app runs, and starts the program
    /// registered for it (with `-Embedding`) when it does not. Each click
    /// whose words name a page calls `handler`; others are ignored.
    pub fn serve(clsid: u128, handler: impl Fn(Target) + Send + Sync + 'static) -> Result<()> {
        let handler: Handler = Arc::new(handler);
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("notification clicks".into())
            .spawn(move || {
                let r = (|| -> Result<()> {
                    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
                    let f: IClassFactory = Factory(handler).into();
                    unsafe {
                        CoRegisterClassObject(&GUID::from_u128(clsid), &f, CLSCTX_LOCAL_SERVER, REGCLS_MULTIPLEUSE)
                    }?;
                    Ok(())
                })();
                let ok = r.is_ok();
                let _ = tx.send(r);
                // The class stays registered while this thread keeps the
                // process's multithreaded apartment.
                if ok {
                    loop {
                        std::thread::park();
                    }
                }
            })?;
        rx.recv().map_err(|_| anyhow!("the notification thread ended"))?
    }

    fn set(key: &str, name: &str, data: &str) -> Result<()> {
        let data: Vec<u16> = data.encode_utf16().chain([0]).collect();
        let name = HSTRING::from(name);
        let r = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                &HSTRING::from(key),
                if name.is_empty() {
                    PCWSTR::null()
                } else {
                    PCWSTR(name.as_ptr())
                },
                REG_SZ.0,
                Some(data.as_ptr().cast()),
                (data.len() * 2) as u32,
            )
        };
        r.ok().with_context(|| format!(r"writing HKCU\{key}"))
    }

    /// Register the class `clsid` for this person (HKCU): served by `exe`,
    /// and named as the notification activator of the app `aumid`.
    pub fn register(clsid: &str, exe: &Path, aumid: &str) -> Result<()> {
        for (key, name, data) in registry_values_for(clsid, exe, aumid) {
            set(&key, &name, &data)?;
        }
        Ok(())
    }

    /// Remove what [`register`] wrote; nothing there is not an error.
    pub fn unregister(clsid: &str, aumid: &str) -> Result<()> {
        for key in registry_keys_for(clsid, aumid) {
            let r = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(key.as_str())) };
            if r != ERROR_FILE_NOT_FOUND {
                r.ok().with_context(|| format!(r"removing HKCU\{key}"))?;
            }
        }
        Ok(())
    }

    /// Name the class on the app's Start menu shortcut
    /// (`System.AppUserModel.ToastActivatorCLSID`).
    pub fn set_shortcut_activator(lnk: &Path, clsid: u128) -> Result<()> {
        let store: IPropertyStore =
            unsafe { SHGetPropertyStoreFromParsingName(&HSTRING::from(lnk.as_os_str()), None, GPS_READWRITE) }
                .with_context(|| format!("opening {}", lnk.display()))?;
        let v = unsafe { InitPropVariantFromCLSID(&GUID::from_u128(clsid)) }?;
        unsafe {
            store.SetValue(&PKEY_AppUserModel_ToastActivatorCLSID, &v)?;
            store.Commit()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_page_words_are_taken() {
        for t in Target::ALL {
            assert_eq!(target_for(t.word()), Some(t));
        }
        for other in [
            "",
            "panel",
            "Attention",
            " attention",
            "attention ",
            "attention&x=1",
            "https://example.com/",
            r"C:\Windows\System32\cmd.exe",
            "settings",
            "about:blank",
        ] {
            assert_eq!(target_for(other), None, "{other:?}");
        }
    }

    /// Windows shows one notification after another, and sometimes keeps one
    /// for minutes (D-122): only "Moved to Arborclone's Trash" can be taken
    /// back, and only by one that asks for something or explains what was
    /// stopped.
    #[test]
    fn only_moved_to_trash_is_taken_back_and_only_by_what_matters_more() {
        for t in Target::ALL {
            assert_eq!(tag(t).is_some(), t == Target::Trash, "{t:?} has a tag");
            assert_eq!(
                takes_back(t),
                matches!(t, Target::Attention | Target::Home),
                "{t:?} takes it back"
            );
        }
    }

    #[test]
    fn the_notification_carries_its_page_and_its_text_safely() {
        let x = toast_xml("“a<b>” & 'c'", Target::Trash, Some("Default"));
        assert!(
            x.starts_with(r#"<toast launch="trash" activationType="foreground" duration="short">"#),
            "{x}"
        );
        assert!(
            x.contains("<text>Arborclone</text><text>“a&lt;b&gt;” &amp; &apos;c&apos;</text>"),
            "{x}"
        );
        assert!(
            x.ends_with(r#"<audio src="ms-winsoundevent:Notification.Default"/></toast>"#),
            "{x}"
        );
        assert!(toast_xml("x", Target::Home, None).ends_with(r#"<audio silent="true"/></toast>"#));
    }

    #[test]
    fn the_app_id_is_the_installers_and_the_installer_writes_the_same_keys() {
        let conf: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tauri.conf.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(conf["identifier"], APP_USER_MODEL_ID);
        let nsh = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/windows/installer-hooks.nsh")).unwrap();
        for (key, name, data) in registry_values(Path::new("$INSTDIR\\${MAINBINARYNAME}.exe"), APP_USER_MODEL_ID) {
            // The installer names the product by its own word.
            let data = data.replace('"', "$\\\"").replace(APP_NAME, "${PRODUCTNAME}");
            let line = format!(r#"WriteRegStr HKCU "{key}" "{name}" "{data}""#);
            assert!(nsh.contains(&line), "the installer lacks: {line}");
        }
    }

    #[test]
    fn the_registration_names_the_program_and_its_class() {
        let v = registry_values(
            Path::new(r"C:\Users\x\AppData\Local\Arborclone\Arborclone.exe"),
            "app.arborclone.desktop",
        );
        assert_eq!(
            v,
            [
                (
                    r"Software\Classes\CLSID\{41C1EDE5-8DFE-4557-99A1-E00E8055A33C}".to_string(),
                    String::new(),
                    "Arborclone notifications".to_string()
                ),
                (
                    r"Software\Classes\CLSID\{41C1EDE5-8DFE-4557-99A1-E00E8055A33C}\LocalServer32".to_string(),
                    String::new(),
                    r#""C:\Users\x\AppData\Local\Arborclone\Arborclone.exe""#.to_string()
                ),
                (
                    r"Software\Classes\AppUserModelId\app.arborclone.desktop".to_string(),
                    "CustomActivator".to_string(),
                    "{41C1EDE5-8DFE-4557-99A1-E00E8055A33C}".to_string()
                ),
                (
                    r"Software\Classes\AppUserModelId\app.arborclone.desktop".to_string(),
                    "DisplayName".to_string(),
                    "Arborclone".to_string()
                ),
            ]
        );
        assert_eq!(
            format!("{:032X}", ACTIVATOR_CLSID),
            clsid_text().replace(['{', '}', '-'], ""),
            "one class"
        );
    }
}

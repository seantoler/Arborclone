//! Which window a request opens, and its size (UI batch 2, DESIGN.md
//! section 6): Settings opens at 780 x 640, may be made smaller down to
//! 640 x 480, keeps the size the person gave it and never resizes itself;
//! the first-run wizard is a fixed 720 x 640; adding a cloud later happens
//! inside Settings. The old windows are gone.

use arborclone_app::windows::{panel_page, window_for, SETTINGS_MIN, SETTINGS_SIZE, WIZARD_SIZE};

#[test]
fn settings_opens_at_its_size_or_the_one_the_person_gave_it() {
    let w = window_for("settings", None, false, None).unwrap();
    assert_eq!(w.label, "settings");
    assert_eq!((w.width, w.height), SETTINGS_SIZE);
    assert_eq!(SETTINGS_SIZE, (780.0, 640.0));
    assert!(w.resizable);
    assert_eq!(w.min, Some(SETTINGS_MIN));
    assert_eq!(SETTINGS_MIN, (640.0, 480.0));
    assert_eq!(w.title, "Settings \u{2014} Arborclone");
    assert_eq!(w.url, "settings.html");
    let w = window_for("settings", Some("cloud"), false, Some((900.0, 700.0))).unwrap();
    assert_eq!((w.width, w.height), (900.0, 700.0));
    assert_eq!(w.url, "settings.html#cloud");
    // A size under the minimum, or nonsense, is not used.
    let w = window_for("settings", None, false, Some((300.0, 200.0))).unwrap();
    assert_eq!((w.width, w.height), SETTINGS_MIN);
    let w = window_for("settings", None, false, Some((f64::NAN, 700.0))).unwrap();
    assert_eq!((w.width, w.height), SETTINGS_SIZE);
}

#[test]
fn a_drive_and_its_questions_open_on_the_drives_page_in_settings() {
    for (at, url) in [
        ("drive=3", "settings.html#drive=3"),
        ("drive=3&ask=disconnect", "settings.html#drive=3&ask=disconnect"),
        ("drive=3&ask=remove", "settings.html#drive=3&ask=remove"),
        ("general&ask=new_folder", "settings.html#general&ask=new_folder"),
    ] {
        let w = window_for("settings", Some(at), false, None).unwrap();
        assert_eq!((w.label, w.url.as_str()), ("settings", url));
    }
    // Only what Settings knows: no script or stray text in the address.
    assert_eq!(
        window_for("settings", Some("drive=3\"><script>"), false, None)
            .unwrap()
            .url,
        "settings.html"
    );
    assert_eq!(
        window_for("settings", Some("nowhere"), false, None).unwrap().url,
        "settings.html"
    );
}

#[test]
fn adding_a_cloud_is_the_wizard_on_first_run_and_settings_after() {
    let w = window_for("add", None, true, None).unwrap();
    assert_eq!((w.label, w.url.as_str()), ("wizard", "wizard.html"));
    assert_eq!((w.width, w.height), WIZARD_SIZE);
    assert_eq!(WIZARD_SIZE, (720.0, 640.0));
    assert!(!w.resizable, "the wizard is a fixed size");
    assert_eq!(w.min, None);
    assert_eq!(w.title, "Set up Arborclone");
    let w = window_for("add", None, false, None).unwrap();
    assert_eq!((w.label, w.url.as_str()), ("settings", "settings.html#add"));
    // The wizard asked for by name after the first run: Settings' steps.
    let w = window_for("wizard", None, false, None).unwrap();
    assert_eq!(w.url, "settings.html#add");
}

#[test]
fn the_old_windows_are_gone() {
    for old in [
        "trash",
        "conflicts",
        "activity",
        "attention",
        "disconnect",
        "remove",
        "drive",
        "quit",
    ] {
        assert!(window_for(old, None, false, None).is_none(), "{old}");
    }
}

/// "Needs attention" (a click on its notification, `--open=attention`)
/// opens the tray panel on its Needs attention page, not a window of its
/// own (the owner's request of 19 Dec); `--open=panel` opens it at home.
#[test]
fn needs_attention_opens_the_tray_panel_on_its_page() {
    assert_eq!(panel_page("attention"), Some("attention"));
    assert_eq!(panel_page("panel"), Some("home"));
    assert_eq!(panel_page("settings"), None);
    assert!(window_for("attention", None, false, None).is_none());
}

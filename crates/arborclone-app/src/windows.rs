//! Which window a request opens, at what size (UI batch 2, DESIGN.md
//! section 6). Two windows are left besides the tray panel: Settings,
//! which holds every drive's page, its questions and the steps to add a
//! cloud; and the first-run wizard.

use arborclone_core::APP_NAME;

/// Settings opens at this size (CSS pixels)...
pub const SETTINGS_SIZE: (f64, f64) = (780.0, 640.0);
/// ...and may be made as small as this; the person's size is kept.
pub const SETTINGS_MIN: (f64, f64) = (640.0, 480.0);
/// The first-run wizard: a fixed size.
pub const WIZARD_SIZE: (f64, f64) = (720.0, 640.0);

#[derive(Debug, Clone, PartialEq)]
pub struct WindowSpec {
    pub label: &'static str,
    pub url: String,
    pub title: String,
    pub width: f64,
    pub height: f64,
    pub resizable: bool,
    pub min: Option<(f64, f64)>,
}

/// The window for `page` ("settings", "add", "wizard"), opened at `at`
/// (a Settings section, "drive=3", "drive=3&ask=remove"). `first_run`:
/// no Arborclone folder chosen yet. `kept`: the size the person gave
/// Settings last. None for anything else.
pub fn window_for(page: &str, at: Option<&str>, first_run: bool, kept: Option<(f64, f64)>) -> Option<WindowSpec> {
    let settings = |at: Option<&str>| {
        let size = match kept {
            Some((w, h)) if w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0 => {
                (w.max(SETTINGS_MIN.0), h.max(SETTINGS_MIN.1))
            }
            _ => SETTINGS_SIZE,
        };
        WindowSpec {
            label: "settings",
            url: match at.filter(|a| settings_place(a)) {
                Some(a) => format!("settings.html#{a}"),
                None => "settings.html".into(),
            },
            title: format!("Settings \u{2014} {APP_NAME}"),
            width: size.0,
            height: size.1,
            resizable: true,
            min: Some(SETTINGS_MIN),
        }
    };
    match page {
        "settings" => Some(settings(at)),
        "add" | "wizard" if first_run => Some(WindowSpec {
            label: "wizard",
            url: "wizard.html".into(),
            title: format!("Set up {APP_NAME}"),
            width: WIZARD_SIZE.0,
            height: WIZARD_SIZE.1,
            resizable: false,
            min: None,
        }),
        "add" | "wizard" => Some(settings(Some("add"))),
        _ => None,
    }
}

/// The tray panel's page for `page`, when the panel is where it opens:
/// "panel" at home, "attention" on its Needs attention page (a click on
/// that notification; there is no window of its own). None for the
/// windows.
pub fn panel_page(page: &str) -> Option<&'static str> {
    match page {
        "panel" => Some("home"),
        "attention" => Some("attention"),
        _ => None,
    }
}

/// The places Settings opens at: a section, the add steps, or a drive's
/// page with one of its questions.
pub fn settings_place(at: &str) -> bool {
    const SECTIONS: &[&str] = &[
        "general",
        "cloud",
        "network",
        "notifications",
        "advanced",
        "about",
        "licenses",
        "add",
    ];
    // The question before a new Arborclone folder (D-092).
    if SECTIONS.contains(&at) || at == "general&ask=new_folder" {
        return true;
    }
    let Some(rest) = at.strip_prefix("drive=") else {
        return false;
    };
    let (id, ask) = match rest.split_once("&ask=") {
        Some((id, ask)) => (id, Some(ask)),
        None => (rest, None),
    };
    !id.is_empty()
        && id.len() <= 18
        && id.bytes().all(|b| b.is_ascii_digit())
        && ask.is_none_or(|a| matches!(a, "disconnect" | "remove" | "rename"))
}

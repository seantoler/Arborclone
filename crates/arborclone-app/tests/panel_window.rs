//! The panel window's rules (D-087): placement above the clock, the click
//! that opens or closes it, the logo mark's drawing, the right-click menu.

use arborclone_app::panel_window::*;

const MON: Rect = Rect {
    x: 0,
    y: 0,
    w: 1920,
    h: 1080,
};

fn icon_at(x: i32, y: i32) -> Rect {
    Rect { x, y, w: 24, h: 40 }
}

#[test]
fn with_the_taskbar_at_the_bottom_the_panel_sits_above_it_by_the_clock() {
    let work = Rect {
        x: 0,
        y: 0,
        w: 1920,
        h: 1032,
    };
    // An icon near the clock: the panel's right edge stops at the gap.
    assert_eq!(
        place(icon_at(1800, 1036), MON, work, 384, 600, 12),
        (1920 - 12 - 384, 1032 - 12 - 600)
    );
    // An icon further left: centred on it.
    assert_eq!(place(icon_at(1000, 1036), MON, work, 384, 600, 12), (1012 - 192, 420));
}

#[test]
fn a_moved_taskbar_moves_the_panel() {
    // Top.
    let work = Rect {
        x: 0,
        y: 48,
        w: 1920,
        h: 1032,
    };
    assert_eq!(place(icon_at(1800, 4), MON, work, 384, 600, 12), (1524, 60));
    // Right: beside it, level with the icon, inside the screen.
    let work = Rect {
        x: 0,
        y: 0,
        w: 1872,
        h: 1080,
    };
    assert_eq!(
        place(
            Rect {
                x: 1880,
                y: 1000,
                w: 40,
                h: 24
            },
            MON,
            work,
            384,
            600,
            12
        ),
        (1872 - 12 - 384, 1080 - 12 - 600)
    );
    // Left.
    let work = Rect {
        x: 48,
        y: 0,
        w: 1872,
        h: 1080,
    };
    assert_eq!(
        place(
            Rect {
                x: 4,
                y: 100,
                w: 40,
                h: 24
            },
            MON,
            work,
            384,
            600,
            12
        ),
        (60, 12)
    );
}

#[test]
fn on_a_second_screen_the_panel_stays_on_that_screen() {
    let mon = Rect {
        x: -2560,
        y: 0,
        w: 2560,
        h: 1440,
    };
    let work = Rect {
        x: -2560,
        y: 0,
        w: 2560,
        h: 1392,
    };
    let (x, y) = place(icon_at(-80, 1396), mon, work, 576, 900, 18);
    assert_eq!((x, y), (-18 - 576, 1392 - 18 - 900));
}

#[test]
fn a_panel_taller_than_the_screen_starts_at_the_top_gap() {
    let work = Rect {
        x: 0,
        y: 0,
        w: 1280,
        h: 672,
    };
    let (_, y) = place(
        icon_at(1200, 676),
        Rect {
            x: 0,
            y: 0,
            w: 1280,
            h: 720,
        },
        work,
        384,
        700,
        12,
    );
    assert_eq!(y, 12);
}

#[test]
fn a_click_opens_the_panel_and_a_second_click_closes_it() {
    let mut t = Toggle::default();
    assert!(t.clicked(1_000, false), "hidden: opens");
    assert!(!t.clicked(2_000, true), "shown: closes");
}

#[test]
fn the_click_that_took_the_focus_away_does_not_open_it_again() {
    let mut t = Toggle::default();
    assert!(t.clicked(1_000, false));
    // Clicking the tray icon first takes the focus from the panel, which
    // hides it; then the click itself arrives.
    t.blurred(5_000);
    assert!(!t.clicked(5_000 + 120, false), "the same click: stays closed");
    assert!(t.clicked(5_000 + 120 + 1_000, false), "a later click opens it");
    t.blurred(9_000);
    assert!(t.clicked(9_000 + REOPEN_GUARD_MS + 1, false), "after the guard: opens");
}

#[test]
fn the_guard_counts_once() {
    let mut t = Toggle::default();
    t.blurred(5_000);
    assert!(!t.clicked(5_100, false));
    assert!(t.clicked(5_200, false), "a second click within the guard opens it");
}

#[test]
fn the_logo_mark_uses_the_drawing_nearest_its_size() {
    // 22 px at 100 % falls between 20 and 24: the larger.
    assert_eq!(mark_px(1.0), 24);
    assert_eq!(mark_px(1.25), 28);
    assert_eq!(mark_px(1.5), 32);
    assert_eq!(mark_px(1.75), 40);
    assert_eq!(mark_px(2.0), 48);
    assert_eq!(mark_px(3.0), 64);
    for s in [1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0] {
        assert!(
            arborclone_app::tray_icons::SIZES.contains(&mark_px(s)),
            "{s}: a drawn size"
        );
    }
}

fn labels(v: &[MenuEntry]) -> Vec<(&str, &str, bool)> {
    v.iter().map(|e| (e.id, e.label.as_str(), e.enabled)).collect()
}

#[test]
fn the_right_click_menu_is_the_owners_list() {
    let n = arborclone_core::APP_NAME;
    let open = format!("Open {n}");
    let folder = format!("Open {n} folder");
    let quit = format!("Quit {n}\u{2026}");
    assert_eq!(
        labels(&tray_menu(true, false)),
        vec![
            ("open", open.as_str(), true),
            ("folder", folder.as_str(), true),
            ("pause_all", "Pause all", true),
            ("settings", "Settings", true),
            ("quit", quit.as_str(), true),
        ]
    );
    assert_eq!(tray_menu(true, true)[2].id, "resume_all");
    assert_eq!(tray_menu(true, true)[2].label, "Resume all");
    let before = tray_menu(false, false);
    assert_eq!(before[2].id, "pause_all");
    assert!(!before[2].enabled, "nothing to pause before setup");
}

#[test]
fn the_mark_goes_to_the_page_as_a_png_data_uri() {
    assert_eq!(png_data_uri(b"Man"), "data:image/png;base64,TWFu");
    assert_eq!(png_data_uri(b"Ma"), "data:image/png;base64,TWE=");
    assert_eq!(png_data_uri(b"M"), "data:image/png;base64,TQ==");
    assert_eq!(
        png_data_uri(&[0xff, 0xfe, 0xfd, 0x00]),
        "data:image/png;base64,//79AA=="
    );
}

// The owner's rule of 18 Dec (DESIGN.md section 6): one fixed size for
// every screen and state, 400 x 640 logical pixels; on a work area shorter
// than 640 plus a 16 px margin, as tall as fits.
#[test]
fn the_panel_is_400_by_640_in_every_state() {
    assert_eq!(PANEL_WIDTH, 400.0);
    assert_eq!(PANEL_HEIGHT, 640.0);
    assert_eq!(PANEL_MARGIN, 16.0);
    assert_eq!(panel_height(1032.0), 640.0);
    assert_eq!(panel_height(656.0), 640.0);
}

#[test]
fn on_a_short_work_area_the_panel_is_as_tall_as_fits() {
    assert_eq!(panel_height(655.0), 639.0);
    assert_eq!(panel_height(600.0), 584.0);
    assert_eq!(panel_height(500.5), 484.0);
}

#[test]
fn an_unknown_work_area_gives_the_full_height() {
    assert_eq!(panel_height(f64::NAN), 640.0);
    assert_eq!(panel_height(0.0), 640.0);
    assert_eq!(panel_height(-3.0), 640.0);
}

#[test]
fn help_and_feedback_goes_to_the_projects_issues() {
    assert_eq!(HELP_URL, "https://github.com/seantoler/Arborclone/issues");
}

/// What the app wants of the panel's page waits until the page asks
/// (D-093): a click that comes before the page has loaded is not lost.
#[test]
fn what_the_panel_should_show_waits_until_the_page_asks() {
    use arborclone_app::panel_window::{Open, Wanted};
    let mut w = Wanted::default();
    assert!(!w.ask().shown, "made ahead of the first click: hidden");

    // Clicked before the page asked: shown, at that page, once.
    w.show(Some(Open::Attention));
    let a = w.ask();
    assert!(a.shown);
    assert_eq!(a.open, Some(Open::Attention));
    assert_eq!(w.ask().open, None, "opened once");
    assert_eq!(w.ask().shows, a.shows, "the same show, not a new one");

    // Two clicks before the page asks: the later page counts, and a plain
    // show after them does not take it away.
    w.show(Some(Open::Trash));
    w.show(Some(Open::Activity));
    w.show(None);
    assert_eq!(w.ask().open, Some(Open::Activity));

    // Hidden before the page asked: nothing opens at the next show, and
    // the page can tell that it was hidden in between.
    let before = w.ask();
    w.show(Some(Open::Quit));
    w.hide();
    w.show(None);
    let a = w.ask();
    assert!(a.shown && a.hides > before.hides && a.shows > before.shows);
    assert_eq!(a.open, None);
}

#[test]
fn a_notifications_word_names_the_panels_page() {
    use arborclone_app::panel_window::Open;
    use arborclone_app::toast::Target;
    for (t, o) in [
        (Target::Home, Open::Home),
        (Target::Attention, Open::Attention),
        (Target::Trash, Open::Trash),
        (Target::Activity, Open::Activity),
    ] {
        assert_eq!(Open::from_word(t.word()), o);
    }
}

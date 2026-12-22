//! The tray panel's window (D-087), apart from the window itself so the
//! rules are tested without a desktop: where it opens, when a click opens
//! or closes it, which drawing the top bar's logo uses, and the tray icon's
//! right-click menu.

/// A rectangle in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// The panel's width in CSS pixels: the frames' (DESIGN.md section 6: 368 to 400).
pub const PANEL_WIDTH: f64 = 400.0;
/// The panel's height in CSS pixels, the same for every screen and state
/// (DESIGN.md section 6); the list between its bars scrolls.
pub const PANEL_HEIGHT: f64 = 640.0;
/// The least room kept free on a work area shorter than the panel.
pub const PANEL_MARGIN: f64 = 16.0;
/// Help and feedback, in the panel's More menu.
pub const HELP_URL: &str = "https://github.com/seantoler/Arborclone/issues";
/// The gap between the panel and the taskbar or screen edge, in CSS pixels,
/// as Windows 11 leaves under its own flyouts.
pub const PANEL_GAP: f64 = 12.0;
/// How long after the panel closed because the focus left it a click on
/// the tray icon still counts as the click that took the focus away.
pub const REOPEN_GUARD_MS: i64 = 300;
/// The top bar's logo mark, in CSS pixels (DESIGN.md section 9).
pub const MARK_CSS_PX: f64 = 22.0;

/// Where the panel's top-left corner goes, in physical pixels: beside the
/// tray icon, against the taskbar's edge of the screen's work area.
pub fn place(icon: Rect, monitor: Rect, work: Rect, panel_w: i32, panel_h: i32, gap: i32) -> (i32, i32) {
    let (wl, wt, wr, wb) = (work.x, work.y, work.x + work.w, work.y + work.h);
    let clamp = |v: i32, lo: i32, hi: i32| v.min(hi).max(lo);
    let (cx, cy) = (icon.x + icon.w / 2, icon.y + icon.h / 2);
    let x_along = clamp(cx - panel_w / 2, wl + gap, wr - gap - panel_w);
    let y_along = clamp(cy - panel_h / 2, wt + gap, wb - gap - panel_h);
    if wt > monitor.y {
        // Taskbar at the top.
        (x_along, wt + gap)
    } else if wl > monitor.x {
        // At the left.
        (wl + gap, y_along)
    } else if wr < monitor.x + monitor.w {
        // At the right.
        (wr - gap - panel_w, y_along)
    } else {
        // At the bottom (also when it hides itself).
        (x_along, (wb - gap - panel_h).max(wt + gap))
    }
}

/// Opens and closes the panel on clicks and on the focus leaving it.
#[derive(Debug, Default)]
pub struct Toggle {
    closed_by_blur_at: Option<i64>,
}

impl Toggle {
    /// The panel lost the focus at `now` and was hidden.
    pub fn blurred(&mut self, now: i64) {
        self.closed_by_blur_at = Some(now);
    }

    /// A left click on the tray icon: whether the panel should show
    /// (`false`: hide it, or leave it hidden).
    pub fn clicked(&mut self, now: i64, visible: bool) -> bool {
        if visible {
            return false;
        }
        !matches!(self.closed_by_blur_at.take(), Some(at) if now - at <= REOPEN_GUARD_MS)
    }
}

/// What the panel is asked to open at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Open {
    Home,
    Attention,
    Trash,
    Activity,
    /// The tray menu's Quit, which asks in the panel.
    Quit,
}

impl Open {
    /// A notification's word, or a page of `--open=`; anything else is home.
    pub fn from_word(word: &str) -> Self {
        match word {
            "attention" => Open::Attention,
            "trash" => Open::Trash,
            "activity" => Open::Activity,
            _ => Open::Home,
        }
    }
}

/// What the app wants of the panel's page, kept here until the page asks
/// (D-093). The page asks once it has loaded and again at each nudge. A
/// nudge that comes before the page has loaded is lost, and costs nothing.
#[derive(Debug, Default)]
pub struct Wanted {
    shown: bool,
    shows: u64,
    hides: u64,
    open: Option<Open>,
}

/// The answer to the page. The counters tell it of a hide and a new show
/// that both came between two of its questions.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Answer {
    pub shown: bool,
    pub shows: u64,
    pub hides: u64,
    /// Given once.
    pub open: Option<Open>,
}

impl Wanted {
    /// The panel shows; `open` None leaves the page as it is.
    pub fn show(&mut self, open: Option<Open>) {
        self.shown = true;
        self.shows += 1;
        if open.is_some() {
            self.open = open;
        }
    }

    /// The panel hides: what was not opened yet is no longer wanted.
    pub fn hide(&mut self) {
        self.shown = false;
        self.hides += 1;
        self.open = None;
    }

    pub fn ask(&mut self) -> Answer {
        Answer {
            shown: self.shown,
            shows: self.shows,
            hides: self.hides,
            open: self.open.take(),
        }
    }
}

/// The tray drawing (in pixels) the top bar's logo mark uses at `scale`:
/// the drawn size nearest the mark's size, the larger on a tie; shown at
/// exactly that many device pixels, never scaled (DESIGN.md section 12).
pub fn mark_px(scale: f64) -> u32 {
    let want = MARK_CSS_PX * scale;
    let mut best = crate::tray_icons::SIZES[0];
    for &s in &crate::tray_icons::SIZES {
        let (d, b) = ((s as f64 - want).abs(), (best as f64 - want).abs());
        if d < b || (d == b && s > best) {
            best = s;
        }
    }
    best
}

/// One entry of the tray icon's right-click menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuEntry {
    pub id: &'static str,
    pub label: String,
    pub enabled: bool,
}

/// The right-click menu (the owner's list, 17 Dec): Open Arborclone (the
/// panel), Open Arborclone folder, Pause all or Resume all, Settings, Quit
/// Arborclone (which asks first).
pub fn tray_menu(set_up: bool, all_paused: bool) -> Vec<MenuEntry> {
    let n = arborclone_core::APP_NAME;
    let e = |id: &'static str, label: String, enabled: bool| MenuEntry { id, label, enabled };
    vec![
        e("open", format!("Open {n}"), true),
        e("folder", format!("Open {n} folder"), true),
        if all_paused {
            e("resume_all", "Resume all".into(), set_up)
        } else {
            e("pause_all", "Pause all".into(), set_up)
        },
        e("settings", "Settings".into(), true),
        e("quit", format!("Quit {n}\u{2026}"), true),
    ]
}

/// PNG bytes as a `data:` URI, which the panel's page may show (its
/// content security policy allows `img-src data:`).
pub fn png_data_uri(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::from("data:image/png;base64,");
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                out.push(A[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The panel's height in CSS pixels on a work area `work_css` CSS pixels
/// tall: 640, or as tall as fits with the margin kept free. An unknown
/// work area gives the full height.
pub fn panel_height(work_css: f64) -> f64 {
    if !work_css.is_finite() || work_css <= 0.0 {
        return PANEL_HEIGHT;
    }
    (work_css - PANEL_MARGIN).floor().min(PANEL_HEIGHT)
}

//! Which picture the tray shows (D-083): one per state, drawn by hand at
//! each size Windows uses in the notification area. Nothing here needs the
//! GUI, so tests check exactly what the tray shows.
//!
//! Each size is its own drawing, so the tray is given the PNG whose size is
//! the notification area's icon size, never one scaled from another. The
//! `.ico` files beside them are not used for the tray: `Image::from_bytes`
//! decodes only the largest picture of an `.ico` (image 0.25's decoder) and
//! Windows would then shrink it.

/// The five pictures, by what they say.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TrayState {
    NotSetUp,
    Attention,
    Paused,
    Syncing,
    UpToDate,
}

/// The sizes drawn, in pixels: the notification area's icon at 100 % to
/// 400 % display scaling (28 px, for 175 %, added 17 Dec).
pub const SIZES: [u32; 8] = [16, 20, 24, 28, 32, 40, 48, 64];

impl TrayState {
    pub const ALL: [TrayState; 5] = [
        TrayState::NotSetUp,
        TrayState::Attention,
        TrayState::Paused,
        TrayState::Syncing,
        TrayState::UpToDate,
    ];

    /// Before the service's first answer: grey, never "Up to date".
    pub const STARTING: TrayState = TrayState::NotSetUp;

    /// The word in the file names.
    pub fn name(self) -> &'static str {
        match self {
            TrayState::NotSetUp => "notsetup",
            TrayState::Attention => "attention",
            TrayState::Paused => "paused",
            TrayState::Syncing => "syncing",
            TrayState::UpToDate => "uptodate",
        }
    }

    /// The picture for the service's one-line state (its `status` answer's
    /// `state`); `None` when the service did not answer.
    ///
    /// The service already puts the states in one order (not set up,
    /// attention, paused, waiting for a service, syncing, up to date;
    /// `arborclone_daemon::headline_state`), so the picture follows the
    /// line the menu and the tooltip show and the two never disagree.
    pub fn for_service(state: Option<&str>) -> TrayState {
        match state {
            Some("Not set up yet") => TrayState::NotSetUp,
            Some("Attention needed") => TrayState::Attention,
            Some("Paused") => TrayState::Paused,
            // A service that refuses an account for now (D-055): work
            // still to do that needs nothing from the user.
            Some("Syncing") => TrayState::Syncing,
            Some(s) if s.starts_with("Waiting for ") => TrayState::Syncing,
            Some("Up to date") => TrayState::UpToDate,
            // No answer, or a line this version does not know: never
            // "Up to date"; a problem is "attention" (there is no red).
            _ => TrayState::Attention,
        }
    }
}

/// The notification area's icon size at a given DPI, as Windows works it
/// out (SM_CXSMICON: 16 px at 96 DPI, in proportion, rounded down).
pub fn tray_px_for_dpi(dpi: u32) -> u32 {
    16 * dpi / 96
}

/// The drawn size to show when the tray's icon size is `tray_px`: that size
/// if it is drawn, else the next larger one; past the largest, the largest.
pub fn drawn_px_for(tray_px: u32) -> u32 {
    SIZES
        .iter()
        .copied()
        .find(|&px| px >= tray_px)
        .unwrap_or(SIZES[SIZES.len() - 1])
}

macro_rules! pngs {
    ($($state:ident => $name:literal),* $(,)?) => {
        /// The PNG of a state at a drawn size (one of [`SIZES`]; any other
        /// size gets the drawn size [`drawn_px_for`] picks).
        pub fn png(state: TrayState, px: u32) -> &'static [u8] {
            let px = drawn_px_for(px);
            match state {
                $(TrayState::$state => match px {
                    16 => include_bytes!(concat!("../icons/tray/arborclone-tray-", $name, "-16.png")),
                    20 => include_bytes!(concat!("../icons/tray/arborclone-tray-", $name, "-20.png")),
                    24 => include_bytes!(concat!("../icons/tray/arborclone-tray-", $name, "-24.png")),
                    28 => include_bytes!(concat!("../icons/tray/arborclone-tray-", $name, "-28.png")),
                    32 => include_bytes!(concat!("../icons/tray/arborclone-tray-", $name, "-32.png")),
                    40 => include_bytes!(concat!("../icons/tray/arborclone-tray-", $name, "-40.png")),
                    48 => include_bytes!(concat!("../icons/tray/arborclone-tray-", $name, "-48.png")),
                    _ => include_bytes!(concat!("../icons/tray/arborclone-tray-", $name, "-64.png")),
                },)*
            }
        }
    };
}

pngs! {
    NotSetUp => "notsetup",
    Attention => "attention",
    Paused => "paused",
    Syncing => "syncing",
    UpToDate => "uptodate",
}

/// The tooltip: the status line in words, so colour is never the only
/// signal. Windows keeps 127 characters of a tray tooltip; a longer line
/// (a long file name) is cut with "…".
pub fn tooltip(headline: &str) -> String {
    const MAX: usize = 127;
    if headline.encode_utf16().count() <= MAX {
        return headline.to_string();
    }
    let mut out = String::new();
    let mut n = 0;
    for c in headline.chars() {
        if n + c.len_utf16() > MAX - 1 {
            break;
        }
        n += c.len_utf16();
        out.push(c);
    }
    out.truncate(out.trim_end().len());
    out.push('…');
    out
}

/// The notification area's icon size now, in pixels: Windows' small-icon
/// size at the main screen's scaling (the taskbar with the notification
/// area is on the main screen). Read again whenever it is needed, so a
/// change of scaling is followed without restarting.
#[cfg(windows)]
pub fn current_tray_px() -> u32 {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTOPRIMARY};
    use windows::Win32::UI::HiDpi::{
        GetDpiForMonitor, GetSystemMetricsForDpi, SetThreadDpiAwarenessContext,
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, MDT_EFFECTIVE_DPI,
    };
    use windows::Win32::UI::WindowsAndMessaging::SM_CXSMICON;
    unsafe {
        // The screen's own DPI, as it is now: only a per-monitor-aware
        // caller sees it change.
        let old = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let monitor = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let (mut x, mut y) = (96u32, 96u32);
        let dpi = if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y).is_ok() {
            x
        } else {
            96
        };
        if !old.0.is_null() {
            SetThreadDpiAwarenessContext(old);
        }
        match GetSystemMetricsForDpi(SM_CXSMICON, dpi) {
            px if px > 0 => px as u32,
            _ => tray_px_for_dpi(dpi),
        }
    }
}

Arborclone tray icons (Windows) - made 15 Dec 2026, 28 px added 16 Dec for 175% scaling

FILES
  arborclone-tray-<state>.ico        one file per state, holding 16, 20, 24, 28, 32, 40, 48 and 64 px
                                     (32-bit colour with transparency, stored as plain bitmaps)
  arborclone-tray-<state>-<px>.png   the same eight images as separate files
  arborclone-tray-<state>-<px>.svg   vector sources (40, 48, 64 here; 16, 20, 24, 28, 32 are one folder up)

STATES
  uptodate    no mark
  syncing     blue mark (uploading, downloading, checking for changes)
  paused      grey mark with pause bars
  attention   amber mark with "!" - also used for problems; there is no red mark (Sean, 15 Dec)
  notsetup    whole icon grey, no mark - "Up to date" must never show before setup is finished

SIZE WINDOWS SHOWS IN THE TRAY
  100% = 16 px, 125% = 20, 150% = 24, 175% = 28, 200% = 32, 250% = 40, 300% = 48, 400% = 64

IMPORTANT: EVERY SIZE IS ITS OWN DRAWING
  The small sizes were placed on the pixel grid by hand. Scaling one size into another blurs them.
  Two facts from the library sources (checked 15 Dec 2026; check again against the versions in Cargo.lock):
  - Tauri's Image::from_bytes hands an .ico to the image crate, which decodes only ONE entry:
    the one with the highest colour depth, then the largest size. For these files that is 64 px.
  - Tauri then builds the tray icon from that single bitmap (tray_icon::Icon::from_rgba),
    so Windows would shrink 64 px down to the tray size.
  So do not pass the .ico to Image::from_bytes for the tray. Instead either:
  a) load the PNG whose size equals the tray's small-icon size for the current scaling
     (GetSystemMetricsForDpi(SM_CXSMICON, dpi)), and choose again when the scaling changes; or
  b) load the .ico at an explicit size (the tray-icon crate has Windows-only
     Icon::from_path(path, Some((w, h))) and Icon::from_resource(ordinal, Some((w, h)))).
  If the exact size is missing, use the next larger one, never a smaller one.

HOW TO CHECK
  At 125% scaling the tray icon must match arborclone-tray-<state>-20.png pixel for pixel.

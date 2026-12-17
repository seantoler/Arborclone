Arborclone app icon (the logo on its dark green tile) - made 15 Dec 2026, eight sizes added 16 Dec (28, 30, 36, 56, 60, 72, 80, 84 px)

FILES
  arborclone.ico               16, 20, 24, 28, 30, 32, 36, 40, 48, 56, 60, 64, 72, 80, 84, 96, 128 and 256 px in one file
                               (256 px stored as PNG, the others as 32-bit bitmaps with transparency)
  arborclone-app-<px>.png      the same pictures as separate files, plus 512 and 1024 px
  arborclone-app-<px>.svg      vector sources, one per size

WHERE IT GOES
  This replaces the placeholder app icon everywhere on Windows: the app's windows and taskbar button,
  the .exe, the installer and uninstaller, the Start menu and Apps list, and the Arborclone folder's icon
  in Explorer's navigation pane. Check the icon list in tauri.conf.json and the installer settings for
  every place the old icon is named.
  Not the tray icon: that has its own files (PR #59). Not macOS: no .icns is included, leave it as it is.

IMPORTANT: EVERY SIZE IS ITS OWN DRAWING
  The small sizes are fitted to the pixel grid and have the arbor and leaf larger inside the tile.
  Do not regenerate the set from one large picture (for example with "tauri icon"): that would replace
  the small sizes with plain shrunk copies. Use these files as they are. Where a PNG of a size not listed
  is needed, tell the owner instead of scaling one.

HOW TO CHECK
  Each size inside arborclone.ico must be identical to arborclone-app-<px>.png.

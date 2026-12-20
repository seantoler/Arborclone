# Progress

_Last updated: 2026-12-19 (UI batch 2: Settings, the first-run window, the panel's Trash; branch `ui-batch-2`)._

## Current work: UI batch 2 (asked 19 Dec), D-089, branch `ui-batch-2`

- [x] **Housekeeping and designs:** the handoff of 19 Dec copied to `docs/design/` (the arbor drawings copied again after they changed, and the eight All set frames downloaded again); every frame in `docs/design/frames/`.
- [x] **The inventory** (step 0), approved with the owner's answers of 19 Dec.
- [x] **Service** (only the three asked for): the app's own settings store (`ui` in `settings.get`/`settings.set`); the Amazon S3 tile asks with Amazon chosen (`drive.service_options` with `provider`); HTTP, DOI, archive, Google Photos and Internet Archive are no longer offered. `ui_layer.rs`: 3 new tests.
- [x] **The tray panel:** Trash as the third tab ("Trash · N", or "Trash"), Restore, Restore all, Empty Trash and the empty state; five top-bar buttons; fades on the lists; lettered tile, "Waiting for …" and disconnected drive lines; Quit and Empty Trash asked in the panel ("Don't ask again", and Settings > General "Ask before emptying the Trash", on by default); the gear opens Settings at Cloud storage.
- [x] **Settings** (780 x 640, resizable to 640 x 480, the size kept): General, Cloud storage, Network, Notifications, Advanced, About; each drive's page; Licenses and credits; Rename, Disconnect, Remove and Files that never upload as dialogs in the window.
- [x] **The first-run window** (720 x 640, fixed, five steps) and adding later inside Settings (four steps), with Discard changes; nine Popular tiles; Drime as a guided paste; All set, static: 1 drive the 1-drive drawing, 2 to 12 the 8-drive one, 13 and up the 20-drive one.
- [x] **Upload and download limits**, with a test against the real rclone (`rcd.rs` `upload_and_download_limits_go_as_one_pair`).
- [x] **Notifications:** Windows sound or None (the chime stays hidden); "Something needs attention" on or off; Send a test.
- [x] The old Settings, wizard, Trash, Conflicts, Activity, Needs attention, Disconnect, Remove, drive and Quit windows and `style.css` removed.
- [x] **Tests:** `webdriver.rs` ported to the new windows (3 tests, plus one for the sheet only), `panel_webdriver.rs` extended, `windows.rs` (4), `notify_choices.rs` (2), `free_space.rs` (1), `panel_model.rs` (3 new), `panel_assets.rs` (1 new), `ui_text.rs` updated. Not done in order: the Settings and first-run WebDriver tests were written after the pages, not run failing first; they found five bugs, all fixed (the rename call's parameter, two quick limit changes undoing each other, the list not read again after adding, the session on the hidden panel, "add" opening Settings while no cloud is added yet).
- [x] Local checks, the screenshot sheet, the installer, one full round on the build of 0985923 (results below).
- [ ] **The owner's sheet review (19 Dec), eight fixes, all in the app crate's text, pictures and wizard forms** (tests first: `webdriver.rs`, `ui_text.rs`, `panel_assets.rs`):
  1. No rclone type name in default text: "alias" became "the cloud" on a drive's page and in Disconnect, Remove and Rename (`cloudOf` in `settings.js`).
  2. About shows the app icon (`icons/app`, 256 px), not the old blue cloud.
  3. With a sign-in already made, the sign-in form (the test service's "Remote" field) waits behind "Sign in with another account"; What to sync picks the folder.
  4. Drime: the owner's three steps and note; Open Drime opens https://app.drime.cloud/drive.
  5. All set has no corner leaf; the other steps have a faint canopy, as on the frames. The arbor folder copied again (unchanged since 13:40).
  6. Amazon S3: Access key ID, Secret access key and Region; everything else under More settings; no rclone help text.
  7. The search list: thin scrollbar and bottom fade; found by the name shown only.
  8. "A folder on this computer" (rclone's alias) is advanced mode only: offered only with `ARBORCLONE_ADVANCED=1`, read through `dev_env`, which a user build ignores; `ui_layer` checks it is not offered by default. The WebDriver tests set it to use a local folder as their cloud.
  DESIGN.md copied again from the handoff (its refresh of 19 Dec 15:10).
- [x] **The full round on the build of 0985923** (installer SHA-256 51ACBF9A…B4D8, from "Agent - Arborclone alpha.3 installed (15 Dec)", both modes, run `20261219-144510`): installer check 4 of 4; whole clouds 81 passed, 0 failed (4 skipped, 4 not applicable); one folder 84 passed, 0 failed (4 skipped, 1 not applicable); desktop checks 19 of 22 in each mode; tray panel check: all passed but "Quit asks first" and, after it, "left click opens the panel at 125 %". No service told Arborclone or the kit to slow down or refused. **The failures are the kit's, not the app's, and stay in the round's record as they are:** D6 opened the window "What needs attention" and the Quit step waited for a Quit window, both removed in this batch (their questions are in the tray panel now); the kit had not been ported with the app's own tests. The 125 % failure followed from the Quit question left open (the panel was still showing); at 150 % every step passed.
- [x] **The kit ported** (separate commits): the tray panel check's Quit step finds Quit Arborclone and Cancel in the panel (passed in run `20261219-164348`); D6 opens the panel and its Needs attention page. Its first port failed in run `20261219-164348` (both modes, every drive; those results also stay as they are): it looked for a bell named "Needs attention", and with items waiting the bell is named "Needs attention · 2" (the picture shows the panel open, badge 2, the page never opened). D6 now finds the bell and Dismiss all by their element ids (checked on this PC: WebView2 gives the HTML id to UI Automation), opens the panel from the program that looks at it, and also asserts the bell is inside the panel. The old and new assertions side by side are in the owner's thread of 19 Dec; none is weaker.
- [x] After the fixes (a360126): fmt, clippy `-D warnings`, `cargo test --workspace --no-fail-fast`: 610 passed, 1 failed (the known intermittent `renames_and_moves_apply_in_the_cloud`, below; passed three times alone), 1 ignored; the WebDriver tests in both themes. Installer built with the test machine off (SHA-256 40ECBF21…3475). Run `20261219-164348` on it: installer check 4 of 4, tray panel check all passed at 100, 125 and 150 %, desktop checks 19 of 22 in each mode (D6 as above).
- [ ] D6 again on the same installer, both modes (run `20261219-173754`); then push once, the PR, CI.
- **Not a wizard check in the test machine:** the kit adds its drives through `drive.connect`; the wizard is driven only by the WebDriver tests on this PC.
- **Question open for the owner:** clicking a notification ("Something needs attention") has no action of its own; it most likely starts the app again with no page, which opens Settings (not checked). `--open attention` itself opens nothing now, and nothing a person can trigger uses it.

**Known:** the All set drawings show 1, 8 or 20 leaves, so between those counts the leaves do not match the number of drives (as asked).

**Left out of batch 2, for the service batch** (each control left out, not shown doing nothing):
- iCloud Drive (its tile and its search entry; Koofr is the ninth tile);
- Move the Arborclone folder (General shows the path and Open only);
- emptying the Trash by itself after a time;
- Save a report;
- the new-version notice and Check for updates;
- Open on the web;
- transfer notifications and their size;
- keep the computer awake;
- storage used and "checked … ago" on a drive's page;
- the per-drive check interval ("Same as General");
- the rclone version, detailed logging, choosing rclone drives (Advanced keeps the rclone line without the version, and Logs);
- "All other open-source libraries — View full list". **It must return before any release, as a generated list of the license notices** of every library the app is built from (the owner's word, 19 Dec).

**Wordings to look at on the sheet** (the owner's suggestions used as given unless said): Drime's token line; the Empty Trash line; Advanced's rclone line without the version number ("Arborclone uses its own copy of rclone. It shares rclone's settings file with any rclone you installed, so sign-ins made in one show in the other."); the Folder step without "You can move the folder later in Settings."; the Name step's "You can rename it later in Settings. Nothing in {service} is renamed."; the Remove dialog's lines (D-089); About without Check for updates.

**Drime's token page:** rclone 1.76.0 names no address for it; the owner gave the steps and the address (https://app.drime.cloud/drive) on 19 Dec.

**Delete selected from the cloud** (the old Trash window): left out of the app in this batch, on the owner's word (19 Dec); the service's call and its `ui_layer` test stay. It returns with the panel's right-click menus on files, as "Delete from the cloud…" on a Trash item.

## Done: a cloud item off the "can't sync" list is put in the folder (bug list, asked 18 Dec), D-088, branch `clash-name-shown`

- [x] **Found** (time-boxed at about 2 h; it took less): a folder listing that cleared an item's "can't sync" reason, with the cloud file unchanged, made no placeholder; the next start then took the missing file for a delete made here (Arborclone's Trash). In the clash case, removing the gone name's file here also removed the remaining item's, which is shown under the same name. OneDrive against Drime: the records were the same in the saved databases of the 13 to 15 Dec rounds; Windows fills a folder from the records only when it is first opened, so most likely only which `rename-state` folder had been opened before differed. Details in D-088.
- [x] **Fixed** (tests first): the listing puts such an item in the folder; a gone item that was on the "can't sync" list only loses its record; a one-time look per drive puts back what the bug left. Layer 3 `windows_names.rs` (1 new, real Explorer), stub `windows_names.rs` (3 new); all four failed before. Kit check 13 has a fourth stage (the other of the pair deleted in the cloud): `-Local`, it failed without the fix and passes with it.
- [x] Local: fmt, clippy `-D warnings`, `cargo test --workspace --no-fail-fast`: 596 passed, 0 failed, 1 ignored.
- [x] **The round in the test machine** on the build of 8917384 (installer built with the machine off, SHA-256 DE9A333B…BB1F64F2), from "Agent - Arborclone alpha.3 installed (15 Dec)", both modes, run `20261218-153907`: **passed**. Installer check 4 of 4. Whole clouds: 81 passed, 0 failed (4 skipped, 4 not applicable); one folder: 84 passed, 0 failed (4 skipped, 1 not applicable). Check 13's new stage passed on all six drives, OneDrive's included. Desktop checks 22 of 22 in each mode. No service told Arborclone or the kit to slow down or refused. Requests (Arborclone, kit), whole clouds: Google 1023, 96; Drime 1064, 98; OneDrive 1233, 95; one folder: 1150, 97; 1342, 99; 1295, 95. This PC had 16.4 GB free at the start and the watcher never warned (its warning is below 3 GB); the machine is shut down.
- [x] Push, the PR, CI on the final commit (c66778e: all checks passed on the first attempt; the push run's macos-latest got no runner and was canceled, not waited on or re-run). Merged 18 Dec as #65 (9ebcb0a) on the owner's word; the branch deleted.

## Done: UI batch 1, the tray panel (asked 17 Dec), merged 18 Dec as #64 (12850e4)

- [x] **The inventory (17 Dec, no code):** the owner's design handoff copied to `docs/design/` (DESIGN.md, FRAMES.md, tokens.css, the logo mark and, since the revision of 17 Dec 10:40 pm, the logo's leaf) and every frame PNG downloaded to `docs/design/frames/`. `docs/design/INVENTORY.md` says for each element of the batch 1 frames and DESIGN.md sections 9 to 12 whether the service already provides it (the call or field), partly, or needs service work (rough size), and ends with what batch 1 can build today and what waits for the service batch. Found: every cloud name, cloud-only included, is in the index (the full poll crawls each drive), but there is no search call; conflicts are one grouped attention item; no web address exists for any drive; `drive.list` reports alias drives as `alias`.
- [x] **The owner's answers (17 Dec):** frames approved; the right-click menu is Open Arborclone (the panel), Open Arborclone folder, Pause all / Resume all, Settings, Quit Arborclone (asks first); the footer shows activity while anything syncs, otherwise "Needs attention" in amber when items are open, never "Up to date" then; the sign-in notice no longer says the drive is paused.
- [x] **The build, D-087** (tests first throughout): the tray panel replaces the tray menu. Left click opens it above the clock, focus loss and Esc close it, right click gives the owner's short menu. Top bar with the tray's own up-to-date drawing as the mark and six buttons with tooltips; Cloud drives (drive lines with logos or lettered tiles, open drives with Open folder, ••• and three latest files) and All activity (In progress, then by day; drive and type filters); the footer; Needs attention inside the panel; the not-set-up card with the logo's leaf; light, dark and "match Windows". Per-drive words and the footer worked out in the app from the existing calls (`arborclone_app::panel`, 27 tests). Window rules in `panel_window` (12 tests). Open folder and Show in folder in `arborclone-provider-windows` with Layer 3 tests (`panel_explorer.rs`, 3, real Explorer windows). Tokens, Figtree and Besley with their licences, eleven logos and their manifest (`panel_assets.rs`, 6). The weekly logo check (`scripts/check-logos.py`, 7 unit tests in CI on Linux; `logo-check.yml`). Layer 5: `panel_webdriver.rs` drives the real app against a stand-in service through every screen in both themes, checks the calls its buttons make and that Quit asks first; it found two bugs, both fixed (two panel pages under one label; `{app}` left in tooltips). `ui_layer.rs` has the panel reading a real service.
- [x] **Screenshot sheet** (`target/ui-batch-1-sheet/index.html` and `sheet.png`, not committed): every panel screen and state in dark and light from a local debug build (the WebDriver panel test against a stand-in service), beside the approved frames, with the differences noted, plus the test machine's pictures.
- [x] **Checks on this PC:** `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace --no-fail-fast -j 8`: 590 passed, 0 failed, 1 ignored. An earlier full run stopped on one failure outside this batch (`arborclone-provider-windows` `dec8_retest::files_of_a_deleted_folder_are_in_the_recycle_bin_and_cloud_only_entries_are_just_removed`, line 228: removing its own temp cloud folder hit "being used by another process"); it passed alone and in the full rerun. Added to the known flaky tests below. Layer 3 `panel_explorer` (3) and the WebDriver panel test passed.
- [x] **Installer** built locally with the test machine off (`cargo tauri build --ci --config tauri.release.conf.json`, unsigned; SHA-256 bfac7b14…a8ce67e).
- [x] **Test machine**, from "Agent - Arborclone alpha.3 installed (15 Dec)", no sync round, this PC's free memory watched (never below 13 GB):
  - run `20261217-235948`: installer check 4 of 4; desktop checks 22 of 22 (D1–D9); the first tray panel check failed 11 of 20, all faults of the new check (the window rectangle counted the invisible border; a reopen within the app's 300 ms guard; the menu read through UI Automation, which sees no items). The pictures showed the panel above the clock and the right menu.
  - runs `…002904`, `…003449`, `…004050`, `…004714`: the check fixed step by step (visible frame, waits, the menu read from the menu itself, keyboard choice after the name is checked, a variable the picture code overwrote).
  - **run `20261218-005231`: tray panel check 20 of 20 passed** at 100, 125 and 150 %: left click opens, above the clock and over the icon; second click, click elsewhere and Esc close; the menu reads Open Arborclone, Open Arborclone folder, Pause all, Settings, Quit Arborclone…; Open Arborclone opens the panel; Quit asks first and Cancel keeps it running.
- [x] Pushed once as PR #64 (02d40fd). CI: all checks passed, two of them on a re-run (below).
- [x] **The owner's follow-up of 18 Dec** (one more push to #64):
  - The panel is a fixed 400 x 640 in every screen and state (`panel_window::panel_height`: less on a work area shorter than 656); the content-fitting (`panel_fit`, `fit()`) is gone. The bars are pinned, the list and the Needs attention notices scroll, and the not-set-up card is centred. Tests failed first: `panel_window` (3 new, replacing the content-height test the owner's rule retired), and the WebDriver test's size, pinning and centring checks in every state. DESIGN.md section 6 updated.
  - **Dark ground: made opaque** (#1D2828) in the dark theme; the light theme keeps 92 % over acrylic. In the test machine, with the ground at 92 %, it measured #222C2C against the card's #263232 over both its wallpaper and a plain white desktop (the machine's acrylic shows its plain fallback): lighter, but by half the frame's step, and on real acrylic over a light backdrop it would come out near #2F3939, lighter than the card. Opaque, it measures #1D2828 against #263232 over both, the frame's order. A WebDriver check of the ground in each theme failed first. DESIGN.md section 8 and D-087 say so.
  - The Needs attention title is 16 px (--text-lg), Besley 600, as in the frame (a WebDriver check failed first at 20 px).
  - `arborclone-provider-windows`: additions only against main (no line removed or changed): `open_folder`, `show_in_folder`, two binding features, and one export line that also exports the existing `selected_files` under the name `explorer_selected_files`.
  - Local: fmt, clippy `-D warnings`, `cargo test --workspace --no-fail-fast`: 592 passed, 0 failed, 1 ignored. Installer from 379cd73 (SHA-256 ecfd37e3…971f1f5c).
  - Test machine, tray panel check with `-TrayPanelDarkPictures`, from "Agent - Arborclone alpha.3 installed (15 Dec)": run `20261218-035801`, **20 of 20** at 100, 125 and 150 % (the panel 640, 800 and 960 device pixels tall), and the dark pictures. An earlier run of this build (`…035141`, also 20 of 20) showed that the dark step left Windows' app mode dark for the later scalings (it restored the opposite value); fixed and run again.
  - Screenshot sheet updated (`target/ui-batch-1-sheet/`): every screen at 400 x 640 in dark and light, the dark pictures before and after, the test machine at each scaling.
- [x] Push to #64, CI on the final commit (b3125c3: all 7 checks passed on the first attempt). Merged 18 Dec as #64 (12850e4) on the owner's word; the branch deleted.

**Left out of batch 1, for the service batch:**
- the search field and its results (no search call yet);
- Open on the web (no web address for any drive);
- one Needs attention item per conflict (the service groups them);
- the time, drive line and final wording on Needs attention rows (the service gives title and text only; failed items have no drive);
- the activity drive filter in the service (the panel filters the last 200 rows itself);
- the real service behind alias drives (an alias drive gets a lettered tile);
- names for Koofr and Backblaze B2 in the service (the panel names them meanwhile; the footer's "Waiting for …" is the service's own text);
- which S3 provider a drive uses (Amazon S3's logo waits for it).

**Stopgaps in batch 1:** conflict rows come from `conflicts.list`, one per file, with Show in folder and Mark as done and no dismiss X, shown while the grouped conflicts item is; other rows show the fields the service has today; an open drive with nothing in its activity says "No recent activity". The sign-in notice never said the drive is paused (checked: the service's text is "… no longer accepts this computer's sign-in. Nothing has been changed or removed …"), so nothing changed there.

## Done: drawings for 175 % (asked 17 Dec), D-086; merged 17 Dec as #63 (37fccc3)

- [x] **Files:** the owner's of 16 Dec, copied unchanged: the five tray `.ico` files (8 sizes), a 28 px PNG per state and the 28 px SVGs; `arborclone.ico` (18 sizes) with the 28, 56 and 84 px PNGs and SVGs; both READMEs.
- [x] **Code:** the tray chooses from 28 px too (`tray_icons::SIZES`); nothing else in the app changed.
- [x] **Tests** (failing first, then passing): the tray's size at 175 % and its list of sizes; each tray `.ico` is exactly the 8 drawn sizes, each its PNG pixel for pixel (new); `arborclone.ico` and the built .exe hold the 18 sizes, pixel for pixel; the windows' icons at 168 dpi.
- [x] **Kit:** the icon checks know the new sizes; `vm-run.ps1 -TrayIconScales`.
- [x] **In the test machine at 175 %**, run `20261217-012731` (build of 5e4d70b, alpha.3 snapshot): exact (the drawing, pixel for pixel) in the tray in all five states (28 px, on whole pixels), the title bars of the Settings window, the installer and the uninstaller (28), the navigation pane's Arborclone folder (28), Start's pinned icon (56) and Explorer's medium icons (84). Still scaled, as before: the taskbar button (42 px, most like 48 or 56), Start search's large picture (112, most like 256) and the desktop shortcut (84 px, but not the 84 drawing: most like 256); Start's All list not seen at 175 % (below the fold). The check's "pinned and recent" place also took the taskbar button for a second Start icon (a fault of the check, not fixed here). Desktop checks: 22 passed, 0 failed.
- [x] Merged 17 Dec as #63 (37fccc3), on the owner's word.

## Done: the Windows app icon (asked 15 Dec), D-085; merged 16 Dec as #62 (496ee13)

- [x] **Before:** a placeholder (white cloud on blue) in `Arborclone.exe` and so in Explorer, the Start menu, the Apps list and the navigation pane's Arborclone folder; NSIS's own default icon on the installer and uninstaller; each window given only the 32 px picture, shrunk by Windows for the title bar.
- [x] **Now (Windows only; macOS and the tray as they were):** the owner's set copied unchanged into `crates/arborclone-app/icons/app` (`arborclone.ico`, 15 sizes since 16 Dec, a PNG and SVG for each); `tauri.conf.json` names it for the .exe, `tauri.release.conf.json` for the installer and the uninstaller; `icons/icon.ico` removed and `make-icons.py` no longer writes one; `window_icon.rs` sets each window's small and large icons to the drawing of each size at the window's scaling.
- [x] **Tests:** `tests/app_icon.rs`, 4 tests, each failing first; all pass.
- [x] **In the test machine:** `vm-run.ps1 -AppIconCheck` (new `app-icon-check.ps1`), runs `20261215-233650` (before the window fix; the check's finding of places then mostly failed) and `20261215-235335` (after): the shell's pictures, the title bars of the Settings window, the installer and the uninstaller, the navigation pane and Start's large picture are the drawings exactly at 100 % (125 %: the Settings title bar and the navigation pane too). The check stopped at 125 % on a bug of its own (fixed since); 150 and 175 % were not reached.
- [x] **16 Dec, the owner's 15 sizes:** `arborclone.ico` now 16, 20, 24, 30, 32, 36, 40, 48, 60, 64, 72, 80, 96, 128 and 256 px, the five new PNGs and SVGs and the owner's README copied unchanged; the tests list the 15 sizes (they failed first on the old file); `build.rs` reruns when the .ico changes (tauri-build did not, so an incremental build kept the old picture). Installer built from 94ad44f/4761f88; later commits change only the kit's check.
- [x] **Desktop checks on that build:** run `20261216-125656`, 22 passed, 0 failed.
- [x] **App icon check on that build** (final runs `20261216-145655`, 100 to 175 %, and `20261216-150836`, 200 % on the 4K snapshot; the check now also looks at Start's pinned icon and All list, a desktop shortcut and Explorer's medium icons, and where nothing is exact says the size drawn and which drawing it is most like). Exact = the drawing as drawn, pixel for pixel; scaled = Windows drew another size:
  - Taskbar button: scaled at 100, 125, 150 (24, 30, 36 px; about half the opaque pixels wrong) and 175 % (42 px); most like the 32 px drawing at 100/125 and the 48 at 150/175. At 200 % the app's button is the 48 px drawing (every opaque pixel exact; only the see-through edge blends with the button's own background, so the strict check still says FAIL); the installer's and uninstaller's are scaled there (most like 64). Left as it is, as the owner asked.
  - Start's pinned icon (pinned with Start's own menu): exact at 100, 125, 150 and 200 % (32, 40, 48, 64 px); 175 % is 56 px, scaled, most like 96.
  - Start's All (Category view): exact at 100 % (32 px); 125, 150, 200 % scaled (40, 48, 64 px, each most like 32); 175 % not seen (below the fold).
  - Start's Recent ("Recently added"): exact 32 px at 100 % in one run, scaled from 32 at 125 to 175 %; in other runs of the same build it still showed alpha.3's placeholder cloud after the upgrade (Windows' own cache; not worked around).
  - Start search: the large picture is exact at 100 % (64) and 200 % (128), scaled at 125 (80, most like 64), 150 (96, most like 80) and 175 % (112, most like 96); the list rows are scaled at every scaling (24 to 48 px, most like 32, 40 or 48).
  - Desktop shortcut: exact at 100 % (48 px, the arrow and the see-through edge left out over the photo wallpaper); scaled at 125, 150, 175, 200 % (60, 72, 84, 96 px, most like 256).
  - Explorer's medium icons: exact at 100, 125, 150, 200 % (48, 60, 72, 96 px); 175 % is 84 px, no such drawing, most like 128.
  - Title bars and the navigation pane: exact at 100 to 150 % and 200 % (16, 20, 24, 32 px); at 175 % they are 28 px, no such drawing (most like 30 or 32). The installer's and uninstaller's title bars likewise (not DPI aware: scaled by Windows at 175 %).
  - Not tested: a sign-in at a scaling other than 100 % (Windows' system DPI is fixed at sign-in, 96 in every run).
- [x] Merged 16 Dec as #62 (496ee13), on the owner's word. CI on 936729f: all passed but the push run's macos-latest, which twice got no runner; on the merge commit all passed.

## Done: the Windows tray icon shows the state (asked 15 Dec), D-083; merged 15 Dec as #59 (828311e)

- [x] **Before:** one picture, the app icon `icons/32x32.png` given to Windows at 32 px and shrunk by it to the tray's size; it never changed with the state. Only the tooltip and the menu's first line followed the status line.
- [x] **Now (Windows only; macOS as it was):** the owner's five pictures (`notsetup`, `attention`, `paused`, `syncing`, `uptodate`), 7 sizes each, copied unchanged into `crates/arborclone-app/icons/tray` (35 PNG, 5 .ico, the SVG sources in `source/`). The picture follows the service's status line, whose order is the owner's (not set up, attention, paused, syncing, up to date); "Waiting for …" shows syncing; before the first answer it is "not set up", never "up to date". The size is the notification area's icon size at the main screen's scaling (16, 20, 24, 32, 40, 48, 64 px; the next larger if not drawn), chosen again every 3 s, so a scaling change is followed. The PNG is given to Windows at its own size; the .ico is not used (Tauri's `Image::from_bytes` keeps only its largest picture: tauri 2.12.7, image 0.25.10, tray-icon 0.25.1 in Cargo.lock). The tooltip is the status line in words. There is no footer status in the app; the status line (the tray menu's first line) is the one order. Nothing in the service, the sync engine or the Explorer integration changed.
- [x] **Tests:** `crates/arborclone-app/tests/tray_icons.rs`, 8 tests, failing first (8 of 8 against the skeleton), passing after; `cargo test --workspace` 93 suites passed; clippy clean.
- [x] **In the test machine** (`vm-run.ps1 -TrayIconCheck`, new kit scripts `tray-icon-check.ps1` and `display-scale.ps1`): the display was raised to 3840 x 2160 (200 % needs it; at 1920 x 1080 Windows offers at most 175 %); the owner signed tester in after that restart, and the snapshot **"Agent - alpha.3, 4K screen for tray checks (15 Dec)"** was taken (for tray checks only; rounds still start from "Agent - Arborclone alpha.3 installed (15 Dec)"). Four runs of the build of 981049d: `20261215-203337` (stopped for low memory on this PC after 3 states), `20261215-210321` and `20261215-213500` (failures that led to the check's changes below), **`20261215-215912`: passed**: installer check 4 of 4 (installed over the running copy in one step, the app runs again with the same folder and drives), tray 20 of 20 (5 states at 100, 125, 150 and 200 %) and the run folders removed.
- [x] **What the runs showed:** at 100 and 200 % Windows shows the PNG pixel for pixel. At 125 % (always) and 150 % (some states, some runs) the taskbar places the same unscaled picture a fraction of a pixel to the right (32/64 at 125 %, 38/64 or 39/64 at 150 %), each column a blend of two; the check fits that fraction and allows 4 on a blended pixel only, and every other size scaled, and every other state, still differs in at least 45 pixels. Turning the clock off made no difference (tried, taken out). "Attention needed" is brought about by a conflict; a cloud file whose name Windows does not allow left the status "Up to date" for 5 minutes. Windows 11 names the tray button with an earlier tooltip in front of the current one; the check reads the last part.
- [x] Merged 15 Dec as #59 (828311e), on the owner's word. CI: all passed on eda6f87; the push run's windows-latest failed once in `large_file_answers` (timing, see Known gaps) and passed when re-run.

## Done: the two leftover `report:final.txt` files (15 Dec, the owner's word)

- [x] **How they showed in the snapshot "Agent - Arborclone alpha.3 installed (15 Dec)"**, restored 15 Dec (machine time 17:54): Drime's copy is in the Arborclone folder as `C:\Synclone\Drime_synclone-test\rename-state\report：final.txt` (fullwidth colon U+FF1A, which Windows allows), a 37-byte cloud-only file; OneDrive's copy has no entry in the folder. The status was "Attention needed" with 1 item not synced, OneDrive's only; four more readings over the next three minutes listed none. So the not-synced list changes over time on the same machine state: both at install (11:46), none at 11:50, OneDrive's at 17:54, none after 17:55. Why is still not known (the service is outside the tray work's scope); the tray check's first try at "Attention needed" with such a name saw the same.
- [x] Removed with the guard's account check passed (marked account, recorded snapshot, recorded test account): `deletefile _synclone-test/rename-state/report:final.txt` on drime and onedrive2, both exit 0; the listings after show nothing else changed.

## Done: 0.1.0-alpha.3 published (15 Dec), and the new start point for rounds

- [x] Published by the owner: https://github.com/seantoler/Arborclone/releases/tag/v0.1.0-alpha.3, tag `v0.1.0-alpha.3` on 7219c0a, pre-release. The installer from the release page (`gh release download`, in `C:\Users\Public\Downloads\arborclone-alpha.3`): `Arborclone-0.1.0-alpha.3-windows-x64-setup.exe`, SHA-256 706458f590e4a33136bc6b455ddf24f4b4aa04aca3298e25473e36627c877d93 (matches its `.sha256`), signature Valid, Sean Toler, timestamped. (It differs from the tested 4884a61f… because the tag's run built and signed the same code again.)
- [x] On `Arborclone-Test`, from "Agent - alpha.2 installed, Windows updated (13 Dec)", run `20261215-114242` (install only): the published installer installed silently over Synclone alpha.2. Arborclone 0.1.0-alpha.3, commit 7219c0aeb894, running on tester's desktop (session 2), no Synclone process left; the three one-folder drives connected. Its status reads "Attention needed", as at the start of every round from that snapshot since 13 Dec: Drime's and OneDrive's `_synclone-test/rename-state/report:final.txt` (left by the rename check of 13 Dec; Windows does not allow `:` in names) are listed as not synced. Google's copy was removed on 14 Dec with the owner's word; these two are left until the owner says otherwise.
- [x] Snapshot **"Agent - Arborclone alpha.3 installed (15 Dec)"** taken with tester signed in and Arborclone running (11:47). Restored once (run `20261215-114721`): tester's desktop back, Arborclone 0.1.0-alpha.3 running, the three drives connected, and the status **"Up to date"** both times it was read (11:50:33, 11:50:39). Why the two "not synced" items no longer showed is not known yet; nothing removed them from the clouds. The snapshot and the three test accounts are recorded for the trash guard. **Rounds start from it now** (the kit's README and `vm-run.ps1`'s help say so). The kit's Windows Update hold for that run (paused a day, no automatic restart while tester is signed in) is in the snapshot; every round sets it again. The alpha.2 snapshots stay, for the upgrade over Synclone alpha.2 ("Agent - alpha.2 installed, Windows updated (13 Dec)").

## Done: the final round before 0.1.0-alpha.3 (15 Dec), `20261215-015555`: passed

- [x] Installer: the signed installer of the "Windows release" run of 15 Dec on main's 7219c0a (workflow_dispatch, run 49472412986), `Arborclone-0.1.0-alpha.3-windows-x64-setup.exe`, SHA-256 4884a61fc9ce8f3caea278fd1816e04c6687c966933f0639786ef80d7ca7c212 (matches its `.sha256`), signature Valid, Sean Toler, timestamped. Downloaded to `C:\Users\Public\Downloads\arborclone-7219c0a`.
- [x] From "Agent - alpha.2 installed, Windows updated (13 Dec)" on `Arborclone-Test`: installed over Synclone 0.1.0-alpha.2 (the take-over), then the installer check (4 of 4), the kit and the desktop checks in both modes. Failed: none.
  - Whole clouds: kit 81 passed, 0 failed, 4 skipped (6a/6b on Google and OneDrive: Drime only), 4 not applicable (11 on whole clouds, by design; 6b on Drime: Drime did not move the time by itself). Desktop 22 of 22.
  - One folder: kit 84 passed, 0 failed, 4 skipped (the same), 1 not applicable (6b on Drime). Desktop 22 of 22.
  - 8a passed in all 12 moves (every pair, both ways, both modes); 10b passed on all six drives.
- [x] Requests (Arborclone, kit), told to slow down 0 and refused 0 everywhere, the kit too: kit whole clouds Google 943, 94; Drime 825, 95; OneDrive 1154, 93. Kit one folder 1128, 95; 1274, 97; 1509, 94. Desktop whole clouds 217, 245, 234; desktop one folder 248, 279, 274.
- [x] Watched with `watch-round.ps1` only (re-armed twice; each new watcher replaced the one before). Afterwards: no watcher records, no watcher, tail or grep process, the machine Off. This PC's free memory never below 3 GB.

## Done: what still says Synclone, D-082 (asked 14 Dec); merged 14 Dec as #56 (a56d7f0)

- [x] Repository remote set to seantoler/Arborclone; local branches fully merged into main deleted (47); four unmerged ones kept (`integration-batch1`, `integration-stall`, `round-46-47`, `round-batch-1-3`).
- [x] HUMAN_TODO: item 0 done and removed; item 1 (Google verification) for the new names and the two client secrets; item 5 (old secrets and this PC's variables); item 4 lists what the rename left on this PC outside the repository.
- [x] The release workflow reads `ARBORCLONE_GOOGLE_CLIENT_ID` / `ARBORCLONE_GOOGLE_CLIENT_SECRET`; its "Google sign-in in this build" step checks that the program holds both, and failed first while the build still read the old secrets.
- [x] The site's status line (two alphas are out). The live-test config only under `.arborclone-live-test`.
- [x] The test machine renamed `Arborclone-Test` (snapshots unchanged); the kit falls back to `Synclone-Test` when that is the only one.
- [x] The kit's own round watcher (`watch-round.ps1`), the leftovers check before a round and the watcher stop after it (`round-helpers.ps1`); `test-round-helpers.ps1` in CI, failing first.
- [x] A short run on the renamed machine `Arborclone-Test` with this kit (checks 0, 9a, 9b, both modes; installer aa8427d, since the app is unchanged), `20261214-221745`: **passed**, 7 of 7 in each mode. It was followed by `watch-round.ps1` alone, which ended by itself at the summary. Afterwards there were no watcher records, no tail, grep or watcher processes, and the machine was off.
- [x] CI green on the final commit `b1f8ae9` (7 of 7; "Google sign-in in this build" passed with the new names). Merged 14 Dec as #56 (a56d7f0). On `0c35d84` (the check before the build read the new secrets) "Google sign-in in this build" failed as intended: client ID in the program yes, secret no.
- Kept on purpose, with reasons: D-082 (`_synclone-test`, the throwaway mark, the sync root id, migration and take-over, history).

## Done: the kit's 8a with OneDrive (asked 14 Dec), kit only; merged 14 Dec as #55 (5c06840)

- [x] 8a moves a file between every pair of drives, both ways: with three, Google and Drime as before, plus OneDrive to Google, Google to OneDrive, OneDrive to Drime and Drime to OneDrive. Each file is named for both ends (`from <drive> to <drive>.txt`), and each move is reported as `<from> > <to>`. Checked on the test machine: main's head aa8427d (local distribution build, installer SHA-256 f6236142…f9fda578) with this kit, 8a only, both modes, from "Agent - alpha.2 installed, Windows updated (13 Dec)", run `20261214-175512`: **passed**. All 12 moves passed: Google > Drime, Google > OneDrive, Drime > Google, Drime > OneDrive, OneDrive > Google, OneDrive > Drime, in each mode. Installer check 4 of 4; 13 of 13 in each mode, with the ready checks, 9a and 9b. Requests (Arborclone, kit), whole clouds: Google 45, 10; Drime 45, 10; OneDrive 50, 10; one folder: 56, 9; 57, 9; 61, 9. No service told Arborclone or the kit to slow down, or refused; this PC's free memory never below 3 GB.

## CI to watch (18 Dec, PR #64)

Two jobs on 02d40fd failed once and passed on a re-run. Recorded to watch, not to loosen: nothing was skipped, weakened or given more time.
- **CI, windows-latest, "Tests (layers 1-2)":** the test program `alpha1_trial` (`arborclone-provider-windows`) stopped with exit code 0xc0000409 (STATUS_STACK_BUFFER_OVERRUN, also how an abort ends on Windows) about a second after it started, before any of its 9 tests finished and with nothing printed. The same commit's other Windows CI job passed; locally 5 runs of that program passed. The re-run passed. Cause not known. If it comes back: rerun with `RUST_BACKTRACE=1` and `--test-threads=1` to see which test was running.
- **Windows release, windows-installer:** cancelled at the job's 60-minute limit in "Retest kit against the installed copy (local drives)" (that step started at 07:16 UTC and ran about 48 minutes, until 08:04; earlier whole runs took 17 to 27 minutes). GitHub kept no log of the cancelled job. The same kit passed locally against this branch's debug build, and the re-run passed in 33 minutes. Cause not known. If it comes back: give the step its own `timeout-minutes` below the job's so the log is kept, and look at what it waited on.

## Known flaky tests (14 Dec)

Two tests failed once each in a local `cargo test --workspace --no-fail-fast` on #54's branch, and passed when run alone right after; neither touches what #54 changed. Not skipped, weakened or changed; a failure in CI is reported.
- `arborclone-provider-windows` `pr9_retest::files_added_from_a_kept_or_freed_folder_are_ordinary_downloads` (Layer 3, a real sync root; failed at line 41 under the full parallel run).
- `arborclone-rclone` `rcd::sign_in_opens_the_page_once_and_ends_on_a_arborclone_page` (a real rclone; failed at lines 342 and 374 under the full parallel run).
- `arborclone-provider-windows` `dec8_retest::files_of_a_deleted_folder_are_in_the_recycle_bin_and_cloud_only_entries_are_just_removed` (Layer 3; failed once at line 228 under the full run of 17 Dec on ui-batch-1, "being used by another process" while removing its temp cloud folder; passed alone and in the full rerun).

## Done: 8a, a move to another drive seen as a delete first, D-081 (asked 14 Dec); merged 14 Dec as #54 (aa8427d)

Was a known issue on main until #54 merged (workaround then: check Arborclone's Trash after moving files between drives, before emptying it).

- [x] **Worst case, checked first:** yes. In that state Empty Trash deleted the moved file from the first cloud; `emptying_the_trash_after_a_move_to_another_drive_seen_as_a_delete_first_keeps_the_file_in_the_first_cloud` failed on exactly that.
- [x] **Fix:** the "moved out" notice is always handled, even when the scan got there first. It takes the file (or anything under a moved folder) out of the Trash, cancelled with the note "moved out of the drive, not deleted", and shows it again as a placeholder, as D-037's rule says. A file deleted here, with no such notice, still goes into the Trash.
- [x] **Google Drive and OneDrive:** the same race, since it does not depend on the service; each test runs with a cloud like theirs (hashes, kept times) and with a Drime-like one.
- [x] Tests: `moved_out_after_scan.rs` (4: Empty Trash keeps the file; nothing stays in the Trash and the file shows as a placeholder; a folder; a file deleted here still goes into the Trash and is emptied). The first three failed before the fix. Release notes for alpha.3: the 8a fix.
- [x] **The round on main plus #54, `20261214-150614`: passed** (local distribution build e2f230c, installer SHA-256 8abbb814…fddfa44a6; from "Agent - alpha.2 installed, Windows updated (13 Dec)"; this PC's free memory watched, never below 3 GB). Install over Synclone alpha.2 (the take-over) done; installer check 4 of 4. Kit: whole clouds 77 passed, one folder 80 passed, 0 failed (4 skipped; 4 and 1 not applicable). Desktop checks 22 of 22 in each mode. **10b passed on all six drives. 8a passed in all four of its moves** (Google to Drime and Drime to Google, in each mode); the kit moves only between the first two drives, so OneDrive is not in 8a, and the race is not the service's (the engine tests cover a cloud like OneDrive's).
  - Requests (Arborclone, kit): whole clouds Google 921, 91; Drime 794, 96; OneDrive 1092, 87. One folder: Google 1110, 92; Drime 1042, 96; OneDrive 1453, 88. Desktop checks (Arborclone): whole clouds 218, 248, 225; one folder 251, 281, 236. No service told Arborclone to slow down or refused; Drime told the kit to slow down once (one folder).

## Done: Drime's rename steps (10b), D-080 (asked 14 Dec); merged 14 Dec as #53 (70f8cc2)

- [x] **Worst case, checked first:** yes. In the state 10b left, Empty Trash would have deleted the good `a.txt` from Drime (the Trash entry held the renamed file's record: same ID, same content). A test failed on exactly that before the fix.
- [x] **Cause:** rclone's Drime `moveTo` goes through `<new name>.<8 letters>` in the old folder, then the move, then the new name; a look between the calls was taken for a rename in the cloud (rule 11). Fixed: from a rename's cloud call until its record moves, the cloud showing it elsewhere or nowhere is that rename half done; while it waits, its new name and Drime's temporary name for it are too. Rule 11 still holds before the call.
- [x] **Google Drive and OneDrive** move in one call (rclone source), so no temporary name; seeing the new name early was D-056; the missing-at-both-names guard applies to all.
- [x] Tests: `drime_midway_rename.rs` (3, the mock does Drime's steps; two failed first, the folder one passed before too), `is_drime_temporary_name`. Release notes for alpha.3: #52 and #53.
- [x] **The round on main plus #53** (local distribution build b32b6c5, installer SHA-256 4fbfa25d…59aca88; from "Agent - alpha.2 installed, Windows updated (13 Dec)"; this PC's free memory watched, never below 3 GB). **10b passed on all six drives**, and again on the three whole-cloud drives in the rerun.
  - Run `20261214-105440`, both modes. Install over Synclone alpha.2 (the take-over) done; installer check 4 of 4. One folder: kit 80 passed, 0 failed (4 skipped, 1 not applicable); desktop checks 22 of 22. Whole clouds: kit 76 passed, 1 failed (9b), desktop checks 19 of 22 (D6 on each drive): all four from my own leftovers, the `_retest-*` folders of #52's test-machine check with `Clash.txt`/`clash.txt` pairs in Google's `_synclone-test`, which only the one-folder cleanup removes (it did, through the guard, in this run).
  - Rerun `20261214-123300`, whole clouds only, the cloud clean: installer check 4 of 4; desktop checks 22 of 22; kit 76 passed, **1 failed: 8a on Drime** (4 skipped, 4 not applicable).
  - Requests (Arborclone, kit), told to slow down or refused: none, for Arborclone or the kit, in either run. Kit one folder: Google 1096, 92; Drime 1227, 96; OneDrive 1414, 88. Kit whole clouds (rerun): Google 944, 91; Drime 807, 94; OneDrive 1141, 87. Desktop checks (Arborclone): one folder 241, 288, 244; whole clouds (rerun) 220, 243, 227.
  - **8a on Drime (found, not in the code #53 changes):** the file moved by `File.Move` from the Drime drive to the Google drive went into Arborclone's Trash on Drime, then the "moved out" notice came; `moved_out` skips a row already in the Trash, so the Trash entry stayed (still in the cloud; Empty Trash would delete it from Drime). An ordering race between a reconcile and the move-out notice. It passed in run `20261214-105440` on the same build. Not fixed; waiting for the owner's word.

## Done: Synclone becomes Arborclone (asked 13 Dec), 0.1.0-alpha.3; merged 14 Dec as #51 (94b72d7)

- [x] **The name in one place** (D-078): crate `arborclone-name`; Rust text, windows (`{app}`), installer (`${PRODUCTNAME}`, `PREVIOUSNAME`); `one_name.rs` checks that nothing else writes it and that `tauri.conf.json` agrees. Crates `arborclone-*`, CLI `arborclonectl`, `Arborclone.exe`, identifier `app.arborclone.desktop`.
- [x] **The sync root keeps its id** (`Synclone!<SID>!<account>`), new display name and icon in place: Layer 3 `previous_name.rs` (fails when the id follows the name).
- [x] **Taking over Synclone:** stop it, move its startup entry, copy and verify its data (original kept), remove its install; installer closes it first and runs `--take-over`; uninstall with the box ticked also deletes the kept folder. Tests: `take_over_data.rs` (9), `daemon/tests/take_over.rs` (6), `app/tests/uninstall.rs` (+1).
- [x] README, site and notices: the rclone line; "Upgrading from Synclone". Kit host files fall back to `.synclone-*`. HUMAN_TODO 0 (repository, Azure subject, Google consent screen, Pages, clone folder). Release notes for alpha.3 drafted.
- [x] **PR #51.** CI on caeace1: windows-installer failed (check 4: the pre-install step that moves a copy out of its own data folder had been dropped); fixed in 38dd3cb, which passed all six test jobs.
- [x] **Test machine, the upgrade (13 Dec).** Snapshot **"Agent - Synclone alpha.2 with state, before Arborclone (13 Dec)"**, recorded for the trash guard: alpha.2 with three one-folder drives, in each `rename-state`: cloud-only files, an opened file, an "Always keep" folder, a file deleted to Trash, a conflict, a name with a full-width look-alike (`report：final.txt`, which alpha.2 could never upload: 18 failed steps), a case clash in Google (What needs attention), OneDrive paused with a change not uploaded. Upgrade through the installer's windows, compared by `rename-check.ps1`:
  - First run (build 38dd3cb): 12 of 16. The 4 failures were all the look-alike file: Arborclone uploaded it correctly as `report:final.txt` (Google, Drime), but alpha.2's 18 failed steps stayed in What needs attention, and Try again on one uploaded a second file `report：final.txt` to Google. **Fixed: migration 9** (D-078), failing test first.
  - Second run (build c02e991): 15 of 17, zero uploads and downloads, the cloud unchanged; the two differences are the fix (one waiting step in place of 18 failed; the stale items gone). The clouds still held the first run's files, including the stray duplicate in Google, which Arborclone lists as not synced (a collision pair); left there, since the kit's guard deletes only in a run's own folder.
  - OneDrive (clean for that file) resumed: exactly two uploads, `unsynced.txt` and `report:final.txt`, no duplicate, no failed item. A dismissed item, then installer-check -AlsoUninstall: 6 of 6 (install over, uninstall keeping settings, install again). After it: same drives, Trash, conflicts, file contents and states, sign-ins; the kept backup there; one Installed apps entry.
- **Found, not caused by the rename (the same in alpha.2), fixed in #52 (D-079):** after uninstalling and installing again with settings kept, (1) the start-at-sign-in entry is gone (the uninstaller deletes it, and a start with kept settings writes it only if it is still there); (2) "Always keep" on a folder is gone (its files stay kept); (3) a dismissed attention item shows again.
- [x] **Four test files removed (14 Dec, the owner's word):** `Clash.txt`, `clash.txt`, `report:final.txt` and `report：final.txt` in Google's `_synclone-test/rename-state`, after the guard's account check passed (marked account, recorded snapshot, recorded test account); nothing else touched. From now on, test files go only inside a run's own folder.
- [x] **The full round on #51's final build** (local distribution build of cdabd2d, installer SHA-256 68930eb4…e1ea1b; from "Agent - alpha.2 installed, Windows updated (13 Dec)"; run `20261213-233225`; this PC's free memory watched throughout, never below the watch's 3 GB warning level). The first attempt (build c02e991, 13 Dec) was stopped by low memory on this PC (another program, not a leak) after the whole-cloud kit.
  - Install over Synclone alpha.2 (silent, the take-over): done. Installer check: 4 of 4.
  - Kit, whole clouds: 77 passed, 0 failed (4 skipped, 4 not applicable). Desktop checks: 22 of 22.
  - Kit, one folder: 79 passed, **1 failed** (10b on Drime), 4 skipped, 1 not applicable. Desktop checks: 22 of 22.
  - Requests (Arborclone, kit), whole clouds: Google 1074, 91; Drime 949, 92; OneDrive 1274, 87. One folder: Google 1069, 92; Drime 1023, 92; OneDrive 1408, 88. Desktop checks (Arborclone): whole clouds 179, 240, 216; one folder 238, 279, 232. No service told Arborclone to slow down or refused; Drime told the kit to slow down once (one folder).
  - **10b on Drime (one folder), found, not caused by the rename:** delete `c.txt`, rename `sub/f.txt` to `c.txt` and then to `a.txt`. Arborclone's rename reached the cloud correctly (`a.txt` with the right content), but Drime renames in steps through a temporary name (`sub/a.txt.yorebic6`), and a look at the open folder in between saw that name: Arborclone took it for a second rename made in the cloud, then moved the local `a.txt` to Arborclone's Trash, and when the temporary name went, moved a copy to the Recycle Bin. Nothing was lost (the cloud holds `a.txt`; the copies are in Arborclone's Trash and the Recycle Bin), but `a.txt` was missing here. Passed on Drime in whole-cloud mode the same round, and in every earlier round. Not fixed yet.
- [x] **The three reinstall bugs** found in the upgrade check: fixed in **#52**, a separate PR from main (D-079), failing tests first.


## Done: the reinstall keeps the settings (asked 13 Dec), D-079; merged 14 Dec as #52 (d62196d)

- [x] After uninstalling with settings kept and installing again: the startup entry comes back as it was, "Always keep" on a folder stays, dismissed items stay dismissed. Failing tests first (b37f793), then the fix; local suite 493 passed, 0 failed.
- [x] Test machine, from "Agent - alpha.2 installed, Windows updated (13 Dec)", this branch's build: dismissed a "not synced" item, kept a folder on this device, uninstalled silently with settings kept and installed again: all three as before. Then the kit's installer check with -AlsoUninstall: 6 of 6, I6 comparing all three. Test files only in run folders (`_retest-<time>` in Google's `_synclone-test`, removed by the next round's cleanup).
- [x] CI's windows-installer failed once: the kit refused its own new question (`attention`); fixed (39467a7 before the rebase).
- [x] Rebased on main after #51 (14 Dec): the new code takes the Arborclone names (crates, the startup entry's name `Arborclone`, the kit's texts); DECISIONS keeps D-078 and D-079 both.

## Done: three small fixes and the Drime time investigation (asked 12 Dec); merged 13 Dec

One PR each, based on main, not stacked; version still 0.1.0-alpha.2.

- [x] **#43 "Not set up yet"** (D-070): the tray never says "Up to date" while no drive is set up or the first drive's setup isn't finished (first run, wizard left partway, last drive removed). Merged as 7b944d9.
- [x] **#44 Names Windows does not allow** (D-071): cloud names with `"` `*` `:` `<` `>` `?` `\` `|` are shown with full-width look-alikes and mapped back for the cloud, for every service; names that would still be one name here stay on the "can't sync" list. Kit check 13. The first CI run failed: the kit could not read the "can't sync" list; fixed in 130473b. Rebased after #43 (DECISIONS: both entries kept), CI green on 86a9a88, merged as 7fb7170. This also settles the earlier known issue about OneDrive's full-width names.
- [x] **#45 Dismiss in What needs attention** (D-072): in the service, the window and synclonectl. Rebased after #44 (DECISIONS and the tray headline: both sides kept, identical to the tested build), CI green on cb9e367, merged as d6d4a49.
- [x] **The round on the three together** (local build 39bcdfe, over the alpha.2 snapshot, run `20261212-223453`). Installer check 4 of 4. Desktop checks 22 of 22 in each mode. Kit, whole clouds: 80 passed, 0 failed (4 skipped, 4 not applicable); one folder: 81 passed, 2 failed (11 and 6a, both on Drime; see #46 and #47). Check 13 passed on all six drives with real names. Synclone was never told to slow down or refused; Drime told the kit once (whole clouds). Requests (Synclone, kit), whole clouds: Google 1221, 96; Drime 1192, 100; OneDrive 1411, 92; one folder: 1455, 97; 1284, 99; 1671, 93.
- [x] **Drime and file times (investigation, D-073):** Drime keeps `client_last_modified` (sent on upload as `lastModified`, or set afterwards with `POST /file-entries/{id}/metadata`, kept through a rename); rclone v1.76.0 neither sends nor reads it, and lists `updated_at`, which moves at every upload, rename and move.

## Done 13 Dec: #46 and #47, the round on them, the test machine updated

- [x] **#46 Drime's 6a** (D-073): not Synclone writing times. The kit's check 11 removed and added back the drive while 6a waited (one-folder mode only), so 6a read a new placeholder. The kit now runs 11 after 6a; a layer 3 guard of 6a's sequence stays. Merged as ed49133.
- [x] **#47 The account question asked again** (D-074): after a failure, from the background, with growing gaps; never blocks syncing, never shows another sign-in's account. Rebased after #46 (DECISIONS: both kept, identical in content to the round's build), merged as 828c44b.
- [x] **#48** (this file after #43 to #45) merged as e5aea74.
- [x] **The round on #46 and #47 together** (local build 85708ce, over the alpha.2 snapshot, run `20261213-104549`): installer check 4 of 4; desktop checks 22 of 22 in each mode; kit, whole clouds 80 passed, 0 failed; one folder 83 passed, 0 failed (6a and 11 passed on Drime). No service told Synclone or the kit to slow down or refused. Requests (Synclone, kit), whole clouds: Google 1257, 96; Drime 1204, 98; OneDrive 1374, 92; one folder: 1394, 97; 1296, 99; 1663, 93.
- [x] **The test machine updated (D-076):** from the alpha.2 snapshot, every pending Windows update installed (December's security update KB5143579, .NET Framework KB5137299, Defender definitions; build 26300.10248 to 26300.10251), restarted until none was pending. alpha.2 ran with all three drives connected. Snapshot **"Agent - alpha.2 installed, Windows updated (13 Dec)"**, taken with tester signed in (the owner signed in after the restarts), recorded for the trash guard; rounds start from it now. The kit's update hold during rounds (D-068) is unchanged.

- [x] **#49** (D-075): three Windows-level tests that failed every time on the owner's PC after a .NET update now hold the order of their edits; the #31 test showed a real race (a file written into a synced folder just before the folder's rename was not uploaded until the minute's scan), fixed with failing tests first. Merged as a683355.
- [x] **The rclone change (option C), tested and then superseded (D-077).** Branch `drime-modtime` in `C:\Users\talle\dev\rclone`, commit 29dd4857b (author the owner, Claude as co-author). Its live tests ran in the test machine against the throwaway Drime account, through an alias onto `_synclone-test-rclone/run-<time>` after the kit's guard; the folder and this run's entries in Drime's trash were removed afterwards, through the guard. Backend tests: as rclone without the change (146 passed) plus the 8 new tests, after one fix the live run found (`ObjectSetModTime`). `fs/operations`: 235 passed, 0 failed; `fs/sync`: 161 passed, 0 failed. Not offered: rclone's open pull request #10116 covers it and adds SHA-256 hashes. The branch is kept on the owner's PC for reference only.

## Waiting

- **Check rclone's releases for #10116** ("drime: add modification time and SHA-256 hash support"). When a release includes it: bundle that rclone, then use Drime's real modified times and consider Drime's SHA-256 hash as the content signal in place of D-048's `file_name` signal (D-077), each with its own tests.
- **The Arborclone rename:** the owner sends it next.

## Earlier: branch `progressive-hydration` (#41), asked 11 Dec; Full hydration again since 12 Dec (D-069); merged 12 Dec as 4135cd8

The owner released alpha.2 as it is, with Explorer's 0% as a known behaviour. #39 (release notes) merged as c9b057a; the steps to tag and publish are HUMAN_TODO 16 (in PR #40, not merged). Then, on a new branch from main, not merged without the owner's word: progressive hydration (D-067).

- [x] Failing Windows-level tests first (`crates/synclone-provider-windows/tests/progressive.rs`). Under the old registration: the copy engine's first bytes came at the end, with 0 of 97 progress calls in the first four fifths of the download. Content that did not match the cloud was handed over whole.
- [x] Registered with `HydrationType::Progressive`. The copy engine's first bytes now come at 434 ms of 4299 ms, with 77 of 97 progress calls in the first four fifths, before Synclone's own progress reaches 100.
- [x] Found: a program opening a file the ordinary way waits in the *open* until all of it is here, under either registration (3795 ms open, 92 ms read; most likely the antivirus scan on open). Only copying moves; D-067 says so, and the release notes must not promise more.
- [x] Safety (D-067):
  - the last ≤ 1 MiB is held until the size and the content check pass (the cloud's hash as it streams, quickxor checked against rclone; otherwise the SHA-256 last synced, or one more look at the cloud's file);
  - one download per file, with Windows' further requests waiting on it;
  - a download cancelled, failed or cut by a crash leaves a cloud-only file (dropped at once, or at the next start).
- [x] Existing users: the registration is changed in place by the start that runs anyway. Tested: no event, no file changed, nothing transferred, the policy reads Progressive. D-067 also records what the Arborclone rename needs (a frozen sync root id).
- [x] Kit check 12, tightened: at least three falling readings of Explorer's dialog while Synclone's download is under way, the first fall before Synclone reaches 50%; each reading carries Synclone's percentage. Failed runs still report every reading. The service's trash is emptied (through the guard) for every drive whose large file was written, passed or failed. `kit_check12_explorer.rs`: 9 tests.
- [x] alpha.2 published by the owner (tag on c9b057a); #40 merged. Snapshot "Agent - alpha.2 installed (signed release), three clouds, one-folder drives (12 Dec)": the signed alpha.2 installed over the alpha.1 snapshot, its test accounts recorded for the guard.
- [x] **The round on this branch's build (c500da0), upgrading over alpha.2, run `20261212-025023`.** Upgrade and installer check 4 of 4. Desktop checks 22 of 22 in each mode. Kit, whole clouds: 74 passed, 3 failed (12 on all three); one folder: 76 passed, 4 failed (12 on all three; 6a on Drime, known). Check 11 passed on all three. No service asked for a slower pace or refused. Requests (Synclone + kit), whole clouds: Google 1415 + 87, Drime 1462 + 92, OneDrive 1580 + 85; one folder: 1354 + 88, 1399 + 92, 1323 + 85. Every hash matched.
- [x] **Check 12 failed: the branch did not move Explorer's copy dialog.** Every reading (seconds since the copy began, Synclone's percentage): Google whole cloud 8.00 GB at 4 s (1%), 3.07 GB at 120 s (100%), 861 MB at 122 s; Drime whole cloud 8.00 GB at 2 s (0%), 3.36 GB at 100 s (100%), 1.36 GB at 101 s; OneDrive whole cloud 2.00 GB at 3 s (12%), nothing else; Google one folder 8.00 GB at 2 s (0%), 2.90 GB at 124 s (100%), 970 MB at 126 s; Drime one folder 8.00 GB at 2 s (0%), 2.42 GB at 98 s (100%), 810 MB at 100 s; OneDrive one folder 2.00 GB at 2 s, nothing else. Explorer's copy asks for the whole file in one explicit request; the branch's CopyFileEx tests had measured another path.
- [x] **CI on #41's head 79c8de7 (12 Dec):** all green on the first attempt, no re-runs (CI on push and on the pull request: macOS, Ubuntu, Windows; the Windows installer build).
- [x] **The time-boxed last attempt (D-069).** Benchmark: Microsoft's OneDrive app's own copy dialog moves during a 2 GB download (1 % at 4 s to 49 % at 50 s, download ended at 51.5 s), with OneDrive registered with *Full* hydration. A test through the shell's copy engine (IFileOperation) moved on Synclone's harness under every variant (Full or Progressive; progress v1, v2, both or none; this PC and the test machine; 96 MiB and 1 GB; a file written, uploaded and freed up), so it could not be made to fail; with the installed app the dialog sat at 0% under v1, v2 and both while the bytes landed on disk steadily. Cause not found in the time box; experiment dropped.
- [x] **Full hydration again (D-069)**; D-067's safety work kept: the content check before the last bytes, one download per file, nothing partial left after a failure or crash. Under Full, a reader that goes away does not cancel the download: it ends whole and checked. Layer 3 (`progressive.rs`, 7 tests): nothing reaches a reader until the whole file is here and checked, one download; content that changed in the cloud never handed over whole; no half file when the reader goes away or after a crash; a Full registration stays Full untouched; a Progressive one is put back to Full in place.
- [x] **Kit check 12 changed to what can be achieved (D-069):** the hash matches; Synclone's progress is shown, rises, never goes back and reaches 100 %; Explorer finishes within 30 s of the download being complete. The dialog's readings stay in the report. `kit_check12_explorer.rs`: 10 tests. The cleanup of earlier runs also removes the benchmark's `_synclone-benchmark` folder (OneDrive, whole-cloud pass), its trash emptied through the guard.
- [x] **Registration after upgrade, downgrade and upgrade again** (test machine, from the alpha.2 snapshot): a progressive test build over alpha.2 reads Progressive; the published alpha.2 over it, Full; the progressive build again, Progressive; e3691cd's build over it, Full. All three drives connected after each.
- [x] **The round on e3691cd's build (Full), upgrading over alpha.2, run `20261212-142716`.** Installer check 4 of 4. Cleanup of earlier runs: the benchmark's `_synclone-benchmark` (OneDrive) and the probe's `_retest-20261212-150000` (Google Drive) removed (9a PASS), each service's trash emptied through the guard. Kit, whole clouds: 77 passed, 0 failed (4 skipped, 4 not applicable: 11 on whole-cloud drives, Drime's 6b); one folder: 79 passed, 1 failed (6a on Drime, known: its Modified time changed from 21:30:15.94 to 21:30:37), 5 skipped. Desktop checks 22 of 22 in each mode. Check 12 passed on all six drives: download complete then copy finished at 148/153 s (Google), 96/101 s (Drime), 13/16 s (OneDrive) whole cloud; 120/124 s, 99/104 s, 13/15 s one folder; Explorer's dialog read at its first figure (8.00 GB or 2.00 GB) until Synclone's 100 % each time. Requests (Synclone + kit), whole clouds: Google 1210 + 87, Drime 1016 + 90, OneDrive 1308 + 85; one folder: 1347 + 88, 1205 + 91, 1547 + 86; desktop checks 218/229/214 and 236/271/224. No service told Synclone to slow down or refused; Drime told the kit to slow down once (one folder).
- [x] The first attempt (`20261212-004152`) was cut 1.5 h in: Windows Update restarted the machine (event 1074). The kit now holds Windows Update for a round, stops when the machine restarts, and cleans up run folders an interrupted run left (D-068); the second attempt removed the 11 Dec interrupted run's folders and a 10 Dec one from all three clouds, the service trash emptied through the guard. Found there and fixed: the kit's "I emptied it" answer missed drives whose id had not been through check 11 (an Int32 key looked up as Int64).

## Earlier: post-release batch 1, then the alpha.2 round (asked 10 and 11 Dec)

Pull requests are merged only at the owner's word. No tag, publish or release.

- **Merged into main:** #32 (issue #31, D-059; version 0.1.0-alpha.2; the kit's waits by a stopwatch, D-063). #35 (#33's work: Remove a drive, the account per drive, D-061; #33 itself was merged into #32's branch by mistake, so #35 brought it to main). #36 (the kit empties a service's own trash only for the recorded test accounts, on a recorded snapshot, D-064).
- **Merged: #37 `drime-stall`** (rebased on main after #36, merged at the owner's word once its CI passed): whole files read off the service's async workers, so it answers during a 4 GB upload (D-065); an upload never goes ahead with the size and time of a file still being written (found in the first of five Drime runs: 4 GB sent twice); a folder the cloud will not list, such as OneDrive's Personal Vault, asked again only when it changes, and an empty one not shown (D-066). Five Drime runs of check 12 on build f573e08: all passed (11 Dec).
- **#38 `installer-test-flake`:** the CI installer test removed the uninstaller's folder with a question a console-less shell cannot show (PowerShell 7: "Object reference not set"); fixed without loosening.
- **#34 `progress`** (rebased on main; not to be merged until the owner says): per-file progress (D-062), kit check 12. Added on the rebase: check 12 timed by the stopwatch again (the dropped merge commit had done that); the trash emptying asks #36's guard; check 12 fails unless Explorer's remaining size is read at least three times, falling, during the copy (`kit_check12_explorer.rs`); D6 makes `what?.txt` and `star*.txt` where the cloud refuses `nul.txt` and `aux.txt` (OneDrive; tried in the test OneDrive: stored as look-alike characters, listed back with `?` and `*`).
- **Merged: #34 and #38** (11 Dec, at the owner's word). Main's head: f656783.
- **The alpha.2 round on main's head** (run `20261211-150149`; installer built on this PC from f6567832a1f1 exactly, as signed builds are made only for tags; from the new snapshot "Agent - alpha.1 installed, three clouds, one-folder drives (11 Dec)", the signed alpha.1 installed over the 10 Dec snapshot). Upgrade over alpha.1 and the installer check with uninstall: 6 of 6. Desktop checks, both modes: all passed (Google 6, Drime 8, OneDrive 6 including D6 now, machine 2). Kit, whole clouds: 75 passed, 2 failed (12 on Google Drive and OneDrive); one folder: 78 passed, 2 failed (12 on OneDrive, 6a on Drime). Check 11 passed on all three. No service asked for a slower pace or refused. Trash emptied only through the guard (D-064).
- **Check 12 fails on Explorer's progress, a real finding.** A diagnostic run that logged the copy dialog every 0.4 s (`20261211-171133`): the dialog says 0% complete for the whole download (about 115 s on Google Drive, 12 s on OneDrive) while the service's percentage rises 0 to 100; it moves only in the last seconds, copying the file once it is here (3, 77, 89, 99, 100 %). The remaining size likewise stays at 8.00 GB (2.00 GB) until then. Cause: the sync root is registered with full hydration (`HydrationType::Full`, provider.rs), so Windows holds the copy's first read until the whole file is down; the progress Synclone reports (`CfReportProviderProgress`) does not move the copy dialog. Drime and Google one-folder passed only because three readings fell in those last seconds. D-062's line that Explorer's progress shows the download is corrected there. Not fixed; the owner decides (progressive hydration is the likely change).
- **Next:** the owner's decision on Explorer's progress before alpha.2; then release notes (drafted in `.github/release-notes.md`) and the tag, at the owner's word.

### Batch 1's first round (10 and 11 Dec)

**The round** (installer built from the combined code at 9651198 on the local branch `integration-batch1`, not pushed; from the snapshot "Agent - three clouds, one-folder drives, build fe5196b (10 Dec, OneDrive back)"; new snapshot "Agent - batch 1 round, build 9651198 (10 Dec)"). Runs `20261210-210322` (full), then `20261210-233406` and `20261211-001123` (checks 11, 12 and 9 again after the kit's fixes).
- Upgrade over the snapshot's build, the installer check with uninstall and reinstall: 6 of 6. Desktop checks, both modes: all passed (Google 6, Drime 8, OneDrive 5 and 1 skipped, machine 2).
- Kit, both modes: checks 1 to 10 passed on all three except 6a on Drime in one-folder mode (below). Check 10 (#31's sequence with Empty Trash) passed on all three in both modes.
- Check 11, Remove and add back: passed on all three one-folder drives, the cloud unchanged, the same name, the same account (the test account's email) shown; not applicable on whole-cloud drives. Its first run failed on two kit faults (D-061).
- Check 12, the large file, five times per service over the runs: all passed with matching SHA-256 except once on Drime (below). The copy dialog's remaining figure is twice the file: 8.00 GB for 4097 MB, 2.00 GB for 1024 MB (D-062).
- No service asked Synclone or the kit for a slower pace, or refused, in any run.

**Kit faults found and fixed in the round:** the clock jumping after a restore (D-063); check 11's account read and its whole-cloud guard; the kit's own cleanup of a leftover folder now answers "I emptied it"; `-Only` arriving as one text through `powershell -File`; the runner's test for a desktop already on the screen (it read `$Matches` after another `-match`), and a session on the screen is now cut off and put back; the copy dialog's *More details* opened; the services' own trash emptied after every run (Drime through its API, as rclone cannot).

### Open after batch 1

- **Drime, 6a, one-folder mode, once:** no download and nothing compared after the rename, but the file's Modified time became Drime's time for the move (1 s after it). It passed in whole-cloud mode the same round. Not fixed.
- **Drime, check 12, once in five 4 GB runs:** the service did not answer for 5 s. Cause proven and fixed in #37 (D-065).
- **OneDrive's Personal Vault** listing error recurred in rclone's log. Fixed in #37 (D-066).
- **Fixed by #44 (D-071), was a known issue: OneDrive names with full-width characters.** Synclone uses rclone's default name encoding for OneDrive, which stores `?`, `*`, `:` and other characters Windows and OneDrive refuse as full-width look-alikes (`？`, `＊`, `：`) and turns them back on listing. A real OneDrive file whose name holds `？` therefore reaches Synclone as `?` and is listed as not synced ("Windows does not allow the character '?'"), although Windows could hold its real name. Seen while giving kit check D6 two items on OneDrive (11 Dec: `what?.txt` made through rclone was stored as `what？.txt`). Not changed for alpha.2; the likely fix is to list OneDrive without that decoding, or to map the look-alikes back on this side, with a test either way.
- Not run: the two-account uninstall in the machine (needs a second local account, HUMAN_TODO 15); the removable-drive check stays manual.

## Earlier: two pieces asked for on 10 Dec, each its own pull request

The owner wants the agent to run the retests itself in the Hyper-V machine "Synclone-Test". Part 1: OneDrive will not connect on a new personal Microsoft account (possible release blocker). Part 2: a runner that drives the test machine.

The machine can be reached since the owner signed in again (HUMAN_TODO 7, done). The agent drives it from this PC: PowerShell Direct with the tester credential, and a scheduled task with an interactive sign-in for whatever must run on tester's desktop. Snapshots made by the agent: "Agent - as found 10 Dec, before the first agent run" and "Agent - three clouds signed in, whole-cloud drives, local build fe5196b (10 Dec)".

### Part 1, branch `onedrive-personal-drive` (D-052)

- [x] **O1** Cause found by reading rclone 1.76.0: Synclone answers rclone's "which drive" question with rclone's default, the first drive of Microsoft's list, and stopped at the error. Fixed: the first drive that can be read is connected. Failing test first, against a stand-in that returns such a list.
- [x] **O2** A failed sign-in is one plain paragraph; the technical text is under "Details".
- [x] **O3** Test added for the Personal Vault on a whole drive; it passed without a change (D-052 says what that does and does not show).
- [x] Checked in the test machine with installers built on this PC from the branch (a6d124a, 030fe42, fe5196b): OneDrive connects; the drive is Microsoft's own drive for the account (same ID as `/me/drive`); a file made in the machine is on onedrive.com (screenshot) and a file made in the cloud appears and opens in the machine. No password was needed: Edge's session was enough.
- [x] The account's list of drives (the old logs did not hold it; the sign-in now logs it): four "personal" drives, three GUID-named ones with "b!" IDs that cannot be read, and "OneDrive" third. D-052.
- [x] The Personal Vault on the real OneDrive: quiet, as asked. On the way: its warning is logged once, and a deleted folder is no longer reported with the vault's line. D-052.
- [x] At the owner's word, the fault with cloud-only entries (D-053) ships in this pull request; checked on the real OneDrive.
- Last local run: `cargo test --workspace --no-fail-fast`, 59 test binaries, 368 passed, 0 failed; clippy clean.

### Part 2, branch `vm-runner` (on top of Part 1): the runner (D-054)

- [x] The runner, `scripts/retest/vm-run.ps1` with `vm-guest.ps1`: restores a snapshot, puts tester's desktop on the machine's screen, copies in an installer (signed or built here) and the kit, installs, connects the test drives from the sign-ins in the machine, runs `installer-check.ps1`, `retest.ps1` and `desktop-checks.ps1`, copies the reports to `target\vm-runs\<time>`, prints a summary per drive.
- [x] The kit against a whole cloud (`retest.ps1 -WholeCloud`) for accounts whose top holds `synclone-throwaway-account.txt`; the `_synclone-test` guard for everything else.
- [x] The manual page's steps as `desktop-checks.ps1`: D1 Home, D2/D3 Send to, D4 Compress to, D5 icons, D6 What needs attention, D7 Windows Security's history, D8 navigation pane, D9a/D9b Drime's website editor (Edge in the machine, mouse and keys). `docs/RETEST_MANUAL.md` is down to how the windows read and the installer part.
- [x] The three tests PR #24 left out: two engine tests and two layer 3 tests. **One failed on main and found a fault, fixed:** a folder deleted in the cloud that held entries never downloaded was made again in the cloud, empty, with every folder inside it (D-053; shipped in Part 1's pull request at the owner's word).
- [x] How to refresh the snapshots: `scripts/retest/README.md`.
- [x] The owner signed in again on 10 Dec; Microsoft went on refusing programs for a quarter of an hour, then stopped (HUMAN_TODO 12). Pull requests #25 and #26 were merged on 10 Dec at the owner's word.
- [x] **The full round on all three clouds, `20261209-192312`** (local build fe5196b, both modes). Installer check 4 of 4. Kit, whole clouds: Google 21 passed, 1 skipped; Drime 21 passed, 1 inconclusive (6a); OneDrive 21 passed, 1 skipped; nothing failed (8a and 9b passed). Kit, one folder: Google and Drime as before; OneDrive 20 passed, **2a failed** again with the `mkdir` `itemNotFound` entry (finding 2 below, now twice). Desktop checks, one folder: Google 5 of 6, Drime 7 of 8, OneDrive 4 of 5 and 1 skipped, machine 2 of 2. Desktop checks, whole clouds: **did not run.**
- [ ] **Open from that round, not yet looked into further:** (a) the whole-cloud desktop checks stopped for every drive because on OneDrive `look on this device.txt` still showed the cloud icon 45 s after it was opened: either OneDrive was slow or a download did not happen, not known; and one drive not ready should not stop the others. (b) D3 on OneDrive: the script took Windows' own "Compressing..." box for an error (the picture shows the box at work); a fault of the check. (c) D6 on Google: the window was open with its heading and no items when the script read it; D6 on Drime then waited in vain for the list to empty. Both passed in the two rounds before; whether the check reads too early or the window was empty is not known.

Rounds in the machine, local build fe5196b (reports in `target\vm-runs`, not in the repository):
- `20261209-124801`, kit only, both modes: installer check 4 of 4. Whole clouds: 67 passed, 0 failed, 1 inconclusive (Drime 6a), 2 skipped. One folder: 1 failed, **8a on Drime**.
- `20261209-140841`, with the desktop checks, both modes: installer check 4 of 4. Whole clouds: Google 21 passed, 1 skipped; Drime 21 passed, 1 inconclusive (6a); OneDrive 20 passed, **2a failed**. Desktop checks: Google 6 of 6, Drime 6 of 6, machine 2 of 2; OneDrive 5 failed and 1 skipped, all after Microsoft withdrew the sign-in. One folder: Google and Drime all passed (6a inconclusive on Drime), desktop checks 6 of 6 each; OneDrive not connected.
- D9a and D9b, run by themselves on the one-folder Drime drive afterwards: both passed.
- `20261209-160128`: **the runner's own failure.** With OneDrive's sign-in dead the connect step's cloud calls never ended, and the kit stopped at the first cloud it could not read. Both fixed (4f974c3).
- `20261209-163552`, the round after that fix, both modes, OneDrive's sign-in still dead: installer check 4 of 4. One folder: Google 21 passed, 1 skipped; Drime 21 passed, 1 inconclusive (6a); desktop checks Google 6 of 6, Drime 8 of 8 (with D9a, D9b), machine 2 of 2; nothing failed. Whole clouds: Google 21 passed, 1 skipped; Drime 21 passed, 1 inconclusive, **8a failed again**; **9b failed** (status stayed "Syncing", 4 waiting, with the dead OneDrive drive connected); desktop checks Google 6 of 6, Drime 8 of 8; OneDrive left out of the kit with one failure line, and 5 desktop checks failed on it, all from the dead sign-in.

Known failures and findings of those rounds, **not fixed** (not part of this work):
1. **8a on Drime, twice in four rounds:** two files with the same content swapped between two drives at the same moment are read in the Drime drive as a rename, so the file moved out is renamed in the cloud when it should have stayed. Passed in the other rounds; both failures were in rounds where a OneDrive drive was among the drives.
2. **2a on OneDrive, once:** a new folder's `mkdir` got `500 itemNotFound` from OneDrive; the upload then worked, but a "Could not sync" entry stayed in What needs attention. A passing error of the cloud should not end as an entry.
3. **A sign-in withdrawn by the cloud:** the log warns every 20 s, downloads fail with wording about the network, a new file keeps its arrows. What the tray and What needs attention say then was not looked at. In the last round the drive read "connected" and the status never left "Syncing" (4 waiting), which failed 9b.
4. Windows Terminal shows the window of the runner's scheduled task although it is asked to be hidden. Harmless so far.
5. Left in the throwaway accounts: `_retest-manual` at the top of Google's and Drime's clouds, from a clean-up that stopped when OneDrive refused (the clean-up now goes drive by drive).

### The follow-up to the first three-cloud round, branch `passing-cloud-errors` (D-055)

- [x] **2a on OneDrive:** OneDrive answered `itemNotFound: Item not found` to making a folder inside a folder made a moment before; Synclone read "not found" as final. A new folder is now asked for again and never given up at that answer. Five engine tests, all failed before.
- [x] **A service that refuses an account for a time** (Microsoft, some hours on 9 and 10 Dec): the drive waits, says so in plain words ("Waiting for OneDrive" in the tray, a sentence in the drive's Details, one line in Recent activity), asks once a minute and later once in five, fails nothing for good, and carries on at the first answer. Three engine tests (two failed before) and two for the headline.
- [x] **The kit:** the cloud icon after 45 s was the kit not opening a file an earlier run had left in the cloud; a drive that is not ready no longer stops the others; D3's progress box; D6 read while the list was replaced, and its two files always removed.
- [x] **Counting and pacing:** requests per cloud in every report and in the runner's summary, with whether a service asked for a slower pace; the kit's own questions two seconds apart, three seconds between checks.
- Local: clippy clean; `cargo test --workspace --no-fail-fast`: 60 test binaries, 378 passed, 0 failed; the kit with `-Local`: 46 passed, 2 skipped.

**The round on that build, `20261209-211610`** (local build b8513f5, three clouds, both modes). Installer check 4 of 4. Desktop checks: every one passed on every drive in both modes (Google 6, Drime 8, OneDrive 5 and 1 skipped, machine 2). Kit, whole clouds: Google 21 passed, 1 skipped; Drime 21 passed, 1 inconclusive (6a), **8a failed**; OneDrive 21 passed, 1 skipped. Kit, one folder: Google 21 passed, 1 skipped; Drime 21 passed, 1 inconclusive (6a); OneDrive 20 passed, 1 skipped, **2d failed**. No service asked for a slower pace or refused. Requests to rclone per cloud over the whole round (Synclone's plus the kit's): Google Drive about 2,190, Drime about 2,040, OneDrive about 2,420.

### After the round `20261209-211610`, branch `moves-between-drives` (D-056)

- [x] **8a:** a file that came in from another drive, beside one of the same size and time that had just left, was read as a rename and renamed in the cloud. Fixed; engine tests (the logged timing failed before), a layer 3 guard.
- [x] **2d:** a listing landing between a rename and its answer took the record away; the next rename of the chain uploaded the file as new. Fixed; engine tests with the stand-in answering a rename late (failed before, ending exactly as the round did).
- [x] **A sign-in gone for good:** one item in What needs attention with "Sign in again", at once for an invalid sign-in and after a day of a hold; the button signs in anew, checks it is the same account and carries on. Engine tests and one through the service.
- [x] **The CI test that timed out three times by 8 Dec (D-051), and on #29:** the check of a deleted drive folder was put off again by every waiting step, forever while a few waited out of step. Fixed; engine test (failed before).
- [x] **2d on Drime (round `20261209-232213`):** a rename ran before an older one of the same file that was waiting its turn. Fixed; engine test (failed before). Logging added for the exact trigger.
- [x] **The kit told to slow down:** Drime's 429 to the kit failed check 5 and was not in the summary; now asked again after a pause and counted.
- [x] **Memory (D-057):** the run stopped for low memory was 24 compilers (17.9 GB) and 17 linkers (8.6 GB) at once beside the 8 GB test machine; the tests stay flat. Builds capped at 8 jobs here; the runner shuts the machine down after a round and starts none during a build.
- [x] **Round `20261210-011913`** (local build 3158540, three clouds, both modes): **passed**. Installer check 4 of 4. Desktop checks all passed (Google 6, Drime 8, OneDrive 5 and 1 skipped, machine 2) in both modes. Kit, both modes: Google 22 passed, 1 skipped; Drime 22 passed, 1 inconclusive (6a); OneDrive 21 passed, 1 skipped. 8a and 2d passed on every drive; the new log shows renames of the chain waiting for the older one, and no "not in the cloud yet". No service asked Synclone or the kit for a slower pace or refused.
- [ ] **Open, found on the way:** a POSIX-style rename between two drives' folders is seen as a delete (the cloud keeps the file; it shows in Synclone's Trash).

## Earlier: what the 8 Dec retest found (D-051), merged as pull request #24

Build #56 (91c3f6a) was retested on 8 Dec in a Hyper-V machine, the kit's first run against real clouds: 41 passed, 4 failed, 1 skipped; all passed on Drime; the installer check 6 of 6; the manual page passed on both drives. Evidence in `target\retest-vm-2026-12-08` (not in the repository). Causes, fixes and what is not known are in D-051.

- [x] **B1** A conflict copy was itself taken for a conflict (five deep on OneDrive). The copy's own look ran beside the step still uploading it, which Refresh makes happen. **Not from pull requests #19 to #23:** the code is from 27 Nov, and the new tests fail the same way on dcdd0fb (build #46). Fixed: the step keeps the copy's name to itself until the copy is uploaded and recorded; a recorded conflict copy is never judged a conflict.
- [x] **B2** Refresh did not answer in 300 s: a fault of its own (it ran "until idle" and made every wait due again each round), set off by what B1 and B3 left. Fixed: Refresh makes waits due once, leaves waiting and failing steps to the service's loop, and the service answers after 30 s at most while the work goes on.
- [x] **B3** A folder deleted in the cloud stayed here and its "What needs attention" entry came back: OneDrive answers a question about a path in a deleted folder with an error; folders inside a deleted folder were never looked at; a failed step was never dropped. Fixed, all three; the state build #56 left clears up by itself.
- [x] **D1** "What needs attention": Close and "Try all again" stay at the window's bottom edge.
- [x] **Kit** K1 `installer-check.ps1` finds the installer or says what it needs (no prompt); K2, K3 `INCONCLUSIVE` as a result of its own, 2e far more likely to catch the upload, 6a says whether Drime moved the time; K4 clean-up looks and fails with `NOT CLEANED UP`; K5 renaming a drive's folder is supported today (D-022) and is the new check 8d.
- [x] **CI timeouts** looked into, **not explained**: B1 was the suspect for the two conflict tests, but `a_deleted_conflict_copy_does_not_come_back` timed out once here with B1 fixed (one of three whole-workspace runs; 14 runs afterwards passed), so B1 is not its cause, or not alone; the drive-folder one has nothing to do with B1 or B2. No timeout lengthened, no test changed except that the drive-folder wait prints what Synclone knew. D-051.
- [x] **Found by CI on this pull request:** the service starting again on a newly chosen folder ended with "Access is denied" when a program was still connected to it (an old race, also seen once on 8 Dec). Fixed with a test; D-051, last paragraph.
- [x] **Found by CI on this pull request, second run:** the new layer 3 folder test failed in one of two Windows jobs: a folder inside the deleted folder was made again in the cloud and kept. Reproduced here under load (1 in 11). The folder rule is now: kept only for something that is on this computer alone. Two engine tests, both failed before. Which of two known ways it happened in CI is not known. D-051, last paragraph.
- Last local run after that: `cargo test --workspace --no-fail-fast` 58 test binaries, 354 passed, 0 failed; the layer 3 folder test 25 times under load, 25 passed.
- [x] Docs: D-051, HUMAN_TODO 6 (the next round), `docs/MANUAL_CHECKLIST.md` items 49 to 53, `docs/RETEST_MANUAL.md`, `scripts/retest/README.md`.
- [ ] The owner's next round in the virtual machine (HUMAN_TODO 6, "The round after the 8 Dec fixes").

Recorded runs (2026-12-09, this PC, Windows 11 26300):
- `cargo test --workspace --no-fail-fast`: 58 test binaries, 350 passed, 1 failed: `a_deleted_conflict_copy_does_not_come_back` timed out (see "CI timeouts" above and D-051); it passed in the 14 runs made afterwards. The run before it, against the first form of the B3 change, had 347 passed and 1 failed: the new layer 3 folder test, which found a real fault in that change (D-051, B3).
- `synclone-provider-stub --test dec8_retest`: 19 passed. `synclone-provider-windows` (all its tests, layer 3 included): 4 runs, all passed.
- WebDriver, `SYNCLONE_WEBDRIVER=1 SYNCLONE_WEBDRIVER_ATTENTION=1`: `attention_buttons_stay_in_reach_with_two_items` failed before the D1 change and passes after.
- The kit, `retest.ps1 -Local`: run `_retest-20261209-015647`, 46 passed, 0 failed, 0 inconclusive, 2 skipped (6a is for Drime only); 2e caught its upload on both drives. The run before it failed 8d on both drives: the check counted Trash entries that earlier checks had left; it now compares before and after.
- `installer-check.ps1` with no arguments and no installer: says what it needs, exit 2.

Not verified: anything of this round against the real OneDrive or Drime (the agent has no sign-in and must not use the owner's); what OneDrive answers about a file whose upload is still running; the Windows Recycle Bin with the 287-character name left in the virtual machine; the kit's new checks against real clouds.

Known flakes, unexplained and unchanged: `deleting_the_drive_folder_disconnects_without_touching_the_cloud` (CI only so far), `a_deleted_conflict_copy_does_not_come_back` (CI, and once here on 9 Dec with the B1 fix in), `a_conflict_on_a_drime_like_drive_ends_in_sync` (CI only so far).

## Earlier: the retest kit (D-049), then other cloud services

The owner retested each build by hand for a week, about 70 minutes a round, and each round found something new. Asked for, as two pull requests: **A**, most of that retest as a script run in the test account; **B**, where Synclone stands on cloud services other than the three priority ones (audit of the pinned rclone, an explicit comparison method per drive, `docs/PROVIDERS.md`, a WebDAV plan). The version stays `0.1.0-alpha.1`; no tag, nothing published. **Neither is to be merged without the owner's yes.**

### Part A, branch `retest-kit`

- [x] `scripts/retest/retest.ps1`: checks 1 to 9 of the retest list on the test drives, through the service's own interface (a fixed list of calls) and the bundled rclone, everything inside `_retest-<time>` of each drive; `report.txt` and `logs.zip` under `C:\Users\Public\synclone-retest-<time>\`; exit code 0 only if every check passed. Options: `-Drives`, `-LargeFileMB`, `-KeepRunFolder`, `-TimeoutScale`, `-PrepareManual` / `-RemoveManual`.
- [x] `-Local`: the same checks against a developer build on two drives backed by rclone's local backend, nothing of the developer's own Synclone or rclone used. Runs in `ci.yml` on Windows; the release workflow runs it against the installed build (`-InstalledCopy`).
- [x] `scripts/retest/installer-check.ps1`: the new installer over the running copy; with `-AlsoUninstall`, uninstalled keeping settings and installed again. No administrator. Exercised by the release workflow on its runner.
- [x] The release workflow uploads the kit as the artifact `synclone-retest-kit` (not a release asset).
- [x] The service's `status` carries the build's commit (from `GITHUB_SHA`), for the report's first lines.
- [x] **Found by the kit's first full run and fixed:** a save that replaces the file (Windows' ReplaceFile without a backup name; Word) left `name~RF....TMP` / `~WRL....tmp` in the cloud for good. A rename to a name that is never synced is no longer sent to the cloud. Tests (`rename_races.rs`, each failed before): `a_save_that_replaces_the_file_leaves_no_temporary_file_in_the_cloud`, `a_save_the_way_word_does_it_leaves_no_temporary_file_in_the_cloud`, `a_file_renamed_to_a_never_synced_name_is_not_renamed_in_the_cloud`.
- [x] `docs/RETEST_MANUAL.md` (one page: what only a person can check, each step naming the files that must show the cloud icon first); HUMAN_TODO 6 rewritten around the kit; `scripts/retest/README.md`.
- [ ] The owner's first run in the test account (HUMAN_TODO 6). The kit has never met a real cloud.

Recorded runs (2026-12-08):
- The kit, `-Local`, Windows 11 (26300), Windows PowerShell 5.1, developer build: **44 passed, 0 failed, 2 skipped** (6a on both drives: the local backend does not move a file's time as Drime does), 5 min 33 s. Before the engine fix the same run reported 6 failures, all from the temporary file (3a and 3b: a temporary file in the cloud; 8c: it was downloaded after connecting again).
- `-Local -PrepareManual`: both drives ready, each file with the icon its step needs.
- Local: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo test --workspace --no-fail-fast`: 312 passed, 0 failed.
- CI on 9ca65d7: the kit's `-Local` run passed on the Windows runner (`ci.yml`), and so did the kit against the installed build in the release workflow. `installer-check.ps1` ran there for the first time: 5 of 6, the sixth being the check's own wrong expectation about an empty Synclone folder (fixed in 079e44a). One of the two CI runs failed in the layer 3 test `deleting_the_drive_folder_disconnects_without_touching_the_cloud` ("timed out waiting for: drive disconnected"); the same commit passed it in the other run and locally, and the test carries a note that CI once timed out there. Not changed, not skipped: recorded here as a known flake.

Not verified: everything about real clouds (timeouts, check 6a, the large-file option); `-RemoveManual` in a later process than `-PrepareManual`; `installer-check.ps1` in a standard account with real drives (the runner is an administrator with no cloud connected and an unsigned build; there it is run with `-AllowUnsigned` and the administrator condition lifted).

Seen in CI on the last commits (2026-12-08), recorded as they were:
- Windows, one of two runs of b2d4d49: `a_new_folder_is_taken_over_once_the_old_service_lets_go` failed in its setup with "rclone starts: 401 Unauthorized". Two rclone services started in parallel met on one port; the start already tried another port when rclone "exited right away", and now does so for this shape too. No test forces the race.
- macOS, twice: the job was cancelled by GitHub after about 15 minutes with "The job was not acquired by Runner of type hosted" (no macOS runner free). Nothing ran; the same commit's other macOS job passed.
- The release workflow's installer-check step timed out once in its own setup (waiting for the installed copy to take its folder); it now waits 300 s and prints the service's log if that happens again. It passed on the next run.

- After the merge, CI on main (d433f80): the kit's check 2e failed on the Windows runner; a half-written upload's working file (`movie final.bin.aaa1c01f.partial`) had been taken in from a cloud listing as a file. Fixed on branch `partial-names` (D-050 addendum), with a test that failed before.

### Part B, branch `other-clouds` (on top of `retest-kit`)

- [x] The audit: `scripts/provider-audit.py` writes `docs/PROVIDER_AUDIT.md` and `docs/provider-audit.json` from the pinned rclone's own data (`rclone config providers`), file IDs from rclone's source (`scripts/rclone-file-ids.txt`); notes and groups are documentation and are marked so. CI checks that the files match.
- [x] The way a drive tells changes is explicit (`compare::CompareMethod`): content hash; else size and modified time; else size with the content deciding when the time is new or missing (the service's name for the content on Drime, else reading the file back). Logged at connect, in the "Connected" entry's details, in `drive.list` and in the drive's Details window.
- [x] Reading back when in doubt now holds for **every** drive with neither a hash nor kept times, not only Drime. Before: a restamp was a download, a restamp under a local edit a conflict copy, the Trash refused a restamped file, and a missing time counted as "unchanged". Tests: `tests/other_clouds.rs` (11; four failed before), unit tests in `compare.rs`.
- [x] `docs/PROVIDERS.md` (tested / should work, not tested / needs care / not a place for a synced folder / wrappers) and the README section "Which cloud services work".
- [x] `docs/plans/webdav.md`, with a first automated test against `rclone serve webdav` (`crates/synclone-rclone/tests/webdav.rs`); the feature is not built.
- [x] `docs/plans/missing-sync-clients.md`: a plan only.
- [ ] Not done, by design: no service was added to the wizard, nothing about WebDAV was built.

Recorded runs (2026-12-08), Part B:
- Local, Windows 11 (26300): `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo test --workspace --no-fail-fast`: all passed (count in the pull request).
- `python scripts/provider-audit.py --check`: matches rclone v1.76.0.

Not verified, Part B: no service other than OneDrive and Drime has been run with Synclone; the read-back's cost on a real service other than Drime; the Details window's new line in the running app; whether rclone's data is identical on the macOS and Linux builds of the pin.

## Earlier: Drime content signal (D-048), merged as PR #20


The owner gave a Drime API token to measure what Drime's own API reports, so that changes on Drime are detected without reading files back (D-047's cost). The version stays `0.1.0-alpha.1`; no tag, nothing published. One PR on branch `drime-content-signal`; **not to be merged without the owner's yes**.

- [x] Measured on the real Drime, inside a scratch folder that is gone again (table in D-048): `file_hash` is an MD5 that exists only after a save in place; the version list grows at each save in place; `file_name` (the stored object) is new after every content change and the same through rename, move, metadata write, trash and back. The website's editor saves with `POST file-entries/{id}/replace-content`.
- [x] `synclone-rclone`: `drime.rs` (one read-only request), `RcloneApi::content_tag` (default: no answer), `RcClient` answers for a remote of type `drime` with the token from rclone's configuration; the fake cloud answers in Drime mode with `with_content_tags()`.
- [x] `synclone-core`: schema 8 `items.synced_tag`; `synced_content_still_there` asks the name first and reads back only without one; the name is noted at upload and download, and learned once for files already in sync; a drive that does not answer is left alone for ten minutes.
- [x] Tests, engine (`synclone-provider-stub` `tests/drime_content_signal.rs`, 13): nothing read back after an upload Drime restamps, after a rename there or here, when an opened file is restamped; a same-size in-place edit downloaded; an edit here against one there gives a conflict copy and is never uploaded over; an edit here after a restamp uploads with nothing read; the Trash's check; names learned without reads; no name on record means one read, then none; a failing API and a drive with no answer behave as PR #19. Ten of the 13 failed with the new path switched off (the other three assert what PR #19 already did). Unit: `drime::tests` (4). `dec7_retest.rs` and `dec6_retest.rs` unchanged.
- [ ] The owner's retest (HUMAN_TODO 6), and revoking the test token (HUMAN_TODO 6, first line).

Recorded runs (2026-12-08):
- Local, Windows 11 (26300): `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo test --workspace`: all passed.
- By hand against the real Drime, read-only: `drime::tests::live_content_tag` (a name, a 404 for an entry that is not the account's, a 403 for a wrong token with nothing of the token in the error).
- Drime afterwards: `_synclone-test/claude-api-probe` is no longer in `_synclone-test` (it is in Drime's trash, which was not emptied); the 25 other entries of `_synclone-test` have the IDs, sizes and times they had before.

Not verified: a workspace other than the default; files of several GB; Drime's own restamp after an upload was not seen in this run (D-048 says why the name is expected to survive it); nothing was tried in the installed app.

## Earlier: what the 7 Dec retest found (D-047)

The owner retested the signed release run 47756441844 (dcdd0fb, with PR #18) in the trial account test_user_01. The version stays `0.1.0-alpha.1`; no tag, nothing published. One PR on branch `dec7-retest-fixes`; **not to be merged without the owner's yes**. Each item's test failed before its fix unless it says otherwise.

- [x] T1 (blocker). A same-size edit made in Drime's website editor keeps the file's ID and was read as unchanged. A new time on the same ID and size is now settled by content: the cloud's copy is read and compared with a SHA-256 kept at the last sync (schema 7). Tests, engine (`synclone-provider-stub` `tests/dec7_retest.rs`, fake cloud in Drime mode with `edit_in_place`): `a_same_size_edit_in_drimes_editor_is_downloaded`, `the_open_folders_check_notices_a_same_size_edit_too`, `an_edit_here_on_top_of_an_in_place_edit_there_makes_a_conflict_copy` (a same-size and a longer local edit; before the fix the website's version was overwritten), `a_restamp_is_checked_once_and_changes_nothing_here`, `files_synced_by_an_older_version_are_verified_or_kept_twice`, `emptying_the_trash_never_deletes_a_file_edited_in_place_meanwhile` (all six failed before); `a_cloud_only_file_edited_in_place_opens_with_the_new_content` and `an_edit_here_after_a_restamp_is_checked_then_uploaded` passed before and guard. Unit: `on_drime_a_new_time_on_the_same_id_is_neither_same_nor_changed` (rewritten from PR #18's rule), `migration_7_adds_the_synced_contents_digest`. Layer 3 guard: `on_a_drime_like_drive_a_same_size_cloud_edit_arrives_and_conflicts`. **Changed assertions, not weakened behaviour:** `an_uploaded_file_is_not_downloaded_when_drime_restamps_it` and `the_next_cloud_checks_report_no_change_after_a_restamp` (`dec6_retest.rs`) said "no transfer at all"; they now say "one read of the cloud's copy, no upload", because that read is the fix. Everything else N4 asserts is unchanged: no "Downloaded" line, no "changed" count, the local file and its time untouched, a rename transfers nothing.
- [x] T4. A plain read by explorer.exe is served when the file is selected in the Explorer window showing its folder. Tests: unit `explorer_gets_a_file_the_person_has_selected`; layer 3 `explorer_reading_the_file_a_person_selected_downloads_it` (a real Explorer window with a selection, a stand-in named explorer.exe reading; failed before; needs `SYNCLONE_EXPLORER_WINDOW_TEST=1`), `the_send_to_zip_target_zips_a_cloud_only_file` (the real Send to target, driven in PowerShell; a guard, it passed before). `explorer_reading_a_file_by_itself_downloads_nothing` (Home's case) still passes.
- [x] T5. Explorer is told about each new placeholder. Tests, layer 3: `a_file_restored_in_the_cloud_appears_in_the_open_window` (reads the real window's list; with `SYNCLONE_EXPLORER_WINDOW_TEST=1`), `explorer_is_told_about_a_new_cloud_file` (runs in CI). Both failed before.
- [x] T2. "Delete selected from the cloud". Tests: engine `deleting_selected_entries_from_the_cloud_leaves_the_rest`; app `deleting_selected_trash_items_leaves_the_others` (failed before: it would have deleted everything); WebDriver, below.
- [x] T3. No stale question or note; one name for each trash. Tests: engine `each_trash_is_called_by_one_name` (failed before); WebDriver `trash_selected_delete_and_no_stale_question_or_note` (failed before; `SYNCLONE_WEBDRIVER=1 SYNCLONE_WEBDRIVER_TRASH=1`, not in CI).
- [x] T6. Three tests that register a second account now unregister it however they end. Tests: `every_test_that_registers_its_own_account_unregisters_it_whatever_happens` (failed before, naming the three), `a_test_that_stops_halfway_leaves_no_registration`.
- [x] T7. "Not downloaded: File Explorer wanted a preview of X". Test: unit `a_refusal_reads_plainly`; the layer 3 tests of 4 and 6 Dec assert the new line.
- [x] HUMAN_TODO 6 rewritten with the next retest order; `docs/MANUAL_CHECKLIST.md` 44 to 47 new, 38 and 40 reworded; README's Trash section.
- [ ] The owner's retest (HUMAN_TODO 6).

Recorded runs (2026-12-07):
- Local, Windows 11 (26300): `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo test --workspace --no-fail-fast`: 291 passed, 0 failed (layer 3 included).
- With `SYNCLONE_EXPLORER_WINDOW_TEST=1` (real Explorer windows): `dec7_retest` 7, `dec6_retest` 6, `dec5_retest` 6, `cloud_files` 13 (without the 5 GiB one): all passed.
- With `SYNCLONE_WEBDRIVER=1 SYNCLONE_WEBDRIVER_TRASH=1`: `trash_selected_delete_and_no_stale_question_or_note`, `trash_empty_asks_once_and_shows_what_it_does`, `wizard_and_trash_windows_through_webdriver`: passed.
- Before each fix, its tests were run and failed as listed above (T1: six engine tests, among them the local edit uploaded over the website's version; T4: the selected file refused; T5: the placeholder in the folder and not in the window; T2: everything deleted; T3: three names, and the question still open; T6: three tests named).
- Measurements with the real Explorer (`tests/measure_explorer.rs` and scripts kept outside the repository): D-047. Afterwards: no `Synclone!*` registration on this PC under the owner's account, no dialog left open.
- CI on PR #19 (26f4562): all six checks passed: CI on Windows, macOS and Linux, for the push and for the pull request. "Windows release" did not run: this pull request changes none of the installer files that trigger it.

Not verified: anything against the real Drime (no Drime test account on this PC; T1's cause is read from the trial's database, the fix is tested against a stand-in); the Send to menu inside the real explorer.exe (its target was driven in PowerShell); the Details tab of Properties; Send to's other targets; reopening the Trash window from the real tray (the page's reset is tested, the tray's call to it is not).

## Current work: what the 6 Dec retest found (D-046)

The owner retested the signed release run 47688446039 (7b89ada, with PR #17) in the trial account test_user_01. The version stays `0.1.0-alpha.1`; no tag, nothing published. One PR on branch `dec6-retest-fixes`; **not to be merged without the owner's yes**. Each item's test failed before its fix unless it says otherwise.

- [x] N4 (must fix). On Drime, files were downloaded again after an upload or a rename, and took the cloud's time. Drime's time is the entry's, not the content's; on Drime the file's ID now marks the version (schema 6 keeps the synced version's ID). Tests, engine (`synclone-provider-stub` `tests/dec6_retest.rs`, against the fake cloud in Drime mode): `an_uploaded_file_is_not_downloaded_when_drime_restamps_it` (4.9 MB), `a_renamed_file_is_not_downloaded_though_drime_stamps_the_rename` (small, empty, 3 MB), `the_next_cloud_checks_report_no_change_after_a_restamp`, `a_file_replaced_in_the_cloud_with_the_same_size_is_still_downloaded`, `an_edit_after_a_restamp_uploads_without_a_conflict`, `services_with_hashes_are_compared_as_before`; unit `where_the_id_marks_the_version_the_time_is_not_looked_at`, `migration_6_gives_synced_versions_their_own_id`. Layer 3 (`synclone-provider-windows` `tests/dec6_retest.rs`): `a_download_into_a_renamed_empty_file_tells_explorer` (the sync arrows that stayed; failed before), `on_a_drime_like_drive_upload_and_rename_download_nothing` (a guard: it passes without the fix too, because the layer 3 cloud is a folder and cannot restamp files as Drime does).
- [x] F3 (must fix). explorer.exe reading a file without asking for it by name downloads nothing; its copies, moves and double-clicks ask by name and work as before. Tests: unit `explorer_downloads_only_when_it_asks_for_the_whole_file`; layer 3 `explorer_reading_a_file_by_itself_downloads_nothing` (a stand-in named explorer.exe; failed before), `explorer_copying_or_moving_a_file_out_still_downloads_it` (the real Explorer; opens windows, so only with `SYNCLONE_EXPLORER_WINDOW_TEST=1`; run that way here). **Not reproduced** with the real Home page on this PC (its "Recommended" section is off here). Checklist 38.
- [x] N6 (must fix). The uninstall stops every Synclone and rclone process running from the install folder and waits for them before releasing or deleting; the installer waits until the program files are free. Tests: layer 3 `programs_running_from_the_install_folder_are_stopped_before_it_is_deleted`; app `uninstall_stops_what_runs_from_the_install_folder_and_leaves_no_empty_data_folder` (failed before); CI installer test step 10b (Synclone itself running while installed over and while uninstalled with the box ticked: nothing left in Program Files, no process, no data folder). Step 10b runs only in CI; it passed on PR #18.
- [x] R1. No cause found in the installer's changes; D-046 and HUMAN_TODO 9.
- [x] N1 (closed without asking), N2 (no desktop shortcut box on an upgrade), N3 and N5 (short box, what is kept under it, empty data folder removed). Tests: CI installer test (steps 7, 7b, 9, 10, 10b check N2 and N1; steps 8 to 10b the page's text); `scripts/uninstaller-window-check.ps1` run locally on a local build: passes.
- [x] N7. Lines name their drive; sizes are under the entry. Tests: unit `activity_lines_name_their_drive_once`, `sizes_are_written_for_people_and_exactly`; engine `sizes_are_in_the_details_of_an_activity_entry_not_in_its_line`; app `recent_activity_lines_name_their_cloud_drive`.
- [x] Found by CI on the PR: a file renamed while its first upload is still running was kept in the cloud under both names, the old one in Synclone's Trash (Windows reports such a rename only as two changed names). This is the failure of `a_rename_or_delete_before_the_first_upload_is_not_an_error` that PR #17 left unexplained; it is a fault in Synclone, older than this round, and is now handled as the rename it is. The new name also kept its sync arrows; fixed. Tests: engine `a_rename_reported_only_as_two_changes_is_still_a_rename` (both orders; failed before), `a_delete_next_to_a_new_file_is_still_a_delete`; layer 3 `a_rename_seen_as_gone_and_new_is_one_cloud_file_with_a_tick` (failed 6 of 6 before the arrows fix, passes 6 of 6 after). The old test is unchanged: 1 failure in 12 runs before, 1 in 25 with the first half of the fix (the arrows), 0 in 26 with both.
- [x] HUMAN_TODO 6 rewritten (order: N4, F3, short F9 and F6, the list not tested on 6 Dec, installer items); HUMAN_TODO 9 (blocked download); `docs/MANUAL_CHECKLIST.md` 38 rewritten, 41 to 43 new.
- [ ] The owner's retest (HUMAN_TODO 6).

Recorded runs (2026-12-06):
- Local, Windows 11 (26300): `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo test --workspace --no-fail-fast`: 265 passed, 0 failed (layer 3 included). `explorer_copying_or_moving_a_file_out_still_downloads_it` was also run with `SYNCLONE_EXPLORER_WINDOW_TEST=1`: passed.
- The first whole run failed in `registering_over_a_stale_registration_updates_the_icon_and_tells_explorer` (PR #16): its account was named `test-icon<pid>`, which the leftover sweep reads as owned by nobody, so a test starting in parallel unregistered it in the middle. The same mistake as `test-gone<pid>` in the last round; now `test-<pid>-icon`. The test itself is unchanged.
- `a_conflict_on_a_drime_like_drive_ends_in_sync` (the one that timed out once in PR #17's CI): 6 of 6 runs pass here after the N4 change, 14 to 15 s each. Why it timed out that once is still not known.
- Local: the installer built with tauri-cli 2.13.0 and NSIS 3.13 (the changed script compiles); `scripts/uninstaller-window-check.ps1` passes on it (the page shows the short box and the two lines under it; Cancel closes it). Nothing was installed on this PC.
- CI on PR #18 (74cc985): every check passed: CI on Windows, macOS and Linux (push and pull request), and "Windows release" (unsigned, as for every pull request) with the installer test, including the new step 10b: Synclone, its service and rclone running from `C:\Program Files\Synclone` while installed over (closed without a message, three pages, no shortcut box) and while uninstalled with the box ticked (no process left, the folder gone, the data folder gone).
- CI on PR #18, next commit (3ce45a4, PROGRESS.md only): **both Windows runs failed**, push and pull request, in step "Tests (layers 1-2)", test `a_rename_or_delete_before_the_first_upload_is_not_an_error`, "the old name in the cloud (Synclone's Trash: [\"New Text Document.txt\", ...])". Re-running the failed jobs passed both, but the failure is real and reproduces locally (see above), so it was fixed, not left as a flake.
- Local after that fix: fmt and clippy clean; `cargo test --workspace --no-fail-fast`: 268 passed, 0 failed.
- CI on the fix (c7d14a8): the pull-request run and "Windows release" passed; the **push run's Windows job failed** in step "Tests (layers 1-2)", in a different test, `a_deleted_conflict_copy_does_not_come_back` (`alpha1_trial.rs`): "timed out waiting for: conflict copy made and uploaded" (20 s). Not one of the known flakes and never recorded before. **Not reproduced**: 14 runs of the test alone, 10 runs of its whole test binary and the whole suite pass here. Reading the code, the rename detection added in c7d14a8 cannot apply (the conflicted file is neither gone nor of the copy's size and time), but that is reasoning, not proof. The cause is **not known**. The test now prints the copies, the pending steps and Recent activity when that wait runs out; what it checks is unchanged.
- CI on 6adb6d2 (that diagnostic): all seven checks passed, both Windows runs included. The conflict-copy timeout did not recur, so it is still unexplained; one occurrence in three Windows runs of this code.

Not verified: anything against the real Drime (no Drime test account on this PC); F3 on the real Home page, a drag with the mouse, Send to Compressed folder, the preview pane; administrator prompts and the switch-user case of N6 (CI is one account, already an administrator); whether the browser block (R1) goes away.

## Current work: what the 5 Dec retest found (D-045)

The owner retested the signed release run #31 in the trial account test_user_01. The version stays `0.1.0-alpha.1`; no tag, nothing published. One PR (#17) on branch `dec5-retest-fixes`; **not to be merged without the owner's yes**. Each item's test failed before its fix unless it says otherwise.

- [x] F9 (blocker). A file made here, uploaded and freed read back as zeros. Freeing restates the file's size to Windows; a freed file that shows up with content is checked against the cloud and fetched, never uploaded; `copyfile` never skips. Older than PR #16. In the trial no zero-filled upload was sent (`rclone.log` has no transfer at those times). Tests: layer 3 `dec5_retest` `a_small_file_made_here_and_freed_comes_back_with_its_bytes`, `an_empty_file_made_here_and_freed_is_not_uploaded_again`, `a_large_file_made_here_and_freed_comes_back_with_its_bytes`; engine (`synclone-provider-stub` `tests/dec5_retest.rs`) `a_freed_file_that_reappears_with_other_bytes_is_fetched_not_uploaded`, `a_freed_file_that_reappears_unchanged_is_not_uploaded`; real rclone (`synclone-rclone` `tests/rcd.rs`) `copyfile_sends_the_file_even_when_size_and_time_match`.
- [x] F6 (blocker). Rename or delete before the first upload raised "Attention needed". A step whose file changed while it ran is looked at again after the usual short wait. Tests: engine `a_file_renamed_before_its_first_upload_is_not_a_failure`, `a_file_deleted_before_its_first_upload_is_not_a_failure`, `a_file_renamed_twice_before_its_first_upload_is_not_a_failure`, `a_real_upload_failure_is_reported_in_plain_words`; layer 3 `a_rename_or_delete_before_the_first_upload_is_not_an_error`.
- [x] F11 (blocker). The uninstaller crashed before its first page (an apostrophe in PR #16's checkbox text). Tests: `scripts/uninstaller-window-check.ps1` (fails on run #31's installer, passes on this build's; run locally); CI `scripts/installer-test.ps1` steps 6 to 10, which press the buttons of the real windows.
- [x] F1, F12. Installing over a copy is one step and keeps place and mode; "Just for me" first. Tests: CI installer test steps 6, 7, 7b, 9, 10 (older version number, same version, another folder, a copy for everyone, a broken uninstaller in place).
- [ ] F3. Downloads asked for by explorer.exe: **not reproduced** here (folder window with thumbnails, freed pictures, Home with the pictures in Recent), so not known to be fixed. Each request's priority, kind and byte range are now logged. Test: layer 3 `an_explorer_window_with_thumbnails_downloads_nothing` (passes before and after; it opens Explorer windows, so it runs only with `SYNCLONE_EXPLORER_WINDOW_TEST=1`, like the existing Explorer-window test, and was run that way here). Checklist 38.
- [x] F4. Opened entries stay open; long lines wrap. Test: WebDriver `opened_entries_stay_open_and_long_lines_wrap` (SYNCLONE_WEBDRIVER=1 SYNCLONE_WEBDRIVER_ENTRIES=1; run locally).
- [x] F10. One save, one upload. Notepad's own sequence was not reproduced; the fix follows the trial's `rclone.log`. Tests: engine `a_file_touched_without_new_content_is_not_uploaded_again`; layer 3 asserts at most the expected uploads in the F9 tests.
- [x] F7. Emptying the Trash is in Recent activity. Test: engine `emptying_the_trash_is_in_recent_activity`.
- [x] F8. Arrows on a folder beside the drives: 0.1 to 0.25 s measured, which is the platform's floor (D-045). No code change. Test: layer 3 `a_folder_made_in_the_synclone_folder_loses_its_arrows_at_once` (sampled every 15 ms).
- [x] F2. No test registration left on this PC after this session's runs; the test that deletes a registered folder cleans up also when it stops halfway. HUMAN_TODO 4 rewritten.
- [x] Found by CI on the PR: `a_deleted_folder_leaves_an_orphan_record_and_registering_again_works` (PR #16) named its account `test-gone<pid>`, which the leftover sweep reads as owned by nobody, so a test starting in parallel could unregister it in the middle (it failed once in CI with "only supported on files under a cloud sync root"). Now `test-<pid>-gone`. And the new F6 layer 3 test expected a file deleted half a second after it was made to be in no cloud; one that had already uploaded is, by design, in Synclone's Trash. The expectation was wrong, not the engine; corrected (10 of 10 runs pass). It also failed once in CI with the renamed file's **old name still in the cloud**; that did not happen in more than 20 local runs and is **not explained**. The test now prints Recent activity and the Trash if it happens again.
- [x] F0. HUMAN_TODO 6 rewritten for the next retest; paths say `C:\Users\talle\dev\Synclone`; `docs/MANUAL_CHECKLIST.md` items 34 to 40.
- [ ] The owner's retest (HUMAN_TODO 6), which starts by installing over run #31.

Recorded runs (2026-12-05):
- Local, Windows 11 (26300): `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo test --workspace`: 246 passed, 0 failed (layer 3 included; WebDriver tests are opt-in and were run for F4 alone).
- Local: the installer built with tauri-cli 2.13.0 and NSIS 3.13; `scripts/uninstaller-window-check.ps1` fails on run #31's installer ("ended without showing a window", exit code -1073741819) and passes on the new one.
- CI on PR #17: "Windows release" (unsigned, as for every pull request) passed with all ten installer test steps, steps 6 to 10 through the real windows. Its first run failed in step 8 on the test's own mistake (it asked for the exit code of a process Windows had started), which is fixed. One macOS job failed once before running anything (the runner could not download an action; a network error on GitHub's side) and was run again. After the test fixes above (dfbadbe), every check on the PR passed: CI on Windows, macOS and Linux (push and pull request), and "Windows release" with the installer test. On the next (docs-only) commit one of the two Windows runs failed in `a_conflict_on_a_drime_like_drive_ends_in_sync` (alpha1_retest; "timed out waiting for: the cloud version takes the name"). That test had not failed in CI before this round, passes 8 of 8 here, and passed in every later run (five Windows runs on bfe4768 and 4878585), so it is **not explained, and this round's engine changes cannot be ruled out as the cause**. It now prints the file, the cloud copy, the queued steps and Recent activity when it times out. All checks pass on 4878585.

Not verified: the Drime upload after a same-size edit (no Drime test account on this PC); every administrator prompt (CI is already an administrator); installing over the real run #31 in the trial account (the agent does not install on the owner's accounts; CI installs over a copy whose uninstaller was replaced by a broken file).

## Current work: what the 4 Dec retest found (D-044)

The owner retested release run #25 (6964694) in the trial account test_user_01. The version stays `0.1.0-alpha.1`; no tag, nothing published. One PR on branch `dec4-retest-fixes`. Each item's test failed before its fix.

- [x] 1. "Just for me" uninstall deleted settings, the DB and logs with the box unticked. Program in `%LOCALAPPDATA%\Programs\Synclone`, data stays; data deleted only when the box is ticked; upgrades always uninstall with `/UPDATE`; an old copy in the data folder is moved out. Tests: `synclone-app` `tests/uninstall.rs` `uninstalling_keeps_synclones_data_unless_asked_to_delete_it`; `scripts/installer-test.ps1` in the release workflow (CI only: install, reinstall, uninstall keeping data, move from the data folder, uninstall deleting data); drives reconnect after a reinstall: `synclone-provider-stub` `tests/uninstall_resume.rs`.
- [x] 2. First run with existing sign-ins skipped the folder step. Nothing is registered, imported or connected until the folder is chosen. Tests: `synclone-daemon` `windows_service` `a_first_run_with_existing_sign_ins_asks_for_the_folder_first`, `tests/first_run.rs`.
- [x] 3. All-users uninstall by another administrator left the registration and an unusable folder. Released as administrator for every registered user (hives loaded when signed out); failures named in plain words; a stale own registration is released on a first run. Tests: `dec4_retest` `an_administrator_release_leaves_a_usable_folder_and_no_registration` (elevated only: **skipped locally, runs in CI**), `windows_service` `a_stale_registration_is_released_on_a_first_run`, `tests/uninstall.rs` `a_folder_that_is_not_registered_is_never_touched`. The cross-account case is manual (checklist 30).
- [x] 4. Generic navigation pane icon after installing over a stale registration. Explorer is told after registering. Test: `dec4_retest` `registering_over_a_stale_registration_updates_the_icon_and_tells_explorer`.
- [x] 5. Sign-in page opened twice; rclone's success text. Test: `synclone-rclone` `sign_in_opens_the_page_once_and_ends_on_a_synclone_page`.
- [x] 6. Wizard to the front after sign-in. Not testable automatically (foreground rules depend on a real person's input); checklist 31.
- [x] 7. Files downloaded by themselves. Each download logs and shows who asked; Windows' background readers are refused. Test: `dec4_retest` `background_readers_do_not_download_and_downloads_name_who_asked`. Which program caused the retest's downloads is **not known** (the retest build did not log it); checklist 32 checks it with this build.
- [x] 8. Rename right after creating left two cloud files. Tests: `synclone-provider-stub` `tests/rename_races.rs`.
- [x] 9. Uninstaller checkbox wording (NSIS; checked in the local build, checklist 28).
- [x] 10. Start at sign-in on by default for new installs. Test: `gui.rs` `autostart_entry_wanted` unit test.
- [x] 11. Leftover registrations. Tests unregister in a `Drop`; each run sweeps stale `test-*` registrations, and orphaned records when elevated. Test: `dec4_retest` `a_leftover_probe_registration_is_swept`. `test-exitprobe` and `trial` are gone from this PC; four orphaned `test-*` records need an administrator (HUMAN_TODO 4).
- [x] 12. Logging: the sign-in page opening, each download with its requester, how each rename ended, the uninstall release steps (`uninstall.log`). No passwords or tokens.
- [x] 13. Actions on Node.js 24.
- [x] 14. A folder made beside the drives showed sync arrows for 2 s. Test: `dec4_retest` `a_folder_made_in_the_synclone_folder_shows_no_status_icon`.
- [x] Also: OneDrive's locked Personal Vault failed every full check (round 2 logs). Test: `synclone-provider-stub` `tests/unlistable_folder.rs`.
- [x] README (SmartScreen, install folder, uninstall, Troubleshooting with the manual `Unregister`), `docs/MANUAL_CHECKLIST.md` items 28 to 33.
- [x] CI on PR #16 passes on all three systems, including the elevated administrator-release test (it ran, not skipped) and every step of the installer test.
- [ ] The owner's retest (HUMAN_TODO 6).

Found by CI on the PR, and fixed:
- The daemon's service tests deleted their folder before unregistering. Windows then forgets the sync root but keeps its HKLM record (an orphan only an administrator can remove; pinned down by `dec4_retest` `a_deleted_folder_leaves_an_orphan_record_and_registering_again_works`). That is where this PC's orphaned `test-*` records came from. They now unregister first.
- While such orphans were present, CI's elevated run ended the provider unit tests with an access violation in `this_users_registrations_are_listed_with_their_folders`. It does not happen without orphans and was never reproduced here (not elevated), so **the faulting call is not known**. The test prints each registration before querying Windows; if it comes back, the log names the record.
- The finding-5 test's stand-in browser could sign in before Synclone offered the page (a race in the test only). It now waits for the offer.
- `deleting_the_drive_folder_disconnects_without_touching_the_cloud` timed out once in CI (10 of 10 passed here, then passed in CI). Not explained; it now says whether the delete itself failed, if it happens again.

Known: during this session the old elevated uninstall code, run by hand, walked `C:\Users\talle\Synclone` (this repository) as if it were a Synclone folder: it removed the empty `.git\refs\tags` folder (there were no tags) and wrote `Read me - Synclone was removed.txt` in the repository root. Nothing else was lost. The new code touches only registered folders, and a test covers it.

Recorded local run (2026-12-04): the installer built locally with tauri-cli 2.13.0 and NSIS 3.13 (`Synclone_0.1.0-alpha.1_x64-setup.exe`, 26.64 MiB). The full workspace test run is in the PR.

## Current work: the first signed build (D-040)

Signing is configured (all six repository variables; OIDC works). The first signed "Windows release" run failed when Tauri signed Synclone.exe: the sign command was a string, which tauri-cli splits on bare spaces, so the quotes around the script path reached PowerShell (`Illegal characters in path`).

- [x] The sign command is written in Tauri's object form (`scripts/set-windows-sign-command.ps1`); the same arguments are used for Synclone.exe, the uninstaller (NSIS `!uninstfinalize`) and the installer. Paths with spaces work.
- [x] Every unsigned build of the workflow (pull requests touching packaging or the signing scripts) runs that exact command through Tauri with the script under a path with spaces, in check mode (nothing signed), and fails unless it ran for Synclone.exe, rclone.exe, the uninstaller and the installer.
- [x] HUMAN_TODO 8: the federated credential subject in GitHub's ID format.
- [x] The signed run then failed on Synclone.exe (`An unexpected internal error has occurred`): under Windows PowerShell 5.1, which Tauri uses, the signing metadata JSON got a byte-order mark the signing library cannot parse. Written without one now; check mode checks it; signtool's output is shown on failure (D-041). Reproduced and checked locally with the signing library under 5.1.
- [x] The next signed run signed past that and failed in the script's own check afterwards: 5.1 started from pwsh 7 could not load `Get-AuthenticodeSignature`'s module. Tauri now runs the script with pwsh; 5.1 also works (its own module path); check mode calls that command too (D-042). Reproduced and checked locally.
- [x] The next run signed every file, and "Check the signatures" failed: Tauri writes the unsigned original back to `target/release/Synclone.exe` after bundling. The check now verifies the copies inside the installer (7-Zip), with one signer (D-043).
- [x] Signed manual run on `main` (run 47177584641, commit `6964694`, 2026-12-03): "Signed with Artifact Signing." and "Built with Synclone's Google client."; "Check the signatures" passed. The installer, and the Synclone.exe, rclone.exe and uninstall.exe inside it, are signed by CN=Sean Toler and timestamped by Microsoft. Artifact `synclone-windows-installer` (kept until 2027-03-03).
- [ ] The owner's retest of the signed build (HUMAN_TODO 6), then the tag.

Recorded local run (2026-12-03): `cargo tauri build --ci --config tauri.release.conf.json` (tauri-cli 2.13.0) with the check-mode command, script in `...\sign check (spaces)\`: built; the command ran for Synclone.exe, rclone.exe, five NSIS plugin DLLs, the uninstaller (`nst70E.tmp`) and the installer; the workflow's check step passed on that log.

## Current work: what the retest of PR #9 found (D-039)

The owner retested PR #9 in the clean account, on a true first run with the Synclone folder on `D:\Synclone`. Most of it passed. The version stays `0.1.0-alpha.1`; no tag, nothing published.

- [x] 1a. Defender's `Behavior:Win32/DefenseEvasion.A!ml`. Defender's records (readable on this PC) put the detection during first-run use, 4.5 minutes after launch. The two behaviours new in PR #9 there are removed:
  - raw volume access (`\\.\D:` plus `DeviceIoControl`; now Plug and Play lookups that open no device);
  - the app killing and re-spawning its own hidden service.

  The service is also started without hidden or detached flags. Whether Defender's model still flags the build can only be seen in the retest.
- [x] 1b. The release workflow signs with Artifact Signing through GitHub OIDC (Synclone.exe, rclone.exe, the uninstaller, the installer; Microsoft timestamps). It stays unsigned until the repository variables exist. Owner steps: HUMAN_TODO 8.
- [x] 2. First-run folder: reproduced exactly (0x8007017C while the old service was still connected). The service now moves onto the chosen folder in its own process, waits for a lingering holder, falls back to the old folder with a plain reason, and the wizard offers Try again. The final path shows before Next; the hint is fixed; no pipe names or commands in windows.
- [x] 3. Pause:
  - the exact immediate upload was **not reproduced**; the whole service held every kind of change;
  - pause is now enforced at every cloud call, read fresh from the database, and a stale copy of a drive can no longer resume it;
  - found and fixed: a ReplaceFile save made while the cloud also changed lost the cloud's change on resume, with no conflict copy.
- [x] 4. New files pinned: Windows copies the pin attribute with the file. Added files now settle to ordinary downloads (or follow a kept folder).
- [x] 5. Icons needing F5: Synclone now tells Explorer (`SHChangeNotify`) after every status change.
- [x] 6. Installer: "Just for me" (the default, no administrator prompt) or "Anyone who uses this computer" (Program Files, one prompt), through Synclone's copy of Tauri's NSIS template. Per-user install and uninstall checked here; all-users needs the owner (checklist 26).
- [x] `docs/MANUAL_CHECKLIST.md`: items 6, 14, 22 and the clean-machine steps updated; items 26 (who it is installed for) and 27 (pause) added. HUMAN_TODO 6 has the new retest list, and 8 the signing setup.
- [ ] Rebuild and the owner's retest (HUMAN_TODO 6); signing once the identity validation is through (HUMAN_TODO 8).

Recorded local run (2026-12-01):
- `cargo fmt --check` and `cargo clippy --workspace --all-targets -D warnings` are clean;
- `cargo test --workspace` passes after one fix: the first run found a property-test case (below);
- CI found three more things, all fixed:
  - the folder check's WinRT list of other apps' cloud folders crashed the test process on GitHub's image; it now reads them from the registry;
  - an empty Plug and Play list buffer;
  - rclone's port race and longer filter-busy retries;
- the release installer (`cargo tauri build`, tauri-cli 2.13.0) built with the new template. A silent per-user install and uninstall worked: HKCU only, `Synclone.exe` a windowed program, the installed service started, and the uninstall left `problems: []`.

New tests from this session:

| Where | Tests |
|---|---|
| layer 3, real sync root (`pr9_retest.rs`) | 3: files added from kept or freed folders, the old service letting go of the folder, Explorer told about every status change (a Shell change listener) |
| whole service, real sync root (`synclone-daemon/tests/windows_service.rs`) | 2: a paused drive holds every change and resumes by the usual rules; choosing the folder on first run moves the running service |
| engine, stub + mock | a step that read the drive before the pause sends nothing (`engine_behaviour.rs`); a new property regression (rename, delete the new name, write the old name) |
| Windows unit | `location`: the system drive found in the device tree, USB and card device IDs |
| app | WebDriver folder step: the final path shown, a refusal in plain words |

## Before: the last fixes before the 0.1.0-alpha.1 pre-release (D-038)

The owner's 13-step retest of the fixed alpha.1 (clean Windows account, OneDrive and Drime limited to `_synclone-test`) passed at its core. These are the last fixes; nothing is published, the version stays `0.1.0-alpha.1`, and no tag exists.

- [x] Bugs 1–4 reproduced in tests that fail on the old code, then fixed: the Conflicts window deadlock, conflicts that never cleared, status icons (folders without icons, sync arrows on things in no cloud, a folder moved in waiting for the scan), and a restore made before the full poll downloading the file again. Drime's stuck arrows after a conflict were **not** reproduced; the scan now repairs in-sync marks every minute.
- [x] The owner's decisions 5–8: ordinary downloads (no automatic pin; Storage Sense still cannot free them), Quit asks first, Disconnect shows progress, the Synclone folder chosen on first run.
- [x] `docs/MANUAL_CHECKLIST.md`: items 1, 6, 10, 11, 13 updated; items 22–25 added (folder location, items in no cloud, restore on the website, Storage Sense). HUMAN_TODO 6 has the short retest list.
- [ ] Rebuild with the "Windows release" workflow and the owner's retest (HUMAN_TODO 6).

Recorded local run (2026-12-01): `cargo fmt --check` and `cargo clippy --workspace --all-targets -D warnings` clean; `cargo test --workspace` 197 passed, 0 failed; WebDriver, all four tests (`SYNCLONE_WEBDRIVER=1` with `_TRASH`, `_CONFLICTS`, `_QUIT`): pass; the new layer 3 file three times in a row: pass.

New tests from this session:

| Where | Tests |
|---|---|
| layer 3, real sync root (`alpha1_retest.rs`) | 7: ordinary downloads, downloads stay without pins (another program's dehydrate refused, also with Synclone stopped), folder icons after upload and free, items in no cloud, a folder moved in, a Drime-like conflict, the folder location moving the registration |
| engine, stub + mock | conflicts resolve (`conflict_rules.rs`, 2), restored before the full poll (`hot_and_restore.rs`, 2), a folder that arrives whole (`engine_behaviour.rs`) |
| app | WebDriver: Conflicts window (bug 1), Quit and Disconnect, the wizard's folder step; UI layer: the folder chosen on first run only |
| Windows unit | `location`: every refusal reason, and facts read from this PC |

## Before: fixing what the 0.1.0-alpha.1 clean-account trial found

The owner tested the alpha.1 installer (built by a manual run of the "Windows release" workflow, with the Google client) in a new Windows account with real OneDrive and Drime accounts. It was not fit to publish; nothing was published and no tag exists. The version stays `0.1.0-alpha.1`. Causes, fixes and the owner's new rules are in D-037.

- [x] Bugs 1–5 and 7–9 reproduced in tests, then fixed. Bug 6 half reproduced: moving between drives was refused (fixed); dropping onto an unopened cloud folder could not be reproduced (it works in the test; checklist item 19).
- [x] The owner's decisions 10–17: no automatic folder opening, settings save as they change, Disconnect keeps local files and resumes on reconnect, moving out is copying, cloud restores come back as placeholders, Free up space sticks in kept folders, a notice after deleting, the wizard comes back after sign-in.
- [x] `docs/MANUAL_CHECKLIST.md`: both item 10s rewritten (Conflicts; Start at login, which had a Save button no longer there), and items 17–21 added (reconnect keeps the folder, no console window, drag and drop, delete notice, attention).
- [ ] Rebuild with the "Windows release" workflow and the owner's retest (HUMAN_TODO 6).

Recorded local run (2026-11-29): `cargo fmt`, `cargo clippy --workspace --all-targets -D warnings` clean; `cargo test --workspace` all pass except one intermittent failure (below); WebDriver (`SYNCLONE_WEBDRIVER=1`, both tests) pass; the live Drime/OneDrive metadata probe passes.

New tests from this session:

| Where | Tests |
|---|---|
| layer 3, real sync root (`alpha1_trial.rs`) | 9: in sync after upload, rename/move/free, free with a lost in-sync mark, drop onto an unopened folder, moves between drives, moves out of Synclone, deleted conflict copy stays gone, free sticks in a kept folder, disconnect and reconnect |
| engine, stub + mock | `drime_like.rs` (4), reconnect and offline (`engine_behaviour.rs`), restores in the cloud (`hot_and_restore.rs`, 2) |
| daemon (`polling.rs`) | open folders checked during a long full poll |
| app | console windows (`no_console.rs`), reconnect keeps the folder, attention, trash empty (`ui_layer.rs`); Trash window confirmation on screen (WebDriver) |
| layer 4 live | `live_metadata_after_upload` (Drime and OneDrive, through the TestRoot guard) |

## Phase exit criteria

### Phase 0: Bootstrap ✅
- [x] CI green on all three OSes; `synclonectl --version` runs; rclone v1.76.0 fetched and checksum-verified; `core/version` ≥ 1.73.

### Phase 1: rclone client and drive management ✅
- [x] Supervised `rclone rcd`, typed client and mock, OAuth state machine, `synclonectl drive list/add/remove`, rc unreachable without credentials, §2.5 VERIFY items (D-003).

### Phase 2: State DB and remote index ✅
- [x] 100,000 items with bounded memory; diff tests; folder listing under 50 ms.

### Phase 3: Sync engine with the stub provider ✅
- [x] Every §5 rule tested; property test 10,000 cases; kill-and-restart (Unix, and now Windows); every §1.1 action through `synclonectl`.

### Phase 4: Windows provider ✅ (local run and CI)
- [x] Spike: `cloud-filter` 0.1.0 chosen over raw `windows` bindings (D-021, with what Windows actually does).
- [x] Layer 3 Windows suite passes: `crates/synclone-provider-windows/tests/cloud_files.rs`, 10 tests plus the 5 GB test. Real sync root, real rclone, real engine; user actions run from a separate PowerShell process. It covers placeholders on browse, open to download (streamed, then kept and pinned), `attrib +P/+U` on folders, uploads and edits, renames and moves, deletes into the trash queue (restore, empty), cloud changes (rules 1 and 2), open-file detection, and drive folder delete (disconnect, cloud untouched) and rename.
- [x] A 5 GB file hydrates and uploads against a `local` (alias) remote: `five_gigabyte_file_hydrates_and_uploads` with `SYNCLONE_BIG_FILE_TEST=1`. 5 GiB hydrated in 46.1 s (including MD5 of it); 5 GiB written and uploaded in 19.9 s; MD5s match both ways.
- [x] Explorer status icons: `docs/evidence/windows-explorer-status.png` (regenerate with `scripts/evidence-windows.ps1`, which renders only the Explorer window of a sandboxed demo drive).
- [x] VERIFY (§7): the Cloud Files API works on GitHub's `windows-latest`. All 10 layer 3 tests ran and passed there, with none skipped (PR CI, 2026-11-28; D-021).

### Phase 5: Tray app and wizard ✅ (local run; live sign-ins pending)
- [x] Tauri 2 app `Synclone.exe`: the tray menu of §6.1 (status line, per-drive Open folder, Refresh, Pause/Resume, Disconnect…, Add cloud storage…, Trash (N)…, Conflicts (N)…, Recent activity…, Pause all, Settings…, Quit), the wizard, and the Trash, Conflicts, Recent activity, Settings and Disconnect windows. Start at login; the daemon lifecycle (the app starts `Synclone --service` and Quit stops it). See D-026.
- [x] WebDriver tests pass for the wizard with a local provider (`crates/synclone-app/tests/webdriver.rs`, `SYNCLONE_WEBDRIVER=1`). They drive the real windows through tauri-driver 2.0.5 and msedgedriver 158.0.4370.45: wizard, then a local (alias) cloud, then the Trash window's Restore and Empty.
- [x] Trash empty and restore work end to end from the UI layer: `tests/ui_layer.rs` (`trash_restore_and_empty_from_the_ui_layer`) and the WebDriver test.
- [x] HUMAN_TODO.md has the live sign-in checklist for Google Drive, OneDrive and Drime (item 3), plus `docs/MANUAL_CHECKLIST.md`.

## Recorded local test run (2026-11-27, Windows 11 Pro 10.0.26300, rustc 1.100.1)

`cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets -- -D warnings` are clean. `cargo test --workspace` passes with no failures, plus these opt-in runs:

| Suite | Tests | Result |
|---|---|---|
| synclone-rclone unit / vs real rclone (`rcd.rs`) | 12 / 7 | pass (new: `open_read_streams_objects_with_ranges`) |
| synclone-core unit / index scale | 10 / 1 | pass |
| conflict rules | 14 | pass |
| engine behaviour | 28 | pass (new: OS hydration ×2, drive-folder-gone, rename race D-025, rename-scan race D-027) |
| property test, 10,000 cases | 1 | pass (277 s on this PC) |
| Windows provider unit / layer 3 (`cloud_files.rs`) | 2 / 11 | pass; repeated runs stable after D-025 and D-027 |
| 5 GB hydrate + upload (`SYNCLONE_BIG_FILE_TEST=1`) | 1 | pass |
| CLI end to end (incl. new Windows kill-and-restart) | 5 | pass |
| app UI layer / UI text | 5 / 4 | pass |
| app WebDriver (`SYNCLONE_WEBDRIVER=1`) | 1 | pass |

The Windows kill-and-restart test was also checked the other way round: with the job object assignment disabled, it fails ("rclone … was left running").

### Layer 4: live cloud smoke tests ✅ (local run, 2026-11-28)
- [x] Harness: `crates/synclone-provider-stub/tests/live.rs` with the `TestRoot` guard (`synclone_rclone::TestRoot`) and the alias check (D-029). Its self-test `local_alias_round_trip` passes, refusals included.
- [x] Live round trips pass on all four test aliases: two Google Drive accounts (`gdrive-test1`, `gdrive-test2`), OneDrive (`onedrive-test`) and Drime (`drime-test`). Each did upload, cloud change and placeholder, download, modify, conflict, trash, empty and cleanup, with the rest of `_synclone-test` unchanged (121 s in all; OneDrive was the slowest at about 38 s). Re-run: set `SYNCLONE_LIVE_TEST_CONFIG` to `%USERPROFILE%/.synclone-live-test/rclone.conf` and `SYNCLONE_LIVE_TEST_REMOTES=gdrive-test1,gdrive-test2,onedrive-test,drime-test`, then `cargo test -p synclone-provider-stub --test live -- --nocapture`.
- [ ] Not covered yet (D-019): Google Docs as link files, and OneDrive for Business file mutation. Both need a test that creates a Google Doc or uses a work account; the aliases are ready for that.

### Google OAuth client and trial mode (D-030)
- [x] Synclone's own Google client is baked in from `SYNCLONE_GOOGLE_CLIENT_ID` / `SYNCLONE_GOOGLE_CLIENT_SECRET` and used for new Google Drive remotes (`tests/drive_setup.rs`, `tests/oauth_client.rs`: right fields, user's own client wins, nothing without it, secret redacted, never in a tracked file).
- [x] `SYNCLONE_ONLY_REMOTES` and `scripts/trial.ps1` (a trial on the test aliases, apart from a real install).
- [ ] A real sign-in with Synclone's client (wizard, then Google Drive) during the trial.

### After the first trial (D-031 to D-033)
- [x] Hot folders: open Explorer windows and recently used folders are checked every 20–30 s, with rate-limit backoff. Tests: `tests/hot_and_restore.rs` (stub) and `folders_open_in_explorer_are_checked_often` (real Explorer window, `SYNCLONE_EXPLORER_WINDOW_TEST=1`).
- [x] Restoring a downloaded file brings it back downloaded: from the Recycle Bin when it still matches the cloud, else downloaded again (stub tests, plus the real-Windows trash test).
- [x] Layer 3 tests remove their own Recycle Bin entries; the leftovers of earlier runs were swept (40 entries, all from `target\tmp`; the owner's 4 untouched).
- UI unchanged on purpose: the owner is designing the tray menu and windows.

### One folder of a cloud (D-034) ✅ (local run)
- [x] Wizard step after sign-in: "The whole cloud" (default) or "Just one folder", with a folder browser (any depth) and a typed path. The folder becomes the drive's root; the default name is the folder's name, deduplicated.
- [x] Every rclone call for a drive passes `scope::check` (`engine::cloud::Cloud`); test `a_folder_drive_never_addresses_anything_outside_its_folder` logs every path the mock is asked about across index, download, upload, edit, rename, cloud change, pin, free and trash empty, and finds none outside the folder. `the_guard_refuses_paths_outside_the_folder_before_rclone_sees_them`.
- [x] One account, several folders, one sign-in (wizard "The account used by …", `synclonectl drive connect remote:Folder`). Overlapping folders are refused, also through aliases and local paths. Import skips overlapping remotes and the live-test aliases.
- [x] Folder renamed or deleted in the cloud: "Attention needed", drive on hold, nothing local removed, resumes when the folder is back. Disconnecting a held drive keeps downloaded files in Recovered.
- [x] `synclonectl drive add <type> --folder P`, `drive connect remote:P`, `drive folders remote:P`.
- [x] Tests: `scope` unit tests, schema 1→2 migration, 9 engine tests (`folder_drives.rs`), real rclone + local backend through the CLI (`one_folder_of_a_cloud_against_the_local_backend`), UI layer (`wizard_connects_one_folder_and_reuses_the_account`), WebDriver (picker two levels down, same account, overlap refused, typed path). Screens use the existing look; the tray gains "(attention needed)" and a Details… item.

### Phase 7 (Windows half): installer and release workflow (D-035, D-036) — built; clean-machine run pending
- [x] Version `0.1.0-alpha.1`, shown in Settings ("About").
- [x] NSIS installer, per-user, no admin rights (VERIFY: the Cloud Files API needs none, D-035). It bundles the pinned rclone and its license, Synclone's licenses, `THIRD-PARTY-NOTICES.md` and a generated `THIRD-PARTY-LICENSES.txt` (307 crates, `scripts/third-party-licenses.py`). WebView2 is installed by the embedded bootstrapper if missing.
- [x] Distribution builds (`SYNCLONE_DISTRIBUTION=1`) ignore every dev/test/trial override, use only the bundled rclone, never import the live-test aliases, and show Google Drive as unavailable when built without the client secrets (test `without_a_google_client_a_distribution_build_refuses_google_drive_plainly`).
- [x] First run with no rclone config (not even its folder) and no Synclone data (`first_run_without_an_rclone_config_or_synclone_data`).
- [x] Uninstall: `Synclone --uninstall` from an NSIS hook (not on updates). It stops the service, keeps every file with content as an ordinary file, removes cloud-only placeholders, unregisters the sync root, deletes state except Recovered, and keeps the rclone config. It never starts rclone. Layer 3 test on a real sync root, plus an end-to-end test of the binary without rclone.
- [x] Release workflow: a `v*` tag builds on `windows-latest`, checks the tag against the version, attaches the installer and its SHA-256, and creates a **draft pre-release**. Pull requests touching packaging build the installer as an artifact. Google secrets are passed only to the build step.
- [x] README for users (install, SmartScreen, Google's unverified-app screen, start with one test folder, deletes and Trash, uninstall, reporting problems); clean-machine checklist in `docs/MANUAL_CHECKLIST.md`; owner steps in HUMAN_TODO 5 and 6.
- [x] Recorded local run (2026-11-28) of the real installer, against a test sync root, config and cloud under `target\tmp`:
  - install without a UAC prompt, from a non-elevated shell, with the files in place and an HKCU uninstall entry for 0.1.0-alpha.1;
  - the installed service started the bundled rclone, registered its sync root and downloaded a file;
  - a silent uninstall stopped it, removed the program files and the entry, and unregistered the sync root;
  - the downloaded file, Recovered and the rclone config were kept, and the cloud folder was unchanged.

  The first run found a timing bug (the release ran while the stopped service still held the folder). It now retries, and the second run was clean.
- [ ] Clean-machine install by a person, following only the README (HUMAN_TODO 6). Not possible from here: this PC has Rust, rclone and the owner's data.
- [ ] Start at login from the installed copy is in the checklist; not automated (needs the tray window).

## Next
1. Human: rebuild 0.1.0-alpha.1 with the "Windows release" workflow (manual run, no tag) and retest in a new account with the short list in HUMAN_TODO 6. If anything is still wrong, export the logs (HUMAN_TODO 7). Set up signing when the identity validation is approved (HUMAN_TODO 8).
2. Fix whatever the retest finds; then the tag and the draft release.
3. Phase 6 on the MacBook (not before the owner says so): spikes (App Group socket from a sandboxed extension; `.appex` in the Tauri bundle), then the File Provider shim. The tray app's code is cross-platform Tauri already. The daemon picks the stub provider on macOS until the native one exists (`SYNCLONE_PROVIDER`).

## Known gaps / failures
- **Being fixed (D-088, branch `clash-name-shown`; bug list, owner, 15 Dec): a name Windows does not allow, on OneDrive.** The cause: a cloud item whose "can't sync" reason went while the cloud file stayed the same got no placeholder. A cloud file with `:` in its name on the test OneDrive (`_synclone-test/rename-state/report:final.txt`) was not in the Arborclone folder at all while the status said "Up to date", and whether such files are listed as not synced changed over time on the same machine state (both Drime's and OneDrive's at 11:46, none at 11:50, OneDrive's at 17:54, none after 17:55; details under the leftover files of 15 Dec above). The tray check's first try at "Attention needed" with such a file on Drime also stayed "Up to date" for 5 minutes (run `20261215-210321`).
- **For the bug list, not being worked on yet (owner, 15 Dec): `large_file_answers` on timing in CI.** `arborclone-daemon` `the_service_answers_while_a_large_file_is_read_for_its_digest` failed once: #59's push run on eda6f87, windows-latest, 15 Dec: "the service took up to 2.3444681s to answer (asked 107 times, not reached 0 times)". The pull_request run on the same commit passed it, and so did the re-run. Not loosened. Each time it happens is noted here:
  - 15 Dec, #59 push run 49715716189 (windows-latest): 2.34 s; re-run passed.
- **CI, seen once (13 Dec, #49):** `index_100k_items_with_bounded_memory_and_fast_listing` failed on a macOS runner: the top folder of 100,000 items listed from the database in 152 ms (limit 50 ms). The re-run passed (10 to 17 ms). Unrelated to #49; watched.
- **Seen once, watched:** `files_of_a_deleted_folder_are_in_the_recycle_bin_and_cloud_only_entries_are_just_removed` failed once in a full local run on 12 Dec: the test's own removal of its stand-in cloud folder got "file in use" (os error 32). It passed 5 times alone and in the next full runs. If it shows again, find what holds the file.
- **Drime times (D-073):** a file that comes to this PC from Drime, or comes back after its drive is added again, shows Drime's time for its last upload, rename or move. Fixed once Synclone bundles an rclone release that includes rclone #10116 (D-077).
- **For the bug list (D-069): Explorer's copy dialog doesn't move during a download with the installed app**, although it does with Synclone's test harness and with Microsoft's OneDrive app (both Full hydration). Something differs between the harness and the installed app. When this is fixed, check 12 goes back to requiring the dialog to move during the download.
- **Drime asked the kit to slow down once in the 12 Dec round** (run `20261212-142716`, one-folder pass: "the kit told to slow down 1"; Synclone itself was not). The first such answer to the kit in the rounds so far. Future reports keep showing these counts per service, for Synclone and for the kit apart.
- **Not reproduced (D-039):** the paused Drime upload of the PR #9 retest. Pause is now enforced at every cloud call; checklist item 27 covers it.
- **CI flake, open (D-039):** on some GitHub Windows runners, the first sync root registration of the job, on the ReFS Dev Drive, is refused for over a minute with 0x801F000F ("do not attach the filter to the volume at this time"). The two whole-service tests then fail; a re-run of the same commit passed everything. The service retries this for about 15 s and the test waits up to a minute. Not skipped: a skip was refused as weakening a test. If it keeps happening, the cause to look for is on the runner (Dev Drive filter policy), or a test that leaves the filter busy.
- Defender (D-039): the triggers new in PR #9 are removed, but whether its machine-learning model still flags the build can only be seen on a real run; signing should add reputation.
- An all-users install (D-039) is not tested here (it needs a UAC prompt; checklist item 26). Uninstalling an all-users copy releases only the uninstalling user's folder.
- USB hard disks are refused through the device tree; not checked with a real one here (none attached).
- `crates/synclone-app/windows/installer.nsi` is a copy of tauri-bundler 2.11.0's template: when tauri-cli is updated, it must be updated too.
- **Not reproduced:** Drime's file and conflict copy staying on sync arrows after the conflict test (retest bug 3). The Drime-like test ends in sync; the scan's repair (every minute) is the safety net. Checklist item 10.9 covers it.
- The Conflicts window's tray path is not driven by a test (WebDriver cannot click the tray); it now goes through the same off-main-thread code as "Open Conflicts", which is tested.
- Moving the Synclone folder after a cloud is added is not built (owner: not this session); choosing it on first run is. A reinstall that imports sign-ins from the rclone config skips the first-run step, since clouds then exist.
- Storage Sense: the remaining risk is in D-038 (another program setting "Free up space" on files; a future Windows changing its rules).
- **Intermittent, open:** `renames_and_moves_apply_in_the_cloud` (layer 3) failed once in the full local run of 29 Nov, while a WebDriver build ran alongside: the Trash was not empty after the in-drive moves. Its message was not kept, and 17 reruns (alone, with the whole suite in parallel, and under CPU load) all passed. Not fixed, since the cause is not known; if CI or a later run catches it, the panic message lists the trash and activity. **Again on 19 Dec** (UI batch 2, full local run, line 224: the Trash not empty); its message was cut by the summary filter of that run, so the trash and activity were again not kept; three reruns alone passed.
- Moving something from a cloud drive to **another disk** is a copy plus a delete to Windows, so its delete goes to Synclone's Trash (nothing is deleted from the cloud; Restore brings it back). Moves on the same disk keep the cloud original as the owner asked (D-037).
- Bug 6a (dropping onto an unopened cloud folder) could not be reproduced; checklist item 19 covers it.
- Bug 7: the starvation of open-folder checks by long full polls is fixed and tested; without the trial's logs it is not proven to be the only cause.
- The delete notice needs the installed copy (Windows shows notifications only for an app with a Start menu entry); it is a checklist item, not automated.
- Disconnecting no longer uses the Recovered folder (D-037 item 12); Recovered is still used by uninstall and by trash restores that could not put a file back.
- CI on the PR found two more property-test cases (fresh random seeds each run). The Windows one was a test-model bug: a poll between a placeholder rename and an overwrite of the new name made the model forget what the placeholder stood for. The macOS one was an engine bug. When a pending local move was dropped because the cloud renamed the same file (rule 11), and the local file could not follow, nothing queued it, so it never uploaded. `relocate_local` now queues what it leaves behind. Both cases are now in `REGRESSIONS`. Pull requests run fixed seeds; random seeds run nightly and file an issue (D-028).
- When a layer 3 test process dies before unregistering, its sync root can be left as a stale HKLM registry key that WinRT no longer lists, so the harness sweep cannot remove it (two exist now; HUMAN_TODO 4). A test-only issue; the app's own registration is stable.
- A file opened while its parent folder is renamed, before the engine applies the cloud rename, fails to download with "try again" (FETCH_DATA reads from the new path). It works once the rename syncs, about 3 s later (D-022).
- Desktop notifications for conflicts are not built; the tray shows "Attention needed" and Conflicts (N) (D-026).
- Settings: diagnostics export (Phase 8), hiding imported drives, and moving the Synclone folder after setup are not built yet; ignore-list changes apply after a restart.
- macOS has no equivalent of `PR_SET_PDEATHSIG` or a job object yet (Phase 6).
- Google Docs handling (§4.7) still needs a live Drive account (D-019).
- Recursive fast-list for ListR backends is not implemented (D-016).

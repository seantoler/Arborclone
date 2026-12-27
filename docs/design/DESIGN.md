# Arborclone — DESIGN.md

The design rules for Arborclone's interface: the tray panel, the Settings window, the setup wizard, dialogs, icons and notifications. Written 11 Dec 2026 from the design pass in Doop (canvas "Arborclone", https://doop.design/c/pWLvnNwiWy). Where this file and a mockup disagree, this file wins; where it is silent, follow the approved frames.

Name: **Arborclone** (renamed from Synclone, 11 Dec 2026). If rclone's author objects to the name, the fallback is **Arborsync**; the design does not change either way. Docs and the GitHub front page carry: "Arborclone is built on rclone and is not affiliated with or endorsed by the rclone project." (Chosen by Sean on 12 Dec 2026 over a trademark-ownership line, since rclone is not a registered US trademark.)

---

## 1. What it is and who it is for

An odrive-style sync client: every cloud drive appears as a folder inside one Arborclone folder, files show up as cloud-only placeholders and download when opened, changes upload by themselves, and nothing is deleted from a cloud until the person empties Arborclone's Trash. Built on rclone.

People it is designed for, in order:
1. The owner, who uses it daily with several clouds (Drime first).
2. A non-technical friend on Windows who uploads large audiobook files monthly. Every screen must make sense to him without help.
3. New users who find it on GitHub.

## 2. Principles

- **Calm utility.** It runs in the background. It speaks when something needs the person, and otherwise stays quiet and small.
- **Nature-inspired, never childish.** An arbor holding many climbing plants is the metaphor: one frame, many clouds. Ivy, vines and soft organic shapes, used sparingly and with intent. No mascots, no puns in functional text.
- **At home on the platform.** Windows 11 sizes and behaviours on Windows, macOS sizes and behaviours on the Mac; the brand (colour, type, leaf corner, illustrations) is shared.
- **Plain words.** Say what happened and what it means for the person's files. Always say when nothing has been deleted from the cloud.
- **Distinct from Drime.** Layout ideas are borrowed from Drime's desktop app; its look is not (see "Never do").

## 3. Wording

- Default interface: "cloud storage", "cloud drive", "cloud". rclone terms ("remote", "backend", "mount", "VFS", "hash") only in Settings › Advanced, logs, docs and the command line.
- Call people trying the app "new users", never "strangers".
- Sentence case everywhere ("Add cloud storage", not "Add Cloud Storage").
- **American English in everything the app shows** ("Licenses and credits", "color", "canceled"); Sean, 19 Dec 2026.
- No "Changes are saved as you make them." line in Settings; switches and lists that apply at once imply it (Sean, 19 Dec 2026).
- Buttons start with a verb and name the result: "Delete from the cloud", "Open folder", "Sign in again". Avoid "OK" and "Yes".
- Reassure on anything that sounds destructive: "Nothing is deleted from OneDrive."
- Dialog pattern: a question as the title ("Disconnect OneDrive · Studio?"), one or two sentences on what will happen and what will not, then the buttons. Cancel is always present.
- Name drives the way the person named them; a one-folder drive shows as "Service · Folder" (for example "OneDrive · Studio").
- Times are relative when recent ("3 min ago"), dates otherwise. Sizes in KB, MB, GB with one decimal under 10.
- "Arborclone's Trash" for the app's own trash, "the Recycle Bin" for Windows'. Open question for macOS, where Finder's bin is also called Trash (section 18).

## 4. Colour

Tokens (Doop canvas tokens; the implementation should mirror the names as CSS custom properties).

| Token | Light | Dark (Spruce) | Use |
|---|---|---|---|
| --color-ground | #F7F6F2 Parchment | #1D2828 | Window and panel background |
| --color-surface | #FFFFFF | #263232 | Cards, grouped rows, fields |
| --color-surface-raised | #ECEEE8 | #303E3E | Hover rows, secondary buttons, chips |
| --color-line | #DADDD6 | #3D4C4B | Hairlines and borders |
| --color-ink | #001F1F Forest Ink | #F4F5F3 | Primary text |
| --color-ink-muted | #5C7070 | #A2B1AF | Secondary text, idle icons |
| --color-accent | #2A4E1C Deep Forest | #B9F4CE Meadow | Main button, selected tab, links, vine |
| --color-accent-ink | #FFFFFF | #12201C | Text on the accent |
| --color-accent-soft | #CDFACE | #274236 | Selected sidebar item, selected rows |

15 Dec 2026: a greener Spruce (toward the logo tile) was tried and rejected by Sean; Spruce stays as above. The logo's forest green is for the logo only, not window backgrounds. **17 Dec 2026: Meadow #B9F4CE and accent-soft #274236 are final** (Sean). **Orange (#E58944) appears only in the logo and brand artwork, never in buttons, links or other controls.**

Status colours (section 10): ok #1F7A45 / #5FD68F; info #1F5FBF / #7DB7FF; warn #A36A14 / #EDBE62; danger #B3261E / #FF8A7A.

File-type chips: audio #652EA3 / #C7ABF2; pictures #0B7A75 / #6FDCCF; documents #A36A14 / #EDBE62; video #7A2251 / #F2A0C6; other uses surface-raised and ink-muted. Chips use the colour at 16 % over the background with the colour as text.

Rules: one accent. Dark is the lead theme; light follows; "Match Windows" by default. Palette origin: GradientDeck's Lattice style (Parchment, Forest Ink, Deep Forest, Meadow), with Spruce as the dark ground.

## 5. Type

- **Body and controls:** Figtree (free, Google Fonts), fallback Segoe UI Variable, Segoe UI, system-ui. Bundle Figtree with the app; do not load it from the web.
- **Display:** Besley 600, only for window titles, section titles, wizard step titles and the wordmark. Never for body text, buttons or labels.

| Token | Size | Use |
|---|---|---|
| --text-xs | 11 px | Labels under the step bar, captions, badges |
| --text-sm | 12.5 px | Hints, meta lines, helper text |
| --text-base | 14 px | Body, buttons, rows |
| --text-lg | 16 px | Section titles, the wordmark |
| --text-xl | 20 px | Window titles |
| --text-2xl | 26 px | Wizard step titles |

Weights: 400 body, 500 rows, 600 titles and buttons, 700 only for small emphasis.

## 6. Spacing and sizes

4 px grid: --spacing-1 4, -2 8, -3 12, -4 16, -5 20, -6 24. Tight inside a group (4–8), generous between groups (16–24).

- Control height --spacing-control: **32 px on Windows**, 28 px on macOS.
- Icon buttons 32 × 32 with an 18 px icon.
- Tray panel: **a fixed 400 × 640 px in every screen and state** (Sean, 18 Dec 2026; Drime's panel measures about 435 × 647). Top bar, tabs and footer are pinned; the list and the Needs attention page scroll between them; the not-set-up card is centred. Only when the screen's work area is shorter than 656 px is the panel as tall as fits.
- **Settings window: opens at 780 × 640 and never changes size by itself** (Sean, 19 Dec 2026). Sidebar 200 px, pinned. Each section scrolls inside the right-hand area when it is taller than the window (the drive page and Licenses and credits do today), with the panel's 32 px fade at the bottom while more is below, a top fade once scrolled, and Windows' thin scrollbar. The person may resize it (minimum 640 × 480); it remembers the size.
- **Wizard window: a fixed 720 × 640 on every step**, not resizable. Step bar pinned at the top, Back and the main button pinned at the bottom, the step's content between them; every current step fits without scrolling, and a longer one would scroll in the middle with the same fades. Inside Settings the wizard uses the Settings window's size, with the same pinned step bar and buttons.
- 640 px is the one height of all three surfaces (panel 400 × 640, wizard 720 × 640, Settings 780 × 640).
- Dialogs: 440–520 px wide.

## 7. Shape

| Token | Windows | macOS | Use |
|---|---|---|---|
| --radius-sm | 4 px | 5 px | Chips, tooltips |
| --radius-md | 6 px | 8 px (capsule for large buttons) | Buttons, fields, rows |
| --radius-lg | 8 px | 12 px, concentric with the window | Cards, panel, dialogs |
| --radius-full | 999 px | same | Dots, toggles, badges |
| --radius-leaf | 16 4 16 4 | same | Signature shape (below) |

**The leaf corner** (two opposite corners round, two nearly square) is Arborclone's one signature shape. Use it only on: the selected sidebar item, file-type chips, the selected choice card, logo tiles and badges, notice icons, and tooltips (smaller, 2 11 2 11; section 12). Never on ordinary buttons, fields or cards.

Fields have a slightly darker bottom border (ink-muted), as WinUI draws text boxes.

## 8. Elevation and materials

- Cards: 1 px line border, no shadow.
- Tray panel (Windows): 8 px corners, 1 px border, shadow 0 8 32 at 45 % black plus 0 2 8 at 25 %. **Dark: the ground is opaque #1D2828** (18 Dec 2026, PR #64: at 92 % over a light backdrop it came out lighter than the open drive's card, reversing the layers). Light keeps about 92 % opacity over Windows acrylic, since its card is white. No title bar. Opens above the clock; closes when focus leaves it.
- Settings and wizard windows (Windows): standard title bar; try Mica as the backdrop behind the ground colour.
- macOS: the panel drops down from the menu bar; use window vibrancy as an approximation of Liquid Glass. Native AppKit controls would get real glass; the web-drawn interface cannot.
- Tooltips: the menus' box in the leaf shape, no pointer (Sean, 25 Dec 2026; section 12). The inverted white one with an arrow is retired.

## 9. Icons and artwork

- Interface icons: line icons in a 24 px box, drawn at 18 px, 1.8 px stroke, round caps and joins, currentColor. Idle in ink-muted, ink on hover.
- Cloud services always show their real logo (Drime, OneDrive, Google Drive, Dropbox, pCloud…), never a generic cloud.
- **Tray icon (Windows), chosen by Sean 15 Dec 2026:** the finished logo without its tile, in its own colours (orange arbor #E58944, teal stem #2DC0AF, leaf gradient #2ABDAF to #63E87D, dark-green veins). One icon for light and dark taskbars. Every size keeps the three rafters, beam, post, brace, leaf, veins and stem. Eight sizes: 16, 20, 24, 28, 32, 40, 48, 64 px (28 px added 16 Dec for 175 % scaling). **The logo itself is the master at every size** (15 Dec; Sean asked that the icons echo the full-size logo, after an interim version based on a hand-fitted 32 px drawing put the veins on the wrong side of the stem). Rule: the arbor's straight parts (rafters, beam, post) are placed on whole pixels; everything under the beam and right of the post (brace, leaf, veins, stem) is the logo's own shape scaled to fit that space, so the stem meets the leaf's lower-left corner and the midrib starts at the stem's lower edge, as in the logo. From 32 px up the scaling is even (within 0.2 %) and the leaf and stem cover 96–99 % of the same area as the logo; 48 and 64 px also carry the post-cap shadow. Rafters and beam ends are slanted from 32 px up and stepped in whole pixels at 16–24 px. Small-size aids, 16–24 px only: a thin midrib on a whole-pixel diagonal, a slightly thickened stem, and at 16 and 20 px the leaf starts 0.4–0.5 px lower to keep its gap under the beam (the beam sits lower than in the logo there). At 16 px the space under the beam is short, so the leaf is about 18 % flatter than the logo's. The post touches the beam at 16 and 20 px (a 1–2 px gap from 24 px up). Masters: `arborclone-tray-<state>-<size>.svg` and `.png`. This replaces the earlier one-colour ivy-leaf tray icon.
- **Tray .ico files (15 Dec 2026):** `arborclone-tray-<state>.ico`, one per state, each holding 16, 20, 24, 32, 40, 48 and 64 px (100 % to 400 % scaling). **The app must show the size that matches the tray's icon size for the current scaling and never let one size be scaled into another:** Tauri's `Image::from_bytes` decodes only the largest entry of an .ico, so use the per-size PNGs (or load the .ico at an explicit size).
- **Tray status marks (drawn and approved by Sean 15 Dec 2026; amber also covers problems, his decision):** a round mark in the bottom-right corner with a clear (transparent) ring around it, so it works on dark and light taskbars. Up to date: no mark. Syncing: blue #2B7FE3 with a white broken ring (16, 20 and 24 px); at 32 px the ring becomes two turning arrows with arrowheads. Paused: grey #7C8589 with two white bars. Needs attention: amber #F2B233 with a dark "!" (#2A1E00). Not set up yet: the whole icon in grey #8E979B, no mark. One rule for every size (set 15 Dec after Sean noticed the marks did not scale evenly): the mark is 44–46 % of the icon's width (7 px on the 16 px icon, 9 on 20, 11 on 24, 12 on 28, 14 on 32, 18 on 40, 21 on 48, 28 on 64), flush with the bottom-right corner; the clear ring is 4.5 % of the icon, never under 1 px; pause is two bars about 1:3 with a gap about one bar wide, together about 44 % of the mark; the "!" is about one seventh of the mark wide and 56–64 % of it tall with a square dot; all straight edges sit on whole pixels. Two exceptions forced by the pixel grid: at 20 px the pause bars are 1 x 5 px (thinner than the rule), and at 16 px the "!" is 5 of 7 px tall. Files: `arborclone-tray-<state>-<size>.svg/.png`, states `uptodate`, `syncing`, `paused`, `attention`, `notsetup`. There is no separate red mark; problems show as needs attention.
- **Menu bar icon (macOS):** a template image tinted by the system, single colour; still to be drawn from the same logo.
- **App icon (15 Dec 2026, replaces the placeholder concepts):** Sean's logo on its dark green tile (#103725, corner radius 20.7 % of the width): orange arbor corner, teal-to-green leaf. One `arborclone.ico` with 18 sizes: 16, 20, 24, 28, 30, 32, 36, 40, 48, 56, 60, 64, 72, 80, 84, 96, 128 and 256 px (30, 36, 60, 72, 80 added 16 Dec for 125 % and 150 % scaling; 28, 56, 84 for 175 %), plus PNGs up to 1024 px. Measured in the test machine (PR #62): Explorer and Start's pinned icon use the drawn size exactly; the Windows 11 taskbar button scales its own picture at every scaling but 200 %, so 30 and 36 px (and 42) cannot help there; nothing was seen using 80 px. Every size is its own drawing by the same rule as the tray icon (straight parts on whole pixels, the rest the logo's own shapes). From 64 px up the arbor and leaf fill 77 % of the tile, as in the logo; below that they use the nearest pixel-fitted drawing (75–88 % of the tile; largest share at 16 px, where it matters most). Never regenerate the set from one large picture. Used for the app's windows, taskbar button, .exe, installer, Start menu and the Arborclone folder in Explorer. Known limit: on a dark taskbar or dark Explorer the tile's edge is hard to see; the arbor and leaf carry the icon there.
- **The leaf (17 Dec 2026, replaces the ivy):** the logo's plain leaf is the one leaf of the interface: status (not set up = outlined leaf), wizard step bar, All set arbor, canopy corners, empty states. In the UI it is a line icon in currentColor (Doop component `Leaf`, look outline or filled), never the logo's gradient. Filled = done, outline = in progress or not set up; a closed bud for later steps is still to be drawn. **The All set arbor uses 3–4 variants of the same leaf** (different turn, size, curl and vein count) so it doesn't look like one shape repeated; these are drawn as full vectors in VectorCraft from the logo's leaf, saved as .vectorcraft and SVG in `D:\Documents\Arborclone logo\leaves\`, each with a line-icon version, when batch 2 is designed.
- **Logo mark in the interface:** the logo without its tile, in its own colours, beside the Besley wordmark (Doop component `Wordmark`): tray panel top bar, About. Never recoloured for light or dark.
- **The arbor:** pergola top, arched beam with keystone, two posts, rounded line work in surface and ink-muted, leaves in accent.
- **Cloud service logo tiles (17 Dec 2026):** real logos at launch for Drime, OneDrive, Google Drive, Dropbox, Box, pCloud, MEGA, Proton Drive, Koofr, Amazon S3 and Backblaze B2. Services with no brand of their own (WebDAV, S3-compatible providers that aren't Amazon, anything else) get a neutral tile with the service's first letter. Logos are bundled with the app, never loaded from the web. Each logo's source URL and the service's brand-guideline link are recorded in one manifest; **a weekly scheduled GitHub check** fetches each source, compares it with the bundled copy's hash and opens (or updates) one issue per changed logo. Nothing is replaced automatically.
- **App icon on dark backgrounds:** left as is, no lighter edge (Sean, 17 Dec 2026).

## 10. Status

Five colours, used for dots, badges and marks. Do not add more.

| Colour | Meaning | Examples |
|---|---|---|
| Green (ok) | Up to date | "Up to date", synced files |
| Blue (info) | Syncing | Uploading ↑, downloading ↓, checking for changes |
| Amber (warn) | Needs the person | Conflict, a file that cannot sync, sign in again |
| Red (danger) | A problem Arborclone stopped on; delete-from-cloud buttons | "Could not upload…" |
| Grey (ink-muted) | Paused (solid dot); disconnected (hollow dot); not set up (the logo's leaf in outline) | |

The overall status lives in the tray panel's footer ("Syncing 2 items", "Up to date", "Paused", "Not set up yet") — never a toast that needs dismissing. "Up to date" must never show before setup is finished.

## 11. Components

Defined on the Doop canvas (Components page). Screens are composed from these; anything reused is added here, not redrawn.

| Component | Use |
|---|---|
| WindowBar | Title bar of every window |
| Button (primary, secondary, ghost, danger) | One primary per window; danger only for delete-from-cloud and Remove |
| IconButton | 32 px icon buttons in the panel's top bar and rows; always with a tooltip |
| Tooltip | Hover label for icon buttons, files and drives, with an optional quieter second line |
| BellButton | Opens Needs attention; badge shows the count |
| SearchField | Top of the tray panel |
| Tab | The panel's three views (Cloud drives, All activity, Trash) |
| DriveLine | One drive in the tray panel; opens to show its recent files |
| DriveRow | One drive in Settings › Cloud storage |
| FileRow | One file in activity lists: type chip, name, what happened, state mark |
| ProgressBar | Thin bar for work of a known size (moving the folder), always beside the figures in words; same look as the storage-used bar (24 Dec 2026) |
| StatusBadge | Dot plus short status phrase |
| NoticeRow | One item on Needs attention, with actions and a dismiss X |
| NavItem | Settings sidebar sections |
| SettingRow | One setting: title, hint, control on the right |
| Toggle, Field | On/off and choice controls in settings rows |
| LeafSteps | Wizard step bar (19 Dec 2026, replaces VineSteps and its ivy): a thin vine with the logo's plain leaf at each step, one accent colour. Done = filled leaf, current = outlined leaf with a bold label, later = small closed bud. Five steps on first run, four (no Folder) when adding a drive later. Not shown on All set |
| ServiceTile | One popular cloud service on the wizard's Cloud step: real logo on a small leaf-cornered tile plus its name; hover lifts it and sprouts a leaf; chosen fills the leaf |
| ServiceOption | One row in the Cloud step's search list: logo (or lettered tile) and name |
| Dialog | A question before something the person might not want: Besley title, one or two sentences, buttons. A small size fits inside the tray panel |
| ChoiceCard | Big either/or choices in the wizard |
| FolderRow | Cloud folder browser in the wizard |
| Wordmark | Logo mark plus name in Besley |
| Leaf | The logo's plain leaf as a line icon (outline or filled) |
| Menu, MenuItem | Small drop-down menu (the panel's More button) |
| LogoLeaf | The logo's own leaf as artwork (gradient, veins, stem) for first-run and empty states, 48 px and up |

NoticeRow kinds: problem (red), conflict (amber), action (amber; sign in again and similar), info (grey). FileRow kinds include folder; FileRow state cloud marks a cloud-only item; state attention (amber triangle, 24 Dec 2026) marks a file the person should close or look at, while problem stays red. SearchField has a filled state with a clear button.

Focus: every interactive component shows a 2 px ink outline, 2 px outside the control, on keyboard focus.

## 12. Layouts

**Tray panel, changed 19 Dec 2026 (Sean): Trash is a third tab.** Tabs are Cloud drives, All activity and **Trash · N** (plain "Trash" when empty). The Trash tab lists what is waiting (file, when deleted, size, drive) with a restore and a delete icon per item (25 Dec 2026, see Trash rows below), Restore all and Empty Trash… (danger, asks first), and has an empty state. **The top bar's Trash button is gone, leaving five buttons** (Add cloud storage, Open folder, bell, gear, More). Settings has no Trash section; its one setting, "Empty the Trash by itself" (Never by default), is in General, so **the Settings sidebar has six sections**: General, Cloud storage, Network, Notifications, Advanced, About. Where the numbered points below still mention a Trash button or seven sections, this paragraph wins. Appearance in General reads "Light, dark, or system. System follows Windows." with the choices Light, Dark, System. Notifications has a Sound setting (Arborclone chime, Windows sound, None); the chime is still to be made.

**Scrolling lists in the panel (19 Dec 2026):** the footer never covers content: the list ends above it and scrolls all the way. When there is more below, the last 32 px of the list fade into the panel's background; the fade goes away at the end of the list, and the same fade appears at the top once the list has been scrolled. Windows' thin scrollbar shows on hover as usual.

**Tray panel** (replaces the old tray menu entirely):
1. Top bar: logo mark and wordmark (Besley), then five icon buttons — Add cloud storage, Open Arborclone folder, the bell (Needs attention), **Settings (a gear; opens Settings directly, at Cloud storage)** and **More (three dots; a small menu with Help and feedback and Quit Arborclone…, Quit asks first)**. Sean chose the gear over the sliders icon and the separate More button on 17 Dec 2026. The buttons and the wordmark fit at 368 px. A right-click on the tray icon gives a short native menu: Open Arborclone (opens the panel), Open Arborclone folder, Pause all / Resume all, Settings, Quit Arborclone (Sean, 17 Dec 2026).
2. Search ("Search your files"): **file and folder names on every drive, cloud-only items included, never file contents** (17 Dec 2026). Results are grouped Folders, then Files; each shows where it is and whether it is on this computer or cloud only (a grey cloud mark); clicking a result shows it in its folder in Explorer. No helper sentences above or below the results (Sean found them confusing). Search needs a new service call, so the field is left out of the panel until the service batch.
3. Three tabs (Trash is the third, see above): **Cloud drives** (one DriveLine per drive; several can be open; an open drive shows Open folder, Open on the web, ••• and its three latest files, then "Show all … activity") and **All activity** (In progress, Today, Yesterday…; filters "All drives" and "All types").
4. Footer: overall status on the left, "Pause all" / "Resume all" on the right.
5. Needs attention is a page inside the panel (back arrow, "Dismiss all"), one NoticeRow per item. Conflicts live here; there is no separate Conflicts window.
6. Not set up yet: the panel shows one card (**the logo's own leaf as artwork**: gradient, veins and stem, Doop component `LogoLeaf`, about 96 px wide; "Add your first cloud", where files will appear, Add cloud storage) and the footer says "Not set up yet" with the small outlined leaf; no Pause all, no bell badge.
7. **A drive says "Needs attention" whenever it has an open Needs attention item** (conflicts included), until the item is dismissed or resolved (Sean, 17 Dec 2026, erring on the side of caution).
8. **Footer rule:** the footer shows activity ("Syncing 2 items", "Paused"); the bell and the tray icon show attention. When nothing is syncing and items are open, the footer says "Needs attention" in amber, never "Up to date" (Sean agreed, 17 Dec 2026).
9. Crispness: in the app, the top bar's logo mark uses the pixel-fitted tray drawing nearest its size for the current scaling, not the vector logo scaled down. Artwork such as LogoLeaf is vector.

**Settings window:** left sidebar — General, Cloud storage, Network, Notifications, Advanced, About (six sections; no Trash section) — and the version at the bottom. Settings save as they change, with no line saying so. Each drive in Cloud storage opens its own page: header (logo tile, name, status, "checked 2 minutes ago"), Open folder / Open on the web / Pause syncing, then "What it syncs" (cloud folder, folder on this computer with Rename…, account with Sign in again, storage used), "Changes" (check interval, how changes are found), "Stop syncing" (Disconnect…, Remove…), and a link to Advanced.

**Setup wizard:** LeafSteps across the top — Folder (first run only), Cloud, Sign in, What to sync, Name — then a Besley title, one-line lead, content, and the action row (Back or Cancel on the left, the main button on the right; nothing else). A faint canopy of leaves sits in the top-right corner of the steps, as on the frames, but not on the All set screen, where the arbor is the only artwork. The wizard opens inside the Settings window when adding a drive later; Cancel asks "Discard changes?".
- **Folder step default (17 Dec 2026):** `C:\Users\<name>\Arborclone`, with Change…; never inside Documents. Existing installs keep their folder.
- **Drime's Sign in step (17 Dec 2026):** guided paste, since Drime uses a token. Three short numbered steps, a button that opens Drime's token page in the browser, then a hidden field "Paste your Drime token" with Show; the token is checked before Next.

**All set (redrawn 19 Dec 2026 in the logo's style; Sean liked draft 2 and its height):** a front view of a small standing arbor built from the logo's own shapes: seven rafters, the beam, two posts with the darker cap, and the logo's curved brace mirrored into an arch, all in the logo's orange. A teal vine, thick at the ground and tapering, winds three times round the left post (passing behind and in front), runs along the top of the beam, and comes down inside the right post, ending in a small curl. Leaves use the logo's gradient and veins in **four variants** (A the logo's leaf; B longer, slimmer, curled; C shorter and broader, mirrored; D a small young leaf), each on a curved, tapered stem; one leaf per drive. The newest drive's leaf is the last one on the right-hand strand, with a badge beside it (logo tile, folder name, service). "All set" (Besley) and the drive count sit inside the arch. Below: one line saying what is now a folder in Arborclone, the reassurance line, then Add another (left), Close and Open folder (right; Open folder is the main button). No step bar on this screen. Masters: `D:\\Documents\\Arborclone logo\\arbor\\` (SVG, .vectorcraft, the script `arbor3.py` that draws it, which needs `arbor2.py` beside it) and `…\\leaves\\` (each variant as artwork and as a line icon). The vine starts hidden behind the left post near the ground and wraps round into view (Sean, 19 Dec). **How the vine grows with the number of drives (drawn for 1, 8 and 20; approved by Sean 19 Dec with the All set frames; since 22 Dec there is a drawing for every count from 1 to 24, made with `arbor/arbor4.py`, and the app shows the one for the exact number, 24 for more; `arbor/badge.json` has the badge's place in each):** 1–3 drives: a short vine on the left post only, longer with each drive (one drive: a bare arbor with one young vine and its first leaf). 4–8: the vine reaches the beam, runs along it, and by 8 comes down inside the right post. 9–16: a second vine climbs the right post (also starting hidden behind it) and runs back along the beam; the newest drive's strand hangs from the beam into the arch. 17 and more: leaves get slightly smaller; past about 24 leaves the drawing stops adding leaves and the count in the text carries the number. In every case the newest drive's leaf is on the newest strand and is the one that animates. Masters for 1, 8 and 20 drives are in the `arbor\\` folder with `arbor3.py`.

**Batch 2 drawings (19 Dec 2026; every frame approved by Sean the same day):**
- **Wizard steps.** Folder: the path with "212 GB free on this drive" and Change…; no Back on the first step. Cloud: search field and nine Popular tiles (see "Cloud step" below). Sign in (browser): a card that says "Finish in your browser", a blue "Waiting for Microsoft" status, "Open the page again"; Next is dimmed until sign-in finishes. Sign in (Drime): three numbered steps, Open Drime, the hidden token field with Show, and a green "Token checked. It works." What to sync: as before. Name: a text field, a preview of the full folder path, and the main button "Add cloud drive". First-run window title: "Set up Arborclone".
- **Wizard inside Settings:** breadcrumb "Cloud storage / Add cloud storage", the four-step LeafSteps, the same step content, and Cancel in place of Back on the first step (Cancel asks "Discard changes?").
- **Settings.** The Arborclone folder row (path, Open, Move…) is in General, not Cloud storage. Cloud storage lists every drive, including the lettered tile, "Waiting for …" (grey dot) and Disconnected (hollow dot, greyed name and logo). About › Licenses and credits is a page inside Settings: Built with (rclone, Tauri, Figtree, Besley, "All other open-source libraries"), Thanks (OpenCfDrive), and the logo and rclone notes.
- **Dialogs** (Windows order: main button, then Cancel): Disconnect, Remove (danger button; **its text follows what Remove really does, Sean 19 Dec:** downloaded files go to the Recycle Bin and the drive's folder is removed, a file not yet uploaded blocks Remove until it is uploaded or kept, the sign-in is deleted only if Arborclone made it and no other drive uses it, and nothing is deleted from the cloud; frames redrawn 20 Dec), Discard changes, Move the Arborclone folder, Rename a drive, Files that never upload (the ten built-in patterns as chips, the person's own list with remove, an add field, Done). Over the Settings window a dialog sits centred on a 45 % black scrim.
- **Move the Arborclone folder (drawn and approved by Sean 24 Dec 2026):** one dialog over Settings whose content changes as the move goes on: question (another disk, or a shorter one for the same disk), not enough space, waiting for uploads, a file is open (Try again, Cancel move), copying (bar, "3.1 GB of 12.4 GB copied"), done, done with files left in the old folder, failed. While it waits or copies, **Hide** closes the dialog and the move carries on; it then shows as a bar in the Arborclone folder card in Settings › General (with Cancel move) and in the tray panel's footer, where every drive says Paused and Pause all is gone. During the short switch to the new folder the line reads "Switching to the new folder. This can take a minute." and there is no Cancel move (in words only, no frame). A result that came while the dialog was hidden shows the next time Settings opens; a failure is also an item on Needs attention. "Can't find the Arborclone folder" follows what PR #70 built, in Settings and on Needs attention; new there: Open and Move… are dimmed.
- **In the tray panel** a question is a small Dialog centred over the dimmed panel: "Quit Arborclone?" and "Empty Arborclone's Trash?" (danger button "Delete from the cloud").
- **Empty Trash question, settled 19 Dec ~2:40 am (Sean):** "Empty the Trash?", "N items (size) will be removed from their clouds.", a small line that a cloud's own trash still holds them where it has one, a **"Don't ask again" checkbox** (component Checkbox), an ordinary main button "Empty Trash", Cancel. With the box ticked, the Trash tab's red "Empty Trash" button acts at once from then on. Settings › General has the matching switch **"Ask before emptying the Trash"** (on by default), next to "Empty the Trash by itself". Sean's reason: the Trash is the safety net he valued in odrive, but emptying it is routine and should not always cost an extra click. The Trash tab's button stays red.
- **Trash rows (chosen by Sean 25 Dec 2026):** two icon buttons on each row, a curved arrow (tooltip "Restore to File Explorer") and a bin ("Delete from the cloud", red on hover; the same action and question as the right-click entry). No cloud mark: the sentence above the list already says it. Frames bkdr9JbBfr / tShxTbyFZk; long names 41qx54aJqF / YSQtbAni30. The dimmed panel behind the two delete questions still shows the old rows; these frames win.
- **Tooltips (style and wording chosen by Sean 25 Dec 2026; frames 96ZSZ-r4pk / pP4VTVnyg1, q-wpAavgco; motion MGu9E-wOz7 / Jm9m8VgKjU):** one tooltip for the whole app, replacing the white one with an arrow and Windows' own (`title`). Same box as the menus (surface, 1 px line, soft shadow), no arrow, in the leaf shape: corners 11 px and 2 px, a square corner by the thing it belongs to, 8 px under it. A file's tooltip: full name, then service, drive and folder ("Drime · Books › Recitals › 2026"; the service is left out when the drive's name already says it). A drive's: name, then service and its folder on this computer ("Drime · D:\Arborclone\Books"). The panel already gets all of this from the service, search results included. Motion, later: it opens out of its square corner (Sean, 25 Dec 2026): it starts 300 ms after the pointer arrives (400 today) and opens in 280 ms, from 55 % of its width and 40 % of its height, cubic-bezier(.2,.75,.25,1), fully opaque by about halfway so it can be read early. It leaves with an 80 ms fade, no motion when moving from one icon to the next, none with reduced motion.
- **No Delete entry for ordinary files in the panel (Sean, 25 Dec 2026):** the panel shows what is happening to files and how to get to them; deleting is done in File Explorer.
- **Right-click menus in the panel (approved by Sean 25 Dec 2026; "Tray panel" page, dark y 120, light y 900, x 8040 to 9800).** "Always keep on this device" is left out on purpose; it stays in File Explorer's menu. Text only, no icons (MenuItem `icon="text"`; `tone="danger"` only for Delete from the cloud). They open on right-click, the Menu key and Shift+F10, at the pointer, always inside the panel; the row stays marked; Esc or a click elsewhere closes them. **An entry that can't work now is left out, never dimmed.** Order always: Open, Show in folder, Open on the web, then what changes something.
  - *A drive* (the same menu as its ••• button): Open folder, Open on the web / Refresh, Pause (or Resume) / Details…, Disconnect…, Remove…. Disconnected: Connect again / Remove….
  - *A file or folder on this computer* (All activity, recent files, search): Open, Show in folder, Open on the web / Free up space (not for Always keep, nor while something in it isn't uploaded).
  - *Only in the cloud:* Open, Show in folder, Open on the web / Download now. A folder with some of each has both Download now and Free up space. A file that is gone has no menu.
  - *An item in the Trash:* Restore, Open on the web / Delete from the cloud… (red), for that one item. It asks "Delete from the cloud?" while "Ask before emptying the Trash" is on; with it off the label has no dots and it acts at once. No "Don't ask again" box there.
  - "Open on the web" is left out where the service has no page for the item. "Copy share link" goes under it later (not for Drime).
- **Tray right-click menu** is Windows' own menu: Open Arborclone, Open Arborclone folder, Pause all / Resume all, Settings, Quit Arborclone.
- "Waiting for …" uses the grey solid dot (Claude's choice, not yet confirmed by Sean).
- **Cloud step (Sean, 19 Dec, after Rclone UI's add window):** a full-width search field, "Search every cloud service", then **Popular**: nine ServiceTiles in three columns, in this order (the most widely used services, Sean's request): Google Drive, OneDrive, Dropbox, Box, MEGA, pCloud, Proton Drive, Amazon S3, Koofr. **iCloud Drive is left out until the service batch (Sean, 19 Dec afternoon):** it cannot be set up today, its sign-in expires every 30 days and it takes the Apple password itself. Drime and the rest are in the search list. (Frames redrawn 20 Dec with Koofr ninth.) The first four are clearly the most used; the order after that is Claude's judgment, since no reliable ranking exists. iCloud Drive must be tested in Arborclone before it stays on this list (rclone's support for it is recent and has sign-in limits). The tile's leaf sits small in its top-right corner so names keep their room. Clicking or typing in the field opens a list of every service Arborclone can connect to, in alphabetical order, each row with its logo (component ServiceOption; a lettered tile where there is no logo), filtered as the person types, the bottom fading like the panel's lists. Amazon S3, Backblaze B2, WebDAV and the rest are reached through the list. **Hover on a tile is growth, not just lift:** the tile rises 2 px with a soft shadow, takes the leaf corner, and an outlined leaf sprouts at its right end (150 ms); when chosen the leaf fills in. No movement with reduce-motion. Goal for later: a logo for every service rclone supports.
- **Wording corrected against the app (19 Dec, from Claude Code's inventory):** Drime step (checked against Sean's screenshots of Drime, 19 Dec): note under the field "The token is saved on this computer and is only ever sent to Drime. You can revoke it at any time under Developers in Drime's settings." (no mention of rclone outside Advanced). Step 1 "Open Drime in your browser": "Sign in, click your profile picture at the top right and choose Settings. Go to Developers and turn on Developer mode if it is off.", with an Open Drime button to https://app.drime.cloud/drive. Step 2 "Create a token and copy it": "Under API access tokens, choose Create token. Name it "Arborclone" so you can recognize it later." Step 3 "Paste your Drime token". (Drime titles its settings window "Preferences"; the Developers page is near the bottom of its list.) Quit: "It starts again from the beginning next time." Empty Trash: "Where a cloud has a trash of its own, they go there, and you can restore them on its website for a while." Advanced: "Arborclone uses its own copy of rclone. It shares rclone's settings file with any rclone you installed, so sign-ins made in one show in the other."; no "Kept for 14 days". Licenses and credits: OpenCfDrive is under Built with (MIT), "How Arborclone runs rclone and tells whether a file changed."; no Thanks entry. **The word "alias" (or any rclone type name) never appears in default text;** where the real service behind a one-folder drive is not known yet, say "the cloud".
- **No "What does this do?" link** in the wizard's action row (Sean, 19 Dec: it had no defined purpose). The row is Back (or Cancel) on the left and the main button on the right.

**Uninstall (17 Dec 2026):** the uninstaller offers a checkbox "Also remove cloud sign-ins from this computer", unticked by default. Never shown during an upgrade or reinstall; it never touches the person's own rclone config; folders, files and clouds are left alone.

**Between UI batch 1 and batch 2** the old Settings and wizard windows keep their old look; nothing is released in between (17 Dec 2026).

## 13. Motion

Rare, short, purposeful. All motion stops when the system's reduce-motion setting is on (Windows: Animation effects off; macOS: Reduce motion); state changes then happen instantly.

| Moment | Motion | Duration |
|---|---|---|
| Wizard next step | Next stretch of vine draws, its leaf unfurls | ~500 ms |
| All set | The right-hand strand grows down from the beam (about 0.7 s), the new leaf's stem appears and the leaf unfurls from its base with a slight overshoot (about 0.45 s, starting just before the strand finishes), then the badge rises and settles (about 0.35 s) | ~1.25 s, once |
| Leaf hover on the arbor | Leaf steps out (scale 1.4, 5 px outward), label with the drive's logo and name appears; keyboard focus does the same | 150 ms in, 150 ms out |
| Panel open | Rises 8 px and fades in, like Windows flyouts | ~150 ms |
| Tooltip | Opens out of its square corner, like a leaf (section 12) | 280 ms, after a 300 ms wait |

Easing: ease-out for entrances, a small overshoot (cubic-bezier(.3,1.4,.5,1)) only for badges settling. No looping animation outside the syncing indicator.

## 14. Windows and macOS

| | Windows 11 | macOS |
|---|---|---|
| Tray / menu bar | Panel above the clock | Panel below the menu bar icon |
| Window controls | Right | Left |
| Corners | 4 / 6 / 8 px | 5 / 8 / 12 px, concentric; capsule large buttons |
| Control height | 32 px | 28 px |
| Backdrop | Acrylic (panel), Mica (windows) | Vibrancy |
| Dialog buttons | Primary then Cancel, right-aligned | Cancel then primary, right-aligned |
| File manager words | "Always keep on this device", "Free up space" | "Download Now", "Remove Download" |
| Tray icon | The logo in colour plus a coloured status mark (section 9) | Template image, single colour |

Everything else is shared: tokens, type, components, layouts, illustrations, wording.

## 15. Accessibility

- Text contrast at least 4.5:1 (body) and 3:1 (large text, icons) in both themes.
- Every action reachable by keyboard, in reading order, with the focus ring visible.
- Icon buttons have names (the tooltip text) for screen readers.
- Colour is never the only signal: status always has words, marks have shapes (arrows, pause, "!").
- Works with Windows contrast themes and text scaling up to 200 %.

## 16. Never do

- Purple gradients, glassmorphism everywhere, shadows on every card.
- A second accent colour, or a near-black background.
- Drime's filled square avatar, its "+ Add a sync" pill in the top bar, bright green filled buttons, or its top-bar icon order.
- Plant puns or cute copy in functional text.
- rclone terms in the default interface.
- A toast that the person has to dismiss to keep using the app.
- "Up to date" before setup is finished.
- Animation that ignores reduce-motion, or anything that loops for attention.
- Buttons stacked awkwardly or spread over two rows in a window (old Trash and Conflicts windows).

## 17. Needs building (features the designs assume)

- Tray panel replacing the tray menu, with search, three tabs, per-drive recent files, All activity with filters. **(First redesign stage after the rename, chosen 12 Dec.)**
- Needs attention page with dismiss and Dismiss all. (Dismiss is being built in the service first, before the rename.)
- Settings as one window with the six sections; the add wizard inside it with "Discard changes?".
- Per-drive page: Open on the web, Rename…, storage used, per-drive check interval.
- Network: separate upload and download limits; keep the computer awake while syncing.
- General: Appearance (light, dark, match Windows).
- Notifications section; Advanced section (rclone details, logs, diagnostics export).
- Trash as the panel's third tab: list, Restore, Restore all, Empty Trash with its question and "Don't ask again", empty state; in Settings › General: "Ask before emptying the Trash" and "Empty the Trash by itself" (opt-in).
- Move the Arborclone folder.
- The animations in section 13; leaf hover on the arbor.
- Tray icon states (section 9).
- Thumbnails and a friendlier preview for cloud-only files (later).

**Service batch scope (Sean, 20 Dec 2026):** everything the approved frames show that the app leaves out today (Open on the web; transfer notifications and the large-transfer size; keep the computer awake; storage used and "checked … ago"; per-drive check interval; rclone version, detailed logging, bringing in drives from your own rclone setup; Save a report), plus the batch 1 service gaps (per-drive status words, one attention item per conflict, fields on attention items, drive filter and sizes on All activity, the real service behind one-folder drives, Koofr and B2 names), plus **search of file names**, **Empty the Trash by itself**, and **notification-centre clicks** opening the right page. **New-version notice:** checks GitHub's releases once a week, on by default, with a switch in Settings › Notifications and Check for updates in About; it sends nothing but the request itself. **Sign-ins move to Arborclone's own rclone settings file** (moved over once on upgrade; the person's own rclone file is not written to afterwards; Advanced still brings in drives from it); not encrypted for now. Drives brought in from the person's own rclone setup are copied, except for services where using one copy cancels the other (Box; others found by Claude Code), where the person signs in fresh in Arborclone instead. Restoring the automatic backup by hand is the downgrade path during the alpha. **Detailed logging turns itself off after 24 hours.** **Empty the Trash by itself: Never (default), after 7, 30 or 90 days.** Advanced's rclone line becomes "…its sign-ins in a settings file of its own, so an rclone you installed yourself is left alone." once the move ships. **Move the Arborclone folder is its own batch, right after**, with its own full round. Decided 22 Dec 2026 (Sean): after a move to another disk the old files are deleted once checked, except files not uploaded yet, which go to the Recycle Bin; Arborclone makes its folder private to the person, at first run too. The dialog's wording was redrawn and approved on 24 Dec (section 12), and the folder picker adds `\Arborclone` to the folder picked. iCloud Drive waits for a throwaway Apple account.

**A third File Explorer entry that only downloads (Sean, 24 Dec 2026):** today the only way to download a whole folder is "Always keep on this device", which also keeps it on the device and downloads whatever is added later. Wanted: an entry, **"Download now"**, that downloads a file, or everything in a folder, once. Sean also wants **"Open on the web"** in the menu. **"Download now" must sit directly in the menu beside "Always keep on this device" and "Free up space", never inside an Arborclone submenu.** Microsoft groups an app's entries into a submenu as soon as there is more than one, so "Download now" comes first, alone if need be; the experiment finds out whether "Open on the web" can be added without creating the submenu. If it can't, it stays in the panel's right-click menus only. Still proposals: files added to the folder later stay cloud-only; it can be freed again as usual; dimmed when everything is already here; it asks first when the disk lacks room; progress shows in the panel. It needs a Windows package identity (a small signed package beside the normal installer). One batch with the panel's right-click menus, starting with a short experiment in the test machine (install, upgrade, uninstall, "Just for me" and everyone, Windows 10).

**Folder status in File Explorer (Sean, 25 Dec 2026), wanted:** a folder keeps the cloud icon while anything in it is only in the cloud, also after it has been opened, and shows the green check only once everything in it is downloaded. alpha.4 does this only in part: a folder with a cloud-only file directly in it keeps the cloud after it was opened (seen), but the drive folder "Books" shows the check although the folders below it are nearly all cloud-only. The cause is not known yet. Experiment first; a folder must still open while Arborclone is closed.

**Deleting a drive's main folder in File Explorer (Sean, 25 Dec 2026, for the menus' batch):** block deleting it and moving it out of the Arborclone folder, with a notification such as "To take Books off this computer, choose Remove… in Arborclone."; today it disconnects the drive, and that stays as the fallback while Arborclone is closed. Renaming the folder still renames the drive. Experiment first: File Explorer may delete the files inside before it asks about the folder itself. Check too what a delete stopped halfway leaves in Arborclone's Trash today.

**Offline status (Sean, 25 Dec 2026): keep today's behavior.** While Arborclone isn't running, only items that need the cloud lose their status.

**Polish pass, after the main UI is all in place (Sean, 21 Dec 2026; not before):** (1) shorten the descriptions everywhere; most hints under settings, dialogs and notices run long, and Sean wants to go through the wording with Claude; (2) make the gap between a row's description and its button or switch uniform across Settings; the worst case is About, where the "… is available" line runs nearly under the Check for updates button; (3) the clear × in the wizard's search field is the browser's own blue one, not the panel's grey one; (4) Popular tiles peek out below the open search list; (5) the Advanced frames' Logs line should say logs are kept for 14 days, which the app now does.

## 18. Open questions

- Name of Arborclone's Trash on macOS, where Finder's bin is "Trash" (candidates: "Deleted items", "Waiting to delete").
- macOS menu-bar icon (template image from the logo).
- Final artwork from an artist (list kept with the design notes): app icon, tray icon set, wordmark, arbor, ivy set, canopy corners, empty-state drawings, installer artwork, Explorer navigation-pane icon, web and GitHub images.

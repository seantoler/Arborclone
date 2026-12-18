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
- **Nature-inspired, never childish.** An arbor holding many climbing plants is the metaphor: one frame, many clouds. Leaves, vines and soft organic shapes, used sparingly and with intent. No mascots, no puns in functional text.
- **At home on the platform.** Windows 11 sizes and behaviours on Windows, macOS sizes and behaviours on the Mac; the brand (colour, type, leaf corner, illustrations) is shared.
- **Plain words.** Say what happened and what it means for the person's files. Always say when nothing has been deleted from the cloud.
- **Distinct from Drime.** Layout ideas are borrowed from Drime's desktop app; its look is not (see "Never do").

## 3. Wording

- Default interface: "cloud storage", "cloud drive", "cloud". rclone terms ("remote", "backend", "mount", "VFS", "hash") only in Settings › Advanced, logs, docs and the command line.
- Call people trying the app "new users", never "strangers".
- Sentence case everywhere ("Add cloud storage", not "Add Cloud Storage").
- Buttons start with a verb and name the result: "Delete from the cloud", "Open folder", "Sign in again". Avoid "OK" and "Yes".
- Reassure on anything that sounds destructive: "Nothing is deleted from OneDrive."
- Dialog pattern: a question as the title ("Disconnect OneDrive · Studio?"), one or two sentences on what will happen and what will not, then the buttons. Cancel is always present.
- Name drives the way the person named them; a one-folder drive shows as "Service · Folder" (for example "OneDrive · Studio").
- Times are relative when recent ("3 min ago"), dates otherwise. Sizes in KB, MB, GB with one decimal under 10.
- "Arborclone's Trash" for the app's own trash, "the Recycle Bin" for Windows'. Open question for macOS, where Finder's bin is also called Trash (section 18).

## 4. Colour

Tokens (Doop canvas tokens; the implementation mirrors the names as CSS custom properties; see tokens.css beside this file).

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

Meadow #B9F4CE and accent-soft #274236 are final (17 Dec 2026). The logo's forest green is for the logo only, not window backgrounds. **Orange (#E58944) appears only in the logo and brand artwork, never in buttons, links or other controls.**

Status colours (section 10): ok #1F7A45 / #5FD68F; info #1F5FBF / #7DB7FF; warn #A36A14 / #EDBE62; danger #B3261E / #FF8A7A.

File-type chips: audio #652EA3 / #C7ABF2; pictures #0B7A75 / #6FDCCF; documents #A36A14 / #EDBE62; video #7A2251 / #F2A0C6; other uses surface-raised and ink-muted. Chips use the colour at 16 % over the background with the colour as text.

Rules: one accent. Dark is the lead theme; light follows; "Match Windows" by default. Palette origin: GradientDeck's Lattice style (Parchment, Forest Ink, Deep Forest, Meadow), with Spruce as the dark ground.

## 5. Type

- **Body and controls:** Figtree (free, Google Fonts), fallback Segoe UI Variable, Segoe UI, system-ui. Bundle Figtree with the app; do not load it from the web.
- **Display:** Besley 600, only for window titles, section titles, wizard step titles and the wordmark. Never for body text, buttons or labels. Bundle it too; use the real 600 weight, never a synthesized bold.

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
- Tray panel: a fixed 400 × 640 (logical pixels) for every screen and state, not sized to its content. The top bar, tabs and footer stay pinned; the list between them scrolls, and the Needs attention page scrolls the same way. The not-set-up card sits centred in that space. If the screen's work area is shorter than 640 plus a 16 px margin, the panel is as tall as fits.
- Settings window: 780 × 600 default, minimum 640 × 480; sidebar 200 px.
- Wizard window: 720 px wide, height fitted to the step.
- Dialogs: 440–520 px wide.

## 7. Shape

| Token | Windows | macOS | Use |
|---|---|---|---|
| --radius-sm | 4 px | 5 px | Chips, tooltips |
| --radius-md | 6 px | 8 px (capsule for large buttons) | Buttons, fields, rows |
| --radius-lg | 8 px | 12 px, concentric with the window | Cards, panel, dialogs |
| --radius-full | 999 px | same | Dots, toggles, badges |
| --radius-leaf | 16 4 16 4 | same | Signature shape (below) |

**The leaf corner** (two opposite corners round, two nearly square) is Arborclone's one signature shape. Use it only on: the selected sidebar item, file-type chips, the selected choice card, logo tiles and badges, notice icons. Never on ordinary buttons, fields or cards.

Fields have a slightly darker bottom border (ink-muted), as WinUI draws text boxes.

## 8. Elevation and materials

- Cards: 1 px line border, no shadow.
- Tray panel (Windows): 8 px corners, 1 px border, shadow 0 8 32 at 45 % black plus 0 2 8 at 25 %, background at about 92 % opacity over Windows acrylic in the light theme; opaque in the dark theme, so the open drive's card stays lighter than the ground over any backdrop (at 92 % over a light backdrop the dark ground comes out near #2F3939, lighter than the card's #263232). No title bar. Opens above the clock; closes when focus leaves it.
- Settings and wizard windows (Windows): standard title bar; try Mica as the backdrop behind the ground colour.
- macOS: the panel drops down from the menu bar; use window vibrancy as an approximation of Liquid Glass.
- Tooltips: inverted colours (ink background, ground text), 6 px radius, a small pointer toward the control.
- Menus (the panel's Settings menu): surface background, 1 px line border, 8 px corners, shadow 0 8 24 at 30 % black plus 0 2 6 at 18 %.

## 9. Icons and artwork

- Interface icons: line icons in a 24 px box, drawn at 18 px, 1.8 px stroke, round caps and joins, currentColor. Idle in ink-muted, ink on hover.
- Cloud services always show their real logo, never a generic cloud (see logo tiles below).
- **Tray icon (Windows):** the finished logo without its tile, in its own colours, with status marks (up to date: none; syncing blue; paused grey; needs attention amber; not set up: whole icon grey). Eight sizes, 16–64 px, each its own drawing; already built (PRs #59, #63). The app shows the exact size for the current scaling and never scales one size into another.
- **App icon:** the logo on its dark green tile, `arborclone.ico` with 18 sizes; already built (PRs #62, #63). No lighter edge on dark backgrounds (decided 17 Dec 2026).
- **Logo mark in the interface:** the logo without its tile, in its own colours (`arborclone-mark.svg` beside this file), beside the Besley wordmark: tray panel top bar, About. About 22 px tall in the panel. Never recoloured for light or dark.
- **The leaf (17 Dec 2026, replaces the ivy):** the logo's plain leaf is the one leaf of the interface: status (not set up = outlined leaf), wizard step bar, All set arbor, canopy corners, empty states. In the UI it is a line icon in currentColor, never the logo's gradient. Filled = done, outline = in progress or not set up. The All set arbor (batch 2) uses 3–4 variants of the same leaf, drawn later.
- **Cloud service logo tiles (17 Dec 2026):** real logos at launch for Drime, OneDrive, Google Drive, Dropbox, Box, pCloud, MEGA, Proton Drive, Koofr, Amazon S3 and Backblaze B2. Services with no brand of their own (WebDAV, S3-compatible providers that aren't Amazon, anything else) get a neutral tile with the service's first letter. Logos are bundled with the app, never loaded from the web. Each logo's source URL and the service's brand-guideline link are recorded in one manifest; a weekly scheduled GitHub check fetches each source, compares it with the bundled copy's hash and opens (or updates) one issue per changed logo. Nothing is replaced automatically.
- **The arbor (batch 2):** pergola top, arched beam with keystone, two posts, rounded line work in surface and ink-muted, leaves in accent.

## 10. Status

Five colours, used for dots, badges and marks. Do not add more.

| Colour | Meaning | Examples |
|---|---|---|
| Green (ok) | Up to date | "Up to date", synced files |
| Blue (info) | Syncing | Uploading ↑, downloading ↓, checking for changes |
| Amber (warn) | Needs the person | Conflict, sign in again |
| Red (danger) | A problem Arborclone stopped on; delete-from-cloud buttons | "Could not upload…" |
| Grey (ink-muted) | Paused (solid dot); disconnected (hollow dot); not set up (the logo's leaf in outline); cloud-only file (cloud outline) | |

The overall status lives in the tray panel's footer ("Syncing 2 items", "Up to date", "Paused", "Not set up yet") — never a toast that needs dismissing. "Up to date" must never show before setup is finished. When several states apply, the tray icon shows the most urgent: not set up, needs attention, paused, syncing, up to date.

## 11. Components

Defined on the Doop canvas (Components page). Screens are composed from these; build each once in code and reuse it.

| Component | Use |
|---|---|
| WindowBar | Title bar of every window |
| Button (primary, secondary, ghost, danger) | One primary per window; danger only for delete-from-cloud and Remove |
| IconButton | 32 px icon buttons in the panel's top bar and rows; always with a tooltip |
| Tooltip | Hover label for icon buttons |
| BellButton | Opens Needs attention; badge shows the count, hidden at zero |
| SearchField | Top of the tray panel; filled state shows a clear (X) button |
| Tab | The panel's two views |
| DriveLine | One drive in the tray panel; opens to show its recent files |
| DriveRow | One drive in Settings › Cloud storage |
| FileRow | One file or folder in activity lists and search results: type chip (folder picture for folders), name, what happened or where, state mark (synced, uploading, downloading, problem, cloud-only) |
| StatusBadge | Status mark plus short phrase |
| NoticeRow | One item on Needs attention, with actions and a dismiss X. Kinds: problem (red), conflict (amber), action (amber; sign in again and similar), info (grey) |
| Wordmark | Logo mark plus name in Besley |
| Leaf | The logo's plain leaf as a line icon (outline or filled) |
| Menu, MenuItem | Small drop-down menu (the panel's More button) |
| LogoLeaf | The logo's own leaf as artwork (gradient, veins, stem) for the first-run card |
| NavItem, SettingRow, Toggle, Field | Settings window (batch 2) |
| VineSteps, ChoiceCard, FolderRow | Wizard (batch 2) |

Focus: every interactive component shows a 2 px ink outline, 2 px outside the control, on keyboard focus.

## 12. Layouts

**Tray panel** (replaces the old tray menu entirely):
1. Top bar: logo mark and wordmark, then six icon buttons — Add cloud storage, Open Arborclone folder, Arborclone's Trash, the bell (Needs attention), **Settings (a gear; opens Settings directly)** and **More (three dots; a small menu with Help and feedback and Quit Arborclone…; Quit asks first, as today)**. The six buttons and the wordmark fit at 368 px. A right-click on the tray icon gives a short native menu (its exact items are in the batch 1 message).
2. Search ("Search your files"): **file and folder names on every drive, cloud-only items included, never file contents.** Results are grouped Folders, then Files; each shows where it is and whether it is on this computer or cloud only (grey cloud mark); clicking a result shows it in its folder in Explorer. No helper sentences. **Search needs a new service call, so the search field is left out of the panel until the service batch.**
3. Two tabs: **Cloud drives** (one DriveLine per drive; several can be open; an open drive shows Open folder, Open on the web, ••• and its three latest files, then "Show all … activity") and **All activity** (In progress, Today, Yesterday…; filters "All drives" and "All types").
4. Footer: overall status on the left, "Pause all" / "Resume all" on the right.
5. Needs attention is a page inside the panel (back arrow, "Dismiss all", the line "Nothing has been deleted from the cloud."), one NoticeRow per item. Conflicts live here; there is no separate Conflicts window.
6. Not set up yet: the panel shows one card (the logo's own leaf as artwork, `arborclone-leaf.svg` beside this file, about 96 px wide; "Add your first cloud", where files will appear, Add cloud storage) and the footer says "Not set up yet" with the small outlined leaf; no Pause all, no bell badge.
7. A drive says "Needs attention" whenever it has an open Needs attention item (conflicts included), until the item is dismissed or resolved.
8. Footer rule: the footer shows activity; the bell and the tray icon show attention. (What the footer says when nothing is syncing and items are open is in the batch 1 message.)
9. Crispness: the top bar's logo mark uses the pixel-fitted tray drawing (up-to-date state) nearest its size for the current scaling, never the vector logo scaled down and never one size scaled into another. Larger artwork (the first-run leaf) is vector. Interface icons sit on whole pixels at 100 % scaling.

**Settings window (batch 2):** left sidebar — General, Cloud storage, Network, Notifications, Trash, Advanced, About — and the version at the bottom. Settings save as they change. Each drive in Cloud storage opens its own page.

**Setup wizard (batch 2):** step bar — Folder (first run only), Cloud, Sign in, What to sync, Name. Folder step default `C:\Users\<name>\Arborclone`, with Change…; never inside Documents; existing installs keep their folder. Drime's Sign in step is a guided paste: three short numbered steps, a button that opens Drime's token page in the browser, then a hidden field "Paste your Drime token" with Show; the token is checked before Next.

**Uninstall:** a checkbox "Also remove cloud sign-ins from this computer", unticked by default. Never shown during an upgrade or reinstall; never touches the person's own rclone config; folders, files and clouds are left alone.

**Between UI batch 1 and batch 2** the old Settings and wizard windows keep their old look; nothing is released in between.

## 13. Motion

Rare, short, purposeful. All motion stops when the system's reduce-motion setting is on (Windows: Animation effects off); state changes then happen instantly.

| Moment | Motion | Duration |
|---|---|---|
| Panel open | Rises 8 px and fades in, like Windows flyouts | ~150 ms |
| Tooltip | Fades in with a slight lift | ~120 ms |
| Wizard next step (batch 2) | Next stretch of vine draws, its leaf unfurls | ~500 ms |
| All set (batch 2) | The new tendril grows, leaf unfurls, badge settles | ~1.2 s, once |

Easing: ease-out for entrances. No looping animation outside the syncing indicator.

## 14. Windows and macOS

Windows 11 first: panel above the clock, window controls right, corners 4 / 6 / 8 px, control height 32 px, acrylic panel, dialog buttons primary then Cancel, right-aligned. macOS later; everything else is shared.

## 15. Accessibility

- Text contrast at least 4.5:1 (body) and 3:1 (large text, icons) in both themes.
- Every action reachable by keyboard, in reading order, with the focus ring visible.
- Icon buttons have names (the tooltip text) for screen readers.
- Colour is never the only signal: status always has words, marks have shapes (arrows, pause, "!").
- Works with Windows contrast themes and text scaling up to 200 %.

## 16. Never do

- Purple gradients, glassmorphism everywhere, shadows on every card.
- A second accent colour, or a near-black background. Orange in controls.
- Drime's filled square avatar, its "+ Add a sync" pill in the top bar, bright green filled buttons, or its top-bar icon order.
- Plant puns or cute copy in functional text.
- rclone terms in the default interface.
- A toast that the person has to dismiss to keep using the app.
- "Up to date" before setup is finished.
- Animation that ignores reduce-motion, or anything that loops for attention.

## 17. Needs building (features the designs assume)

- Tray panel replacing the tray menu, with search, two tabs, per-drive recent files, All activity with filters (batch 1, with what the service already offers).
- Needs attention page with dismiss and Dismiss all.
- Settings as one window with the seven sections; the add wizard inside it (batch 2).
- Per-drive page: Open on the web, Rename…, storage used, per-drive check interval.
- Network: separate upload and download limits; keep the computer awake while syncing.
- General: Appearance (light, dark, match Windows).
- Notifications and Advanced sections.
- Trash in Settings.
- Move the Arborclone folder.
- Service logo manifest and the weekly logo check.
- Animations; thumbnails (later).

## 18. Open questions

- Name of Arborclone's Trash on macOS, where Finder's bin is "Trash".
- macOS menu-bar icon.

# UI batch 1: what the service already offers

Written 17 Dec 2026 on branch `ui-batch-1` (from main at 37fccc3). It covers the batch 1 frames in `frames/` and DESIGN.md sections 9 to 12. It is an inventory only: no code has changed.

**Every frame is still Draft** (FRAMES.md: "Build only from frames he has approved"). Building waits for the owner's approval of each frame.

Each element gets one verdict:

- **ready**: the service already provides it. The call, field or event is named.
- **partly**: it is there in part. What is missing is named.
- **needs service work**: a new call or field. The size is rough: S is under half a day with tests, M is one to two days, L is more.
- **app only**: no service is involved. It is work in the Tauri app and its web pages.

"The service" is the daemon's JSON-RPC (`crates/arborclone-daemon/src/lib.rs`, `dispatch`). The app calls it through the `rpc` command and today polls `status` and `drive.list` every 3 s (`gui.rs`, `refresh_menu`). The service sends no push events except the sign-in URL during a call, so the panel will poll too.

---

## 1. Tray and panel window

- **Left-click opens a panel above the clock**: app only. Tauri 2.12.7: build the tray with `show_menu_on_left_click(false)`, then use `on_tray_icon_event` → `TrayIconEvent::Click { button: Left, rect, .. }`. The panel is one `WebviewWindow` with no decorations, `skip_taskbar`, `always_on_top` and `resizable(false)`. Place it from the icon's `rect` and the monitor's work area. Taskbars on the top, left or right edges need their own placement, since the taskbar can be moved on Windows 10. Size: 368–400 px wide, as tall as the content up to about 640 px.
- **Acrylic, 8 px corners, shadow**: app only. Tauri 2's window `effects` (`Effect::Acrylic`, Windows 10/11) on a transparent window, with the ground colour at about 92 % opacity. Tauri documents acrylic as slow while a window is resized or dragged. The panel is never dragged, but it does change height with its content, so this needs a look. Windows 11 rounds the corners itself (DWM corner preference). Find out whether the system shadow is enough before drawing one in CSS.
- **Closes when focus leaves**: app only. On `WindowEvent::Focused(false)`, hide the panel. Known trap: clicking the tray icon while the panel is open first takes the focus away, which hides it, and then the click opens it again. Ignore a click that comes within about 200 ms of the hide.
- **Opens with a rise and fade (about 150 ms), none under reduce-motion**: app only. Use CSS with `prefers-reduced-motion`. WebView2 maps Windows' "Animation effects" to it. Check that on the test machine.
- **Right-click native menu (Open Arborclone, Pause all, Settings, Quit Arborclone)**: ready. It is today's `MenuBuilder` menu, made shorter, with ids `pause_all`/`resume_all`, `settings` and `quit` (`quit` opens `quit.html`, which asks first). Open question: does "Open Arborclone" open the panel or the folder? The frame's note does not say. The suggestion is the panel, since the folder has its own button.
- **Tray icon by state, with the most urgent state shown**: ready. Done in #59 and #63, from `status.state`.
- **Tray tooltip**: ready (`tray_tooltip(status.state)`).
- **The old tray menu and the Conflicts, Recent activity and What needs attention windows go away**: app only. The panel replaces them (DESIGN §12). The Trash, Settings, wizard, Disconnect, Remove, Details and Quit windows stay, in their old look, until batch 2.

## 2. Top bar (with the "Top bar tooltips" frame)

- **Logo mark and Besley wordmark**: app only (`arborclone-mark.svg`, never recoloured).
- **Add cloud storage**: ready. Opens the existing wizard (`open_window("wizard")`).
- **Open Arborclone folder**: ready. Uses `status.sync_root` (also in `settings.get`) and the app's `open_path` command.
- **Arborclone's Trash, with "· 4 items" in the tooltip**: ready. `status.trash` is `{count, total_size}` and the button opens `trash.html`.
- **Bell and its count, hidden at zero**: partly. The count is `attention.items.length`, one more call on each poll. `status` works the shown list out internally but does not return its length. Adding `"attention_count"` to `status` would save a call (S, optional). Note that the tray icon stays amber while a dismissed item is still going on (`dismissed_still_going_on`), even when the bell shows 0. That is D-072 working as intended, but the design should know about it.
- **Settings button → menu: Settings, Help and feedback, Quit Arborclone…**: ready for Settings (`settings.html`) and Quit (`quit.html`, which asks first, as today). Help and feedback is app only: it needs a target URL (suggested: the repository's Issues page) and opens through `open_url`. Changing the Quit dialog's title to "Quit Arborclone?" and its buttons is a wording change in the app.
- **Tooltips (inverted colours, pointer, about 120 ms fade)**: app only. Each one is also the button's accessible name (`aria-label`).

## 3. Search ("Search your files")

- **File and folder names on every drive, cloud-only included**: needs service work (M). There is no search call. The data is there, though: `items` holds **every name in every drive, cloud-only items too, not only folders already opened**. The full poll crawls each drive breadth-first every 5 minutes by default (`index.rs`, `poll_drive`, from `loops.rs`), and hot folders are listed again every 20–30 s (D-031). Two limits:
  - While a newly added drive is on its first crawl, results are partial. The panel should say so (for example "Still reading OneDrive's file list").
  - Names Windows does not allow are stored by their cloud name and shown with look-alike characters (D-071). Search has to match and show the name as it appears on this computer.

  A new call `search { query, limit }` would return, for each hit: `drive_id`, the drive's name, `path`, `name`, `is_dir`, `size`, `local_state` (cloud-only, on this computer, kept), whether it is unsyncable, and the local path. Folders come first, then files, and entries waiting in Arborclone's Trash are left out. `LIKE '%q%'` on the last path segment is a full table scan. That is fine at the 100,000-item scale of PLAN §10 phase 2 (measure it). A name column or an FTS5 index can come later if it is not.
- **"5 files and folders on 3 drives" line, Folders and Files groups, "Drime › Students" path, "on this computer" or "cloud only", and the state mark**: ready once `search` exists (all from the fields above). The type chip is app only (from the extension).
- **Size for cloud-only files ("2.4 GB")**: ready once `search` exists (`items.remote_size`).
- **Clicking a result shows it in its folder in Explorer**: partly. The app's `reveal_path` command exists, and `search` would return the local path (`provider.content_path`). The risk is a folder that has never been opened: its placeholders do not exist on disk until Windows asks for them (D-032). Explorer's `/select,` on such a path should make Windows ask for the parent's placeholders first, but **this has to be checked on Windows (Layer 3 or manual)**. If it fails, the service needs a small call to create the parent's placeholders first (S).
- **The red mark on a file with a failed upload**: partly. That needs a join with failed steps, which `search` can do (S, part of the M above).
- **Clear (X) button and the hint lines**: app only.

## 4. Cloud drives tab (DriveLine)

- **One line per drive with the service's logo**: ready. `drive.list` gives `id`, `name`, `type` and `service`. The logo comes from `type` (section 9). Checked: alias and other wrapper drives, such as the test drives, report `type: "alias"`, and `service` is `service_name(type)`, which does **not** look through the wrapper (`drives.rs`). `service_name` also has no names for Koofr or Backblaze B2. Add a `wrapped_type` to `drive.list`; the overlap check already finds the storage underneath (`WRAPPERS`). Add the two names as well (S).
- **"Service · Folder" names**: ready. That is `name` as the person named it.
- **Per-drive status word and dot (Up to date, Uploading 1 file, Downloading…, Paused, Needs attention, Disconnected, Waiting for …)**: partly. The app can work it out today from several calls:
  - `drive.list`: `state` (connected or not), `paused`, `attention` (drive held), `waiting` (the service refuses the account for now).
  - `transfers` (or `status.transfers`): running transfers with `drive_id` and `direction`, which gives "Uploading 1 file".
  - `ops`: pending and failed steps by `drive_id`, which gives "Syncing" and a problem.
  - `attention`: `sign_in` and `empty` items by `drive_id`.

  That is four calls every 3 s and a copy of the service's status order in JavaScript. Better: add `status` and `status_text` to each `drive.list` entry, worked out the same way as `headline_state` but per drive, and test it next to the headline tests (S to M). Small catch: `ops` returns every step, not just a count.
- **Open folder**: ready (`drive.list.folder`, `open_path`).
- **Open on the web**: needs service work (S to M). There is no web address anywhere today. A whole-cloud drive can use a fixed page per service: drive.google.com, onedrive.live.com, Drime's web app, and so on. A one-folder drive needs the folder's own address:
  - Google Drive: `drive.google.com/drive/folders/<ID>`, with the ID from `operations/stat` or `items.remote_id`.
  - OneDrive: the address depends on personal or work accounts. Check it.
  - Drime: check the address form.
  - Services with no web app (WebDAV, S3, and so on): hide the action.

  Proposal: a `web_url` field in `drive.list`, or null. Do **not** use rclone's `operations/publiclink`, which creates a share link: that writes to the cloud and is outward-facing.
- **••• menu on a drive**: ready. Use today's drive submenu: Refresh (`sync`), Pause or Resume (`drive.pause`/`drive.resume`), Details… (`drive.html`), Disconnect…, Remove…, and Connect again for a disconnected drive (`drive.connect`). Signed-in account: `drive.list.account`.
- **The drive's three latest files, with "Uploading · 41% of 612 MB", "Uploaded · 9 min ago" and "Downloaded · 1 hr ago"**: partly.
  - In progress: ready. Use `transfers` filtered by `drive_id`, with `name`, `direction`, `percent` and `total`.
  - Finished: `activity` (up to 200 rows, newest first) has `at`, `drive_id`, `path`, `kind` (upload, download, rename, trash, conflict, pin, free, remove, unsyncable, …), `message` and `is_error`. The app can filter by drive and kind. Missing:
    - a per-drive filter in the call. The table keeps only the last 1,000 rows for all drives together, so a quiet drive's last three files can drop out of a busy week. Add `drive_id` and `kinds` parameters (S).
    - the file's size (not in `activity`; join `items`) and whether it is a folder.
    - a clean verb. The kind has to be mapped to "Uploaded" or "Downloaded". The `message` text ("Uploaded Lesson notes/…") is not the frame's wording.

    Total S.
- **"Show all OneDrive activity"**: app only. It switches to All activity with that drive's filter selected.
- **Several drives open at once**: app only (the panel's own state).

## 5. All activity tab

- **In progress group, with % and sizes ("41% of 612 MB")**: ready (`transfers`: `percent`, `done`, `total`, `drive`, `direction`). Steps that are queued but not moving yet are only in `ops` (state `pending`). Whether they show in In progress ("Waiting to upload") is a design question.
- **Today, Yesterday and older groups**: ready. Grouped in the app from `activity[].at` (ms), in local time.
- **A finished row's verb, time and drive ("Uploaded · 9 min ago · OneDrive")**: partly. `at` and `drive` are there. The verb comes from `kind` (as in section 4), and sizes are not there.
- **"Could not upload · 8:05 PM", with the red mark**: ready (`is_error`, `kind`, `at`, and `details` where present).
- **"Moved to Arborclone's Trash"**: ready (`kind: "trash"`). Check the message wording.
- **"All drives" filter**: partly. It can filter in the app over the 200 rows returned, but a `drive_id` parameter (the same one as in section 4) keeps a drive's list full.
- **"All types" filter (audio, pictures, documents, video, other)**: app only. It maps extensions to the five chip colours in DESIGN §4. Folders: decide where they go.
- **Rows of other kinds (renames, conflicts, "Saving … to this device", "Removed … from this device", "is not synced")**: ready as data. The design decides which kinds appear and their words.

## 6. Needs attention page

The service's `attention` call returns `{items, dismissed_still_going_on}`. Each item has `kind`, `key`, `title` and `text`, and some kinds have `drive_id`, `id`, `path` or `details`. The service's kinds: `failed`, `conflicts`, `sign_in`, `drive` (drive held), `empty` (cloud shows nothing), `unsyncable`.

- **NoticeRow kinds**: partly. Map the service's kinds to the design's:
  - problem (red): `failed`, `drive`
  - conflict (amber): `conflicts`
  - action (amber): `sign_in`, `empty`
  - info (grey): `unsyncable`

  The design also needs:
  - **A time on every row ("Drime · 8:05 PM")**: needs service work (S). No item carries a time. Possible sources: `ops.created_at`/`updated_at` for `failed`, `conflicts.detected_at`, and for `sign_in`, `drive` and `empty` the moment the problem was first seen (not recorded now; store it beside D-072's dismissal record).
  - **The drive on its own meta line**: partly. `failed` items name the drive only inside `title` ("… in Drime") and have no `drive_id`. Add `drive_id` and drive name fields to every item, and a title without the drive (S).
  - **Wording**: the frame's titles differ from the service's, for example "Could not upload “x”" against "Could not upload “x” in Drime". Its texts differ too ("It is still on this computer; try again once you are back online"). The service owns these strings (in `attention_items`), so the change is in the service, with its tests (S).
- **Conflicts, one row per file ("“Recital budget.xlsx” changed in two places")**: needs service work (S to M). Today `attention` gives **one** grouped item, "N files changed in two places", keyed `conflicts`, so one dismissal hides every conflict up to the newest. `conflicts.list` already gives each conflict with `drive`, `path`, `detected_at` and `copy_local_path`. Make one attention item per conflict (`conflict:<id>`) and move D-072's "happened once" rule to each conflict, with the dismissal tests changed to match.
- **Try again**: ready (`attention.retry { id }`, for `failed` items).
- **Details**: ready (`failed.details` = `op.last_error`). Where it opens (an expander or a small window) is the app's choice. DESIGN §3 and PLAN §6.4 still apply: rclone wording is acceptable there, as a technical detail.
- **Show in folder (conflict)**: ready (`conflicts.list[].copy_local_path` plus the app's `reveal_path`).
- **Mark as done (conflict)**: ready (`conflicts.resolve { id }`).
- **Sign in again**: ready (`drive.sign_in_again { drive_id }` through the app's `sign_in_again` command, which opens the browser). The frame's "This drive is paused until you sign in" has to match what the service really does: such a drive is not marked `paused` in `drive.list`. Check how it behaves before using that sentence. The item's `text` comes from `sign_in_needed`.
- **"I emptied it" (the `empty` kind)**: ready (`drive.emptied_ok`). It is not in the frames, but the page has to offer it.
- **Unsyncable: Show in folder**: partly. It has `drive_id` and `path`, but no local path. Add `local_path` (S, or the app joins it with `drive.list.folder`).
- **Dismiss (X)**: ready (`attention.dismiss { key }`).
- **Dismiss all**: ready (`attention.dismiss_all`).
- **"Nothing has been deleted from the cloud."**: app only (fixed text).
- **Back arrow**: app only.

## 7. Footer

- **Overall status words ("Syncing 2 items", "Up to date", "Paused", "Not set up yet")**: partly.
  - "Syncing N items": `status.pending` plus the running entries in `status.transfers`, with `status.transfer_line` for "41%".
  - Up to date, Paused and Not set up yet: `status.state`.
  - `status.state` also gives "Attention needed" and "Waiting for OneDrive". The frames show the footer as "Syncing 1 item" while a drive needs attention, so the footer does **not** follow the tray icon's urgency order. The rule needs one line in DESIGN: footer = activity; the bell and the icon = attention. The words can then come from the app, or from a new `status.footer` (S).
- **Pause all / Resume all**: ready (`pause_all`, `resume_all`, with `all_paused` worked out from `drive.list`). Hidden when not set up.
- **The leaf in outline when not set up**: app only.

## 8. Not set up yet

- **The state**: ready. `status.state == "Not set up yet"` before any drive and on first run (D-070). Up to date never shows before setup is finished.
- **"…appear as a folder in C:\Users\Sean\Arborclone"**: partly. `settings.get.sync_root` is there. On a first run, before the folder step, it is the **suggested** folder, which may change. Wording such as "by default in …" covers that, or use `first_run` to choose the sentence.
- **Add cloud storage button**: ready (the wizard).
- **No bell badge, no Pause all**: app only.

## 9. Fonts: Figtree and Besley (SIL Open Font License 1.1)

App only, no service work.

- Put the files with the app, for example `crates/arborclone-app/ui/fonts/`, as WOFF2:
  - Figtree 400, 500, 600 and 700, or the variable font covering 300–900.
  - Besley 600 as a **real static 600 instance**, never synthesized (DESIGN §5). Google Fonts serves Besley as a variable font; the static 600 is in the font's GitHub repository.
- Declare them with `@font-face` in `style.css`. The present CSP (`default-src 'self'`) already allows local fonts. Nothing is loaded from the web.
- Licences: each font's `OFL.txt` goes into `licenses/` (beside `rclone-COPYING.txt`), with one entry each in `THIRD-PARTY-NOTICES.md`. The OFL allows bundling. The fonts must not be sold alone, and a renamed modified version may not use the reserved name.
- Fallbacks: Segoe UI Variable, Segoe UI, system-ui.
- A test: the bundled files exist and their licences are present (in the spirit of `one_name.rs`).

## 10. Light and dark, following Windows

App only, no service work.

- `tokens.css` puts light in `:root` and dark in `[data-theme="dark"]`. A short script in `common.js` sets `data-theme` from `matchMedia('(prefers-color-scheme: dark)')` and follows its `change` event. WebView2 reports Windows' app mode there.
- `style.css` already has one `prefers-color-scheme` rule for the old windows. Batch 1 restyles only the panel; the old windows stay as they are (DESIGN §12).
- Set the panel's acrylic tint per theme. When the theme changes, `WindowEvent::ThemeChanged` lets Rust do that.
- "Match Windows" is the only mode in batch 1. The Appearance setting (light, dark, match) is batch 2.
- Windows contrast themes: check them with `forced-colors` (DESIGN §15).

## 11. Cloud service logos: manifest and weekly check

App and repository only, no service work.

- **Logos** (DESIGN §9): Drime, OneDrive, Google Drive, Dropbox, Box, pCloud, MEGA, Proton Drive, Koofr, Amazon S3 and Backblaze B2. Every other service gets a neutral tile with its first letter. They are bundled under `crates/arborclone-app/ui/logos/` as SVG where the brand offers one.
- **Manifest** `ui/logos/manifest.json`, one entry per logo:
  - `id`
  - `rclone_types`, for example `["onedrive"]`. S3 needs the provider too: only `provider = AWS` gets Amazon's logo, so `drive.list` would need to expose the S3 provider (S, service).
  - `file`
  - `sha256` of the bundled file
  - `source_url`: a direct link to the asset, not a web page, so it can be hashed
  - `guidelines_url`: the brand guideline
  - `checked`: a date
- **Weekly workflow** `.github/workflows/logo-check.yml`: `schedule: cron` weekly plus `workflow_dispatch`, `runs-on: ubuntu-latest`, `permissions: issues: write, contents: read`. A script (`scripts/check-logos`, POSIX sh or Python) fetches each `source_url` and compares its SHA-256 with the manifest's.
  - On a difference, it opens one issue per logo titled "Logo changed: <service>", labelled `logo-check`. When that issue is already open, it adds a comment instead (`gh issue list --label … --search`).
  - A failed fetch is reported the same way as "could not check", so a dead link is not silent.
  - Nothing is replaced and nothing is committed. `GITHUB_TOKEN` is enough.
  - The comparison is easier to test if the script takes a fixture folder (as with `test-round-helpers.ps1`).
- **Caveats**:
  - Some brands publish their logos only inside a press-kit page or a zip. Then `source_url` points at the zip or file, and the check compares the extracted file.
  - Hashing raw SVG text flags changes that alter no pixels. Accept that, or normalise whitespace first.
  - **Needs the owner (HUMAN_TODO)**: read each brand's guideline and confirm that showing the logo for "connects to <service>" is allowed. Some, Google's for example, set rules on size, clear space and colour.
  - THIRD-PARTY-NOTICES should say that the logos are their owners' trademarks and are not under the project's licence.

## 12. Other items from DESIGN §9 to §12, briefly

- Interface icons (24 px box, 18 px drawn, 1.8 px stroke): app only.
- The Leaf component (outline or filled): app only.
- Focus ring (2 px, outside the control) and keyboard order: app only.
- Icon buttons named for screen readers: app only.
- Status colours (five, with words and shapes, never colour alone): app only.
- Times relative when recent, sizes with one decimal under 10: app only. Shared JS helpers, with tests through the WebDriver layer or a small JS test.
- Components (Button, IconButton, Tooltip, BellButton, SearchField, Tab, DriveLine, FileRow, StatusBadge, NoticeRow, Menu, MenuItem, Wordmark, Leaf): app only. Build each once in `ui/`.
- Text scaling to 200 %: app only. The panel's height cap and scrolling have to hold up.
- macOS: the batch 1 panel is Windows first (DESIGN §14). The menu bar version follows later and uses vibrancy.

---

## What batch 1 can build today

All of this needs no change to the service:

- The panel window: left-click, placement above the clock, acrylic, hiding when focus leaves, the open motion and reduce-motion.
- The right-click native menu: Open Arborclone, Pause all or Resume all, Settings, Quit Arborclone (asks first).
- The top bar: logo, wordmark, Add cloud storage, Open Arborclone folder, Arborclone's Trash with its count in the tooltip, the bell with its count (from `attention`), and the Settings menu with Settings, Help and feedback, and Quit.
- The Cloud drives tab: lines with logo and name; Open folder; the ••• menu; in-progress rows from `transfers`. Status words and dots worked out in the app from `drive.list`, `transfers`, `ops` and `attention`, as a stopgap until `drive.list` gives them.
- The All activity tab: In progress with % and sizes; Today, Yesterday and older groups; error rows; the drive filter over the 200 newest rows; the type filter.
- The Needs attention page, with the service's present wording and rows: Try again, Details, Sign in again, I emptied it, dismiss, Dismiss all. The grouped conflicts row opens a list from `conflicts.list` with Show in folder and Mark as done for each file.
- The footer: status words from `status`, and Pause all / Resume all.
- The not-set-up state.
- The fonts bundled, with their licences.
- Light and dark that follow Windows.
- The logo manifest, the bundled logos (once the owner has checked the brand guidelines) and the weekly logo-check workflow.

## What waits for the service batch

Largest first:

1. **`search`**: file and folder names on every drive, cloud-only included, from the index. Also the Explorer check that "show in folder" works for a folder never opened, plus the call to create placeholders if it does not. **M.**
2. **One Needs attention item per conflict** (`conflict:<id>`), with D-072's dismissal rule per conflict. **S–M.**
3. **Per-drive status in `drive.list`** (`status`, `status_text`). This replaces the app-side stopgap. **S–M.**
4. **Open on the web**: a `web_url` per drive, including the folder address for one-folder drives on Google Drive, OneDrive and Drime. Never a share link. **S–M.**
5. **The attention items' fields**: a time, `drive_id` and the drive's name on every item, titles without the drive, the frame's wording, and `local_path` for unsyncable items. **S.**
6. **`activity` parameters**: `drive_id` and `kinds`, plus each row's size and whether it is a folder, so that a drive's three latest files and the drive filter stay full. **S.**
7. **Small additions to `status` and `drive.list`**: `attention_count`, a `footer` line (once DESIGN says the footer shows activity, not attention), the type behind a wrapped drive, and the S3 provider for the logo. **S.**

## Questions for the owner

1. Does the tray's right-click "Open Arborclone" open the panel or the folder?
2. The footer while something needs attention: the frames show "Syncing 1 item", so is the rule "footer = activity, bell and icon = attention"?
3. Should steps that are waiting but not yet moving show under In progress?
4. Where does Help and feedback go? (Suggested: the repository's Issues page.)
5. Approval of the Draft frames before building.
6. The logo brand-guideline review (goes into HUMAN_TODO when the logo work starts).

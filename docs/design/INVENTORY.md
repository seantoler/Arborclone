# UI batch 2: what the service already offers

Written 19 Dec 2026 on branch `ui-batch-2` (from main at 9ebcb0a). It covers the frames of FRAMES.md's first three tables, all approved, and DESIGN.md as copied the same day. It is an inventory only: no code has changed. The batch 1 inventory is in git history (`git show 12850e4:docs/design/INVENTORY.md`).

Verdicts:

- **ready**: the app can build it today. The call, field or command is named.
- **needs service work (S/M/L)**: a new call, field or behavior in the service, or new native code. S is under half a day with tests, M is one to two days, L is more.
- **app only**: no service is involved.
- **not true**: a sentence in a frame that the app does not do. It is not built as drawn; what is true is said.

"The service" is the daemon's JSON-RPC (`crates/arborclone-daemon/src/lib.rs`, `dispatch`). One thing applies to the whole Settings window: the service has no general settings store. `settings.set` knows three keys (`bandwidth_limit`, `poll_minutes`, `ignore`). Any new setting (appearance, notification switches, ask before emptying, and so on) needs either new keys there or an app-side file. **Planned: one small generic `settings.set`/`settings.get` for the app's own keys, kept in the service's database next to the others (S).** It is counted once here and not again in each row.

---

## 1. Cloud services

### The nine Popular tiles

Checked against the pinned rclone (v1.76.0, `rclone config providers`, run on an empty temporary config) and `service_form` (which decides browser sign-in, token or form).

| Service | Verdict | What is there, what is missing |
|---|---|---|
| Google Drive | **ready** | Browser sign-in (`drive.sign_in`, `open_browser` event). Tested in every round. Only in builds that carry the Google client (`drive.service_options` says `unavailable` otherwise). |
| iCloud Drive | **needs service work (M)** | rclone's `iclouddrive` asks for Apple ID and password, then for a **two-factor code** sent to the person's Apple device, as a second question during setup. The service answers every such question with Cancel (`drive.add`/`drive.sign_in`: `ask` → `Answer::Cancel`), so setup fails. Needed: a wizard step that shows the question and sends the answer back (the config state machine). Apple also expires the session regularly, which would come back as "Sign in again" and needs the same code step. Never tested with a real account (rclone measured no test account either, D-050). **Not to be tested with the owner's own Apple ID.** |
| OneDrive | **ready** | Browser sign-in. Tested in every round. |
| Dropbox | **ready, untested** | Browser sign-in with rclone's own app key. Never run with a real account. |
| Box | **ready, untested** | Browser sign-in. Never run with a real account. |
| MEGA | **ready, untested** | Form: email, password, and a 2FA code field when the account has one. Never run with a real account; whether MEGA asks for a new code later is not known. |
| pCloud | **ready, untested** | Browser sign-in (rclone picks the EU or US server from the sign-in). |
| Proton Drive | **ready, untested** | Form: username, password, 2FA code, mailbox password (two-password accounts). rclone marks the backend beta. |
| Amazon S3 | **ready, untested; S for the tile** | Form (`s3`): access key, secret, region. The tile must preset `provider = AWS` and hide rclone's 30-odd other S3 providers (app, S). The Amazon logo for a connected drive needs `drive.list` to say the S3 provider (service, S; left out in batch 1). |

Under "ready" the wizard works today for that service; "untested" means no person has used it with a real account. Sign-ins of the "form" kind ask for a password inside Arborclone, which is passed to rclone and stored (obscured) in the rclone config.

### What the search list can offer today

`drive.services` (without advanced mode) lists every type the pinned rclone does not hide, minus wrappers and the local disk (`ADVANCED_ONLY_SERVICES`). That is **60 services**, alphabetically by the names shown:

1Fichier, Akamai NetStorage, Amazon S3 (and S3-compatible), Backblaze B2, Box, Citrix ShareFile, Cloudinary, DOI datasets, Dropbox, dosya.dev, Drime, Enterprise File Fabric, FileLu, Filen, Files.com, FTP, Gofile, Google Cloud Storage, Google Drive, Google Photos, Hadoop (HDFS), HiDrive, HTTP, Huawei Drive, iCloud Drive, ImageKit.io, Infomaniak kDrive, Internet Archive, Internxt Drive, Jottacloud, Koofr, Linkbox, Mail.ru Cloud, MEGA, Microsoft Azure Blob Storage, Microsoft Azure Files, Microsoft OneDrive, OpenDrive, OpenStack Swift, Oracle Object Storage, pCloud, PikPak, Pixeldrain, premiumize.me, Proton Drive, Put.io, QingStor, Quatrix, "Read archives", Seafile, Shade FS, Sia, SMB, SFTP, Storj, SugarSync, Uloz.to, WebDAV, Yandex Disk, Zoho WorkDrive.

Findings for the list:
- **Read-only or unsuitable types are offered**: DOI datasets, HTTP, "Read archives", Google Photos and Internet Archive cannot hold a synced folder (D-050's audit says so). Proposed: take them off the default list (service, S), like the wrappers.
- Several names are rclone's (`service_name` has no name for many: "Pcloud", "seafile", "Mega" come through as rclone writes them). The list needs a display name for each (service or app, S).
- Logos exist for eleven services (batch 1). The rest get the lettered tile, as DESIGN §9 says.

## 2. Setup wizard

- **Window: fixed 720 x 640, not resizable; inside Settings at the Settings size**: app only.
- **LeafSteps, pinned step bar and action row, fades**: app only.
- **Folder step** (path, "212 GB free on this drive", Change…): ready for the path (`settings.get.sync_root`, `location.check`, `location.set` on first run). The free space is app only (a Windows call from Rust, S).
- **Cloud step**: search field and nine tiles, hover and chosen states (DESIGN §12): app only, over `drive.services`. Rules in section 1.
- **Sign in, browser**: ready. `drive.sign_in` sends `open_browser`; "Open the page again" reopens the same address; `drive.cancel_signin` on Back or Cancel. "Waiting for Microsoft" uses the service's name.
- **Sign in, Drime token** (guided paste, Show, "Token checked. It works."): ready. The token goes to `drive.sign_in` with `access_token`; the service checks it by connecting, and the green line shows after that succeeds. "Open Drime" uses `token_help_url`. The closing sentence: see section 9.
- **What to sync**: ready (`drive.folders`, `drive.check_folder`).
- **Name** (field, full path preview, "Add cloud drive"): ready (`drive.suggest_name`, `drive.add`/`drive.connect`; the path is `sync_root` + name).
- **Discard changes? on Cancel inside Settings**: app only.
- **All set** (static arbor by drive count, badge, Add another, Close, Open folder): app only, over `drive.list` and `open_path`. Drawings: 1 to 24 drives, 24 for more (22 Dec).

## 3. Settings window

- **780 x 640 at first, never resizes itself; resizable to 640 x 480 at least; remembers its size**: app only (the size kept in the app's own file or the generic store).
- **Six sections, sidebar, version at the bottom** (`status.version`): app only.

### General

| Control | Verdict |
|---|---|
| Start Arborclone when I sign in | **ready** (`autostart_get`, `autostart_set`; the uninstall keeps the choice, D-079). |
| Appearance: Light, Dark, System | **app only** (stored in the generic store; System is today's behavior). |
| Arborclone folder: path, Open | **ready** (`sync_root`, `open_path`). |
| Arborclone folder: Move… | **needs service work (L).** The service refuses a new folder once any drive exists (`location.set`: "can be chosen only before the first cloud storage is added"). Moving means: pause everything, unregister the Windows sync root, move the downloaded files and the folders, register the new root, recreate the cloud-only placeholders, and recover safely when any step fails half way (another disk, a full disk, a file in use). Layer 3 tests throughout. **Leave the button out.** |
| Check each cloud for changes | **ready** (`poll_minutes`, applies to all drives). |
| Files that never upload, Edit list… | **ready** (`settings.get.builtin_ignore`, `ignore`; `settings.set { ignore }`). The service has 12 built-in patterns; the frame shows 10. The two others are Arborclone's own working files (`*.sclstub`, `.arborclone-*`) and stay hidden. |
| Ask before emptying the Trash | **app only** over the generic store; on by default. The panel reads it before Empty Trash. |
| Empty the Trash by itself (Never, or after a time) | **needs service work (M).** No such timer exists. It deletes from clouds unattended, so it belongs in the service's loop, with tests that it never deletes an entry younger than the chosen time or one changed in the cloud since (the existing emptying rules). **Leave it out.** |

### Network

| Control | Verdict |
|---|---|
| Upload speed, Download speed | **ready, to be confirmed by a test (S).** The service passes one rate string to rclone's `core/bwlimit` and reapplies it at start. rclone's rate syntax takes `UPLOAD:DOWNLOAD` (for example `off:4M`), so the two menus can be written as one string. A test against the real rclone has to confirm `core/bwlimit` accepts the pair. |
| Keep this computer awake while syncing | **needs service work (S).** Nothing asks Windows to stay awake today. The service would call `SetThreadExecutionState` while transfers or steps are waiting, and release it when idle. |
| "Limits apply to all cloud drives together." | True (one rclone limit). |

### Notifications

Today the app sends one notification: "moved to Arborclone's Trash", once per new entry (`notify_new_trash`, tauri-plugin-notification). It is not in the frame; it stays as it is.

| Control | Verdict |
|---|---|
| Something needs attention | **app only** (the app sees new `attention` items on its 3 s poll). |
| A large upload or download finishes; Large means bigger than | **needs service work (S).** Finished transfers stay in `transfers` for only 5 s (`DONE_KEPT_MS`), so a poll can miss one, and `activity` rows have no size. Needed: finished transfers kept until read (or a size in `activity`). |
| A new version is available | **needs work and your decision (M).** No update check exists. It would contact GitHub regularly, the app's first outward call that is not a cloud. **Leave it out** until you decide. |
| Every upload or download finishes | **needs service work (S)**, the same as the large-transfer switch. |
| Sound: Windows sound, None | **app only** (see section 7). The Arborclone chime stays hidden. |
| Try it: Send a test | **app only.** |

### Advanced

| Control | Verdict |
|---|---|
| rclone: version, "its own copy", Details | **needs service work (S)** for the version (rclone's `core/version` is not passed on; `status.rclone` is only its state). The frame says 1.73.0; the pin is 1.76.0. **"An rclone you installed yourself is never changed" is only half true:** Arborclone uses its own rclone program, but it reads and writes the person's own rclone settings file (`%APPDATA%\rclone\rclone.conf`, unless `RCLONE_CONFIG` is set). Sign-ins made in Arborclone appear in the person's rclone, and the other way round. |
| Cloud drives from your own rclone setup: Choose… | **partly.** `drive.import` adds every remote not yet a drive, with no choice. A list of candidates to choose from needs a small call (S). |
| Logs: Open logs folder | **app only** (the state folder's `logs`). **"Kept for 14 days" is not true:** `daemon.log` and `rclone.log` grow with no limit. A 14-day limit is service work (S). Until then the hint is left out. |
| Save a report for troubleshooting | **needs service work (M).** No diagnostics export exists. CLAUDE.md rule 9 requires paths and tokens redacted. **Leave it out.** |
| Detailed logging | **needs service work (S)** (the log level is fixed at start from `RUST_LOG`). **Leave it out.** |

### Cloud storage and the drive page

| Control | Verdict |
|---|---|
| List of drives, with lettered tile, "Waiting for …", Disconnected | **ready** (`drive.list`: `state`, `waiting`, `type`; the app's per-drive status from batch 1). |
| Header status and "checked 2 minutes ago" | Status **ready** (batch 1's per-drive words). "Checked … ago" **needs service work (S)**: `drives.last_poll_at` exists in the database but is not read or sent. |
| Open folder | **ready**. |
| Open on the web | **needs service work (S–M)**, as in batch 1: no web address for any drive. **Leave it out.** |
| Pause syncing / Resume syncing | **ready** (`drive.pause`, `drive.resume`). |
| Cloud folder sentence | **ready** (`cloud_folder`, `location`). |
| On this computer: path, Rename… | **ready** (`drive.rename`; it renames the folder on disk too). |
| Account and Sign in again | **ready** for the account name (`account`) and Sign in again (`drive.sign_in_again`). "…signed in with **on December 9**": not recorded (S). Without it the line names the account only. |
| Cloud storage used, with the bar | **needs service work (S).** rclone's `operations/about` is wrapped (`api.about`) but not offered as a call. Some services report no total; then the row hides. |
| Check for changes, per drive ("Same as General") | **needs service work (S).** Each drive has its own `poll_interval_secs`, but `settings.set poll_minutes` overwrites all of them and no call sets one drive. |
| How changes are found | **ready** (`compared_by_text`; the wording is the service's). |
| Disconnect… | **ready** (`drive.remove` without `forget`): stops syncing, keeps downloaded files as ordinary files, removes cloud-only placeholders, keeps the sign-in and records, zero cloud calls. The Disconnect dialog's sentences are true. |
| Remove… | **ready as a call** (`drive.remove_preview`, `drive.remove_for_good`), **but the frame's text is not true** (section 9). |
| "Technical details for this drive are under Advanced" | Advanced has no per-drive details today. Leave the line out, or show the drive's details (rclone type, remote name, how changes are found) in Advanced (app only, S). |

### About and Licenses and credits

- **Version, links**: app only (`status.version`, `status.commit`).
- **Built with** rclone (MIT), Tauri (MIT or Apache 2.0), Figtree and Besley (OFL 1.1), with View license: app only (the texts are in `licenses/`). **"All other open-source libraries", View full list:** app only, from `ui/licenses/open-source.json`, made by `scripts/third-party-licenses.py` (D-094).
- **Thanks: OpenCfDrive**: **not true as drawn** (section 9).

## 4. Trash tab in the panel

- **"Trash · N" tab, list (name, when deleted, size, drive), the cloud mark**: ready (`trash.list`: `path`, `is_dir`, `size`, `deleted_at`, `drive`; `status.trash` for the count).
- **Restore, Restore all**: ready (`trash.restore {id}`, `trash.restore {all: true}`).
- **Empty Trash…**: ready (`trash.empty {confirm: true}`; the answer says what was really deleted and what was put back because it changed in the cloud).
- **The question with "Don't ask again"**: app only (the generic store; the Settings switch turns it back on).
- **Empty state**: app only.
- **The top bar's Trash button removed (five buttons)**: app only.

## 5. The rest of the panel

- **Fades at the bottom and, once scrolled, at the top**: app only.
- **Drive states: lettered tile, "Waiting for …", disconnected**: ready (batch 1 already works them out).
- **Quit and Empty Trash as small dialogs inside the panel**: app only. The Quit dialog's upload line counts running uploads in `status.transfers`.
- **The gear opens Settings at Cloud storage**: app only.
- **The old Settings, wizard, Trash and Conflicts windows go**, and with them Disconnect, Remove, Details and Quit as windows: app only. The CLI keeps its commands.

## 6. Dialogs

- **Disconnect**: ready, text true.
- **Remove**: call ready, text not true (section 9).
- **Discard changes**: app only.
- **Move the Arborclone folder**: needs service work (L). Left out with the button.
- **Rename a drive**: ready (`drive.rename`).
- **Files that never upload**: ready (section 3). "Files that are already in a cloud stay there" is true: a pattern only stops uploads.
- **Order: main button, then Cancel; centered on a 45 % scrim over Settings**: app only.

## 7. Notification sound

Arborclone is installed by its own installer, without an MSIX package, so Windows treats it as an app without package identity. For such an app a notification can only play one of **Windows' own notification sounds** (`ms-winsoundevent:…`) or be silent. Microsoft documents a custom sound file only through `ms-appx:///`, which points inside an app package, and Arborclone has none. So: **"Windows sound" and "None" are notification settings; a future Arborclone chime would have to be a silent notification while the app plays the sound itself.** Not yet tried in the test machine; it will be when the chime exists. Batch 2 builds only Windows sound and None.

## 8. iCloud Drive

Not to be tested with any real account of the owner's. HUMAN_TODO gets an item for a throwaway Apple account. PROGRESS notes that iCloud Drive must be tested, or taken off Popular, before any release. Today it cannot be set up at all (section 1: the two-factor code).

## 9. The sentences checked

1. **Drime: "The token stays on this computer."** True as far as it goes: it is saved only on this computer and is sent only to Drime. But it is kept as **plain text** in the rclone settings file, `%APPDATA%\rclone\rclone.conf` (rclone marks it sensitive, not a password, so it is not obscured). That file is the person's own rclone file, read by any rclone on the computer, and uninstalling Arborclone keeps it. Proposed: "The token is saved on this computer, in rclone's settings, and is only ever sent to Drime. You can cancel it at any time on Drime's token page."
2. **Quit: "1 upload is in progress. It starts again next time."** True. A step that was running when the service stopped is set back to waiting at the next start (`reset_running_ops`). It starts again from the beginning, not where it stopped. Running downloads that Explorer asked for are not steps; they don't start again by themselves.
3. **Empty Trash: "Where a cloud has a trash of its own, they go there and can still be restored from it."** True for drives set up in Arborclone: it never sets rclone's `hard_delete` (Drime, OneDrive, MEGA) or `use_trash = false` (Google Drive), so deletions go to the service's own trash. Not guaranteed for a drive imported from the person's own rclone setup, where they may have set those. "Restored from it" means on the service's website, for as long as that service keeps its trash; Arborclone cannot restore from there. Services with no trash (S3, SFTP, WebDAV) delete for good. Suggested: "Where a cloud has a trash of its own, they go there, and you can restore them on its website for a while."
4. **Thanks: OpenCfDrive, "Studied for how cloud-only files can work on Windows."** Not true. Arborclone adapted OpenCfDrive's designs for running rclone in the background and for deciding whether a file changed and when it is safe to upload or delete (D-006). It did not adapt its Windows cloud-files code. The adapted parts are under OpenCfDrive's MIT license, so it belongs under **Built with** (MIT, View license; `licenses/OpenCfDrive-LICENSE.txt`), not only under Thanks. Suggested: "OpenCfDrive: how Arborclone runs rclone and tells whether a file changed. MIT."

And three more found while checking:

5. **Remove dialog and drive page** ("forgets its sign-in on this computer. Files already downloaded stay in its folder." and "1 file has not finished uploading. It will stay on this computer only."). **Not true.** What Remove does (D-061):
   - Downloaded files go to the Recycle Bin, and the drive's folder is removed.
   - A file not yet uploaded blocks Remove, until it is uploaded or the person chooses to keep it in a Recovered folder.
   - The sign-in is deleted only if Arborclone made it and no other drive uses it.
   - The drive's Trash entries are dropped; the cloud keeps those files.

   Either the text follows the service, or the service changes to match the frame (M: keep downloaded files in place, keep unfinished files in place). **Your choice.**
6. **Advanced: "An rclone you installed yourself is never changed."** The program, yes. Its settings file is shared, as in 1 above.
7. **Advanced: "Logs: Kept for 14 days."** Not true: no limit today.

---

## What batch 2 can build today

- Tray panel: Trash tab with Restore, Restore all, Empty Trash and the empty state; five top-bar buttons; fades; the drive states; Quit and Empty Trash as in-panel dialogs; the gear to Settings at Cloud storage.
- Empty Trash question with "Don't ask again", and "Ask before emptying the Trash" in General (with the generic settings store, S).
- Settings window, six sections, sizes and fades. General: start at sign-in, Appearance, the folder's path and Open, check interval, Files that never upload, Ask before emptying. Network: upload and download limits (once the test confirms the pair), the note. Notifications: Something needs attention, Sound (Windows sound, None), Send a test. Advanced: Open logs folder, Choose… as "Add all" or left out. About with Licenses and credits (with the OpenCfDrive correction). Cloud storage list and each drive page: status, Open folder, Pause, cloud folder, Rename…, account and Sign in again, how changes are found, Disconnect…, Remove… (with true text).
- The wizard, both forms, with every Popular tile but iCloud Drive working (S3 with the preset provider).
- Dialogs: Disconnect, Remove (true text), Discard changes, Rename a drive, Files that never upload.
- All set, static, from the three drawings.
- The old windows removed.

## What waits (left out of batch 2 unless you say otherwise)

Largest first:

1. **Move the Arborclone folder** (button and dialog). **L.**
2. **iCloud Drive setup** (the two-factor question in the wizard). **M.** The tile stays only if it works; see the question below.
3. **Empty the Trash by itself.** **M.**
4. **Save a report for troubleshooting** (redacted). **M.**
5. **A new version is available** (also needs your decision on contacting GitHub). **M.**
6. **Open on the web.** **S–M.**
7. **Large and every transfer finishes notifications** (finished transfers kept until read). **S.**
8. **Keep this computer awake.** **S.**
9. **Cloud storage used; "checked … ago"; the sign-in date; per-drive check interval; rclone version; detailed logging; a 14-day log limit; choosing which rclone drives to add; the S3 provider for the logo; read-only services off the list.** **S each.**

## Questions for you

1. **iCloud Drive** cannot be set up today (two-factor code). Build the code step in this batch (M, tested only once a throwaway Apple account exists), or leave the tile out of Popular until then?
2. **Remove**: change the text to what Remove does now (downloaded files to the Recycle Bin, unfinished files block or go to Recovered, the sign-in deleted only when Arborclone made it), or change Remove to match the frame (M)?
3. **The S items in the list above**: build any of them in this batch? Each is small, but each is service work and lengthens the round.
4. **The four sentences** in section 9: are the suggested wordings right?

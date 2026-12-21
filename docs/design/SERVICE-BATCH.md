# The service batch: what each item needs

Written 20 Dec 2026 on branch `service-batch` (from main at 7289655), as step 0: no code has changed. Updated the same day with the owner's answers to section 7, and DESIGN.md copied again with them. The scope is DESIGN.md's "Service batch scope" paragraph (copied from the handoff the same day) and the owner's list of 20 Dec. `docs/design/INVENTORY.md` (batch 2) and the batch 1 inventory (`git show 12850e4:docs/design/INVENTORY.md`) say what the service offers today; this file does not repeat them.

Sizes, as in the inventories: **S** is under half a day with its tests, **M** one to two days, **L** more. "The service" is the daemon's JSON-RPC (`crates/arborclone-daemon/src/lib.rs`, `dispatch`). "Layer 2" is the engine against rclone's stand-in, "layer 3" the Windows provider on a real sync root, "WebDriver" the app's windows against the real service on this PC, "the kit" the checks in the test machine against the three real clouds. Every new setting goes in the service's existing store (`ui` keys, or a named service key), not in a new file.

Each test is written first and seen failing, as before.

---

## 1. What the approved frames show and the app leaves out

### 1.1 Open on the web

- **Service:** a `web_url` on each drive in `drive.list`. A whole-cloud drive gets its service's fixed page (drive.google.com, onedrive.live.com, Drime's web app, and so on, from one table). A one-folder drive gets the folder's own page where the service has one: Google Drive from the folder's ID (`https://drive.google.com/drive/folders/<id>`), OneDrive and Drime from their IDs. The OneDrive and Drime address forms are **VERIFY** items, checked against the test accounts by reading the API only, never by scripting the websites. A service with no known page gets no `web_url`, and the button is then not shown. It is never a share link: nothing is made public (`operations/publiclink` is never called).
- **App:** the drive page's Open on the web button, shown only with a `web_url`, opening it in the default browser.
- **Size:** M (S for the fixed pages; the folder addresses make it M).
- **Tests:** layer 2: the address for each service and mode, and no call to the cloud other than reading the folder's ID. Unit: no address is ever built from anything but the table and an ID. WebDriver: the button is there or not. Kit: on each of the three clouds, in both modes, the address the service gives has the expected form and the ID matches the run folder's ID read through the API. The kit does not open a browser.

### 1.2 Transfer notifications and the large-transfer size

- **Service:** today a finished transfer stays in `transfers` for 5 s (`DONE_KEPT_MS`), so a poll can miss it. New: `transfers.finished { after }` gives each finished upload or download with an increasing number, its size, drive, name and result, kept for 10 minutes. The app asks for everything after the last number it saw, so nothing is missed between two polls and nothing is told twice.
- **App:** two switches in Notifications, "A large upload or download finishes" (on, with "Large means bigger than" at 1 GB, as in the frame) and "Every upload or download finishes" (off), both stored under `ui`. One notification per finished transfer, or one summary line when several finish within a poll. Nothing is told at start for transfers that finished before.
- **Size:** S.
- **Tests:** layer 2: a transfer finishing between two polls is reported once; the numbers survive a quick finish; a failed one says so. Unit (app): which transfers are told, for each switch and size. Kit: a large upload on one cloud shows the notification (read as D10 reads the attention notification).

### 1.3 Keep this computer awake

- **Service:** while any transfer runs or any step waits on a drive that is not paused, the service asks Windows to stay awake (`SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED)`, never `ES_DISPLAY_REQUIRED`: the screen may still turn off). It lets go within a minute of going idle, and at once on pause or quit. The switch is a service setting, off by default as in the frame.
- **App:** the switch in Network.
- **Size:** S.
- **Tests:** layer 3, on this PC: with the switch on and an upload held running, Windows' own record of the process's request (read with `CallNtPowerInformation`, which needs no administrator) shows it; after the upload, and with the switch off, it does not. Kit: the same check in the test machine during the large upload.

### 1.4 Storage used and "checked … ago"

- **Service:** `drive.about { id }` gives total, used and free from rclone's `operations/about` (already wrapped as `api.about`), asked at most once every 10 minutes per drive and kept in memory. A service that reports no total gives none, and the row hides. `drive.list` gains `last_checked_at` from `drives.last_poll_at`, which is already written at each full look and not read.
- **App:** the storage row with its bar, and "checked … ago" in the drive page's header.
- **Size:** S.
- **Tests:** layer 2: the numbers, the 10-minute limit (counted calls), a service without a total; `last_checked_at` moves after a poll. WebDriver: the row and the line. Kit: on the three clouds, `drive.about` answers and the used figure is a number (whether Drime gives a total is a **VERIFY**).

### 1.5 The per-drive check interval

- **Service:** each drive already has `poll_interval_secs`, but `settings.set { poll_minutes }` overwrites every drive. New: a drive's interval is either "Same as General" (stored as no value) or its own; `drive.set_interval { id, minutes | null }`; the General setting changes only the drives that follow it.
- **App:** the menu on the drive page, "Same as General" first.
- **Size:** S.
- **Tests:** layer 2: General changes only the drives that follow it; a drive's own value survives a restart and a General change; the loop polls each drive at its own pace (counted with the test clock). The database change has an upgrade test from alpha.3's schema.

### 1.6 Advanced: the rclone version, detailed logging, bringing in drives

- **The rclone version.** Service: `status.rclone_version` from rclone's `core/version`, asked once when rclone starts. App: the version in Advanced's rclone line. **S.** Tests: layer 2 against the stand-in, and `rcd.rs` against the real pinned rclone (1.76.0).
- **Detailed logging.** Service: `settings.set { detailed_logging }` switches the service's log level (a reload handle on its log filter) and rclone's (`options/set` with `LogLevel` DEBUG or NOTICE) without a restart, and it is kept across restarts. Detailed logging turns itself off after 24 hours (the owner's decision), and Advanced says so. With it: the 14-day limit on `daemon.log` and `rclone.log` (daily files, older ones removed at start and once a day), so the frame's "Kept for 14 days" becomes true. App: the switch and the hint. **S.** Tests: unit for the file rotation and removal with a test clock; layer 2: the level changes without a restart, and comes back after 24 hours; `rcd.rs`: rclone accepts the level.
- **Bringing in drives from my own rclone setup.** This depends on section 4. Service: `drive.import_candidates` reads the person's own rclone file (only when asked, never written) and lists its sign-ins that are not drives yet, with their service names. `drive.import { names }` copies the chosen ones, and any sign-in they wrap (an alias, crypt or union names another), into Arborclone's file and adds them as drives. A sign-in of a service where using one copy cancels the other (3.5, step 5) is listed with "sign in again in Arborclone" instead of a check box, and is never copied. The automatic import of every sign-in at each start ends. App: Choose… opens a list with a check box per sign-in. **M.** Tests: layer 2 with two temporary rclone files: the list, the copy of a wrapped sign-in with what it wraps, nothing imported unasked at start, and the person's file byte for byte the same afterwards. WebDriver: the dialog.

### 1.7 Save a report for troubleshooting

- **Service:** `report.save { path }` writes one zip to a place the person chooses. It holds the logs of the last 3 days; a summary of the database (drives with their service, mode, state and counts, the steps waiting or failed, the attention items, the settings); the versions of Windows, Arborclone and rclone. It never holds the rclone settings file or any token, key or password. Redaction, in line with CLAUDE.md rule 9: the person's folder and the Arborclone folder become `%USERPROFILE%` and `<Arborclone folder>`; every file and folder name inside a drive becomes a short stable code (the same name gives the same code in the whole report, so a reader can follow one file through the logs); account e-mail addresses are masked; anything shaped like a token (`access_token`, `refresh_token`, `Bearer`, rclone's `--rc-pass`) is removed. Nothing is sent anywhere: the person attaches the file to an issue if they choose to.
- **App:** the button opens Windows' save dialog, then shows the file in its folder.
- **Size:** M.
- **Tests:** unit: the redaction, on a fixture of real log lines from the rounds with names, paths, an address and tokens planted in them: none of them survives, and the same name gives the same code. Layer 2: the zip's contents and the absence of the rclone file. Kit: in the test machine, save a report after a round and search it for the run folder's names, the tester's account name and every cloud token in the machine's rclone file. None may appear. The kit reads the tokens there only to compare, and prints none.

## 2. The batch 1 service gaps (INVENTORY.md, batch 1)

### 2.1 Per-drive status words

- **Service:** `drive.list` gains `status` and `status_text`, worked out in the service by the rules the panel uses today (D-087: Disconnected, Needs attention, Paused, Waiting for …, Uploading/Downloading/Syncing N files, Syncing N items, Up to date). The panel's stopgap (`panel.rs`) then reads them instead of working them out.
- **App:** the panel and the drive pages read the service's words.
- **Size:** S–M.
- **Tests:** the existing panel rule tests (`panel_model.rs`) move to the service as layer 2 tests with the same cases; the panel keeps a test that it shows what the service says.

### 2.2 One Needs attention item per conflict

- **Service:** `attention` gives one item per open conflict (`conflict:<id>`, "“Recital budget.xlsx” changed in two places"), with its Show in folder and Mark as done, and D-072's dismissal rule applied per conflict. The grouped `conflicts` item goes.
- **App:** the panel drops its stopgap rows from `conflicts.list`; dismissing one conflict hides that one only.
- **Size:** S–M.
- **Tests:** layer 2: two conflicts give two items; dismissing one leaves the other; a new conflict on a dismissed file shows again (D-072). The panel WebDriver test with two conflicts.

### 2.3 The fields on attention items

- **Service:** every item gains `at` (when the problem was first seen, now stored beside D-072's dismissal record), `drive_id` and the drive's name; titles without the drive in them; the frame's wording; `local_path` for "can't sync" items.
- **App:** the meta line ("Drime · 8:05 PM") from the fields.
- **Size:** S.
- **Tests:** layer 2: every kind of item carries the fields, and `at` stays the same across polls and a restart.

### 2.4 The drive filter and sizes on All activity

- **Service:** `activity { drive_id, kinds, limit }`, each row with its size and whether it is a folder. The table keeps its last 1,000 rows per drive instead of 1,000 for all drives together, so a quiet drive's rows do not drop out of a busy week.
- **App:** the drive filter asks the service instead of filtering the 200 newest rows; sizes on the rows; a drive's three latest files on the home page.
- **Size:** S.
- **Tests:** layer 2: the filters, the per-drive keep, the sizes; an upgrade test of the table.

### 2.5 The real service behind wrapped drives

- **Service:** a drive made from an alias, crypt or other wrapping sign-in (the test drives, and drives brought in from the person's own rclone setup) says `type: "alias"` today, so it gets a letter tile and rclone's word. `drive.list` gains `service_type`, found by following the wrapped sign-in's `remote` to the end, and `service` names that. Arborclone's own one-folder drives (D-034) store the folder in the drive and already carry the real type; nothing changes for them.
- **App:** the logo and name from `service_type`.
- **Size:** S.
- **Tests:** layer 2: an alias over Google Drive gives Google Drive; an alias over a local folder gives "A folder on this computer"; a chain of two; a loop of sign-ins naming each other ends without hanging.

### 2.6 Koofr and Backblaze B2 names

- **Service:** `service_name` gains "Koofr" and "Backblaze B2" (the panel names them itself today).
- **App:** the panel's own names go.
- **Size:** S (minutes).
- **Tests:** the unit test of `service_name`.

## 3. New in this batch

### 3.1 Search of file and folder names

- **Service:** `search { q, limit }` over the index (`items`), which holds every name on every drive, cloud-only items included (the full look crawls each drive). It matches names only, without case, and the start of words first; never contents. Each result gives the drive, its path, file or folder, size, and whether it is on this computer or cloud-only. A search reads only the database: no cloud call, no download. Show in folder works for a folder Windows has never listed, by asking the provider to create the placeholders along the path first. That provider step is the only Windows-side piece.
- **App:** the panel's search field and results ("5 files and folders on 3 drives", Folders and Files, the path, the state mark), Open and Show in folder.
- **Size:** M.
- **Tests:** layer 2: cloud-only items are found; a name inside a file's contents is not; zero cloud calls during a search (counted on the stand-in); 100,000 items answered in under 50 ms on this PC (the index test's size). Layer 3: Show in folder on a file in a folder never opened selects it without downloading it. WebDriver: the panel's search.

### 3.2 Empty the Trash by itself

- **Service:** a service setting `trash.auto_empty`: Never (the default), after 7 days, after 30 days or after 90 days (the owner's choices; no 1-day choice). Once an hour, entries older than the chosen time are emptied by the same code and rules as Empty Trash: an entry changed in the cloud since it was deleted here is put back, not deleted, and reported. Each automatic emptying writes one activity row saying how many went and how many were put back. A drive that is paused or waiting is skipped. Nothing else deletes.
- **App:** the menu in General, Never first.
- **Size:** M.
- **Tests:** layer 2 with the test clock and counted cloud calls: with Never, zero delete calls in a simulated year; an entry one minute younger than the time is never deleted; an entry changed in the cloud is put back; a paused drive is skipped; a setting changed back to Never stops a pass that has not started. Kit: with the default, nothing is deleted from any cloud during the round. The round does not wait days for an automatic emptying on a real cloud; that path is the same call as Empty Trash, which the kit already runs.

### 3.3 A click on a notification in the notification centre

- **Today:** a click on the toast opens the right page (D10, batch 2), because the app is running and gets the click. After the toast has gone to the notification centre and the app has quit, Windows starts Arborclone with no word of what was clicked, so it opens with no page.
- **Service:** none.
- **App:** Arborclone registers as the notification activator for its own app ID: a COM class registered for the person (under `HKCU`, by the installer and again at each start) and named on the Start menu shortcut (`ToastActivatorCLSID`). Windows then hands the click's arguments to Arborclone whether it is running or not. Each notification carries its page (`attention`, `trash`, `activity`, or the panel's home), and Arborclone accepts only those words. The uninstaller removes the registration. A web-callable address (`arborclone:`), the smaller alternative, is not used: any web page could ask the browser to open it.
- **Size:** M.
- **Tests:** unit: the arguments map to pages and anything else is ignored. A layer 3 test on this PC: Windows activates the registered class with the arguments (through `INotificationActivationCallback`, no click needed). Kit, extending D10: a notification is left to go to the notification centre, Arborclone is quit through the panel, then the notification centre is opened and the notification clicked; the panel must open on Needs attention. A second case, with the app still running and the toast gone, has the same result.

### 3.4 New-version notice

- **Service:** once a week (and at the first start after an install), if the switch is on (on by default): one HTTPS GET to `https://api.github.com/repos/seantoler/Arborclone/releases?per_page=10`. That address lists pre-releases; `/releases/latest` does not. **What the request sends:** the address above; the headers `User-Agent: Arborclone` (GitHub refuses requests without one; it carries no version), `Accept: application/vnd.github+json` and `X-GitHub-Api-Version`; nothing else. No cookie, no account, no ID, no version of this install, no list of clouds. Like any connection, it shows GitHub this computer's IP address and when it asked. The answer is compared with this build's version (a pre-release counts only for a pre-release build); a newer one becomes one notice ("Arborclone 0.1.0-alpha.4 is available") with a link to its release page. The check never downloads or installs anything. A failed check is retried at the next week's turn and is never an attention item. The time of the last check is stored. With the switch off there is no request at all.
- **App:** the switch in Settings > Notifications; Check for updates in About (asks at once, says "You have the latest version" or names the new one); the notice once per new version.
- **Size:** M.
- **Tests:** unit: version comparison, including pre-release order. Layer 2 against a local stand-in server: once a week by the test clock; zero requests with the switch off; the request's headers exactly as listed above and nothing else (the stand-in records them); the notice once per version. Kit: Check for updates in the test machine against the real GitHub (a read, no account).

### 3.5 Sign-ins move to Arborclone's own rclone settings file

The plan below is for the owner to approve before any of it is written. Today Arborclone reads and writes the person's own rclone file (`%APPDATA%\rclone\rclone.conf`, or wherever `RCLONE_CONFIG` points): sign-ins made in Arborclone show in the person's rclone, and Arborclone imports every sign-in it finds there as a drive at each start.

**After the move.** Arborclone's sign-ins live in `%LOCALAPPDATA%\Arborclone\rclone.conf`, readable only by the person (the file's access list says so). rclone runs with `--config` pointing there. The person's own rclone file is never written again. It is read only when the person opens Advanced's "Cloud drives from your own rclone setup" (1.6). The file is not encrypted for now (DESIGN.md).

**The one-time move on upgrade**, before rclone starts, at the first start of the new version. It is safe to interrupt at any point, a crash or power loss included: after a restart it either finishes or leaves everything as it was (see the tests).

1. **What is copied:** the sign-ins of every drive in Arborclone's database, connected or disconnected, and any sign-in those wrap (an alias, crypt or union names another). Nothing else: sign-ins in the person's file that no drive uses stay where they are and are not copied, including those of drives the person removed (`hidden_remotes`).
2. Arborclone's file is written and then checked: each copied sign-in must read back the same as the original (as built: read back and compared key by key; rclone then starts on it, D-090).
3. **A backup** of the person's file, byte for byte, next to it: `rclone.conf.arborclone-backup-<date>`, **made only when something is taken out of the file** (as built, D-090: a file nothing is taken out of needs no way back). It stays there; an uninstall does not remove it.
4. **What is taken out of the person's file:** only the sign-ins Arborclone made, as the owner proposed. Those are the drives not marked `imported` (the database records which drives were brought in), plus nothing they wrap that the person made. It happens only after the backup exists and Arborclone's file has passed its check. If the person's file changed since it was read (another rclone refreshed a token meanwhile), nothing is taken out this time and the step is tried again at the next start. The file is replaced in one step (written beside it, then renamed), so a crash leaves the old file or the new one, never half of one.
5. **Sign-ins Arborclone brought in from the person's own setup** (`imported`) are copied, and stay in the person's file as well; from then on the two copies renew separately (the owner's decision). **Except where using one copy cancels the other.** Checked against rclone v1.76.0's documentation and code:
   - **Box:** a refresh token "can be used to obtain a new Access Token and Refresh Token only once" (Box's documentation, quoted by rclone); rclone names copying the config file and using it in two places as a cause of "invalid refresh token".
   - **Jottacloud, and the services built on it** (rclone's `jottacloud` type: Telia Cloud, Tele2 Cloud, Onlime, Elkjøp Cloud): "Refresh Token Rotation" and "Automatic Reuse Detection": each renewal invalidates the old refresh token, and reusing an old one invalidates the whole family, so both copies fail.
   - **Proton Drive:** rclone writes a new access and refresh token back to the config at every renewal of the session (`authHandler` in `backend/protondrive`), so the copy left behind holds a replaced token. Treated as cancelling.
   - **iCloud Drive** (not offered in this batch): its session is a trust token rclone renews; treated as cancelling if it is ever offered.
   - **Not cancelling, so copied:** Google Drive (its refresh token does not change), OneDrive (Microsoft issues a new refresh token at each renewal but does not revoke the old one), Dropbox (long-lived refresh token), pCloud (no renewal), HiDrive (its 60-day validity is extended by use), the services signed in by password or key (MEGA, Koofr, S3, B2, SFTP, WebDAV and the like: each copy logs in itself) and Drime (a fixed token).
   For the cancelling services the sign-in is **not copied**. At the move, its drive is left as it is in the database but marked "Sign in again", and the attention item says, plainly: "Box gives a sign-in to one program at a time. To keep your own rclone working, Arborclone did not take its copy: sign in to Box again here." Sign in again then makes Arborclone's own sign-in in its own file; the person's stays untouched. A test pins the list (a service type added to it or taken off it fails the test until this section changes).
6. A marker in the database records that the move is done. A start that finds the marker does nothing. A move that failed at any step before 4 leaves the person's file as it was, and Arborclone keeps working on the person's file until a later start finishes the move. The activity list says so once.
7. An encrypted rclone file cannot be read without its password, so nothing moves. Arborclone cannot use such a file today either; that is unchanged, and Advanced says why.

**Downgrade.** An older Arborclone reads the person's file again. The sign-ins Arborclone made are no longer there, so its drives cannot connect and show "Sign in again". Brought-in drives still work. The way back is to put the backup in place of the person's file: during the alpha that is enough (the owner's decision), and the release notes say so. Nothing in Arborclone undoes the move automatically.

**Uninstall.** Without the checkbox, Arborclone's data is kept, its rclone file with it, and a reinstall carries on with the same sign-ins. With the checkbox ("delete Arborclone's data"), Arborclone's rclone file goes with the rest of its data: every sign-in Arborclone held on this computer is gone. Nothing changes in any cloud, and the sign-ins can be revoked on each service's account page. The person's own rclone file and the backup are never touched by an uninstall. The checkbox's text says that sign-ins are removed.

**What else changes:** the Drime token sentence and Advanced's rclone line ("It shares rclone's settings file …") become true to the new state. `RCLONE_CONFIG` then means "where the person's own file is" (read for bringing in drives); `ARBORCLONE_RCLONE_CONFIG` names Arborclone's file (tests).

- **Size:** L.
- **Tests:** layer 2 with temporary files only (the person's file a fixture, never the real one): a file with an Arborclone-made sign-in, a brought-in one, an unused one, an alias chain and a removed drive's. After the move: Arborclone's file holds exactly the first two and what they wrap. The person's file holds the brought-in, the unused and the removed drive's sign-ins, and everything else in it is unchanged. The backup equals the original byte for byte. A second start does nothing. A failure injected at each step, and a process killed at each step (a stand-in for a crash or power loss: the move run in a child process stopped at a numbered point, then a normal start), leaves either the finished move or everything as it was, never a mix; the next start finishes it. A change to the person's file between read and write takes nothing out. An encrypted file moves nothing. Then a long run (sign in, sign in again, token renewal on the stand-in, remove for good with sign-out, bring in a drive): the person's file's hash and time do not change. Uninstall with and without the checkbox. Kit: the upgrade from the alpha.3 snapshot moves the tester's sign-ins (the test machine's own file, never the owner's). The round then runs on Arborclone's file; the tester's rclone file keeps one hash from the move to the end of the round; the backup is there; every cloud works in both modes.

## 4. Small leftovers

- **Hide the Popular heading while the search list is open** (app, S). WebDriver: the heading is not shown with the list open, and shown again after.
- **A fixed clock for the panel tests** (app tests, S): `panel_webdriver.rs` sets the panel's "now" through a test-only setting, so "1 hr ago" and "Yesterday" no longer depend on the time of day. Test: run at a clock set to 00:30 and 01:30, where it fails today.
- **The two timing-failure occurrences of #66's push run and the #66 tick in PROGRESS:** these go in with the `progressive-early-bytes` PR (the test fix of main's CI failure, opened 20 Dec), which is a change to main. Nothing is left for this batch.

## 5. Not in this batch

Moving the Arborclone folder (its own batch right after, with its own full round); iCloud Drive (until there is a throwaway Apple account); right-click menus in the panel; the S3 provider for the Amazon logo; the generated license list (owed before any release, PROGRESS).

## 6. Pull requests and rounds

**Two pull requests, two full rounds.**

1. **The sign-ins move (3.5) alone, first.** It changes where every sign-in lives and is the one item that can stop drives working on an upgrade. Its round is the usual upgrade from the alpha.3 snapshot, on the three clouds in both modes, plus the new checks above. Bringing in drives (1.6) and the uninstall text belong with it.
2. **Everything else (sections 1, 2, 3.1 to 3.4, 4)**, on top of the first once it is merged. Most of it adds calls and fields; the parts that delete (3.2) or run unattended (3.2, 3.4) have their layer 2 tests and the round's checks. One full round, including the extended D10 and the new kit checks.

The whole batch fits in one PR tested by one round, but a problem in the move would then hold back everything else, and the move is easier to review alone. Expected: **two full rounds**, plus short test-machine checks while building D10's notification-centre case (as with D10 in batch 2); a third round only if one of the two fails on something that needs a new build.

## 7. The owner's answers (20 Dec)

1. Brought-in sign-ins: copied, except for services where using one copy cancels the other (3.5, step 5: Box, Jottacloud and its white labels, Proton Drive; iCloud Drive if offered). For those, the person signs in fresh in Arborclone, with a plain message why.
2. Downgrade: restoring the backup by hand is enough during the alpha; the release notes say so.
3. Detailed logging turns itself off after 24 hours.
4. Empty the Trash by itself: Never (the default), after 7 days, after 30 days, after 90 days.

PR 1 (the sign-ins move) is built first and alone; PR 2 starts only after PR 1 is merged.

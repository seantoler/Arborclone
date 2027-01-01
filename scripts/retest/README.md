# Retest kit

Does the file work of a retest round in the test account, checks the results and writes one report (DECISIONS.md D-049). The agent runs the rounds; what a script cannot do is on one page, `docs/RETEST_MANUAL.md` (`MANUAL-CHECKS.md` in the downloaded kit).

| File | What it is |
| --- | --- |
| `retest.ps1` | The retest: checks 1 to 11 on the test drives (8d renames each test drive's folder and back; 10 is issue #31: a file renamed onto the name of a file just deleted, then on, and for synced files Empty Trash afterwards; 11 removes each test drive and adds it back with the same name, last because the drive comes back with a new number. A sign-in that is a copy of one in the tester's own rclone file goes with the drive and is brought in again, only on a recorded test account; the tester's file must not change (D-092); with `-LargeFile`, 12 is a large file there and back: free space looked at first, upload, Free up space, copy back by File Explorer with its dialog's remaining-size figure read, the service's percentages both ways, the SHA-256, and the service's own trash emptied afterwards in accounts marked as made for testing; 19 moves the Arborclone folder, see below). Also `-PrepareManual` and `-RemoveManual` for the manual page's files, and `-Local` to prove the kit without any cloud account. |
| `installer-check.ps1` | The installer paths that need no administrator: the new build over the running copy; with `-AlsoUninstall`, uninstalled keeping settings and installed again. |
| `desktop-checks.ps1` | The steps of the manual page a script can do on the desktop after all: Explorer's Home, Send to > Compressed (zipped) folder, Compress to > ZIP file, the status icons, "What needs attention" with two items, Windows Security's history, and on Drime the website's editor saving in place (in Edge, in the session already signed in). It works Explorer's own menus, so nobody may be at the keyboard. |
| `vm-run.ps1` | Runs a whole round in the Hyper-V test machine from the PC that hosts it: snapshot, install, connect, the three scripts above, reports back, a one-screen summary. See "The test machine" below. |
| `vm-guest.ps1` | The part of `vm-run.ps1` that runs inside the machine. Not for use by hand. |
| `awake-recorder.ps1` | Writes down what Windows says keeps the machine awake, for check 16. Started by `vm-run.ps1`; not for use by hand. |
| `guest-network.ps1` | The machine's network address and its way to the clouds, at the start of a round. Not for use by hand. |
| `installer-gui.ps1` (in `scripts/`) | Presses the installer's and the uninstaller's buttons; shared with the release workflow's installer test. |

The **Windows release** workflow packs these as the artifact `arborclone-retest-kit`, next to the installer. It is a workflow artifact only, never a release asset.

## In the test account

Windows PowerShell 5.1, standard user, Arborclone installed and running, the test drives connected by hand, each on a cloud folder named `_synclone-test`.

```powershell
powershell -ExecutionPolicy Bypass -File C:\Users\Public\arborclone-retest-kit\retest.ps1
```

Options: `-Drives <name>,<name>` (default: every connected drive on a `_synclone-test` folder), `-LargeFileMB <n>` (a timed upload, off by default), `-KeepRunFolder`, `-DrimeWaitMinutes <n>` (default 4), `-TimeoutScale 2` on a slow connection.

**Pace and count (D-055).** Against real clouds the kit waits three seconds before each check (`-PauseBetweenChecksSec`) and leaves at least two seconds between two of its own questions to one cloud (`-CloudQuestionEveryMs`), so that a round does not look like an attack to the service. The report ends with the requests made to each cloud during the run: Arborclone's (counted by the service, one request to rclone, which may be several to the cloud), the kit's own rclone commands, and how many were answered by "slow down" or by refusing. Everything the kit does on the cloud side goes through rclone; it never works the OneDrive or Google Drive websites. The one website worked by a script is Drime's editor (`desktop-checks.ps1`, D9), because nothing else saves the way it does.

Output: `C:\Users\Public\arborclone-retest-<time>\report.txt` (paste it into the chat) and `logs.zip` (logs and database copies, taken before any cleanup). Exit code 0 only if no check failed.

Each check ends as one of:

| Result | Meaning |
| --- | --- |
| `PASS` | What the check is about happened, and Arborclone did the right thing. |
| `FAIL` | Something went wrong; the lines under it say what. |
| `INCONCLUSIVE` | Nothing went wrong, but what the check is about did not happen in this run, so it shows nothing either way. Counted on its own in the `RESULT` line, never as passed. Check 2e (a file renamed while its upload runs) when the upload was not running at the rename; check 6a when Drime did not move the file's time by itself. Run again; for 6a a longer `-DrimeWaitMinutes` may catch it. |
| `N/A` | The check does not apply in this run (no room for the large file, for example, or no second disk for 19a to 19c); the reason says why. Never counted as passed. Only with `-Local`: check 15 for a folder without an ID (a folder on a disk has none), and check 18 for a developer build (only a build for users asks GitHub). Against a real cloud both fail instead, and so does check 18 on an installed copy. |
| `SKIP` | Not run here (wrong kind of drive, `-Local`, an option). |

## The installer check

```powershell
powershell -ExecutionPolicy Bypass -File C:\Users\Public\arborclone-retest-kit\installer-check.ps1
powershell -ExecutionPolicy Bypass -File C:\Users\Public\arborclone-retest-kit\installer-check.ps1 -Setup C:\Users\Public\Downloads\Arborclone-0.1.0-alpha.5-windows-x64-setup.exe -AlsoUninstall
```

`-Setup <path>` names the installer to check. Left out, the newest `Arborclone-*-windows-x64-setup.exe` in `C:\Users\Public\Downloads` is used, then the newest in `C:\Users\Public`, then in the account's own Downloads folder; the script prints which one it took. If there is none it says what it needs and ends with exit code 2. It never stops to ask. Other options: `-AlsoUninstall` (also uninstall, keeping settings, and install again), `-AllowUnsigned` (a pull request's build), `-OutRoot <folder>` (where the report folder goes; default `C:\Users\Public`).

## What it touches

- **Files:** only inside `_retest-<time>` in each test drive's folder (`_retest-manual` for `-PrepareManual`). Every path goes through one function that refuses anything outside that folder. A drive whose cloud folder is not `_synclone-test` is refused.
- **Arborclone:** through the service's own interface, the one the tray and the windows use, with a fixed list of calls: reading (status, drives, settings, activity, steps waiting, Trash, conflicts) and the actions a person has in the tray (Refresh, Pause, Resume, Disconnect, connect again, Restore selected, Delete selected, and moving the Arborclone folder to check 19's own places). Delete selected is only ever sent with the IDs of the run's own Trash entries; the whole Trash is never emptied. Disconnect is never sent with "forget" or "sign out".
- **The cloud:** with the `rclone.exe` Arborclone ships and the account's existing sign-ins, only inside the run's folder: listing, and the cloud edit, cloud replacement and cloud delete some checks need. The sign-ins are never read, printed or copied; command lines and outputs in the report pass through a filter for tokens.
- **Windows Recycle Bin:** files Arborclone put there because the run deleted them in the cloud are removed again, matched by their original path inside the run's folder. Nothing else in the Recycle Bin is touched.
- **Cleanup:** at the end the run's folder is deleted in the cloud and here, and its own Trash entries are removed. The kit waits for as long as Arborclone is still at it (up to 15 minutes), and check 9c says whether Arborclone itself removed the folder from the cloud and how long that took, before the kit removes anything with rclone. Then the kit looks, whatever happened before: check 9a fails with `NOT CLEANED UP` when the run's folder is still on this PC or still in the cloud folder. (Paths longer than 260 characters, which Windows PowerShell 5.1 cannot remove, are removed with `rd` on the long form of the path, inside the run's folder only.)
- **A service's own trash** (Google Drive's, OneDrive's recycle bin, Drime's trash) is emptied only when all of these hold, checked just before, every time: the account carries the mark; the runner passed the record of the test accounts (`-TestAccounts`); the machine was restored from a snapshot that record lists (`-Snapshot`); and the service, asked then with that very sign-in, names an email address whose SHA-256 is the one recorded for that service. Otherwise nothing is emptied and the report's notes say why. Run by hand, the kit never empties a service's trash. See `test-accounts.ps1` and D-064.

Check 8c disconnects each test drive and connects it again, which is the whole drive by nature; it does so only for drives on a `_synclone-test` folder. Check 8d renames each test drive's folder in the Arborclone folder to `<name> renamed`, which renames the drive, and renames it back; the cloud is not touched. If the run stops in between, the kit renames it back at the end, or says in the report's notes which folder to rename by hand.

## Check 19: the Arborclone folder is moved

Runs after check 11, on every test drive at once, because there is one Arborclone folder. The run's folder then holds files in the cloud only, on this device and always kept.

| Case | What happens |
| --- | --- |
| 19a | To another disk, stopped from outside in the middle (every Arborclone program killed) and started again: the move is undone and says why. |
| 19b, 19c | To another disk, and back. |
| 19d | To another folder on the same disk, stopped in the middle in the same way. With an installed Arborclone the uninstaller is started first and must refuse (exit code 3) and leave the program folder as it was. |
| 19e, 19f | To another folder on the same disk, and back. |
| 19g | A file that was in the cloud only opens after all that. |

After each move, for every drive: each file and folder of the run with its size, time, state and SHA-256 (a file in the cloud only is not read, that would download it), the cloud's list with path, size, time and ID, and Arborclone's waiting steps, Trash and conflicts, all as before; no upload, download or delete in its activity; the old folder gone; nobody else let into the new one. For the two stops the kit holds one file open, so that the move is still going on when Arborclone is stopped; the report says how much was copied by then.

The other disk is `-OtherDisk <its top>`. In a round `vm-run.ps1` makes one inside the machine (T:, a virtual disk). Without it 19a to 19c are `N/A`. With `-Local` a folder counts as the other disk (`ARBORCLONE_MOVE_OTHER_DISK`, developer builds only). The kit moves the folder only to its own two places and back home; if a case fails it moves it home when it can, and the report's notes say where it is otherwise.

## Check 20: a drive nobody opened is disconnected

Runs after check 11 and before check 19 (D-116). Afterwards the drive's folder has to be an ordinary one: left as a cloud folder in no drive, it opened for nobody and stopped a move to another disk (25 Dec). With `-Local` the kit connects a third cloud for it, opens nothing and disconnects it. In the test machine it looks at the folder of the drive that check 11 brings in and disconnects; where check 11 brings none in, it is `N/A`. The folder stays, so check 19 moves it with the rest.

## Check 16: who keeps the computer awake

Windows says who only to an administrator. In a round `vm-run.ps1` starts `awake-recorder.ps1` with those rights beside the steps with `-LargeFile`; it asks Windows every 3 seconds while the kit wants to know, and the kit reads its file (`-AwakeRecord`). Arborclone must be named during the upload and no longer after it, whatever else keeps the computer awake. Without a fresh answer the check fails and says why. Without a recorder the check reads Windows' state for the whole computer, as it did before D-116.

## Proving the kit (`-Local`)

```powershell
cargo build -p arborclone-cli
powershell -ExecutionPolicy Bypass -File scripts\retest\retest.ps1 -Local -ServiceExe target\debug\arborclonectl.exe
```

Starts a developer build of the service in `target\tmp\retest-local-<pid>` with its own settings folder, pipe, Arborclone folder and a temporary rclone config holding two drives backed by rclone's local backend, and a third for check 20, then runs the same checks. No cloud account, no real Arborclone folder and no real rclone settings are used. CI runs this on Windows on every push (`ci.yml`), and the release workflow runs it against the installed build (`-InstalledCopy`, CI only).

What the local backend cannot show is reported as SKIP, never PASS: check 6a (Drime moving a file's time by itself).

## Whole clouds (`-WholeCloud`)

`retest.ps1 -WholeCloud` runs on drives that show a whole cloud, so that whole-cloud behaviour is tested too. It does so only for a cloud whose top folder holds a file named `synclone-throwaway-account.txt`: the mark that the account was made for testing and everything in it may be created, changed and deleted. A whole-cloud drive without the mark is refused, with or without the switch; without the switch only drives on a `_synclone-test` folder are accepted, as before. The kit still keeps its files inside `_retest-<time>` (at the top of the cloud), but check 8c disconnects and connects the whole drive and 8d renames its folder.

The mark is written by `vm-run.ps1 -MarkThrowawayAccounts`, never by the kit itself. Never put it in an account that holds anything you want to keep.

## The test machine

`vm-run.ps1` drives the Hyper-V machine `Arborclone-Test` from the PC that hosts it (DECISIONS.md D-054; `Synclone-Test`, its name until 14 Dec, is used when no `Arborclone-Test` exists, D-082). Windows PowerShell 5.1, an ordinary window, by a member of **Hyper-V Administrators**:

```powershell
# a build made on this PC from a branch (not signed), on one-folder drives
powershell -ExecutionPolicy Bypass -File scripts\retest\vm-run.ps1 -Snapshot "<snapshot>" -Installer target\release\bundle\nsis\Arborclone_0.1.0-alpha.5_x64-setup.exe

# a signed installer from a Windows release run, on whole clouds and then on one-folder drives
powershell -ExecutionPolicy Bypass -File scripts\retest\vm-run.ps1 -Snapshot "<snapshot>" -Installer C:\Users\<you>\Downloads\Arborclone-0.1.0-alpha.5-windows-x64-setup.exe -Mode Both -LargeFile

# the last round before a release: nothing takes turns
powershell -ExecutionPolicy Bypass -File scripts\retest\vm-run.ps1 -Snapshot "<snapshot>" -Installer <signed setup.exe> -Mode Both -LargeFile -BothModes
```

**Taking turns (D-106).** In a round with `-Mode Both` the two slow parts run on one kind of drives each: the large files (checks 12 and 16, with `-LargeFile`) and the desktop checks. The first such round has the large files on whole clouds and the desktop checks on one-folder drives, the next one the other way round. The summary says what ran where and what is next; `target\vm-runs\turns.json` keeps it. A part that did not run to its end keeps its turn. **The last round before a release runs both kinds: `-BothModes`.** A round narrowed by `-Only`, `-DesktopOnly` or `-Drives` takes no turns and runs both.

**The time sheet (D-106).** Each round leaves `time-sheet.txt` beside `summary.txt`: per check, by how many minutes it made the round longer, when it last failed and why, and the last real fault in Arborclone it caught. The rounds' own files say when a check failed; what the failure was is in `caught.csv` here. **After a round with a failure, once it is explained, add a line:** the check, the round's folder name, the cause (`program`, `kit`, `cloud` or `unknown`) and a few words. No names, addresses or IDs from the logs.

**Where rounds start.** Since 31 Dec: `-Snapshot "Agent - Arborclone alpha.5 installed, Drime website signed in (31 Dec)"`: "Agent - Arborclone alpha.5 installed, Drime website signed in (29 Dec)" with a new sign-in to Drime's website, which had run out. That one is the published 0.1.0-alpha.5 installed over "Agent - Arborclone alpha.4 installed, Drime website signed in (25 Dec)", with the one-folder drives connected and Edge signed in to Drime's website for D9a and D9b. The alpha.4 snapshot is kept for the upgrade over alpha.4, and "Agent - Arborclone alpha.3 installed (15 Dec)" for the one over alpha.3. For the upgrade from Synclone alpha.2 (the take-over), start from "Agent - alpha.2 installed, Windows updated (13 Dec)" instead; the alpha.2 snapshots are kept for that.

What it does, in order: restores the snapshot; waits for tester's desktop; copies in the installer and this folder; installs silently; connects the test drives from the sign-ins the machine already has (no browser); runs `installer-check.ps1`, `retest.ps1` and `desktop-checks.ps1` on tester's desktop; copies every report folder to `target\vm-runs\<time>`; prints the summary (also `summary.txt` there; `run.txt` is everything it printed, written as it goes). Exit code 0 only if nothing failed.

**Free memory before a round (D-084).** Before the snapshot is restored, `vm-run.ps1` checks this PC's free memory: the machine's own memory (8 GB; Hyper-V takes all of it when the machine starts) plus a 5 GB margin, so 13 GB. With less, it says how much is free and how much is needed and waits, checking every 30 s and saying it again every 5 minutes, then starts on its own; nothing is restored or started meanwhile. `-MemoryMarginGB` changes the margin; `-MemoryWaitMinutes` gives up after that long (0, the default, waits until there is enough). A machine already running needs only the margin. During the round `watch-round.ps1` still warns below 3 GB and stops the round below 1.5 GB.

**The way to the clouds (D-109).** After every restore the machine gets a new network address (a snapshot comes back with an old one, which leads nowhere once this PC has restarted). Then each of Google Drive, OneDrive and Drime must answer with the sign-ins in the snapshot, before anything is copied in or installed. If one does not, both are tried once more; then the round stops with "the test machine can't reach" and the cloud's name. With `-SkipDrives` the clouds are not looked at. To try only this: `vm-run.ps1 -Snapshot "<snapshot>" -CloudCheckOnly`.

**Folders left by earlier rounds (D-116).** Before the drives are connected, a folder named exactly `_retest-manual`, at the top of a cloud or in `_synclone-test`, goes to the service's own trash, on each of the three clouds. Only in an account with the mark, and only when everything in it is what the kit makes there; otherwise nothing is deleted and the step fails and says what it found. That trash isn't emptied for it.

**The Drime trial (D-110). `.github/workflows/drime-trial.yml` runs the kit against the real Drime on GitHub's Windows machine, started by hand on main; `docs/plans/drime-trial.md` says what it does and what the public may see. `drime-trial.ps1` is its script, `drime-trial-lib.ps1` the parts that `test-round-helpers.ps1` checks with stand-ins. After a change to either, run it once in the test machine before the pull request: `vm-run.ps1 -DrimeTrial -Snapshot "<snapshot with a Drime sign-in>" -Installer <setup.exe>`. It uses the machine's own Drime sign-in, lists and clears what rounds left there (`drime-leftovers\list.txt`; one thing that is not the kit's, and nothing is deleted and the run stops), runs the look, the checks and the clean-up as GitHub would, and leaves the public reports in `drime-trial-public` in the round's folder, with the kit's full report beside them. A round that uses Drime first asks GitHub whether a trial is running, and waits until it is over.

**Following a round, and what is left running (D-082).** `watch-round.ps1` follows the running round from another window: it prints the results and steps as they come (`-All` for every line), says when this PC's free memory falls below 3 GB, stops the round and shuts the machine down below 1.5 GB, and ends by itself when the round ends or stops. It is one PowerShell process that reads `run.txt` itself; use it rather than `tail` and `grep`, which stay running after the round and keep the folder open. Only one runs at a time (a new one stops the one before; `-SkipExisting` prints only what comes after it started). `vm-run.ps1` checks before a round: another round still running stops it; a watcher, `tail`, `grep` or the like still reading `target\vm-runs` is stopped; anything else with that folder open is listed and left alone. At the end of a round it stops any watcher that has not ended by itself. `test-round-helpers.ps1` checks all of this with stand-in rounds (CI runs it); `-Only` and `-Except` run a part of it, so that parts can run side by side.

Options: `-Mode Folder` (default), `WholeCloud` or `Both`; `-LargeFile` (checks 12 and 16); `-BothModes` (above); `-Only <checks>` (passed to `retest.ps1`); `-AlsoUninstall` (passed to `installer-check.ps1`); `-SkipInstallerCheck`, `-SkipRetest`, `-SkipDesktopChecks`; `-TimeoutScale <n>`; `-SaveSnapshot "<name>"` (takes a snapshot after a run that did not stop early); `-TrayIconCheck` (below). Without `-Snapshot` the machine is used as it is; without `-Installer` what is installed is tested.

**The tray panel check (D-087).** `-TrayPanelCheck` runs `tray-panel-check.ps1` after the desktop checks: at 100, 125 and 150 % scaling (`-TrayPanelScales` for others) a left click on Arborclone's icon opens the panel, which must sit just above the taskbar, inside the screen, 400 px (scaled) wide and over the icon; a second click, a click elsewhere and Esc each close it; the right-click menu has Open Arborclone, Open Arborclone folder, Pause all (or Resume all), Settings and Quit Arborclone…; once, Open Arborclone opens the panel and Quit Arborclone… opens the Quit question, answered Cancel, with Arborclone still running. Positions are the window's visible frame (DWM's extended frame bounds, without the invisible border `GetWindowRect` counts), the width within 3 px per 100 % of scaling. Each new open waits a second, since the app ignores an icon click within 300 ms of the panel closing. The menu's window shows UI Automation no items, so the items are read from the menu itself (`MN_GETHMENU`, `GetMenuString`) and chosen with the keyboard after their name is checked (Down for the first, Up for the last). It changes no file and no drive, and puts the scaling back. Pictures of the open panel and the menu at each scaling are in the run's `arborclone-tray-panel-check-<time>` folder. `-TrayPanelDarkPictures` adds, at the first scaling, pictures of the panel in its dark theme (Windows' app mode set to dark, then put back) with the first drive open, over the wallpaper (`dark-wallpaper.png`) and over a plain white desktop (`dark-white.png`): pictures, not checks. With `-SkipRetest` it needs no sync round: `vm-run.ps1 -Snapshot <s> -Installer <setup.exe> -SkipRetest -TrayPanelCheck`.

**The missing-folder check (D-092).** `-MissingFolderCheck` runs `missing-folder-check.ps1` last: with a file not uploaded, a rename and a delete waiting on every drive, the Arborclone folder is away at a start (M1), has an empty one in its place (M2) and comes back (M3); then a new folder is started with on another disk, a virtual one made in the machine (M4), `folder.txt` is lost and emptied (M5), and that disk goes away while running (M6) and comes back (M7). In M1, M2 and M6 the clouds' listings, the waiting steps and the Trash must stay the same. It leaves Arborclone on another folder; the snapshot restored next undoes that.

**The uninstall check (D-102).** `-UninstallCheck` runs `uninstall-check.ps1` last: Arborclone is installed in folders of the person's choice, one of them with other files in it, "Just for me" (H2 to H11) and for everyone (H12 to H21), and uninstalled or installed over while a small program of the kit's, or one of the system's, has `Arborclone.exe` open. Then the machine restarts once, and what Windows was to remove must be gone and the rest there (H30). It uses no cloud: with `-SkipDrives` it needs no test drive, and with `-UninstallSetup <setup.exe>` it tries another installer than the round's. It ends with Arborclone uninstalled.

**The upgrade check.** `-UpgradeCheck` (with `-Installer`) runs `upgrade-check.ps1` three times. Before the install, in the older version, it makes on every one-folder drive a folder kept on this device, a file deleted here, and, with syncing paused, a new and a changed file that are not uploaded. Right after the install, before the kit connects any drive again: the folder is found (U1), the drives are connected and none asks to sign in (U2), the files not uploaded, the Trash entries and "Always keep on this device" are as they were (U3 to U5), and after Resume all every drive syncs both ways and Restore works (U6 to U8). At the very end it uninstalls with "Also delete settings and sync history" ticked (F1), installs again (F2), sets Arborclone up in a new folder with the sign-ins of the tester's own rclone file (F3) and syncs one file each way on every drive (F4). That is a fresh install for Arborclone, not a new Windows. The kit's cleanup removes the run folders; the snapshot restored next undoes the rest.

**The tray icon check (D-083).** `-TrayIconCheck` runs `tray-icon-check.ps1` last: it brings about each tray state for real (up to date; paused; syncing, with one drive paused and a new file in its run folder; attention, with a conflict in another drive's run folder (edited here while the drive is paused, changed in the cloud); not set up, with every drive removed from Arborclone), and at 100, 125, 150 and 200 % scaling (`-TrayIconScales 175` for 175 %, where the 28 px drawing is shown; `display-scale.ps1` sets it live, as Settings does) compares the pixels Windows shows in the notification area with the drawn PNG of that size: exact, but for half-covered edge pixels (within 2). Where the taskbar places the icon between two pixels (125 % always, 150 % for some states), Windows draws the same picture unscaled that fraction to the right, each column a blend of two of the picture's; the check then fits the fraction (in 64ths), allows 4 on a blended pixel only, places the counter-checks the same way, and names the fraction in the report. Every other size scaled to that size, and every other state, must not match. Its run folders are removed by the kit's own cleanup before the last state. It ends with no drive set up, so it cannot be followed by `-SaveSnapshot`. For the check it sets the largest screen resolution, turns transparency effects off and keeps Arborclone's icon in view; restoring the snapshot undoes them. 200 % needs a machine whose screen can be 3840 x 2160 (`Set-VMVideo -ResolutionType Maximum -HorizontalResolution 3840 -VerticalResolution 2160` while it is off; at 1920 x 1080 Windows offers at most 175 %). The pictures of the notification area and of each icon are in the run's `arborclone-tray-icon-check-<time>` folder.

**The app icon check (D-085).** `-AppIconCheck` runs `app-icon-check.ps1` last. Through the shell it compares the icon of the installed `Arborclone.exe`, its Start menu shortcut, the Apps list entry, the uninstaller and the setup file with the drawn `arborclone-app-<px>.png` at the shell's own sizes (16, 32, 48, 256: exact; at other sizes the shell makes its own picture, which is reported, not failed). On the screen, at 100, 125, 150 and 175 %, it looks for a drawing, pixel for pixel, in the Settings window's title bar and the taskbar, in Explorer's navigation pane, in Start's search for "Arborclone", in Start's pinned and recent icons and its All section (Arborclone is pinned once with Start's own menu, by keyboard, and moved to the front; Start's menus are not visible to UI Automation), on the desktop (the shortcut arrow's corner and the see-through edge left out over the photo wallpaper), in Explorer's medium icons of the install folder, and in the installer's and the uninstaller's windows (started, looked at on their first page and stopped: nothing is installed or removed). Where no drawing is there exactly it measures the tile Windows drew, says whether a drawing of that size exists, and which drawing, scaled with four GDI+ filters, it is most like (mean difference per channel; a likeness, not proof). `-AppIconScales 200` with the 4K snapshot checks 200 %. The kit's copies of the drawings are named `drawn-<px>.png`, because Windows search lists files named after the app beside it. Pictures are in the run's `arborclone-app-icon-check-<time>` folder.

How it gets onto the desktop: the snapshots are taken while tester is signed in, so a restored snapshot comes back with the desktop there. Each step is then started as a scheduled task that runs "only when the user is logged on", which Windows starts in that signed-in session with a standard user's rights and without a password. Nothing is set to sign in automatically and no password is stored in the machine.

It needs the tester account's credential at `%USERPROFILE%\.arborclone-vm-tester.xml` on the host (or `.synclone-vm-tester.xml`, its name until the rename, read when only that exists) (made once with `Get-Credential | Export-Clixml`, readable only by the Windows account that made it). The scripts never print it. Nothing is read from or copied out of the machine's own files.

To build an installer from a branch on the host (about ten minutes; it is not signed, and the runner tells the installer check so):

```powershell
python scripts\third-party-licenses.py
cd crates\arborclone-app
$env:GITHUB_SHA = git rev-parse HEAD
$env:ARBORCLONE_DISTRIBUTION = 1
cargo tauri build --ci --config tauri.release.conf.json
```

Without `ARBORCLONE_DISTRIBUTION` it is a developer build: installed, it refuses to use the installed copy's service (D-097) and ends at once, and the round stops at the install step after ten minutes (27 Dec).

## Refreshing the snapshots

A snapshot holds the machine as it was: Windows, Edge's signed-in websites, Arborclone and its sign-ins to the clouds. Take a new one when:

- **A cloud sign-in has expired** (the runner's "Connect the test drives" step says a drive could not be connected, or the kit's check 0 fails for one cloud). Google's sign-in for a test app lasts 7 days without use; Microsoft's 90 days; a Drime token until it is revoked.
- **Windows wants updates**, or the snapshot is months old.

By hand, in the machine's window (Hyper-V Manager, Connect), signed in as tester:

1. Restore the newest snapshot that still works and start from there.
2. For an expired cloud: tray, the drive, **Disconnect** with "sign out" ticked; then **Add cloud storage**, the same cloud, and sign in in the browser. Passwords and codes are typed by a person; the scripts never see them. Choose the whole cloud and keep the suggested name.
3. Open Edge and check that the three websites (drive.google.com, onedrive.com, app.drime.cloud) still open signed in; sign in again where they do not.
4. Leave tester **signed in, at the desktop, with no window open**. Do not shut the machine down and do not lock it.
5. On the host: `Checkpoint-VM -Name Arborclone-Test -SnapshotName "<what it holds, and the date>"`. Use that name with `-Snapshot` from then on. Old snapshots are never deleted by the scripts.

A new cloud account for testing needs, once: `vm-run.ps1 -MarkThrowawayAccounts` (it writes the mark and makes `_synclone-test`).

**The record of the test accounts** (`%USERPROFILE%\.arborclone-vm-test-accounts.json` on the host, or the older `.synclone-vm-test-accounts.json` when only that exists, beside the tester's credential; never in the repository) lists, per service, the SHA-256 of the test account's email address (never the address) and the snapshots that hold only test accounts. `vm-run.ps1 -Snapshot "<name>" -RecordTestAccounts` adds that snapshot and the signed-in accounts; use it only on a snapshot where nothing but the test accounts was ever signed in. It refuses, and writes nothing, when a service already has a different account recorded. Snapshots where a real account was ever signed in are never added, so the kit empties no trash there.


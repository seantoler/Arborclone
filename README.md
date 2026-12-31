# Arborclone

Your cloud storage as folders on your computer, with files that download when you open them. Built on rclone.

Arborclone is built on rclone and is not affiliated with or endorsed by the rclone project.

Arborclone puts one folder on your computer with a subfolder for each cloud storage you connect (Google Drive, OneDrive, Drime, and anything else rclone supports). Every file shows up without using disk space; open one and it downloads. Downloads stay until you remove them from the device. Changes you make upload automatically, and deleting a file locally never deletes it from the cloud until you empty Arborclone's trash.

![Explorer showing Arborclone's status icons](docs/evidence/windows-explorer-status.png)

> **Status: early alpha, Windows only.** Test versions for Windows 11 are on the [Releases page](https://github.com/seantoler/Arborclone/releases). Windows 10 (22H2) should work too, but hasn't been tested. Arborclone is new: **start with one test folder**, not your whole cloud, and keep other copies of files that matter. macOS comes later. [`PROGRESS.md`](PROGRESS.md) says where things stand.

## Install (Windows)

You need Windows 10 version 22H2 or Windows 11. Nothing else needs to be installed first: rclone comes inside the installer.

1. On the [Releases page](https://github.com/seantoler/Arborclone/releases), download `Arborclone-<version>-windows-x64-setup.exe`.
   To check the download (optional), open PowerShell in your Downloads folder and run `Get-FileHash .\Arborclone-<version>-windows-x64-setup.exe`. The value must match the `.sha256` file next to the installer on the Releases page.
2. Run the installer. The first time, Windows SmartScreen says **"Windows protected your PC"**: Arborclone's signature is new, and SmartScreen warns until enough people have installed it. Click **More info**. It shows **Publisher: US, al, Foley, Sean Toler, Sean Toler** (the signature of Arborclone's developer). Then click **Run anyway**.
3. The installer asks who Arborclone is for. **Just for me** (the default) does not ask for administrator rights and puts Arborclone in `%LOCALAPPDATA%\Programs\Arborclone`. **Anyone who uses this computer** asks for an administrator (Windows shows **Verified publisher: Sean Toler**) and puts it in `C:\Program Files\Arborclone`; each person still adds their own cloud storage and has their own Arborclone folder. Either way, Arborclone's settings and sync history are kept in `%LOCALAPPDATA%\Arborclone`, apart from the program, so installing a newer version keeps your Arborclone folder, its location and your cloud drives. If Microsoft Edge WebView2 is missing (rare on Windows 10, built into Windows 11), the installer downloads it.
4. Arborclone starts. Its icon, a green leaf on an orange arbor, is in the system tray near the clock; it may be hidden under the **^** arrow. The **Set up Arborclone** window opens and first asks where your Arborclone folder should be (`%USERPROFILE%\Arborclone` unless you choose another place). Nothing is connected before you choose, not even sign-ins you already have. Arborclone starts by itself when you sign in to this computer; you can turn that off in Settings, under **General**.

### Upgrading from Synclone

Arborclone was called Synclone up to version 0.1.0-alpha.2. If you still have it, install Arborclone 0.1.0-alpha.3 first, then the newest version: going straight to a later version hasn't been tested. Installing Arborclone over it is an upgrade: the installer closes Synclone, and Arborclone takes its place. Its settings and sync history (with any changes still waiting to upload) move to `%LOCALAPPDATA%\Arborclone`, and the old folder is kept as `%LOCALAPPDATA%\Synclone (kept after the move to Arborclone)` until you delete it (or tick **Also delete settings and sync history** when uninstalling). Your folder stays where it is, with the same files, and nothing downloads or uploads again. It shows as **Arborclone** in Explorer. Sign-ins carry over. Synclone's entry in **Installed apps**, its Start menu shortcut and its startup entry are replaced by Arborclone's; if Synclone started when you signed in, so does Arborclone.

### Your sign-ins move to Arborclone's own settings

Versions up to 0.1.0-alpha.3 kept their sign-ins in your own rclone settings file (`%APPDATA%\rclone\rclone.conf`). From 0.1.0-alpha.4 on, Arborclone moves them once, at its first start, to `%LOCALAPPDATA%\Arborclone\rclone.conf`, and after that never writes your file again. The sign-ins of your cloud drives are copied; those Arborclone made are then taken out of your file, after a copy of it as it was is saved next to it as `rclone.conf.arborclone-backup-<date>`. Sign-ins you made yourself stay in your file. For Box, Jottacloud and Proton Drive, which let a sign-in be used by one program at a time, a drive you brought in from your own rclone is not copied: it asks you to sign in again in Arborclone, and your rclone keeps its sign-in. The move is safe to interrupt, by a crash or a power cut too: at the next start it finishes, or nothing has changed.

**Going back to an earlier version** is by hand during the alpha: quit Arborclone, rename the backup to `rclone.conf` in `%APPDATA%\rclone` (in place of the file there), then install the earlier version.

## First steps: connect one test folder

The window that opens the first time takes you through these steps. Later, the **+** button at the top of Arborclone's panel opens them again.

1. Pick your cloud: one of the popular ones, or search for another. Then sign in:
   - Google Drive and OneDrive open your web browser. Sign in there and allow access. Arborclone then moves on by itself.
   - Drime uses an access token. The window shows where to create one; paste it there.
2. **What should Arborclone sync?** Choose **Just one folder**, then pick the folder you want. Start with a folder that holds a few test files. Nothing outside that folder is shown, downloaded, uploaded or deleted.
3. Keep or change the name, then choose **Add cloud drive**. **Open folder** on the last page opens it in Explorer; it is also under **Arborclone** in the navigation pane (`%USERPROFILE%\Arborclone`).

Arborclone keeps its sign-ins in its own rclone settings file, `%LOCALAPPDATA%\Arborclone\rclone.conf`. If you already use rclone, your own rclone settings are only read, never changed: in **Settings**, **Advanced**, **Cloud drives from your own rclone setup** lists the sign-ins you have there. Each one you tick becomes a cloud drive that shows its whole cloud; nothing downloads until you open it. Box, Jottacloud and Proton Drive let a sign-in be used by one program at a time, so those are not copied: add them with **Add cloud storage** and your own rclone keeps its sign-in. Uninstalling without ticking **Also delete settings and sync history** keeps Arborclone's sign-ins, so installing again carries on with the same drives.

To connect another folder of the same account later, choose **Add cloud storage** again and pick the same service. Under **Already signed in**, choose the account; you don't need to sign in again. Two cloud drives can never show the same files: Arborclone refuses a folder that is inside an already connected one, or that contains one.

### Google says "Google hasn't verified this app"

Arborclone hasn't been submitted to Google for review yet. Until Google has verified it, signing in to Google Drive shows **"Google hasn't verified this app"**, and only 100 people in total can sign in. Click **Advanced**, then **Go to Arborclone (unsafe)**, then allow access. Arborclone only talks to Google from your computer; there is no Arborclone server.

## Arborclone's panel

Click the Arborclone icon near the clock to open the panel. It shows:

- **Cloud drives**: each drive and what it is doing. Point at a drive for **Open folder**, **Open on the web** and **•••**, with **Refresh**, **Pause**, **Details…**, **Disconnect…** and **Remove…**. Click it for its recent files.
- **All activity**: what is syncing now, and what was synced lately.
- **Trash**: files you deleted here that are still in the cloud (see [Deleting files](#deleting-files-and-arborclones-trash)).
- **Search your files**: finds files and folders by name in all your cloud drives, also those that are only in the cloud.
- **Right-click** a drive, a file or an item in the Trash for what you can do with it, for example **Download now** (once, without always keeping it), **Free up space** or **Open on the web**.
- The **bell** opens **Needs attention**: files that changed in two places, sign-ins that ran out, and anything else that needs you.
- The **gear** opens **Settings**.
- **Pause all**, at the bottom, stops syncing until you choose **Resume all**.

A right-click on the icon gives a short menu with **Pause all**, **Settings** and **Quit Arborclone…**.

## How it works

- **Files show up without using space.** A cloud icon means the file is only in the cloud.
- **Open a file to download it.** It stays on your computer (green check) until you remove it.
- **Right-click a file or folder:**
  - **Always keep on this device** downloads it. On a folder, it downloads everything inside.
  - **Free up space** removes the local copy. The cloud copy stays, and files with changes not uploaded yet are kept.
- **Changes upload by themselves**, a few seconds after you save. Changes made elsewhere show up within minutes; opening a folder checks it sooner. To check now, open the panel, click **•••** on the drive and choose **Refresh**.
- **When a file changed in two places**, Arborclone keeps both copies. One of them is called `name (conflict - <computer> <date>)`. The panel lists it under **Needs attention** (the bell). **Show in folder** takes you to the files. When you have sorted them out, choose **Mark as done**.
- **Disconnecting** a cloud drive (in the panel, **•••** on the drive, then **Disconnect…**) stops syncing it. Its folder stays, with the files you downloaded and any changes not uploaded yet, as ordinary files; files that are only in the cloud are removed from this computer. Nothing is deleted in the cloud. **Connect again** picks up where it left off: changes made in the meantime, on either side, sync by the usual rules.
- **A cloud drive's own folder can't be deleted or moved away in File Explorer** while Arborclone is running. File Explorer says "The cloud operation is invalid", and a notification says where to go: **•••** on the drive, then **Remove…**. Files inside that Windows deleted first come back as cloud-only files; a file that wasn't uploaded yet can be lost if you delete for good (Shift+Delete). Renaming the folder is fine and renames the drive.
- **Moving a file or folder out of a cloud drive copies it.** Drag it to another folder, or to another cloud drive, and the original stays in the cloud (it shows again as a cloud-only file). A move within one cloud drive is an ordinary move.
- **When something needs you**, the tray icon gets an amber mark and the bell in the panel shows a number. Click the bell to see what it is.
- **If the folder you connected is renamed or deleted in the cloud**, it shows under **Needs attention**. That drive stops syncing, and nothing on your computer is removed. The message says what to do.

## Which cloud services work

Tested on real accounts, on Windows: **OneDrive** (personal), **Google Drive** and **Drime**.

Arborclone can connect many more (Dropbox, Box, pCloud, Koofr, Jottacloud, an SFTP server or a NAS, and others), but nobody has tested those yet. What matters for a synced folder is whether Arborclone can tell a changed file from an unchanged one without downloading it:

- **Should work, not tested:** services that report a checksum of each file, or keep the time a file is given.
- **Needs care:** services that do neither (Arborclone then re-reads a file when it is unsure, which is safe but uses more data), services that allow two files with one name, storage without real folders (Amazon S3 and the like), and WebDAV servers, where it depends on the server.
- **Not suitable:** photo libraries, read-only sources and the like.

A drive's page in **Settings**, **Cloud storage** says how Arborclone finds changes for that drive. The list of services, group by group, with the reasons: [docs/PROVIDERS.md](docs/PROVIDERS.md). If you try an untested service, start with one test folder and keep other copies.

## Deleting files, and Arborclone's Trash

Deleting a file or folder in the Arborclone folder **does not delete it from the cloud**. It goes to **Arborclone's Trash**, the **Trash** tab in the panel, and waits there:

- **Restore to File Explorer** (the arrow on an item) brings it back. **Restore all** brings everything back.
- **Delete from the cloud** (the bin on an item) deletes only that item in the cloud. It asks first, too, unless you turned that off.
- **Empty Trash…** deletes everything in the Trash from the cloud. It asks first, unless you turned that off. Where a service has a trash of its own (Google Drive and OneDrive do), the files go there, so you can still get them back on its website for a while.
- The Trash can empty itself after 7, 30 or 90 days. This is off unless you turn it on in **Settings**, **General**.
- When more than 100 files of a drive are deleted within a minute, Arborclone asks about them under **Needs attention**: **Put them back** or **Leave in Trash**. Until you answer, the Trash doesn't empty those files by itself.
- If the file changed in the cloud after you deleted it here, emptying the trash keeps it and restores it instead.

Files deleted in the cloud are removed here too. If you had downloaded them, the local copy goes to the Windows Recycle Bin.

## Known behaviors

- **A file moved straight from one drive's folder into another's, by some programs, goes to Arborclone's Trash instead of being copied.** Moving a file out of a cloud drive normally copies it (see How it works). Some programs move a file in a way that Windows reports as a delete in the first folder and a new file in the second, among them programs that use the rename call of Rust's standard library. The file then arrives in the second drive and is uploaded there. It also stays in the cloud it left and shows in **Arborclone's Trash**, as if you had deleted it. **Restore** brings it back to the first drive; **Empty Trash…** finishes the move, together with everything else in the Trash. Moves made in File Explorer are not affected.

## Uninstall

Open **Settings** (Windows), then **Apps**, then **Installed apps**, find **Arborclone**, then **Uninstall**. Or use **Add or remove programs**. Uninstalling:

- **never deletes anything in the cloud**: it does not even start rclone;
- **keeps every file that is on this computer**: files you downloaded, and files you saved there that were not uploaded yet. They stay in `%USERPROFILE%\Arborclone` as ordinary files that no longer sync. A note there explains this. Copy what you need, then delete the folder yourself;
- removes the cloud-only placeholders (their content is in the cloud) and the **Arborclone** entry in Explorer's navigation pane;
- never touches your own rclone settings file (`%APPDATA%\rclone\rclone.conf`), nor the backup of it Arborclone may have made (see Your sign-ins move to Arborclone's own settings, above);
- keeps Arborclone's settings, sign-ins and sync history (`%LOCALAPPDATA%\Arborclone`), so installing again picks up where you left off: the same Arborclone folder, and your cloud drives reconnect. To delete them, tick **Also delete settings and sync history** in the uninstaller; the folder goes with them, and with it every sign-in Arborclone held on this computer. Nothing changes in any cloud: to revoke Arborclone's access too, use your account's security page (for Google: <https://myaccount.google.com/permissions>; for Microsoft: <https://account.live.com/consent/Manage>). `%LOCALAPPDATA%\Arborclone\Recovered`, if Arborclone saved files there, is kept even then.

For a copy installed for **anyone who uses this computer**, the uninstaller runs as administrator and releases every person's Arborclone folder the same way, also for people who are not signed in. If it cannot release someone's folder, it says so at the end and names the person; see Troubleshooting.

If another program, such as a virus scanner or a backup program, has one of Arborclone's files open, the uninstaller removes everything else, names that program, and the file goes the next time you restart the computer. (0.1.0-alpha.3 and 0.1.0-alpha.4 stop there with "Arborclone is still open". Install a newer version over it, then uninstall.)

Items still in Arborclone's Trash were never deleted from the cloud, so they are still there after uninstalling.

## Troubleshooting

### "The cloud file provider is not running" after uninstalling

The Arborclone folder is still registered with Windows, but Arborclone is gone, so the folder cannot be opened. This can happen when an administrator removed a copy installed for everyone and could not release your folder. Installing Arborclone again also fixes it. To fix it without installing:

1. Sign in to Windows as the person whose folder it is (not as the administrator).
2. Open **Windows PowerShell** (version 5.1, the one built into Windows; not PowerShell 7). Find your account's security ID (SID) with `whoami /user`.
3. Run, with your SID in place of `<SID>`:

   ```powershell
   [Windows.Storage.Provider.StorageProviderSyncRootManager,Windows.Storage.Provider,ContentType=WindowsRuntime]::Unregister('Arborclone!<SID>!default')
   ```

The folder becomes an ordinary folder again. Files that were downloaded stay; cloud-only files, whose content is in the cloud, are removed. The Arborclone entry in Explorer's navigation pane goes after Explorer restarts (or after signing out and in).

## Reporting problems

Please open an issue at <https://github.com/seantoler/Arborclone/issues>. Say what you did, what you expected and what happened, and include your Windows version (Settings, then System, then About) and Arborclone's version (at the bottom of Arborclone's Settings).

Logs are in `%LOCALAPPDATA%\Arborclone\logs`, one file a day for Arborclone (`daemon-YYYY-MM-DD.log`) and one for rclone (`rclone-YYYY-MM-DD.log`), kept for 14 days. Settings › Advanced › Detailed logging records more for 24 hours, then turns itself off. They stay on your computer: Arborclone sends no telemetry. They contain file and folder names, so look through them before attaching them; or use Settings › Advanced › **Save report…**, which saves one zip with the last 3 days of logs and a summary, with names of files and folders replaced by codes, accounts and e-mail addresses masked and tokens removed (never the rclone settings file).

## Building from source

Requirements: Rust (stable), `bash`, `curl` and `unzip`.

```bash
scripts/fetch-rclone
```

```bash
cargo build --workspace
```

```bash
cargo test --workspace
```

`scripts/fetch-rclone` downloads the pinned rclone release from GitHub and checks its SHA-256 against `scripts/rclone-checksums.txt`.

## Command-line tool

`arborclonectl` exposes every operation (connecting cloud storage, downloading, freeing space, the trash queue, conflicts). Run `arborclonectl --help`. Paths are written as they appear in the Arborclone folder: `"<cloud drive>/<path>"`.

A build of your own keeps away from an installed Arborclone: it stops with an error until it has names of its own. Set `ARBORCLONE_SOCKET` (on Windows a pipe, for example `\\.\pipe\arborclone-dev`), `ARBORCLONE_STATE_DIR` and `ARBORCLONE_ROOT` (two folders), and on Windows `ARBORCLONE_SYNC_ROOT_ACCOUNT` (any name but `default`) first.

```bash
arborclonectl daemon
```

```bash
arborclonectl drive add drive --name "Google Drive"
```

```bash
arborclonectl download "Google Drive/Audiobooks"
```

```bash
arborclonectl trash list
```

On Windows the Arborclone folder (`%USERPROFILE%\Arborclone`) is a native cloud folder in Explorer's navigation pane: cloud-only files show a cloud icon, "Always keep on this device" and "Free up space" work on files and folders, and opening a file downloads it with Explorer's own progress. On Linux the folders are plain directories, and files not yet downloaded appear as empty `*.sclstub` files (a test-only layout); macOS gets native placeholders in Phase 6.

## The app (Windows)

`Arborclone.exe` (crate `arborclone-app`) is the tray app: the panel (cloud drives, activity, Trash, Needs attention, search), Settings, and the steps for adding cloud storage. It starts the background service itself (`Arborclone --service`) and stops it on Quit.

```bash
cargo build -p arborclone-app
```

The WebDriver tests for its windows need `tauri-driver` and `msedgedriver`; `scripts/webdriver-setup.ps1` puts both in `target/tools`, then run them with `ARBORCLONE_WEBDRIVER=1 cargo test -p arborclone-app --test webdriver -- --include-ignored`. Tests that need a switch like this one are "ignored" without `--include-ignored`; `scripts/test-totals.py` says how many tests passed, failed and were skipped.

Arborclone's rclone runs on its own settings file (`rclone.conf` in Arborclone's state folder; `ARBORCLONE_RCLONE_CONFIG` names another, for tests). `RCLONE_CONFIG` names the person's own file, which is only read, for **Cloud drives from your own rclone setup** (D-090). A developer build reads no person's file unless `RCLONE_CONFIG` is set.

## Credits

- **[rclone](https://rclone.org)** does all the talking to cloud providers. rclone is MIT-licensed; see [`THIRD-PARTY-NOTICES.md`](THIRD-PARTY-NOTICES.md).
- **[OpenCfDrive](https://github.com/dkgs2000/OpenCfDrive)** by dkgs2000 (MIT) showed how to drive `rclone rcd` safely and how to tell file versions apart across backends. Arborclone adapts several of its designs; they are listed in [`DECISIONS.md`](DECISIONS.md) (D-006).
- Nimbus and Cascade were studied for design ideas only (no code used).

Arborclone is not affiliated with odrive.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option.

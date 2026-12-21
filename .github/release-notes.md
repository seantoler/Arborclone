**Early alpha for Windows 11.** Arborclone works, but it is new. Try it on a test folder before trusting it with files that matter. See the [README](https://github.com/seantoler/Arborclone#readme) for the full guide.

Tested on Windows 11 with OneDrive (personal), Google Drive and Drime. Other services rclone supports should work but have not been tested; the README lists them. Windows 10 (22H2) should work but has not been tested either.

### Synclone is now Arborclone

This is the first version under the new name. **If you have Synclone 0.1.0-alpha.2, run this installer over it**; there is nothing to uninstall first. The installer:

- closes Synclone and installs Arborclone in its place, for you only or for everyone, as Synclone was;
- moves Synclone's settings and sync history (including changes still waiting to upload, Trash, conflicts and dismissed items) to `%LOCALAPPDATA%\Arborclone`. The old folder is kept, renamed `Synclone (kept after the move to Arborclone)`, until you delete it;
- leaves your folder where it is. Nothing downloads or uploads again; files that were only in the cloud, downloaded, or set to "Always keep on this device" stay that way. Explorer shows it as **Arborclone**;
- keeps your sign-ins (see **Your sign-ins move to Arborclone's own settings** below);
- replaces Synclone's entry in Installed apps, its Start menu shortcut and its startup entry with Arborclone's. If Synclone started when you signed in, so does Arborclone.

Arborclone is built on rclone and is not affiliated with or endorsed by the rclone project.

### Your sign-ins move to Arborclone's own settings

Until now Arborclone kept its cloud sign-ins in your own rclone settings file (`%APPDATA%\rclone\rclone.conf`), and showed every remote there as a cloud drive. From this version it keeps them in its own file, `%LOCALAPPDATA%\Arborclone\rclone.conf`, and never writes yours again. At the first start, once:

- the sign-ins of your cloud drives are copied to Arborclone's file;
- the ones Arborclone made are then taken out of yours. Before that, a copy of your file as it was is saved next to it, as `rclone.conf.arborclone-backup-<date>`. Sign-ins you made yourself stay in your file;
- **Box, Jottacloud and Proton Drive** let a sign-in be used by one program at a time, so for a drive on one of those that you brought in from your own rclone, nothing is copied: the drive asks you to sign in again in Arborclone, and your own rclone keeps its sign-in.

The move is safe to interrupt, by a crash or a power cut too: at the next start it finishes, or nothing has changed. To add other remotes from your own rclone, open **Settings**, **Advanced**, **Cloud drives from your own rclone setup**.

**Going back to an earlier version:** an earlier Arborclone reads your own rclone file again, where the sign-ins Arborclone made are no longer. During the alpha, the way back is by hand: quit Arborclone, then put the backup in place of your file (rename `rclone.conf.arborclone-backup-<date>` to `rclone.conf` in `%APPDATA%\rclone`), then install the earlier version.

### What's new since 0.1.0-alpha.2

- **Downloads are checked before you get them** (#41). A file opened from the cloud is handed over only once all of it is here and matches the cloud. A download that fails or is cut short leaves nothing half-written, and each file downloads once even when several programs open it at the same time.
- **"Not set up yet" instead of "Up to date"** (#43). Before your first cloud drive is fully set up (first start, the Add cloud storage window closed partway, or the last drive removed), the tray no longer says everything is up to date.
- **Names Windows does not allow** (#44). Cloud files and folders whose names contain `" * : < > ? \ |` now appear, with look-alike characters in place of those, and keep their real names in the cloud. Names that would still clash are listed under "can't sync".
- **Dismiss in What needs attention** (#45). Each item has **Dismiss**, and there is **Dismiss all**. Dismissing only hides the item: no file, conflict or Trash entry changes.
- **The account a drive is signed in to is looked up again** (#47) when the first try fails, in the background, so "Signed in as …" no longer stays empty until the next start.
- **Fixed: a file written just before its folder was renamed** could wait up to a minute before uploading (#49). It uploads straight away now.
- **Uninstalling and installing again keeps your choices** (#52). If you uninstall without ticking **Also delete settings and sync history** and install again, Arborclone starts when you sign in if it did before, folders set to "Always keep on this device" keep that setting, and items you dismissed in What needs attention stay dismissed.
- **Fixed: on Drime, a file moved to another folder under a new name could be lost from this PC** (#53). If Arborclone checked Drime while the move was still in progress, it put the file in its Trash and a copy in the Recycle Bin, and emptying Arborclone's Trash afterwards would have deleted the file from Drime as well. The file now stays where you put it.
- **Fixed: a file moved from one cloud drive's folder to another's could land in Arborclone's Trash** (#54). The file stayed in the first cloud, but emptying Arborclone's Trash would have deleted it from there, although moving between drives copies. It now shows again where it was, as a cloud-only file, and nothing goes into the Trash.

### Install or upgrade

1. Download `Arborclone-…-windows-x64-setup.exe` below. Optionally, check it against the `.sha256` file: in PowerShell, `Get-FileHash .\Arborclone-…-setup.exe` should show the same value.
2. Run it. Over Synclone 0.1.0-alpha.2 it upgrades as described above. The installer is signed by Sean Toler. Because the signature is new, Windows SmartScreen may still say "Windows protected your PC": click **More info**, check the publisher says Sean Toler, then click **Run anyway**. By default it installs for your user only, without administrator rights.
3. On a new install, Arborclone starts in the system tray, and "Add cloud storage" opens. Pick a service and sign in. Choose **Just one folder** and pick a test folder to start with.

### Google Drive sign-in

Google has not finished reviewing Arborclone yet. After you sign in, Google shows **"Google hasn't verified this app"**: click **Advanced**, then **Go to Arborclone (unsafe)**, then allow access. Until the review is done, Arborclone's Google sign-in is limited to 100 people in total.

### Known behaviours

- **File Explorer's copy dialog sits at 0% while a cloud-only file downloads.** When you copy or open a file that is only in the cloud, Windows waits for the whole file before the copy starts. Explorer's dialog shows 0% for the time of the download, then finishes within seconds. Arborclone's tray shows the download's real progress meanwhile.
- **File Explorer says "8.00 GB" remaining for a 4 GB file.** In that dialog (under *More details*), the remaining size for a cloud-only file starts at twice the file's size: 8.00 GB for a 4 GB file, 2.00 GB for a 1 GB file. Windows counts the download into the Arborclone folder and the copy to the destination as two amounts. Arborclone tells Windows the file's real size, and the copy is the real size. Microsoft's own OneDrive shows the same doubling. The figure stays there during the download and falls in the last seconds of the copy.
- More are listed in the [README](https://github.com/seantoler/Arborclone#known-behaviours).

### Good to know

- Deleting a file in the Arborclone folder does **not** delete it from the cloud. It waits in Arborclone's Trash (tray menu) until you choose to delete it from the cloud there. Emptying uses the service's own trash where it has one.
- Uninstalling keeps every file you downloaded, as ordinary files, and never deletes anything in the cloud. It never touches your own rclone settings file. Ticking **Also delete settings and sync history** deletes Arborclone's sign-ins with its settings (nothing changes in any cloud), and also the kept Synclone folder.
- Report problems at https://github.com/seantoler/Arborclone/issues.

Built on [rclone](https://rclone.org) (bundled, MIT). Not affiliated with odrive.

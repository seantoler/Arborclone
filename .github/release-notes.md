**This is an early test version for Windows 11.** Try it with one test folder first, and keep other copies of files that matter.

It has been tested with OneDrive (personal), Google Drive and Drime. Other cloud services may work, but nobody has tested them yet. Windows 10 (22H2) should work too, but hasn't been tested.

### If you already use Arborclone: look through the Trash first

**Look through Arborclone's Trash before you next empty it.** Earlier versions could put a file there that you hadn't deleted. Emptying the Trash deletes those files from your cloud too. If you see a file you want to keep, choose **Restore**.

### What's new

- **A new look.** Click the Arborclone icon near the clock to see what is syncing, your recent files, anything that needs you, and the Trash. Settings and the steps for adding cloud storage are new too.
- **Search.** Find a file or folder by name in all your cloud drives, even if it isn't on your computer.
- **The Trash can empty itself** after 7, 30 or 90 days. This is off unless you turn it on.
- **Notifications** when a large file has finished.
- **Keep this computer awake while syncing**, a switch in Settings.
- **More about each cloud drive**: how much storage is used and when it was last checked.
- **A notice when there's a new version.** Arborclone asks GitHub once a week. You can turn this off in Settings, under Notifications.

### What's fixed

- If your Arborclone folder can't be found, for example because its disk isn't plugged in, Arborclone now waits and tells you.
- If a cloud drive's folder disappears from your computer, its files no longer count as deleted.
- A new file is no longer lost when the folder it's in is deleted in the cloud.
- "Always keep on this device" is remembered when you disconnect a cloud drive and connect it again.

The [full list of changes](https://github.com/seantoler/Arborclone/blob/main/CHANGELOG.md) has the rest.

### Not possible yet

**You can't move the Arborclone folder to another place yet.** Please don't move it yourself in File Explorer. Moving it is planned for a later version.

### How to install

1. Download the file that ends in `setup.exe` below, and open it. If you have 0.1.0-alpha.3, install this version over it. You don't need to uninstall anything, and your folder, cloud drives and settings stay.
2. Windows may say "Windows protected your PC", because Arborclone is still new. Click **More info**, check that the publisher says Sean Toler, then click **Run anyway**.
3. If Arborclone is new to you, it asks where your folder should be and which cloud storage to add. Choose **Just one folder** and pick a test folder.

If you still have Synclone 0.1.0-alpha.2 (Arborclone's old name), install 0.1.0-alpha.3 first, then this version. Going straight to this version hasn't been tested.

### Signing in

- **Google Drive:** Google hasn't verified Arborclone, and it hasn't been submitted for review yet, so Google says "Google hasn't verified this app". Click **Advanced**, then **Go to Arborclone (unsafe)**, then allow access. Until Google has verified it, only 100 people in total can sign in this way.
- **If you're upgrading:** your sign-ins move to Arborclone's own settings the first time it starts. You don't have to do anything.
- **Box, Jottacloud and Proton Drive:** if you set one of these up in your own rclone, Arborclone asks you to sign in to it once more.

### Known issues

- **Uninstalling 0.1.0-alpha.3 or 0.1.0-alpha.4 can get stuck** with "Arborclone is still open and could not be closed", although Arborclone isn't running. It happens when another program, such as a virus scanner or a backup program, has Arborclone's file open. Your files are safe. This version fixes it: install it over your copy, then uninstall. If a program still has the file open, the installer tells you which one. Close it, then click **Retry**.

### Good to know

- Deleting a file in your Arborclone folder doesn't delete it from the cloud. It waits in Arborclone's Trash until you empty it.
- Deleting a folder with many files can take a while to reach the Trash.
- When you copy a file that is only in the cloud, File Explorer stays at 0% while the file downloads. Arborclone's panel shows the real progress.
- Uninstalling never deletes anything in your cloud, and keeps the files you downloaded.

**Going back to 0.1.0-alpha.3** takes a few steps by hand, because your sign-ins have moved. The [README](https://github.com/seantoler/Arborclone#your-sign-ins-move-to-arborclones-own-settings) explains them.

Found a problem? Please tell us at https://github.com/seantoler/Arborclone/issues.

Arborclone is built on [rclone](https://rclone.org). It is not affiliated with or endorsed by the rclone project.

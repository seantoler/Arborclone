# Upgrading Arborclone

Installing a newer version over the one you have keeps your Arborclone folder, your cloud drives and your settings. You don't need to uninstall anything.

| You have | What to do |
| --- | --- |
| **0.1.0-alpha.6** or newer | Click **Update now** in Arborclone's panel when it says that a new version is out. |
| **0.1.0-alpha.3**, **alpha.4** or **alpha.5** | Download the newest installer from the [Releases page](https://github.com/seantoler/Arborclone/releases) and run it. These versions don't have **Update now** yet. |
| **Synclone 0.1.0-alpha.2** or older | Install Arborclone 0.1.0-alpha.3 first, then the newest version. Going straight to a later version hasn't been tested. |

## Coming from alpha.4 or older: look through the Trash first

Versions before 0.1.0-alpha.5 could put files in Arborclone's Trash that you hadn't deleted. Emptying the Trash deletes them from your cloud too. So before you next empty it, look through it. If you see a file you want to keep, choose **Restore**. Then look at the Trash once more before you empty it.

## Coming from Synclone

Arborclone was called Synclone up to version 0.1.0-alpha.2. Installing Arborclone over it is an upgrade: the installer closes Synclone, and Arborclone takes its place.

- **Your folder stays where it is,** with the same files. Nothing downloads or uploads again. File Explorer shows it as **Arborclone**.
- **Your sign-ins carry over.** If Synclone started when you signed in to Windows, so does Arborclone.
- **Settings and sync history** move to `%LOCALAPPDATA%\Arborclone`, with any changes still waiting to upload. The old folder is kept as `%LOCALAPPDATA%\Synclone (kept after the move to Arborclone)` until you delete it, or until you tick **Also delete settings and sync history** when you uninstall.
- **Synclone's entries** in Installed apps, in the Start menu and for starting with Windows are replaced by Arborclone's.

## Your sign-ins move once, from alpha.3 or older

Versions up to 0.1.0-alpha.3 kept their sign-ins in your own rclone settings file, `%APPDATA%\rclone\rclone.conf`. Since 0.1.0-alpha.4 they are in Arborclone's own file, `%LOCALAPPDATA%\Arborclone\rclone.conf`. Arborclone moves them the first time it starts, and never writes to your own file again.

1. The sign-ins of your cloud drives are copied.
2. Those that Arborclone made are taken out of your file. Before that, your file is saved as it was, next to it, as `rclone.conf.arborclone-backup-<date>`.
3. Those you made yourself stay in your file.

**Box, Jottacloud and Proton Drive** let only one program at a time use a sign-in. If you brought such a drive in from your own rclone, Arborclone asks you to sign in to it again, and your rclone keeps its own.

If the computer crashes or loses power during the move, it finishes at the next start, or nothing has changed.

## Going back to an older version

This hasn't been tested, so please don't install an older version over a newer one.

For 0.1.0-alpha.3 and older there is one more step, because they look for the sign-ins in your own rclone file: quit Arborclone, then put the backup back by renaming it to `rclone.conf` in `%APPDATA%\rclone`, in place of the file there.

# Upgrading Arborclone

Installing a newer version over the one you have keeps your Arborclone folder, your cloud drives and your settings. You don't need to uninstall anything.

| You have | What to do |
| --- | --- |
| **0.1.0-alpha.6** or newer | Click **Update now** in Arborclone's panel when it says that a new version is out. |
| **0.1.0-alpha.3**, **alpha.4** or **alpha.5** | Download the newest installer from the [Releases page](https://github.com/seantoler/Arborclone/releases) and run it. These versions don't have **Update now** yet. |
| Anything older | [Open an issue](https://github.com/seantoler/Arborclone/issues), and we help you with it. |

## Coming from alpha.4 or older: look through the Trash first

Versions before 0.1.0-alpha.5 could put files in Arborclone's Trash that you hadn't deleted. Emptying the Trash deletes them from your cloud too. If the Trash empties itself, turn that off first, in **Settings**, **General**. Then look through it before you next empty it. If you see a file you want to keep, choose **Restore**. Then look at the Trash once more before you empty it.

## Your sign-ins move once, from alpha.3 or older

Versions up to 0.1.0-alpha.3 kept their sign-ins in your own rclone settings file, `%APPDATA%\rclone\rclone.conf`. Since 0.1.0-alpha.4 they are in Arborclone's own file, `%LOCALAPPDATA%\Arborclone\rclone.conf`. Arborclone moves them the first time it starts, and never writes to your own file again.

1. The sign-ins of your cloud drives are copied. If your own rclone settings file is encrypted with a password, this isn't possible, and Arborclone asks you to sign in again.
2. Those that Arborclone made are taken out of your file. Before that, your file is saved as it was, next to it, as `rclone.conf.arborclone-backup-<date>`.
3. Those you made yourself stay in your file.

**Box, Jottacloud and Proton Drive** let only one program at a time use a sign-in. If you brought such a drive in from your own rclone, Arborclone asks you to sign in to it again, and your rclone keeps its own.

If the computer crashes or loses power during the move, it finishes at the next start, or nothing has changed.

## Going back to an older version

This hasn't been tested, so please don't install an older version over a newer one.

For 0.1.0-alpha.3 and older there is one more step, because they look for the sign-ins in your own rclone file: quit Arborclone, then put the backup back by renaming it to `rclone.conf` in `%APPDATA%\rclone`, in place of the file there.

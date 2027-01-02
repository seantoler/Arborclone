**This is an early test version for Windows 11.** Try it with one test folder first, and keep other copies of files that matter.

It has been tested with OneDrive (personal), Google Drive and Drime. Other cloud services may work, but nobody has tested them yet. Windows 10 (22H2) should work too, but hasn't been tested.

### What's new

- **Update now.** When a newer version is out, the panel says so and installs it after one click. Uploads and downloads that are running finish first, and the installer is checked before it runs. If the update fails, the version you have keeps working. Nothing is downloaded or installed by itself.

  0.1.0-alpha.5 doesn't have this yet, so you install this version by hand, one last time.
- **A calmer look.** Point at a cloud drive or a file, and small icons appear: open its folder, open it on the web, and a menu with the rest. The wording is shorter everywhere.
- **Smoother motion.** Tabs, steps and questions slide into place. If you turned off "Animation effects" in Windows, nothing moves.
- **One click to what's wrong.** "Needs attention", "Could not upload" and "Changed in two places" are links now, and show what they are about.
- **Restore from the activity list.** A file you deleted can be restored right from its line there.

### What's fixed

- **A file that was only in the cloud could be overwritten.** This could happen after you renamed a file or its folder, your cloud didn't follow (for example because it already had a folder with that name), and you saved a new file under the old name. Now both files stay. 0.1.0-alpha.5 has this fault, so please install this version.
- A folder or file you renamed could end up in the Trash, and a file you restored could stay there, in a few rare cases. Both are fixed.
- An installation that is stopped halfway, or can't replace a file, leaves the version you had.
- "Read me - Arborclone was removed.txt" goes away by itself when you install Arborclone again and use that folder.
- **Save a report** hides names in a few rare messages that could still show one.
- The answer to "Check for updates" stays on the page.

The [full list of changes](https://github.com/seantoler/Arborclone/blob/main/CHANGELOG.md) has the rest.

### If you have 0.1.0-alpha.4 or earlier: look through the Trash first

**Look through Arborclone's Trash before you next empty it.** Versions before 0.1.0-alpha.5 could put files there that you hadn't deleted, and emptying the Trash deletes them from your cloud too. If you see a file you want to keep, choose **Restore**. Then look at the Trash once more before you empty it.

### How to install

1. Download the file that ends in `setup.exe` below, and open it. If you have 0.1.0-alpha.3, 0.1.0-alpha.4 or 0.1.0-alpha.5, install this version over it. You don't need to uninstall anything, and your folder, cloud drives and settings stay.
2. Windows may say "Windows protected your PC", because Arborclone is still new. Click **More info**, check that the publisher says Sean Toler, then click **Run anyway**.
3. If Arborclone is new to you, it asks where your folder should be and which cloud storage to add. Choose **Just one folder** and pick a test folder.

If you still have Synclone 0.1.0-alpha.2 (Arborclone's old name), install 0.1.0-alpha.3 first, then this version. Going straight to this version hasn't been tested.

### Signing in

- **Google Drive:** Google hasn't verified Arborclone, and it hasn't been submitted for review yet, so Google says "Google hasn't verified this app". Click **Advanced**, then **Go to Arborclone (unsafe)**, then allow access. Until Google has verified it, only 100 people in total can sign in this way.
- **If you're upgrading from 0.1.0-alpha.3:** your sign-ins move to Arborclone's own settings the first time it starts. You don't have to do anything.
- **Box, Jottacloud and Proton Drive:** if you set one of these up in your own rclone, Arborclone asks you to sign in to it once more.

### Known problems

None of these deletes a file.

- **After a file is renamed here and in the cloud at about the same time**, it can be there twice, or an entry that can't be opened can stay behind. Delete the one you don't need. If you save a new file at that moment under the name of one you just deleted, the new one can get "conflict" in its name.
- **If you rename a file that is only in the cloud while Arborclone is closed**, it shows under its old name again, and an entry with the new name stays that can't be opened. You can delete that entry. If you delete such a file while Arborclone is closed, it can come back.
- **An entry that can't be opened** can also stay in the folder of a cloud drive that you disconnect while Arborclone is looking at its cloud. You can delete it.
- **The Trash can still list a file that the cloud has renamed** since you deleted it. The file is back under its new name, and emptying the Trash doesn't delete it.
- **The message that nothing shows in the cloud** can go away too early. It comes back the next time Arborclone looks at the cloud.
- **Some programs move files between two cloud drives in a way that looks like a delete.** The file arrives in the second drive and also shows in the Trash of the first. Moving in File Explorer isn't affected.
- **Arborclone can answer slowly for a moment** just after you add a very large file.
- **Uninstalling 0.1.0-alpha.3 or 0.1.0-alpha.4 can get stuck** with "Arborclone is still open and could not be closed". Install this version over it, then uninstall.

### Good to know

- Deleting a file in your Arborclone folder doesn't delete it from the cloud. It waits in Arborclone's Trash until you empty it.
- When you copy a file that is only in the cloud, File Explorer stays at 0% while the file downloads. Arborclone's panel shows the real progress.
- Uninstalling never deletes anything in your cloud, and keeps the files you downloaded.
- **Save a report** takes private details out. Please still look through a report before you share it.
- Going back to an earlier version hasn't been tested, so please don't install one over this version.

Found a problem? Please tell us at https://github.com/seantoler/Arborclone/issues.

Arborclone is built on [rclone](https://rclone.org). It is not affiliated with or endorsed by the rclone project.

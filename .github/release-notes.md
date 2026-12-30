**This is an early test version for Windows 11.** Try it with one test folder first, and keep other copies of files that matter.

It has been tested with OneDrive (personal), Google Drive and Drime. Other cloud services may work, but nobody has tested them yet. Windows 10 (22H2) should work too, but hasn't been tested.

### If you already use Arborclone: look through the Trash first

**Look through Arborclone's Trash before you next empty it.** Earlier versions could put files there that you hadn't deleted, and emptying the Trash deletes them from your cloud too. This version stops that, but it leaves what is already in the Trash for you to check. If you see a file you want to keep, choose **Restore**. Then look at the Trash once more before you empty it.

### What's new

- **Move the Arborclone folder** to another place or another disk, in Settings, under General. Files are copied and checked before anything old is deleted, and nothing changes in your clouds.
- **Right-click in the panel**, on a cloud drive, a file or an item in the Trash.
- **Download now**, for a file or folder that is only in the cloud. It downloads once, without being kept for good.
- **Open on the web**, for drives, and for files where the service has a page for them.
- **Delete from the cloud**, for one item in the Trash instead of all of it.
- **A question when many files go at once.** If more than 100 files of a cloud drive are deleted within a minute, Arborclone asks whether to put them back.

### What's fixed

- Deleting a cloud drive's main folder with Shift+Delete no longer puts all its files in Arborclone's Trash. That folder can't be deleted in File Explorer any more while Arborclone is running. Use **Remove…** in Arborclone instead.
- A file you restore from the Trash stays restored.
- Files renamed here and in the cloud at about the same time no longer end up in the Trash.
- Disconnecting a cloud drive and connecting it again no longer puts files in the Trash.
- One cloud that doesn't answer, or a long upload to it, no longer holds up your other clouds.
- A file that gets nothing from its cloud when you open it is asked for again after 15 seconds. Before, Windows could give up on it.
- Renaming a folder in File Explorer is no longer refused now and then with "Access is denied".
- **Save a report** hides more: your Windows user name, this computer's name and the names of your files.
- Uninstalling no longer gets stuck with "Arborclone is still open".

The [full list of changes](https://github.com/seantoler/Arborclone/blob/main/CHANGELOG.md) has the rest.

### How to install

1. Download the file that ends in `setup.exe` below, and open it. If you have 0.1.0-alpha.3 or 0.1.0-alpha.4, install this version over it. You don't need to uninstall anything, and your folder, cloud drives and settings stay.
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

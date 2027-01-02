# Changelog

What changed for people who use Arborclone. The release notes on the [Releases page](https://github.com/seantoler/Arborclone/releases) say the same in fewer words, and how to install. [Upgrading](docs/UPGRADING.md) says what to do when you come from an older version.

## 0.1.0-alpha.6 (January 2, 2027)

Changes since 0.1.0-alpha.5 (December 29, 2026). 0.1.0-alpha.5 has no **Update now** yet, so this version is installed by hand one last time. If you still have 0.1.0-alpha.2 or older, install 0.1.0-alpha.3 first. Going straight to this version hasn't been tested.

### New

- **Update now.** When a newer version is out, the panel says so and installs it after a click. Uploads that are running finish first, the installer is checked before it runs, and if anything goes wrong, the version you have keeps working. Settings, About has the button too. Nothing is downloaded or installed by itself.
- **A calmer panel.** A drive's folder, its page on the web and its menu are icons that show when you point at it, also with the drive folded. The files in a drive, in All activity and in search have **Show in folder** and a menu the same way.
- **Needs attention**, **Could not upload** and **Changed in two places** are links: a click shows what it is about.
- A file you deleted can be restored from its line in the activity, and a file that is gone says so.
- Tabs, sections, steps and questions move into place. With "Animation effects" off in Windows, nothing moves.
- Shorter wording everywhere.

### Fixed

- **A file that was only in the cloud could be overwritten.** It took three steps: you freed up a file's space, renamed the file or its folder in a way your cloud didn't follow (for example because it already had a folder with the new name), and saved a new file under the old name. The new file then replaced the one in the cloud. Now both stay. 0.1.0-alpha.5 has this fault.
- The same could happen when the file had been renamed while Arborclone was closed, or its drive was disconnected and connected again.
- A new file saved under the name of one you had just deleted could replace the deleted one in the cloud, when that one was renamed in the cloud at about the same time. The deleted one stays now.
- A folder or a file that is only in the cloud, renamed to a name that is never synced (such as one that ends in ".tmp"), could end up in the Trash although nobody deleted it. It shows under its old name again now.
- If you disconnected a cloud drive at the very moment Arborclone began to look at one of its files that is only in the cloud, that file could end up in the Trash although nobody deleted it. It doesn't any more.
- A file you restored from the Trash right after you deleted its folder could stay in the Trash. Now it comes back, and the folder with it.
- An installation that is stopped halfway, or can't replace a file, leaves the version you had. Before, it could leave a half-written program.
- "Read me - Arborclone was removed.txt" goes away by itself when Arborclone is installed again and uses that folder. If you changed what it says, it stays.
- The scrollbar of a license, and of the lists of folders and of your own rclone drives, was white in the dark theme.
- A saved report could hold a file's or a drive's name in a few rare messages. Those are hidden too now.
- Two sentences said more than was true: about a drive that needs a new sign-in, and about when files take up space.
- What "Check for updates" says stays on the page. It went away after a few seconds, or didn't show at all.

## 0.1.0-alpha.5 (December 29, 2026)

Changes since 0.1.0-alpha.4 (December 23, 2026).

### New

- **Move the Arborclone folder** in Settings, General: to another folder or another disk, with everything in it. Files with content are copied and checked before anything old is deleted, files that are only in the cloud stay there, and nothing changes in your clouds. You can hide the window and cancel until the switch begins.
- A new Arborclone folder can be opened only by you, also on a disk where other people using this computer could look into new folders before.
- **Right-click in the panel**: on a drive, on a file in All activity and in search, and on an item in the Trash. What can't be done with it at the moment is left out.
- **Download now**, on a file or folder that is only in the cloud: downloads it once, without marking it as always kept. It doesn't start when there isn't enough room on the disk, and says how much is missing.
- **Open on the web**, on an open drive in the panel, and on single files and folders where the service has a page for them.
- **Delete from the cloud**, on a single item in Arborclone's Trash. It asks first, as Empty Trash does.
- **A question when many files go at once.** When more than 100 files of a drive are deleted within a minute, Needs attention says so, with **Put them back** and **Leave in Trash**. Until you answer, "Empty the Trash by itself" leaves those files alone, and Empty Trash asks first and names them, also with "Ask before emptying the Trash" off.

### Fixed

- **Deleting a drive's main folder for good (Shift+Delete) no longer puts all its files in Arborclone's Trash.** The empty folder stayed and the drive was still connected, so emptying the Trash would have deleted those files in the cloud. Now they come back as files that are only in the cloud. If you did this with 0.1.0-alpha.4 or earlier, choose **Restore all** in the Trash before you empty it.
- **A file restored from Arborclone's Trash stays restored.** When its folder was deleted after it and was still in the Trash, emptying the Trash deleted the restored file from the cloud with the folder.
- **A restored file can no longer end up in the Trash again by itself.** It could when its folder had been deleted too and was opened, for example in a File Explorer window, at the moment the file came back; emptying the Trash then deleted it from the cloud. In 0.1.0-alpha.4 and earlier, look at the Trash again after **Restore all**, before you empty it.
- A file you rename to a name that is deleted in the cloud at the same moment stays where it is. Before, it could be moved to the Recycle Bin.
- A folder with the same name as one in Arborclone's Trash now syncs at once. Before, new files in it were not uploaded until the Trash was emptied.
- A file you restore right after deleting the folder it was in comes back, instead of going to the Trash with the folder.
- After a crash, Arborclone could fail to start again if a virus scanner was looking at its database at that moment. It waits now.
- When you delete many files, "Moved to Arborclone's Trash" is shown once, not again and again, and it makes way when something more important comes.
- Files deleted in the first minute after a drive was connected could come back by themselves. They go to Arborclone's Trash now.
- **A file or folder renamed here and in the cloud at about the same time** could end up in Arborclone's Trash although nobody deleted it, for example a folder renamed to a name that the cloud had just given to another one, or a file you renamed while its folder got another name in the cloud. Emptying the Trash then deleted those files from the cloud. They stay now, or come back as files that are only in the cloud. Now and then one of them is there twice, or an entry that can't be opened is left; nothing is lost with either, and you can delete the one you don't need.
- **Disconnecting a drive and connecting it again** could put files that are only in the cloud into Arborclone's Trash, if Arborclone looked at the folder before all of them were back in it. Emptying the Trash then deleted them from the cloud. If you did this with 0.1.0-alpha.4 or earlier, look at the Trash before you empty it.
- A drive whose folder was deleted by another program could get an empty folder back and stay connected. It is disconnected now, as it should be; nothing in the cloud changes.
- Renaming a folder in File Explorer could be refused with "Access is denied" when Arborclone was looking at what is in it, which it does once a minute. It lets go of the folder now.
- One drive that couldn't sync and had many files waiting, for example a paused one, could stop all other drives from syncing.
- A cloud that doesn't answer, or a long upload to it, no longer holds up your other clouds.
- A file that got nothing from its cloud when you opened it is asked for again after 15 seconds. Before, Windows could give up on it with an error after a minute.
- A file that is new in the cloud, in a folder you deleted here just before, stays and is shown, with its folder. Before, it could go to Arborclone's Trash with the folder, and emptying the Trash then deleted it from the cloud.
- A drive's folder that you delete while Arborclone is closed isn't made again when Arborclone starts. The drive is disconnected, as when Arborclone is running; nothing in the cloud changes.
- **Save a report** hides more: your user name and the names of files and folders in every form they are written in the logs, also of files that are long gone, and this computer's name. In 0.1.0-alpha.4 a report can still show some of them, so look through one before you share it.
- The panel no longer calls a file "Downloaded" when a program, such as File Explorer making a preview, asked for it in the background and Arborclone did not download it.
- Arborclone never tells Windows that a folder of another sync program is empty. Windows could ask it by mistake, and would then have shown that folder as empty.
- **Uninstalling no longer gets stuck** with "Arborclone is still open" when another program, such as a virus scanner or a backup program, has one of Arborclone's files open. Everything else is removed, and that file goes the next time you restart. Installing over an existing Arborclone names the program and lets you try again.
- Installing and uninstalling never close another program any more. Up to 0.1.0-alpha.4 they could close one that had `Arborclone.exe` open.
- Installing into a folder that already has another program's `rclone.exe` or `uninstall.exe` is refused; before, that file was replaced.
- Disconnecting a drive changes nothing on record if the Arborclone folder's disk goes away at that moment.
- **Refresh** could say it was done a moment before a file you had just deleted was in Arborclone's Trash, so that emptying the Trash right after left that file in the cloud. It waits for that now.

### Changed

- **A drive's main folder can't be deleted or moved away in File Explorer any more** while Arborclone is running; that used to disconnect the drive. A notification says how to take the drive off this computer: **Remove…** in Arborclone. Files that Windows deleted first come back as files that are only in the cloud. Renaming the folder still renames the drive.
- "There isn't enough space" now says that the size needed includes room to spare.
- The Trash has two icons on each item, **Restore to File Explorer** and **Delete from the cloud**, instead of the word Restore. A folder has the folder's picture and its size.
- Drives with very many files are checked much faster, and their folders open faster.
- Deleting a folder with many files reaches Arborclone's Trash faster: the cloud is asked about the folder, not about every file in it.

## 0.1.0-alpha.4 (December 23, 2026)

Changes since 0.1.0-alpha.3 (December 15, 2026).

### New

- **A panel in the system tray** in place of the tray menu: what is syncing, recent files, what needs your attention, and Arborclone's Trash (#64, #66).
- **New Settings and new steps for adding cloud storage**, in light and dark (#66). The last step shows an arbor with one leaf for each cloud drive you have, up to 24.
- **Search your files**: finds files and folders in all your cloud drives by name, also those that are only in the cloud (#69).
- **Empty the Trash by itself**, after 7, 30 or 90 days. It is off unless you turn it on (#69).
- **Notifications** when a large transfer finishes, or every transfer if you like. Clicking a notification opens the right page (#66, #69).
- **Keep this computer awake while syncing**, a switch in Settings (#69).
- **On each cloud drive's page**: the storage used, when it was last checked, how often to check it, and Open on the web where the service allows it (#69).
- **A notice when a new version is out.** Arborclone asks GitHub once a week. You can turn it off in Settings, Notifications (#69).
- **Save a report** for troubleshooting, with private details taken out, and Detailed logging, which turns itself off after 24 hours (#69).
- **Licenses and credits** lists every open-source library in Arborclone and in the rclone it comes with, each with its version and license.

### Changed

- **Sign-ins are kept in Arborclone's own file.** They move there once, at the first start. Your own rclone settings file is no longer written, and its other sign-ins no longer show up as cloud drives by themselves (#68).
- **New icons**: the app's icon is drawn for every size, and the tray icon shows whether Arborclone is syncing, paused or needs you (#59, #62, #63).
- Koofr, Backblaze B2 and drives set up through one of rclone's wrappers show the name of the real service (#69).
- Logs are one file a day, kept for 14 days (#69).

### Fixed

- **If the Arborclone folder can't be found**, for example because its disk is not connected, Arborclone waits and says so. Before, it could make an empty folder in its place (#70).
- **A cloud drive's folder that disappears no longer makes its files count as deleted.** Before, they could land in Arborclone's Trash although nobody deleted them (#70).
- A new file is no longer lost when the folder it is in, with only cloud-only files besides, is deleted in the cloud. It stays on this computer (#70).
- "Always keep on this device" is remembered when you disconnect a drive and connect it again, and a kept file is not downloaded again when you delete its folder (#70).
- The panel no longer stalls while a large file uploads or while a cloud is slow to answer (#71).
- A cloud file that was listed under "can't sync" because of its name appears in the folder once the name is no longer a problem (#65).

## Earlier versions

See the [Releases page](https://github.com/seantoler/Arborclone/releases).

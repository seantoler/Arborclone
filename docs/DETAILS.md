# Arborclone in detail

This page has the finer points for Windows, for those who want to know exactly what happens. The everyday steps are in [Help](https://arborclone.com/help).

- [Installing](#installing)
- [Adding a cloud](#adding-a-cloud)
- [Arborclone's panel](#arborclones-panel)
- [How files sync](#how-files-sync)
- [Arborclone's Trash](#arborclones-trash)
- [Disconnect, Remove and uninstall](#disconnect-remove-and-uninstall)
- [Where things are kept](#where-things-are-kept)
- [Troubleshooting](#troubleshooting)
- [Reporting a problem](#reporting-a-problem)

## Installing

You need Windows 11. Windows 10 (version 22H2) should work too, but hasn't been tested. rclone comes inside the installer, so nothing else has to be installed first. If Microsoft Edge WebView2 is missing, which is rare, the installer downloads it.

**Checking the download.** This is optional. Open PowerShell in your Downloads folder and run this, with the version you downloaded:

```powershell
Get-FileHash .\Arborclone-<version>-windows-x64-setup.exe
```

The result must match the `.sha256` file next to the installer on the [Releases page](https://github.com/seantoler/Arborclone/releases).

**Who it is for.** The installer asks this on a computer that doesn't have Arborclone yet.

| Choice | Where the program goes | Administrator |
| --- | --- | --- |
| **Just for me** (recommended) | `%LOCALAPPDATA%\Programs\Arborclone` | Not needed |
| **Anyone who uses this computer** | `C:\Program Files\Arborclone` | Needed. Windows shows "Verified publisher: Sean Toler" |

With the second choice, each person still adds their own clouds and has their own Arborclone folder. This is only about the program. You choose where your cloud files go after the app is installed.

**The first start.** Arborclone asks where your Arborclone folder should be: `%USERPROFILE%\Arborclone`, unless you choose another place. Each cloud you add becomes a folder in there, and File Explorer shows **Arborclone** on its left side. Nothing is connected before you choose, not even sign-ins you already have. Arborclone starts by itself when you sign in to Windows. You can turn that off in **Settings**, **General**.

## Adding a cloud

**Signing in** depends on the cloud. Google Drive and OneDrive open your browser, and you sign in there. Drime asks for a token, which works like a key made just for this app. Others ask for a token, for keys, or for your account's own email address and password.

**Just one folder.** Nothing outside the folder you choose is shown, downloaded, uploaded or deleted.

**Another folder of the same account.** Add the same cloud again and choose the account under **Already signed in**. Please don't sign in a second time. Two cloud drives shouldn't show the same files, and with the same sign-in Arborclone refuses a folder that is inside a connected one or contains one. It can't tell that two separate sign-ins belong to one account.

**If you already use rclone,** your own rclone settings are only read, never changed. **Settings**, **Advanced**, **Cloud drives from your own rclone setup** lists the sign-ins you have there. Each one you tick becomes a cloud drive that shows its whole cloud. Nothing downloads until you open it. Box, Jottacloud and Proton Drive let only one program at a time use a sign-in, so those aren't copied. Add Box or Proton Drive as a new cloud, and your own rclone keeps its sign-in. Jottacloud can't be added to Arborclone yet.

## Arborclone's panel

Click the Arborclone icon, a green leaf on an orange arbor, in the tray area near the clock. If you don't see it, click the small **^** arrow first.

- **Cloud drives** shows each drive and what it is doing. Point at a drive for **Open folder**, **Open on the web** and **•••**, with **Refresh**, **Pause**, **Details…**, **Disconnect…** and **Remove…**. Click it for its recent files.
- **All activity** shows what is syncing now and what was synced lately.
- **Trash** holds files you deleted here that are still in the cloud.
- **Search your files** finds files and folders by name in all your cloud drives, even if they aren't on your PC.
- The **bell** opens **Needs attention**: files that were changed in two places, sign-ins that have run out, and anything else that needs you. When there is something, the tray icon gets an amber mark and the bell shows a number.
- The **gear** opens **Settings**.
- **Pause all**, at the bottom, stops syncing until you choose **Resume all**.

Right-click a drive, a file or an item in the Trash to see what you can do with it, for example **Download now**, which downloads a file once without always keeping it. Right-click the icon itself for a short menu with **Pause all**, **Settings** and **Quit Arborclone…**.

## How files sync

- **Your changes** upload a few seconds after you save.
- **Changes made elsewhere** show up within minutes, and sooner in a folder you open. To look right away, click **•••** on the cloud drive and choose **Refresh**.
- **Downloaded files stay** on your PC until you choose **Free up space**. Files with changes that haven't uploaded yet are kept even then.
- **Always keep on this device**, on a folder, downloads everything in it, and everything you add to it later.
- **A file changed in two places** is kept in both versions. One of them is called `name (conflict - <computer> <date>)`. It is listed under **Needs attention**. **Show in folder** takes you to the files. When you have sorted them out, choose **Mark as done**.
- **Moving a file out of a cloud drive copies it.** Drag it to another folder or another cloud drive, and the first cloud keeps its file, which is then only in the cloud again. Moving a file within one cloud drive simply moves it. Another disk is different: Windows copies the file there and then deletes the first one, so the first one goes to Arborclone's Trash.
- **A cloud drive's own folder** can't be deleted or moved away in File Explorer while Arborclone is running. File Explorer says "The cloud operation is invalid", and a notification says what to do instead: **•••** on the drive, then **Remove…**. If Windows deleted files inside it first, they come back as files that are only in the cloud. A file that hadn't uploaded yet can be lost if you deleted it for good with Shift+Delete. Renaming the folder is fine, and renames the cloud drive.
- **If the folder you connected is renamed or deleted in the cloud,** that drive stops syncing and **Needs attention** says what to do. Nothing on your PC is removed.

How Arborclone tells that a file changed depends on the cloud. [Which clouds work with Arborclone](PROVIDERS.md) explains it, and each drive's page in **Settings**, **Cloud storage** shows it under **How changes are found**.

**Moves made by some programs.** Some programs move a file in a way that Windows reports as a delete in the first folder and a new file in the second. Programs that use the rename call of Rust's standard library are among them. Between two cloud drives, the file then arrives in the second drive and uploads there, but it also shows in Arborclone's Trash, as if you had deleted it from the first. **Restore to File Explorer** brings it back to the first drive. **Empty Trash** finishes the move, together with everything else in the Trash. Moving files in File Explorer isn't affected, except to another disk (see above).

## Arborclone's Trash

When you delete a file on your PC, it isn't deleted from your cloud right away. It waits in the **Trash** tab of Arborclone's panel.

- **Restore to File Explorer**, the arrow on an item, brings it back. **Restore all** brings everything back.
- **Delete from the cloud**, the bin on an item, deletes only that item from your cloud.
- **Empty Trash** deletes everything in the Trash from your clouds.

Both ask first, unless you turned that off. Some clouds, such as Google Drive and OneDrive, then keep the files in a trash of their own for a while, and you can still get them back on their website.

- **The Trash can empty itself** after 7, 30 or 90 days. This is off unless you turn it on in **Settings**, **General**.
- **Many files at once.** If more than 100 files of one drive are deleted within a minute, **Needs attention** asks about them: **Put them back** or **Leave in Trash**. Until you answer, the Trash doesn't empty those files by itself.
- **If a file changed in the cloud** after you deleted it here, emptying the Trash doesn't delete it. It is restored instead.
- **If a file is deleted in your cloud,** it goes away on your PC too. A copy you had downloaded goes to the Windows Recycle Bin.

## Disconnect, Remove and uninstall

None of these deletes anything from your clouds.

**Disconnect** stops syncing a cloud drive. Its folder stays, with the files you downloaded and any changes that haven't uploaded yet, as ordinary files. Files that are only in the cloud are taken off your PC. **Connect again** picks up where it left off. Changes made in the meantime, on either side, sync as usual.

**Remove** takes the cloud drive's folder off your PC. Files you had downloaded go to the Recycle Bin. If some files haven't uploaded yet, Arborclone names them and offers to keep them in a Recovered folder. The drive's sign-in is deleted from your PC too, unless another cloud drive uses it.

**Uninstall** Arborclone in Windows Settings, under **Apps**, **Installed apps**.

- **Files on your PC stay,** those you downloaded and those that haven't uploaded yet. They are ordinary files in your Arborclone folder that no longer sync, and a note there explains this. Copy what you need, then delete the folder yourself.
- **Files that are only in the cloud** go away from the folder. So does the Arborclone entry in File Explorer.
- **Settings, sign-ins and sync history stay,** so that installing again picks up where you left off. To delete them, tick **Also delete settings and sync history**. Files that Arborclone saved in `%LOCALAPPDATA%\Arborclone\Recovered` are kept even then.
- **Items in Arborclone's Trash** were never deleted from the cloud, so they are still there.
- **Your own rclone settings file** isn't touched, and neither is a backup of it that Arborclone made.

To take back Arborclone's access as well, look in the security or privacy settings of your cloud account for the list of connected apps. For Google, that is <https://myaccount.google.com/permissions>. For Microsoft, it is <https://account.live.com/consent/Manage>. If you connected with a token or key, delete it in that account's settings. If you typed in your account's password, change it there.

**A copy for everyone** is uninstalled with administrator rights. Each person's Arborclone folder is released in the same way, also for people who aren't signed in. If someone's folder couldn't be released, the uninstaller shows which folder it is at the end. If the box **Also delete settings and sync history** is ticked there, everyone's settings and sign-ins are deleted. See [Troubleshooting](#troubleshooting).

**If another program has one of Arborclone's files open,** such as a virus scanner or a backup program, the uninstaller removes everything else and names that program. The file goes the next time you restart. If that program lets nobody else open `Arborclone.exe`, nothing is removed until you close it. Versions 0.1.0-alpha.3 and alpha.4 stop with "Arborclone is still open" instead. Install a newer version over them, then uninstall.

## Where things are kept

| What | Where |
| --- | --- |
| Your cloud drives | `%USERPROFILE%\Arborclone`, or the place you chose |
| Settings, sync history and the list of your files | `%LOCALAPPDATA%\Arborclone` |
| Sign-ins | `%LOCALAPPDATA%\Arborclone\rclone.conf`. The file is not encrypted. |
| Logs | `%LOCALAPPDATA%\Arborclone\logs`, one file a day for Arborclone (`daemon-…`) and one for rclone (`rclone-…`), deleted after 14 days. A short log of an uninstall, or of the upgrade from a very old version, stays. |
| The program | See [Installing](#installing) |

All of this stays on your PC. Arborclone has no server and no tracking. The [privacy policy](https://arborclone.com/privacy) has the whole picture.

## Troubleshooting

### "The cloud file provider is not running"

If Arborclone is installed, start it.

If you have uninstalled it, the folder is still registered with Windows, so it can't be opened. This can happen when an administrator removed a copy for everyone and couldn't release your folder. Installing Arborclone again fixes it. To fix it without installing:

1. Sign in to Windows as the person whose folder it is, not as the administrator.
2. Open **Windows PowerShell** (version 5.1, the one built into Windows, not PowerShell 7). Find your account's security ID (SID) with `whoami /user`.
3. Run this, with your SID in place of `<SID>`:

   ```powershell
   [Windows.Storage.Provider.StorageProviderSyncRootManager,Windows.Storage.Provider,ContentType=WindowsRuntime]::Unregister('Synclone!<SID>!default')
   ```

The command says Synclone because Windows still knows the folder by Arborclone's old name. If the uninstaller's message showed you a name of this kind, use that one.

The folder is then an ordinary folder again. Files you had downloaded stay. The Arborclone entry in File Explorer goes after you sign out and in.

### The copy window stays at 0%

File Explorer does this while a file that is only in the cloud downloads. Arborclone's panel shows the real progress.

## Reporting a problem

[Open an issue](https://github.com/seantoler/Arborclone/issues) and say what you did, what you expected and what happened. Everyone can read what you write there. Please add:

- your Windows version (**Settings**, **System**, **About**)
- Arborclone's version (in Arborclone's **Settings**, **About**)
- a report, if you can: **Settings**, **Advanced**, **Save report…**

The report is one zip file with the last 3 days of logs and a summary. Names of files and folders are replaced by codes, email addresses are masked, and sign-ins are taken out. Please look through it before you share it.

**Please don't attach the log files themselves.** They contain the names of your files and folders and the name or email address of your cloud accounts, and with **Detailed logging** on, they can contain your sign-ins. Detailed logging is in **Settings**, **Advanced**. It records more for 24 hours, then turns itself off.

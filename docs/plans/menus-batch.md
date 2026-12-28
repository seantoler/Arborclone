# The menus batch, and "Download now"

**A plan, no code yet** (asked 26 Dec 2026). Each statement about how something works says where it comes from when that matters: "seen" was tried, "code" was read in this repository, "read" stands in Microsoft's, Drime's or rclone's own pages or source, "guess" is a guess. The look of everything is in `docs/design/DESIGN.md`, sections 12 and 17, and in the frames listed in `docs/design/FRAMES.md`.

## In short

- Seven of the ten items depend on nothing new. Items 4 (in File Explorer), 5 and 6 depend on what Windows allows, and each starts with an experiment in the test machine.
- **The largest risk to files is in item 6.** If Windows deletes the files inside a drive's folder first and only then asks about the folder, a "no" comes too late: every file in the drive would stand in Arborclone's Trash, and emptying the Trash would delete them from the cloud. So a refused delete has to put everything back, and a test has to count zero deletions in the cloud.
- Three pull requests rather than one: the panel; the two folder items; the entry in File Explorer with its package and installer.
- Eight decisions are needed, at the end.

## The order

1. The experiments for 4, 5 and 6, in one start of the test machine. Their programs are thrown away; the findings go into this file and `DECISIONS.md`.
2. A stop: the findings and what they change, to the owner.
3. Pull request 1 (the panel). It doesn't wait for the experiments and can be built while they are read.
4. Pull requests 2 and 3, as the experiments allow.

## Item by item

### 1. Right-click menus in the panel, and "Open on the web" on an open drive

**Today** (code): a menu opens at its button, not at the pointer. Only a drive's ••• and the search results have one. The rows in All activity and in the recent files know neither the file's folder nor whether it is a folder, so the service has to add that. "Open on the web" for a drive exists in Settings only.

**To build**

- One menu for the whole panel, as in the frames: right-click, the Menu key and Shift+F10; at the pointer, inside the panel; the row stays marked; Esc or a click elsewhere closes it. What can't work now is left out.
- One new question to the service, which only reads: "what is possible with this item now?" It is asked when the menu opens. Each action is checked again when it is clicked.
- "Free up space" and "Download now" on files and folders. "Download now" is described in item 4; its working part in the service belongs to this pull request.
- The button "Open on the web" on an open drive.
- Pages for single files: Google Drive and OneDrive. The addresses are made from the ID that Arborclone already has, without a question to the cloud. Their form is still to be verified, and the owner looks at one page of each. Folders work today on Google Drive, OneDrive and Box (code). Drime has a page for the drive only, so on Drime's files the entry is left out.

**Risk to files**

| What could go wrong | The test that shows it |
| --- | --- |
| The list changes while the menu is open, and the click hits another file | Panel: open the menu, let the list be drawn again in another order, click. The action must name the first file. |
| "Free up space" on a file with changes that aren't uploaded, or one that is open | Service: the file changes between the menu and the click. It stays, byte for byte, and the menu's answer says so. A folder with one such file: only that one stays. |
| The file was replaced, renamed or deleted meanwhile | Service: nothing is freed or downloaded, a sentence says why. |
| A file name with web code in it does something in the panel | Panel: a file with such a name; it is shown as text. |

### 2. Two icons on each Trash row, and "Delete from the cloud?"

**Today** (code): the row has a cloud mark and the word Restore. The service can already restore or delete a single item, and before deleting it compares the cloud's file with the one that was put in the Trash: one that has changed since is put back instead.

**To build:** the two icon buttons, the same two entries on right-click with "Open on the web", and the question with the file's name, size and drive. While "Ask before emptying the Trash" is on it asks; with it off, the label loses its dots and it acts at once. No "Don't ask again" box.

**Risk to files:** this is the one item here that deletes from a cloud on purpose.

| What could go wrong | The test that shows it |
| --- | --- |
| Another item than the clicked one is deleted | Service with a stand-in cloud: three items, delete the middle one. Exactly one deletion, with that ID; the other two still stand in the Trash and in the cloud. Panel: the list is redrawn while the question is open. |
| Two quick clicks, or Enter twice, delete the next row too | Panel: two clicks and two Enters; one deletion. After a deletion the keyboard's focus goes to the list, never to the next row's bin. |
| The file changed in the cloud since | Service: it is put back and not deleted (a test for the whole Trash exists; the same for one item). |
| The setting is off and the question should have come, or the other way round | Panel: both settings, both ways in (icon and menu). |

### 3. Tooltips, in the approved style and wording

One tooltip for the whole app; the white one with the arrow and Windows' own (`title`, three places: code) go. A file shows its full name and "Drime · Books › Recitals › 2026", a drive its name and "Drime · D:\Arborclone\Books". The wait of 400 ms and the way it appears stay as they are until the motion batch.

**Risk to files:** none; it only shows text. Tests: the wording for each kind; the service's name left out when the drive's name says it; a long name; a name with web code in it; no `title` left on any page; no part of a tooltip outside the panel. A screenshot sheet in both looks.

### 4. "Download now", in File Explorer and in the panel

**What it does:** downloads a file, or everything that is in the folder now, once. It sets no "Always keep" mark and takes none away. Files that come later stay in the cloud, and what was downloaded can be freed as usual.

**Today** (code): "Always keep on this device" already lists a folder completely and downloads every file in it. "Download now" is the same without the mark. Nothing looks at the free space before a download.

**In File Explorer** the entry needs a package identity: a small signed package beside the normal installer (read). Windows has a kind of entry made for cloud files, and puts it next to "Always keep on this device" and "Free up space" (read; Windows 10 1709 and later, the package from Windows 10 2004). An app with more than one entry gets a submenu (read, for ordinary entries; for the cloud files kind it isn't stated).

**The experiment**

1. A package with only "Download now" and an entry that writes one line to a file. Where does it stand: in Windows 11's short menu, directly, next to the two others? For a file, a folder, several items, a drive's folder, and outside the Arborclone folder, where it must not appear.
2. Add "Open on the web". If that makes a submenu, it is taken out again and stays in the panel only, as DESIGN.md says.
3. Can the entry be dimmed when everything is here, and does the menu stay quick when Arborclone doesn't answer or is closed?
4. Install, update and uninstall: "Just for me" and for everyone, with a second Windows account. Does Explorer have to be restarted? Is a file in use, so that an update can't replace it? Is anything left after uninstalling?
5. Signing: a package must be signed by a certificate the computer trusts (read). The test machine gets a test certificate of its own, made there and gone with the snapshot. Whether Azure's signing in `release.yml` signs such a package is read up first and only tried for real at a release's draft. Builds of pull requests are not signed, so they won't have the entry, and GitHub's machine can't test it unless it trusts a test certificate too.

If the package can't be had: a classic entry in the registry, limited to the Arborclone folder. On Windows 10 it stands in the normal menu, on Windows 11 only under "Show more options" (guess, partly read; tried in the same experiment).

**Risk to files**

| What could go wrong | The test that shows it |
| --- | --- |
| The disk fills up. Then other programs can't save their files | Service with a made-up free space: too little room, nothing starts, the sentence names both sizes. Room that shrinks halfway: the downloads stop, nothing half-written is left under a file's name. |
| A download goes over a file changed here | Service: a folder with a changed file, a file in use and a cloud-only file. Only the last one is downloaded; the first is the same byte for byte. |
| "Always keep" is set or lost by accident | Service: the marks are compared before and after, in a kept folder and an ordinary one. A file added in the cloud later stays cloud-only. |
| Someone stops halfway or Arborclone is closed | Service: after the restart the rest is downloaded or, after "stop", isn't; no file is lost or cut short. |
| Another program sends the service a path outside the folder | Service: refused, nothing read or written. |
| The package blocks an update or the uninstaller | Installer checks in the test machine and on GitHub: update and uninstall with the menu open; files in the Arborclone folder the same before and after; the package gone. |

### 5. The green check on a folder that still has files only in the cloud

**Today:** a folder with a cloud-only file directly in it keeps the cloud icon. "Books" shows the green check, although the folders below it are nearly all cloud-only (seen). Guess: Windows only looks at whether the folder itself has been filled and at what is directly in it. Microsoft's pages don't say how a folder's icon is chosen.

**The experiment**

1. Read the state Windows itself gives (the tests can do that already) and take a picture, for: a folder never opened; opened with nothing downloaded; a cloud-only file directly in it, one level down, three levels down; everything downloaded; an empty folder.
2. Then the ways to change it, each in a folder made for this: leaving the parent marked as "not all here"; the mark on the folder itself; Windows' own column for extra status icons, if the two others don't work.
3. For each way that shows the right icon: close Arborclone, sign out and in, and open the folder. It must open and show everything it showed before.
4. What it costs: a drive with many folders, one file downloaded deep down. How many parents have to be marked again?

**Risk to files:** the mark that decides the icon also tells Windows whether it has to ask Arborclone for the folder's contents.

| What could go wrong | The test that shows it |
| --- | --- |
| The folder doesn't open, or looks empty, while Arborclone is closed | Real folder: fill, close the service, open and count. The same after a restart. |
| The change of a mark is taken for a change by the person and is uploaded, or deletes something | Real folder with a counting cloud: marks change through ten levels, zero uploads, zero deletions, zero entries in the Trash. |
| A folder is listed again and a file that was just deleted comes back | The test of #31, repeated with the new marks. |
| A file with changes loses its "not uploaded yet" state | Real folder: change a file, change the marks around it; it is still uploaded. |

If Windows can't do it without one of these, nothing is built and the finding is written down.

### 6. No deleting or moving of a drive's main folder in File Explorer

**Today** (code): Arborclone allows it. Deleting or moving the folder out disconnects the drive; nothing is deleted in the cloud. Moving it into another drive is refused already. Renaming it renames the drive, and that stays.

Windows asks Arborclone before each deletion and move, waits for the answer, up to 60 seconds, and Arborclone can say no (read; what the person then sees isn't stated). With Arborclone closed nobody says no, and today's disconnect stays as the fallback.

**Why the order matters.** A delete into the Recycle Bin asks about the folder alone (seen, D-021), so a "no" comes in time. A permanent delete (Shift+Delete, `rd /s`, a folder too large for the Recycle Bin) deletes the files inside first (a guess; not tried yet, and the experiment's first question). So does a move to another disk, which is a copy and then a delete (guess). It also downloads the whole drive on the way.

**The experiment**, on a drive with files here, cloud-only files, folders and one file that isn't uploaded:

1. Delete; Shift+Delete; `rd /s`; PowerShell; cut and paste on the same disk; the same to another disk; the last four also stopped halfway. Each once allowed, as today, and once refused at the main folder.
2. For each: the order of the questions, whether the same program can be recognised in them, what is gone, what stands in Arborclone's Trash, what Explorer says to the person, and whether it offers "Try again" for each file.
3. Does renaming still work when deleting is refused?
4. What a delete stopped halfway leaves in the Trash **today**, without any change. If files stand there that the person never meant to delete, that is a fault of alpha.4 and is reported separately.

**To build**, if the experiment allows it: the "no", and the notification "To take Books off this computer, choose Remove… in Arborclone." If files inside went before the "no", all entries that this one delete made in the Trash are taken out again and the files are back as cloud-only files. Files the person deleted before that, one by one, stay in the Trash.

**Risk to files**

| What could go wrong | The test that shows it |
| --- | --- |
| The files inside stand in the Trash, and emptying it, by hand or by itself after 7, 30 or 90 days, deletes the drive's files in the cloud | Real folder with a counting cloud, for every way of deleting above: afterwards empty the Trash and run the timed emptying. **Zero deletions in the cloud**, every file listed again. This test comes first and has to fail on a version that only says "no". |
| Something the person did delete is put back, or the other way round | Delete two files one by one, then the main folder. The two stay in the Trash, all others are back. |
| Putting back collides with a new file of the same name | Real folder: both files are there afterwards, the new one under its own name. |
| A file not yet uploaded is gone after a permanent delete | Can't be prevented, as with any permanent delete: the test only records that nothing else is lost, and that the activity list names it. |
| Remove…, Disconnect…, moving the Arborclone folder or the uninstaller are refused too | The tests and kit checks for these four run unchanged; Arborclone's own steps are let through. |
| The service stops between the delete and putting back | Service stopped at that point and started: the entries are still put back, and nothing is emptied before that. |

If a permanent delete can't be refused in time and can't be put back safely, only the ways that ask about the folder first are refused, and the others stay a disconnect as today.

### 7. Drime's account name from `users/me`

The limited token of the trial was refused at `cli/loggedUser` ("the token may not do this") and answered at `users/me` (seen in *Look only*, 26 Dec). This is also why check 11 failed in the trial's checks the same day: the drive shows no account. The name is taken from the same fields (code). One address is replaced, with the note above it and the kit's look line.

**Risk to files:** none. The name is only shown; whether a new sign-in belongs to the same account is decided by the files' IDs, not by the name (code). Tests: the answer of `users/me` read into the same email address as before; a stand-in that refuses the old address and answers the new one; a refusal of both leaves the name empty and the drive syncing; no request to the old address. Proof on GitHub: the trial's checks once more after the merge, on the owner's word. Check 11 should then end as "not applicable" there, as in the practice run.

The trial's report counts only requests that go through rclone, so it said "Refused: 0" although this question was refused. The report gets one line that says so.

**Built** (D-115).

### 8. The kit

| Part | Plan | Risk, and how it shows |
| --- | --- | --- |
| Check 16 asks by name | Only an administrator may ask Windows who keeps the computer awake. So `vm-run.ps1` starts a small recorder with those rights for the length of the check, and the kit reads its file: Arborclone's name must be there during the upload and gone after it. Where there is no recorder, the check stays as it is. | None to files. With stand-ins: another program holds it all the time (must pass), Arborclone never holds it or never lets go (must fail), an empty or old file (must fail). |
| Clean-up of `_retest-manual` | At the start of a round, on all three clouds, through the kit's guard. The trial has these rules for Drime already: only in an account that carries the mark, only when everything in the folder is the kit's own, into the service's trash, which isn't emptied for it. | Deletes in a cloud, in the throwaway accounts only. With stand-ins: no mark, a stranger's file in it, a similar name, a path outside: nothing is deleted. |
| `-Local`: disconnect a drive nobody opened | A new check: connect, open nothing, disconnect. The folder is an ordinary one afterwards, and moving the Arborclone folder isn't stopped. It has to fail with planted fault 2 put back. | Local test folders only. It runs in `-Local` and in the machine. |
| Why the folder test passed with planted fault 3 | First guess (code): for a folder with files on this computer Arborclone doesn't delete at once but looks at each file again, and by then the rename is over. The test reads only the end result. To find out: put the fault back in a copy, record the order of events, and hold the rename at its middle step for longer. | If folders are safe for another reason, that is written beside the test. If they aren't, that is a fault that loses files here, reported before anything else is built. The test isn't loosened either way. |

**Built** (D-116). The new check is number 20; with fault 2 put back, 20 and 19a fail. Fault 3 and folders: the first guess was wrong. The folder here did get the temporary name for the length of the rename, files and all, and the next look gave it its own name back, because each file in it is found by its ID. No file was lost, also with the steps held for 10 seconds each. Today's code doesn't rename it at all. The test now looks during the steps as well and fails with the fault.

### 9. `IncompleteMessage` in the sign-in test

Guess (rclone's source): rclone hands the sign-in code on before it has sent the page, and closes its small web server at once, so the browser's answer is sometimes cut off. The person has signed in by then, but could see an error page. To find out: record the order of the two in a loop, once with a delay put in, which should make it fail each time.

**Time-boxed:** one sitting. At its end either the cause is shown and there is a proposal (for example a report to rclone's makers, sent only on the owner's word), or what was tried is written down. The test stays as it is. **Risk to files:** none.

**What was tried (27 Dec, one sitting): not reproduced, so the cause is likely, not shown.** rclone v1.76.0's source (`lib/oauthutil/oauthutil.go`): `handleAuth` writes the page into the web server's buffer and hands the code on; the page is sent only when `handleAuth` ends. Whoever gets the code calls `Stop`, which closes every connection at once. So the two race, for a few millionths of a second. rclone's own log agrees with that order: "Got code" and "Closing auth server" come after the page is made (a page that takes 5 s to make holds the code back 5 s). The first guess, that the code goes out before the page is made, was wrong.

- 333 sign-ins with a made-up code against the pinned rclone (an empty settings file, a token address on this PC, nothing sent out): every page came whole. 160 of them on a quiet PC, 173 with rclone sharing two processors with 2 to 5 busy loops.
- A longer run with 4 busy loops was stopped before it gave its count. Three times nothing had come after 15 s; in two of these rclone's log shows it only got to the request later, so that was the load, and the third has no log lines. None was a closed connection.
- A delay between the two can only be put into rclone's own code, and Go isn't installed here. A browser that reads slowly doesn't do it: the page still came whole.

Proposal: leave it as the known gap it is. A report to rclone's makers (let the page finish before closing: `Shutdown` instead of `Close`) would only have the source to go by; it's sent only on the owner's word.

### 10. The two corrections from #75

- `PROGRESS.md`: the test counts of the first push were one too high. **Done with this plan.**
- The trial's last line without a token says it looked for copies of the token, although it hadn't. New words: "There was no token, so no copy of it was made." The check that starts the script without a token looks for them. **Built.** Before the pull request the trial's script runs once in the test machine, as the README asks after a change to it.

**Risk to files:** none.

## If it gets too big: three pull requests

| | What | Why there |
| --- | --- | --- |
| 1 | Items 1, 2, 3, 7, 8, 9, 10, and "Download now" in the panel | Nothing in it waits for Windows. |
| 2 | Items 5 and 6 | The same part of the code, and the most careful tests. Each can be left out if its experiment says no. |
| 3 | "Download now" in File Explorer | The package, the signing and the installer. It touches install, update and uninstall, and nothing else should ride on that. |

If the first one is still too big, the kit's part (8 and 9) becomes one of its own.

**Testing.** Each pull request: the tests above, seen failing first, the full tests on this PC (asked for each time) and GitHub's checks. In the test machine: the desktop checks and the changed kit for each, the installer checks for the third, and one full round at the end, on the final build.

## What was decided without asking

- What can't work is left out of the panel's menus, as DESIGN.md says. In File Explorer it is dimmed, as an entry that comes and goes there is confusing.
- "Download now" on a folder also downloads files in it that were freed one by one: that is what was asked for. The folder's mark stays.
- With Arborclone closed, "Download now" in File Explorer is dimmed.
- The experiments' programs go to no branch on GitHub.

## Decisions for the owner

Each with the suggestion first.

1. **Pull requests:** (a) three, as above; (b) two, with 2 and 3 together; (c) all in one.
2. **The test machine for the experiments:** (a) one start, from the alpha.4 snapshot, with a test certificate made in it, and the snapshot restored after; 13 GB of free memory needed, two to three hours is a guess; (b) not yet.
3. **Google's leftover `_retest-manual`**, in the same start: (a) look, and move it to Google's trash if it is there and everything in it is the kit's; (b) only look.
4. **"Download now" without enough room:** (a) it doesn't start and says how much is missing; (b) it asks, and then downloads as much as fits. DESIGN.md says "asks first". (a) is safer: a full disk harms other programs as well. Room to spare as for moving the Arborclone folder today: 5 % of the download, at least 1 GB.
5. **"Download now" when the package can't be had, or not for an installation for everyone:** (a) the classic entry, on Windows 11 under "Show more options"; (b) in the panel only.
6. **A main folder deleted for good, if Windows asks too late:** (a) everything is put back and the notification is shown; (b) it stays a disconnect, as today. (a) only if the test with zero deletions passes.
7. **Windows 10:** the experiment should cover it, and there is no machine with it. (a) The owner allows a second Hyper-V machine with Microsoft's Windows 10 image, made by the agent; (b) the entry is built for Windows 11 and tried on Windows 10 later; until then Windows 10 doesn't get it.
8. **0.1.0-alpha.5:** (a) after pull requests 1 and 2, with the package in the release after it, so that the owner's try of the uninstaller isn't about two things at once; (b) after all three; (c) before this batch.
9. **New, from the experiments: a delete of a main folder stopped halfway** (`rd /s` or PowerShell, closed or stopped before the end). The files that went stand in Arborclone's Trash, still in the cloud. Arborclone can't tell this from somebody deleting those files on purpose. (a) A notice when more than 100 files of a drive go within a minute: "251 files of Books were deleted. They are still in the cloud. Put them back?"; (b) nothing new: they wait in the Trash, and Restore brings them back. (a) also helps against a script or program that deletes files by mistake. **Decided 27 Dec: (a)**, in the owner's words, with "Put them back" and "Leave in Trash" (D-118).

## Sources

Read on 26 Dec 2026. Microsoft (learn.microsoft.com): "Integrate your packaged desktop app with File Explorer", "desktop3:CloudFilesContextMenus", "desktop3:Verb", "Grant package identity by packaging with external location", "Build a cloud sync engine that supports placeholder files", "CF_CALLBACK_TYPE"; its Windows developer blog of 19 July 2021 on Windows 11's context menu. rclone's source, v1.76.0. The reports of *Look only*, run 52027411785, and of the checks, run 52029630414.

## What the experiments showed (night of 27 Dec, in the test machine)

Windows 11, with a stand-in cloud and small programs made for this; nothing was sent to a cloud. The snapshot is restored, so the test certificate and everything installed are gone. Pictures: the owner's folder `menus-experiments`.

### Item 6, question 4: what a delete of a main folder leaves today

Main's app code (build e125514; only a test has changed since) and alpha.4 have the same delete code. On main:

| How | What happens |
| --- | --- |
| Delete, or cut and paste to another disk | The drive is disconnected, the Trash gets nothing. Files that were only in the cloud don't go to the Recycle Bin; Explorer asks first. |
| `rd /s` to the end | The same. |
| **`rd /s` stopped halfway** (605 files, 251 gone) | **1 folder and 51 files stand in Arborclone's Trash**, the drive stays connected. On alpha.4 each file has its own row: 873 of 3,005. |
| **Shift+Delete, to the end** | **Everything stands in the Trash**, the empty main folder stays and the drive stays connected. Explorer shows no error. |

On alpha.4 the Trash was then emptied for a try: the 872 files were deleted from the stand-in cloud. Until the Trash is emptied, every file is safe.

**Found on the way, worse for daily use:** a drive whose main folder was deleted while more than 256 of its steps were waiting stops the syncing of *all* drives, for good. Its steps come due again every two seconds, are the oldest, and fill every batch of 256, so the check that would disconnect it never gets a turn. By the code, a paused or held drive with more than 256 waiting steps does the same. alpha.4 has the same code.

### Item 6: refusing

- Windows asks about the files first, one by one, and about the main folder last. That is so for Delete too, when some files are only in the cloud. A "no" at the main folder keeps the folder, but the files inside are gone from this computer by then. Moving on the same disk is asked once, for the folder, after everything in it was downloaded; a "no" there keeps everything.
- `rd`, PowerShell and Explorer all come under one process number from the first file to the folder. A delete stopped halfway never asks about the main folder, and can't be told from somebody deleting files in it.
- Renaming still works while deleting is refused.
- Explorer says "The cloud operation is invalid" with Skip and Cancel; with another code "Access to the cloud file is denied". No "Try again", and one question only.

### Item 5: the folder icons. Nothing is built

- The plan's guess was wrong: Windows does look into the folders below, and shows the cloud icon for one cloud-only file twelve levels down, for folders never opened, and for files added later.
- It stops after about 200 items (between 181 and 250), level by level, and shows the check if it has met no cloud-only file by then. So only large folders are wrong. "Books" is one.
- What could change that: "not all here" makes the folder unopenable while Arborclone is closed ("The cloud file provider is not running"), "unpinned" frees everything in it, "not in sync" shows the sync arrows. An extra status column would only stand beside the check. None of these passes the plan's condition.
- Also seen: a folder never opened doesn't open while Arborclone is closed. That is so today.

### Item 4: the entry in File Explorer

- **It works as wanted:** an ordinary package entry stands directly in Windows 11's short menu, right under "Always keep on this device" and "Free up space", for a file, a folder, several items and a drive's folder. It also shows outside the Arborclone folder, so it has to hide itself there; that worked, and so did dimming.
- **Two entries become a submenu** with the app's name. So "Open on the web" stays in the panel.
- **The kind made for cloud files doesn't work here:** a cloud folder registered by a program with a package identity lost all its status icons, and its menu lost "Always keep" and "Free up space". The registration must stay without an identity.
- A slow answer shows "Loading..." and holds up nothing else. The entry's file is in use while a menu is open and up to 5 seconds after. Removing the package waits until the menu is closed, then leaves nothing behind; the uninstaller must not wait for it without a limit.
- For everyone: staged and provisioned by an administrator, the entry was there for the first account, and a second one could register it. Removed for everyone, nothing was left.
- The classic registry entry stands only under "Show more options", and only inside the folder it is limited to.
- Not tried: a real sign-in of the second account, Azure's signing of such a package, Windows 10.

### Item 8: Google's leftover

The account has the throwaway mark. There is no folder `_retest-...` at its top or in the test folder, so nothing was moved.

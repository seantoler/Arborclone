# Plan: Move the Arborclone folder, and kit check 11

Step 0, 21 Dec; approved 22 Dec with the owner's decisions and changes A to N below, which hold over the parts before them. Sizes as in SERVICE-BATCH.md (S, M, L).

**In short.** The plan does not count on a plain rename (E1, E2). Unregistering the folder, which a new place then needs, takes the cloud-only files away. So Arborclone carries over only the files with content, checks each one, and makes the cloud-only files again from its own records, without downloading them. To another disk, the old folder stays whole and usable until every copy is checked. A record of the move decides what the next start does.

## 1. What Windows allows

**Known**
- Unregistering turns downloaded files into ordinary files and permanently deletes cloud-only ones here (Microsoft, `CfUnregisterSyncRoot`). The cloud is not touched.
- It is refused while the service is connected to the folder. Two registered folders may not overlap. NTFS only.
- Arborclone already does most of what is needed: Disconnect and Uninstall release a folder, and Connect puts cloud-only files back from the records (D-037, D-079).
- "Always keep" on a folder comes back that way, and is tested.
- The records hold paths relative to each drive, so they need no change.

**Guesses, and what settles each** (small test programs in the test machine, throwaway folders, no cloud)
- E1. Windows refuses to rename the registered folder, or loses it. Rename it with the service running, then stopped. Microsoft's pages don't say.
- E2. Registering the same ID at a new path does not carry cloud-only files over. Try it after a rename, then open one and read its marks.
- E3. What unregistering really leaves. D-078 says cloud-only files stay as broken entries; Microsoft says they are deleted. Read every kind of file before and after.
- E4. "Always keep" on a single file is lost. Reading the code, it is cleared when the file is connected again. **If so, Disconnect and Connect lose it today too**: a bug to fix first, failing test first.
- E5. Making 100,000 cloud-only entries again is quick, since folders fill when opened. Time it.
- E6. Explorer's side entry follows to the new place without a restart.

If E1 and E2 turn out well, a move on the same disk could be one rename. The plan does not count on it.

## 2. The steps, and a power loss at each

The record of the move is `move.json` in Arborclone's data folder, which does not move. It is written before each step and read before anything else at a start.

1. **Check.** The new place, free space, open files. *Power loss:* nothing has changed.
2. **Hold.** No new uploads, downloads or cloud steps; those under way finish. Waiting steps stay in the records. *Power loss:* the next start carries on in the old folder.
3. **List** every file with content: downloaded, edited, new, never synced, and anything lying outside the drives. *Power loss:* as 2.
4. **Copy** (another disk only) into a working folder beside the new place; check size, time and SHA-256. Cloud-only files are skipped and never opened. *Power loss:* the working folder is removed, the old one carries on, and you are told once.
5. **Look again** for files changed meanwhile and copy those again. A file still open for writing stops here. *Power loss:* as 4.
6. **Switch.** From here the move is finished, not undone, after a power loss:
   - stop serving the folder, release it and unregister it;
   - put the checked copies in place (same disk: rename each drive's folder);
   - register the new folder, write its path down, and make the cloud-only files again.

   Each part can be repeated safely. *Power loss:* the next start repeats from the part it reached.
7. **Check the new folder** against the list and the records. *Power loss:* checked again.
8. **Let syncing carry on, then clear the old folder.** Only files on the list, unchanged since, whose copy was checked. Anything else stays, and you are told. *Power loss:* clearing resumes.

**The three rules**
- **No file lost:** to another disk, no old file goes before step 8. On the same disk a file is only ever renamed, one drive folder at a time, each written down.
- **Nothing deleted from a cloud:** while `move.json` exists no upload, rename, delete or Empty Trash runs, by hand or by itself. A test counts the calls: zero.
- **Missing is never deleted:** the folder watcher and the scan make no deletes until step 7 passes. If a file on the list is missing then, Arborclone stops and says so. A missing cloud-only file is simply made again.

**A gap that exists today** and matters more with a second disk: if the Arborclone folder is gone at a start, Arborclone makes an empty one, then disconnects every drive and drops its records. Nothing is deleted from a cloud, but the note of files not uploaded yet would go. From the code, not tried. New rule: with drives set up and no folder, change nothing and say "Arborclone can't find its folder", with Try again.

## 3. Same disk and another disk

- **Same disk:** no extra space. Files are renamed, not copied.
- **Another disk:** free space for all files with content, plus 1 GB or 5 %, whichever is more. Checked before, and again during the copy. The old folder's space comes back at step 8.
- Cloud-only files stay cloud-only on both. Downloaded and "Always keep" files stay so, if E4 is fixed.
- File times must survive, or every file would look edited: checked in step 4.
- **Privacy:** `C:\Users\<name>` is closed to other people using this PC; a new folder on D: usually is not. See decision 2.

## 4. What blocks a move, or makes it wait

- **Uploads and downloads under way:** it waits, and says for how many.
- **Files not uploaded yet** (paused, offline, signed out, failed): moved like the rest, and their waiting steps kept. See decision 3.
- **Files open for writing:** it waits and names the file, with Try again and Cancel.
- **Conflicts and Arborclone's Trash:** no obstacle. Both versions move; the Trash is a list of what is still in the cloud.
- **Paused drives:** moved, still paused. **Disconnected drives:** their kept files move, and they stay disconnected.
- An install, update or uninstall during a move: an update stops Arborclone, so its first start undoes the move while files were still being copied, and finishes it after the switch (as after a power loss); an uninstall is refused until it is done.
- After a move, Restore from the Trash may not find the old copy in the Recycle Bin (it looks by the old path). It then comes back cloud-only.

## 5. Places refused

**Already refused at first run, kept for the move** (D-038, D-039), each with a plain reason:
- a network place or drive; a removable, USB or memory-card drive (it can leave with your files);
- a disk that isn't NTFS (Windows needs it; ReFS stays refused, your rule);
- a whole drive (offered `Arborclone` inside it); a file; the temp folder;
- a folder that isn't empty (files would mix); inside another registered sync folder (Windows forbids it).

**New for a move**
- inside the present folder; Arborclone's data or program folder; `Windows` and `Program Files`;
- a path that reaches one of these through a link: the real path is checked;
- too little space, or no right to write there.

**Not caught:** a sync program that doesn't register its folder with Windows. The best I can do is look for the known ones, such as Dropbox. A longer path that passes 260 characters gets a warning, since some programs can't open it.

## 6. What you see

The approved dialog asks the question: from, to, "Syncing pauses while the files move", Move folder, Cancel.

**While it runs:** a line and a bar in Settings › General and in the panel ("Moving the Arborclone folder: 3.1 of 12 GB"). Opening a cloud-only file still works during the copy, but not during the short switch.

**Cancel:** any time before the switch; the copies are removed and nothing has changed. During the switch there is no Cancel.

**If it fails:** before the switch, back to the old folder at once. During it, Arborclone tries to finish. If it can't, it puts the old folder back: registers it, makes the cloud-only files again from the records, and says why. On the same disk the drive folders are renamed back first.

**Not covered by the approved dialog**
- the Move… button's folder picker, and each refusal; not enough space, with both figures;
- waiting for uploads; a file open in another program;
- progress, cancelling, and the switch without Cancel;
- done; failed and put back; continued after a power loss; files left in the old folder;
- "Arborclone can't find its folder";
- a hint that shortcuts and recent files in other programs still point to the old place.

"Files that are only in the cloud take no time" holds if E5 does.

## 7. Tests, round and size

- **Engine, with counted cloud calls:** a stop at every step and part, in a child process, then a restart. Afterwards: every byte there, zero cloud writes, nothing in the Trash.
- **Real Windows folders:** all kinds of files; same disk; another volume where CI has one; open file; full disk; file changed during the copy; put back after a failure.
- **Places:** one test per refusal. **Windows and dialogs:** WebDriver, then a screenshot sheet for your OK.
- **Kit, new check 19:** in the machine, move to a second volume and back on all three clouds, both modes, comparing each file's state and hash, the cloud before and after, and one stop in mid-move.
- **One full round** on the final build, from alpha.3.
- **Size: L**, the largest single item so far. Experiments S; the engine's record and recovery L; Windows part M; dialogs M; kit M. Two PRs: first the experiments' results, E4 and the missing-folder rule; then the move.

## Kit check 11: Remove the drive and add it again

**When it last ran on a real cloud:** 20 Dec, run `20261220-215641` (the last round of #68), one-folder drives: passed on Google Drive, Drime and OneDrive. In whole-cloud mode it has never run, by the kit's own rule. Since #69 it is not applicable on every cloud (`20261221-130705`, `20261221-214102`), and in CI's installed copy too.

**Cause:** since #69, Remove also takes out Arborclone's copy of the sign-in, and the check then steps aside.

**The fix (S to M)**
1. Go on only if the sign-in is a copy of one in the tester's own rclone file. One made by Arborclone stays not applicable.
2. Note that file's SHA-256, size and time.
3. Remove. The drive and its folder are gone, the cloud is the same, the sign-in is out of Arborclone's file, **and the tester's file is unchanged**.
4. Bring the sign-in in again (`drive.bring_in`). That makes a drive of the *whole* cloud, so the kit disconnects that one, keeping the sign-in, and connects the one folder again.
5. Same name, same account, the file's content comes back, and the tester's file is still unchanged.

**Guards:** only in an account on the test-account record, since the whole cloud shows for a moment; `drive.bring_in` only for a sign-in this run removed. If bringing in fails, the check fails and the cleanup still works, through the kit's own copy.

**Unsure:** whether the tester's older OneDrive token still works after Arborclone's copy has been renewed. The first run shows it.

With this, CI's installed copy runs check 11 too. Tests for the guards and the refused cases go in `test-round-helpers.ps1`.

## The owner's decisions (22 Dec)

The six questions this plan asked, answered.

1. **Old files after a move to another disk:** delete each one once its copy is checked. Files not uploaded yet go to the Recycle Bin instead. If the bin can't take a file, leave it where it is and say so; never let Windows delete it for good.
2. **Privacy:** make the Arborclone folder private to the person, at first run too. SYSTEM and Administrators keep access. Only on the Arborclone folder itself, never on a folder above it.
3. **Files not uploaded yet** move along. They don't block a move.
4. **The main missing screens** are drawn in Doop. PR 2 waits for those frames; PR 1 doesn't.
5. **A second volume:** the kit may split the test machine's own disk inside a run. Nothing new in D:\VM.
6. **A real power cut:** allowed for the power-loss test only, on a snapshot that is restored afterwards. Everywhere else, shutdown from inside stays the rule. The results say what a Hyper-V power-off does and doesn't prove about data still in a disk's cache.

## The owner's changes to the plan (22 Dec)

They come from reading main, not from running it. If the code shows one is wrong, that is said here, with evidence. They were written from a shorter version of this plan; the parts below on code locations and traps stay. **Where a change and the rest of this file disagree, the safer one for the files holds** (list at the end of this part).

- **A. The missing-folder rule applies while running too**, not only at a start. Today `scan_drive` and `reconcile` lead to `drive_folder_missing`, then after 2 seconds `drive_root_removed`, which clears items, trash, ops and conflicts. If the whole Arborclone folder can't be found or read, hold everything: change no records, make no folder, register and unregister nothing, and say it can't find its folder. When the folder is back, carry on by itself. Deleting one drive's folder while the Arborclone folder is there keeps today's meaning (disconnect).
- **B. At a start, this check comes before `WindowsProvider::start`**, which today creates the folder and unregisters the old one if the path differs. Recognize the folder by more than its path, so an empty or different folder at the same path isn't taken for it.
- **C. Only a clear "not found" counts as absent.** Today `local_status` turns every error into Absent, and the scan silently skips a folder it can't list. Access denied, a sharing violation, a device that isn't ready or any other error means "unknown": nothing goes to the Trash, no record changes, and it is looked at again later. Every caller is checked.
- **D. `folder.txt`:** written safely (new file, flushed, then renamed over). If it is missing, empty or unreadable while there are drives, never fall back to the default folder: use the folder Windows has registered, or hold as in A.
- **E. The move must not reuse `disconnect()` and `reconnect()`.** Disconnect clears the queued steps and re-marks missing files as cloud-only, which would hide a lost file that was never uploaded. Reconnect needs the network and clears the records if the drive's folder is absent. The move keeps every drive's state, its queued steps (renames included), Trash, conflicts, "Always keep" and "Free up space" marks, and works offline.
- **F. The move must not use `run_from_env`'s fallback**, which deletes `folder.txt` when the new folder fails.
- **G. The list of files comes from walking the disk**, not from the records. It includes ignored files, loose files and folders at the top of the Arborclone folder, disconnected drives' kept files, empty folders made here, and hidden and read-only files. Anything that can't be listed or read stops the move before the switch.
- **H. "Checked" means** the copy was flushed to disk, read back, and has the same content as the original. Its modified time is kept exactly, or every file would look edited. Reading for the copy must never download a cloud-only file.
- **I. After the old folder is released and before the new one is used**, compare the old folder with the list once more and copy anything new or changed. Just before deleting an old file, check that it is still exactly the one that was copied. If not, keep it and list it under files left behind.
- **J. Same disk:** there is no second copy, so record each rename before it is made and never overwrite anything. A file found in neither place, or in both, stops the move.
- **K. Going back to the old folder** is allowed only while nothing new has been saved in the new one. After that, only finish forward. If the new disk is missing at the next start, wait and say so.
- **L. Keep a copy of the database** from the start of the move until step 8 is done.
- **M. During a move, refuse** Empty Trash (by hand and by itself), Restore, and adding, connecting, disconnecting, removing or renaming a drive, in plain words. Cover an uninstall, an upgrade and a second start of the service in the middle of a move.
- **N. Compare real paths**, so a junction or a substituted drive letter can't hide that the new place is inside the old one or on the same disk. If the person picks a folder that isn't already named Arborclone, use an Arborclone folder inside it.

**Where they disagree with the parts above, and what holds**

- Part 3, step 7 says a missing cloud-only file is simply made again. With E and G: only if the walk of the disk did not list it as a file with content; otherwise the move stops and says so.
- Part 6 says a failed switch puts the old folder back. K holds: only while nothing new was saved in the new folder.
- Part 2, step 8 clears every old file the same way. Decision 1 and I hold: not uploaded yet goes to the Recycle Bin, and anything not exactly the file that was copied stays.
- Part 5 refuses a folder that isn't empty. N changes what is judged (the `Arborclone` folder inside the picked one), not the refusal.
- Part 2 states the missing-folder rule for a start only. A holds: also while running.

### PR 1 (branch `move-folder-1`)

1. Experiments E1 to E6 in the test machine, with throwaway folders and test accounts only; about an hour each at most. Results in this file. If E1, E2, E3 or E5 shows that the planned move can't work, stop there and tell the owner first.
2. E4: fix "Always keep" on a single file if Disconnect and Connect lose it; check "Free up space" on a file inside an "Always keep" folder too.
3. A, B, C and D.
4. Kit check 11 as planned above, only on the recorded test accounts; the short-lived whole-cloud drive is paused or removed before it does anything.

The message for A until the frames exist. Title: "Can't find the Arborclone folder". Text: "It should be at <path>. Syncing is paused, and nothing has been deleted." Buttons: "Try again" and "Start with a new folder...". The second asks first, names any files not uploaded yet, and only then does what happens today: drives disconnected, nothing deleted from a cloud.

Tests, failing first: the whole folder gone at a start and while running, with files not uploaded yet, Trash entries and waiting renames (records the same afterwards, syncing resumes when it returns); an empty folder at the same path; `folder.txt` missing, empty and unreadable with the real folder not at the default; one file and one folder that can't be read (nothing to the Trash); a real delete still goes to Arborclone's Trash and deleting one drive's folder still disconnects it; layer 3 for each where Windows is involved; zero upload, rename, delete and Empty Trash calls in every missing-folder case.

Checks: the workspace tests, the kit with `-Local` before pushing, then a targeted test-machine run (installer, check 11 on all three clouds, the missing-folder cases, desktop checks). The full round comes once, on PR 2's final build. Then stop and report; new screens as a sheet in `D:\Documents\Arborclone logo\sheets\move-folder-1\`.

## What the experiments showed (22 Dec)

Run in the test machine from its alpha.3 snapshot, Windows build 10.0.26300, throwaway folders, no cloud: `crates/arborclone-provider-windows/examples/move_experiments.rs`. A first run measured nothing (the clean machine has no Visual C++ runtime, so the program never started); these are the second run's.

| | Result |
|---|---|
| **E1** rename the registered folder | Service running: refused to other programs (0x8007018B), allowed to the service's own process. Service stopped: allowed to anyone. Everything keeps its content, its cloud-only state and its marks. Windows' list no longer finds the ID at the new path, but the folder's own mark and file ID go along. Connecting at the new path works without registering; registering the same ID there replaces the old entry, and cloud-only files then open. |
| **E1b** another folder at the same path | Windows' list, which goes by the path, calls the new empty folder registered. The folder has no mark of its own, and connecting is refused (0x80070186). |
| **E2a** same ID at a second folder | Works without unregistering the first. The list then names the second; both folders carry the mark. No cloud-only file is carried over. |
| **E2b** a drive's folder moved from one registered folder into the other, neither released | Stopped: refused (362). Running: it moves, but "Always keep" is lost and cloud-only files and unopened folders can no longer be opened. **Never do this.** |
| **E2c** a cloud-only file to another volume | Renaming is refused (17), service running or not. Copying with the service stopped is refused (362); with it running the file is **downloaded** and the copy is an ordinary file (24 Dec). So the move never reads a cloud-only file. |
| **E3** what unregistering leaves | Downloaded, edited, kept and never-synced files stay, with content, as ordinary files. Cloud-only files and unopened folders are gone, as Microsoft says; D-078's "broken entries" did not appear. While connected it is refused (0x8007017C) and nothing changes. |
| **E4** "Always keep" on one file | Lost by Disconnect and Connect, as suspected, and more: on a file already downloaded it was never recorded, and taking the tick off was not recorded either. A file freed inside a kept folder lost its mark too. Fixed in PR 1 (D-092). |
| **E5** time | 100,000 cloud-only files made at once: 36.5 s. 1,000 unopened folders: 0.27 s. Opening one with 10,000 files: 2.5 s. Unregistering a folder with 110,000 cloud-only files: 50.9 s. |
| **Copies** | The modified time is kept exactly, 200 of 200, both with `CopyFile` and with a copy of our own. On the second volume other people on the PC can read a new folder and signed-in ones can change it, which confirms decision 2. |
| **E6** Explorer's side entry | Follows to the new place in an open window, without a restart, and goes when unregistered. **Unclear:** whether a click on it opens the new place; the automated click did nothing. |

None of this shows that the move can't work.

**What changes in the plan**

- **Same disk: one rename of the whole folder** by the service itself, then registering the same ID at the new path. No unregistering, nothing made again, no drive-by-drive renames, and every mark stays. Part 2's step 6 and J shrink to one recorded rename with two outcomes. Tried only within one parent folder, so PR 2 first tries it to another parent, with open files, and with a power loss right after.
- **Another disk: as planned.** The new folder can be registered before the old one is unregistered (E2a), so the old one can stay whole until the copies are checked. Windows' list names only the last one registered, so `move.json` decides which is in use, not that list.
- Never move anything between the two registered folders (E2b); only copy files with content.
- "Cloud-only files take no time" is true of making them (folders fill when opened), not of releasing a large folder that was opened everywhere: about a minute for 110,000. The dialog should say "very little time", and the switch needs its own progress line.
- A folder is recognized by its file ID and its own mark, never by its path or Windows' list (E1b). Built in PR 1.

### Asked for on 22 Dec, for PR 2

- **Disconnect uses the same "clearly gone" rule as everything else.** Today it reads the disk its own way after the folder is released (`drives.rs`): a file it doesn't find becomes cloud-only on record, and one never uploaded loses its record. It must use `clearly_absent`, and confirm the Arborclone folder and the drive's folder after the error (D-092). A file that can't be read keeps its record. Failing tests first.
- **Tests that skip themselves say "skipped", never "passed".** Today they print "SKIPPED" and return, so `cargo test` counts them as passed: the WebDriver tests, the tray panel test, the tests that open Explorer windows, the 5 GB test, the live cloud tests and the measuring bench. The totals must say how many were skipped, on CI too.
- **The tray panel test and the Explorer window tests run before PR 2 is pushed**, in the test machine or on the owner's PC through `scripts/desktop-run.ps1`, and the report says where and with what result.
- **Deleting a large folder is slow.** When a folder is deleted here, Windows reports each file and then the folder, and each file's step asks the cloud about that file before it finds that the folder above it is gone: 81 questions for a folder with 80 files, four at a time, 9 to 10 seconds on Drime and OneDrive (D-093). The answer could be known without asking: if the folder above is `clearly_absent` and the drive's own folder is confirmed there (D-092), the files left with it. Everything still goes to Arborclone's Trash, and a file with changes not uploaded yet keeps its rules. Failing test first, counting the questions on the stand-in cloud. What to look out for: the first try at this in PR 1 made every file wait 5 seconds (corrected in a4b6186).

## The experiments that were still open (24 Dec)

Same program, from the alpha.4 snapshot, by `scripts/retest/move-experiments.ps1`, throwaway folders, no cloud. The machine was put back at the snapshot afterwards.

| | Result |
|---|---|
| **E7** rename the registered folder into another parent folder | Works with the service running and stopped. Every file keeps its content, its state and its marks; registering at the new place works. An Explorer window in the folder does not stop it. **Any open file does**, whatever its sharing: "Access is denied" (0x80070005), nothing has changed, and it works once the file is closed. A console standing in a folder stops it only with the service stopped. An existing folder at the new place, even an empty one, is refused (0x800700B7). |
| **E8** the power cut while the folder is renamed there and back without end | Four cuts, 1.3 to 3.1 s into it, each from a fresh snapshot. Each time the folder was in **exactly one** of the two places, the one the record allows, with every kind of file as before and all 500 small files with their content. **But they could be read only once the service was registered and connected.** Until then everything in the folder, ordinary files too, answered 0x801F0005 ("An invalid name request was made"), also after 30 s and after registering alone; the folder itself could be looked at, with its file ID. In two of the four Windows had also lost the registration, and registering again worked. The control, a power cut with no rename before it: everything could be read at once, so it is not the restart alone. |
| **E9** the new place on another disk registered while the old one is whole | The same ID can be registered there without unregistering the old one, and both can be connected. The old folder stays as it was and can be served again: that is going back. `CfUnregisterSyncRoot` on the old **path** then releases only the old one: files with content become ordinary, cloud-only ones go, and the new folder keeps its registration, its mark and its cloud-only files. |

A first run of E8 said "BAD" for its two cuts: its check looked at the files before connecting and never again, and called every error "gone". A third cut in a row on the same machine then did not come back within 5 minutes and was not looked into; since then each cut starts from the snapshot. A Hyper-V power cut loses what Windows has not written yet; it does not show what a real disk loses from its own memory.

None of this shows that the move can't work or could lose a file. What it adds to the plan:

- After a power loss in a same-disk move, **where** the folder is can be told at once, by its file ID; **what is in it** only after connecting. So the new place is registered and connected with everything held, then looked at, and only then does syncing carry on.
- 0x801F0005 is one more "can't tell", never "gone" (change C; `clearly_absent` has it right).
- An open file is looked for before the switch and answered with "close it", since the rename is refused as a whole.

## What was learned while building it (24 Dec)

Decisions: D-101. Traps, for whoever changes this code:

- **Windows does not serve cloud-only files to the service's own process.** A test in that process that opens one gets an error; read through another program.
- **Opening a cloud-only file for itself alone** (sharing nothing) makes Windows download it. Looking whether a file is in use must skip those.
- **A virus scanner opens new files for a moment**, `move.json` too. Everything written, renamed or removed in a move tries again for a few seconds.
- **Before the folder is connected its files can't be read after a power loss** (0x801F0005, E8). So: register, connect with everything held, look, then go on.
- **After a rename to a longer path, connect twice.** The first connection makes Windows take every other registered folder on the disk for ours, for good; the second is right (`connect_once_before`, D-101). If the first one fails ten times, the start fails: without it, the one that stays would do the harm. E1 and E7 did not see it: they had one registered folder.
- **Never answer a request for a folder that is not ours with "nothing in it".** Windows keeps that answer for good.
- **The record goes first when a move ends.** Every other file of it can be cleared by any later start.
- **Look once more after the last copy**, until a look finds nothing changed; only then switch.
- **The service starts again in the same process at the switch.** Whoever watches it (panel, windows, tray, the kit) sees it gone for a few seconds and must not take that for the end of the move.

## For the session that builds it

### How sure each part is

**Sure, from Microsoft's pages** (read 21 Dec: `CfUnregisterSyncRoot`, `CfRegisterSyncRoot`, `CfRevertPlaceholder`, "Build a cloud sync engine"): the first two points under "Known" in part 1. They do not say what happens when a registered folder is renamed or moved, or registered at another path, or when a cloud-only file is moved or copied to another volume.

**Sure, from the code or tests that pass today:** the other "Known" points, and the refusals marked "already refused".

**From reading the code only, never tried:** E4; the missing-folder gap; Restore not finding the old copy in the Recycle Bin.

**Guesses:** E1, E2, E5, E6; that a copy keeps file times exactly enough for the records; that a folder on another disk is open to other people on the PC (it depends on that disk's rights); the 1 GB or 5 % margin, which is my choice; the older OneDrive token in check 11.

**Design, not built or tested:** everything in parts 2 to 6 not named above.

### Where things are

- `arborclone-daemon/src/lib.rs`: `location.check`, `location.set` (refuses once a drive exists; writes `folder.txt`, restarts the service in the same process), `Daemon::start` (`move.json` must be read before the provider starts).
- `arborclone-provider-windows/src/provider.rs`, `start()`: makes the folder if it is missing (the gap in part 2); if the ID is registered elsewhere it unregisters that, trying for 15 s, removes the old folder only if empty, and registers the new one.
- `arborclone-provider-windows/src/location.rs`: `Facts` and `judge`, the refusals. Our own folder does not count there as another cloud's, so "inside the present folder" needs its own refusal.
- `arborclone-provider-windows/src/uninstall.rs`: `release_folder` removes cloud-only files and makes the rest ordinary.
- `arborclone-core/src/engine/drives.rs`: `disconnect`, `reconnect`, `resume`, `drive_folder_missing`, `drive_root_removed`. `sync.rs`: `scan_drive`. `auto_empty.rs`: the Trash emptying itself.
- E4: `set_state` and `mark_synced` convert a file and then call `settle_new_pin`; only `mark_dir_synced` puts "Always keep" back from the records, and only for folders.

### Traps found while reading

- `disconnect` clears the drive's waiting steps (`clear_ops`). The move must keep them, so it can't simply call it.
- `reconnect` asks the cloud whether a one-folder drive's folder is still there, so it fails offline. The move needs its own way back that asks nothing.
- `reconnect` drops the drive's records when its folder is absent. Never call it on a folder not yet in place.
- `scan_drive` takes a known file that is not on disk for one deleted here. It must not run before step 7 passes.
- Files are matched by size and time (`local_base`): a copy with another time looks edited and would be uploaded.

### Tests to build on

`previous_name.rs`, `reinstall.rs`, `remove_drive.rs` and `alpha1_retest.rs` (`starting_on_a_newly_chosen_folder_moves_the_registration`) in the Windows provider; `take_over_data.rs` and `signins_move.rs` (a stop at every point, in a child process) in the core; `windows_service.rs` and `first_run.rs` in the daemon.

### Kit check 11, in the kit's terms

- In `scripts/retest/retest.ps1`. `drive.remove_preview` answers `sign_in_copy`: true is the case to go on with.
- The kit's guard needs `drive.bring_in` in `$script:AllowedMethods`, only for sign-ins of drives in `$script:Removed`, and `drive.remove` for the whole-cloud drive just made. `drive.remove` is Disconnect and keeps the sign-in.
- `drive.bring_in` refuses the one-copy services (Box, Jottacloud, Proton Drive, iCloud Drive) and a name that is already a drive.
- The kit lists the cloud through its own throwaway copy (`$script:KitConfig`), so it can still look after Remove.
- With `-Local`, only the run's own throwaway file is read, never the person's.

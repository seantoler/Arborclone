# Plan: Move the Arborclone folder, and kit check 11

Step 0, 21 Dec. A plan only: nothing is built. Sizes as in SERVICE-BATCH.md (S, M, L).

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
- **Privacy:** `C:\Users\<name>` is closed to other people using this PC; a new folder on D: usually is not. See question 2.

## 4. What blocks a move, or makes it wait

- **Uploads and downloads under way:** it waits, and says for how many.
- **Files not uploaded yet** (paused, offline, signed out, failed): moved like the rest, and their waiting steps kept. See question 3.
- **Files open for writing:** it waits and names the file, with Try again and Cancel.
- **Conflicts and Arborclone's Trash:** no obstacle. Both versions move; the Trash is a list of what is still in the cloud.
- **Paused drives:** moved, still paused. **Disconnected drives:** their kept files move, and they stay disconnected.
- An install, update or uninstall during a move: an update finishes the move at its first start; an uninstall is refused until it is done.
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

## Questions only you can answer

1. **The old files after a move to another disk:** delete them once every copy is checked, or put them in the Recycle Bin? I suggest deleting: the bin would keep the space used.
2. **A folder on D: that other people on this PC could open:** make it private to you? I suggest yes, for first run too.
3. **Files not uploaded yet:** move them along, or refuse until they are uploaded? I suggest moving them; otherwise one paused drive blocks the move.
4. **The missing screens in part 6:** will you draw them, or shall I build them in the approved style and show you a sheet?
5. **A second volume in the test machine:** may the kit split the machine's own disk inside each run? Nothing new in D:\VM, and the snapshot undoes it.
6. **A real power cut:** your rule is to shut the machine down only from inside. May I cut its power for this one test, on a restored snapshot? Otherwise I end only Arborclone's programs, which doesn't show what Windows had not yet written to disk.

No answers yet (21 Dec). My suggestions are not decisions.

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

# The Drime trial: a plan

**Not built.** The retest kit against the real Drime, on GitHub's Windows machine, started by hand. Written 26 Dec 2026 for the owner. Each statement says where it comes from when it was not tried: "read" means in Drime's, GitHub's or rclone's own pages or source, "guess" means a guess.

## In short

- One extra workflow, **Drime trial**, with two choices: *Look only* (2 to 3 minutes) and *Look and run the checks* (30 to 40 minutes, a guess from today's round).
- One drive, on a folder of its own inside `_synclone-test`. 39 results are expected; 12 and 16 (the 4 GB file), 11, 8a, 19a to 19c and 6b do not run or do not apply.
- The kit's own report must never be uploaded: it holds the account's email address (check 11 writes it, in both one-folder reports looked at). GitHub gets a new, much smaller report, and a check that has to prove itself first.
- The first thing to learn is whether Drime answers GitHub's machines at all. That is what *Look only* is for.

## What is there already

- GitHub's Windows machine already runs the kit on every push (`ci.yml`, a developer build) and on the installed copy (`release.yml`): 78 and 70 passed on 26 Dec, on two folders on its own disk instead of a cloud. So Explorer's icons, cloud-only files, moves and the uninstaller work there. It is Windows Server 2025, not Windows 11, and the account is an administrator.
- What it has never had is a real cloud. In the test machine the kit's one-folder pass passed on Drime on 26 Dec (120 passed on three clouds). That is what the trial is compared with.

## Which checks run

| Checks | On GitHub | Why |
| --- | --- | --- |
| 0; 1a to 1d; 2a to 2g; 3a, 3b; 4; 5; 7a, 7b; 10a, 10b; 13 | yes | Files here and in the cloud only. 2e (renamed while it uploads) may be inconclusive: GitHub's line may be too quick for a 16 MB file. |
| 6a | yes | Only Drime has it. The kit waits 4 minutes, while other checks run. |
| 8b, 8c, 8d | yes | Pause, disconnect, rename: one drive is enough. |
| 9a, 9b, 9c | yes | The kit's own clean-up. |
| 14, 15, 17, 18 | yes | 15 and 18 do not apply to local folders in today's runs; here they do. |
| 19d to 19g | yes | Moving the Arborclone folder on the same disk. |
| 19a to 19c | not at first | Need a second disk. The test machine makes a virtual one; that could be tried here later. |
| 8a | no | Moves a file between two drives; there is one. |
| 11 | no | Removes the drive and its sign-in and brings the sign-in back, which shows the whole account for a moment. The kit allows that only on a recorded snapshot of the test machine. |
| 6b | probably not applicable | Needs Drime to move a file's time by itself; it has not since 6 Dec. |
| 12, 16 | no | The 4 GB file, below. |
| Installer and uninstall checks | no need | `release.yml` runs them on GitHub already, and they use no cloud. |
| Desktop checks, tray panel, missing folder, upgrade | no | They need Windows 11's Explorer, a browser signed in to Drime's website, or a snapshot. They stay in the test machine. |

**Whole clouds: not in the trial**, as asked: one-folder drives only.

### The 4 GB file

Left out, and check 16 with it, which only runs during that upload.

- GitHub promises 14 GB of disk (read). The check wants 10 GB free, for the file, its copy and room to spare. With Windows' tools and Arborclone's build on the same disk that is too close.
- Every run would leave 4 GB in Drime's own trash. The kit empties a service's trash only in the test machine, by design. A free Drime account has 20 GB (read), and deleted files can be restored for 30 days (read). Whether they count towards the 20 GB is not said.
- It takes 10 minutes on Drime by itself, and reads Explorer's copy window.

The test machine's rounds keep covering it. If the trial goes well, a 1 GB file could be a third choice in the workflow; it would first need its own emptying of just this run's folder from Drime's trash.

## How long it takes

| Part | Minutes |
| --- | --- |
| Build the installer from main (job 1, no token) | 10 to 15; about 6 once GitHub has a build cache for main |
| Install, look at Drime, connect | 3 |
| The checks | 15 to 20 |
| Clean-up, privacy check, report | 2 to 3 |
| **Together** | **30 to 40** |

The checks' figure is a guess: today's one-folder pass took 27.7 minutes with three clouds; the parts Drime takes part in add up to about 17. The job with the token stops after 60 minutes at the latest. GitHub's machines cost nothing for a public repository (read).

## How it starts

By hand only, from main only. Three locks, of which the third is GitHub's own and holds even if someone changes the workflow's file:

1. The only trigger is GitHub's **Run workflow** button. No push, pull request, tag or timetable starts it. The button needs write access to the repository; today only the owner has that.
2. The job stops at once unless it runs in this repository and on `main`.
3. The token is in an environment named `drime-trial`, which GitHub opens only for the branch `main`. A pull request, another branch or a fork gets no token, whatever its workflow file says.

What this does not stop: whoever can put code on `main` can reach the token. Today that is the owner's account only (and the agent, working through it).

## How the token is kept

- **A new token on the throwaway account, with limited permissions:** Files *Write*, Folders *Write*, Analytics *Read* (Drime counts "how much space is left" under it), everything else *No Access*. Such a token cannot share anything, reach the Vault or change the account (read). It can still reach every file in the throwaway account: Drime offers no token for one folder only.
  - Not tried: whether Arborclone is content with it. It asks for the account's name at an address that is not on Drime's list, so the name may stay empty. *Look only* shows it. If it isn't enough, the plan stops there and says so, rather than asking for more rights quietly.
- **In GitHub:** a secret, `DRIME_TRIAL_TOKEN`, in the environment `drime-trial`. Nobody can read it back there, the owner included.
- **Two jobs.** Job 1 builds the installer and has no token. That is where everyone else's code runs: the Rust libraries, the build tools. Job 2 has the token, builds nothing, and uses only GitHub's own actions (checkout, download, upload), each fixed to an exact version.
- **While job 2 runs** the token is given to one step only, which writes it to a settings file in the machine's temp folder. Arborclone and the kit each make their copy, as they do in the test machine. It never stands on a command line. At the end all copies are deleted, also after a failure, and GitHub throws the machine away.
- **Never printed.** GitHub blanks a secret where it appears whole. It does not promise that for a changed form (read), so the job also has it blank the token's parts and its encoded forms, and the log gets nothing from the kit directly (next section).
- **The right account:** before anything is written, the top of the account must hold `synclone-throwaway-account.txt`, the mark the test rounds use. A token of any other account stops the run there, with nothing changed.

## What the public may see

GitHub's logs and reports of this repository are open to everyone.

**Shown:** the date, the commit, the versions of Arborclone, rclone and Windows; per check its number, its title from the kit, the result and the seconds; how many requests went to Drime and how many it slowed down or refused; for a failure, its reason in the kit's own words.

**Never shown or uploaded:** the account's name, email address and number, the token, file and folder names, IDs and addresses from Drime, the kit's `report.txt`, `logs.zip`, the saved report of check 14, Arborclone's logs and database.

How:

1. **Nothing goes straight to the log.** Everything the kit prints goes to a file in the machine. The log gets one line per finished check, made as below.
2. **The public report is written new, from a list of what is allowed**, not by blanking things out of the kit's report. A failure's reason passes word by word: a word is kept only if it stands in the kit's own script, which is public anyway; every other word and every path becomes `[...]`. An email address, a token, an ID or a stranger's file name is not in the script, so it cannot get through.
3. **Then a check looks through it**, every byte that would be uploaded, for: the token, whole, in parts, its first 16 characters and its encoded forms; the account's email address, the part before the @, its names and its number, which Drime is asked for just before; the IDs of the folders used; anything with an @; any long run of letters and digits other than the commit and the installer's checksum.
4. **The check proves itself first, in the same run.** It gets a copy of the report with one made-up example of each of those planted in it, and must find every one. The report's last line says so: "Privacy check: 8 of 8 planted examples found; 0 in this report."
5. **Upload only after that.** If a planted example is missed, or anything is found in the real report, nothing is uploaded. The run is red and says only which kind of thing was found, never the thing.

The same check runs with stand-ins in `test-round-helpers.ps1` on every push, with no token, so it is tested before it is ever needed.

The price: a failure here comes with little detail. The details stay in the machine and are lost with it. A failure that can't be explained from the report is repeated in the test machine, where the full logs are kept.

## Staying inside `_synclone-test`, and cleaning up

- **Each run gets a folder of its own:** `_synclone-test/github-<run number>-<try>/`. In it is one more folder named `_synclone-test`, which the drive shows, because the kit works only on a folder of that name and that rule stays; the kit's usual `_retest-<time>` is inside that. Two runs can't meet, and nothing a run lists or compares belongs to anyone else.
- **Two barriers.** The sign-in is fixed to the ID of `_synclone-test`, so for rclone, and so for Arborclone, that folder is the top of the cloud and nothing above it exists (rclone's `root_folder_id`; read in its source, to be proven on a stand-in or by *Look only* before anything is written). And every delete goes through one function that refuses any path that is not this run's folder, as the kit's guard does today. Only finding that ID and looking for the mark happen before the fix; both only read.
- **Cleaning up, three times over:**
  1. The kit does it as part of checks 9a to 9c, and says so if something is left.
  2. A last job, on a new machine, always runs, also when the checks failed or the run was cancelled. It deletes this run's folder and looks that it is gone.
  3. Each run begins by looking for `github-…` folders of runs that GitHub says are over, and deletes those.
- What is deleted goes to Drime's own trash and leaves it after 30 days (read; about 40 MB per run). The trial never empties Drime's trash.
- **Two runs at once:** GitHub lets one run go and keeps the next one waiting. A third takes the place of the waiting one, not of the running one (read).
- **Cancelled halfway:** GitHub stops the checks within about 10 seconds. The clean-up job still runs. If that is stopped too, the next run cleans up.
- **A test-machine round at the same time** uses the same account and would see the trial's folder; its check 19 could then fail for nothing. So `vm-run.ps1` asks GitHub first whether a trial is running and waits, and the trial stops at its start if it finds a `_retest-…` folder of a round.

## Drime refuses or slows us down: how to tell

Known: Drime sits behind Cloudflare (seen from this PC, 26 Dec), a service that can turn away or test visitors, and GitHub's Windows machines are in Microsoft's data centres (read). Drime's pages say nothing about blocking such addresses. Whether it happens nobody can say before trying. Drime publishes no limit for personal tokens, only that over it the answer is "429", try later (read). From this PC its answers named a limit of 10,000, without a period. A one-folder pass made about 1,000 to 1,300 requests to Drime in mid-December.

**Three ways to ask, each without the next one:** a plain web request to Drime; rclone alone, writing, reading and deleting one small file in the run's folder; then Arborclone. The first two run at the start, at the end, and right after every failed check.

| What we would see | Said in the report | Whose fault |
| --- | --- | --- |
| The plain request gets "403" or a web page in place of an answer, at the start | "Drime turned this machine away. No check was run." | Neither. Not a fault in Arborclone; the trial's answer is no. |
| The plain request gets "401", or "missing the required scope" | "Drime doesn't accept the token" or "the token may not do this" | The token |
| No answer at all | "Drime could not be reached" | The network or Drime |
| "429", or much longer times for plain request and rclone too | "Drime slowed us down", with how often. The kit waits 15, 30 and 60 seconds and stops when it goes on | Drime's limit |
| Fine at the start, turned away later | "Drime stopped answering this machine after check N"; the rest counts as not run | Drime |
| A check fails, and plain request and rclone work right then | "Failed, and Drime was answering": a possible fault | Arborclone or the kit. First repeated in the test machine |

One thing in the kit has to change for this: today, checks left out because a service holds back count as skipped, and the result can still say "passed". The trial needs its own rule: **green only if every expected check ran and passed.** Otherwise "not complete", in words, and red.

One gap to close: Arborclone's count of requests starts again whenever its service restarts, and check 19 restarts it, so the counts are too low. The trial adds them up before each restart.

## What would be built

1. `.github/workflows/drime-trial.yml`: build, checks, clean-up.
2. A script in `scripts/retest/` for GitHub's side: look, connect, clean up; the public report; the privacy check.
3. Small additions to `retest.ps1` (the list of expected checks, counting across restarts) and to `vm-run.ps1` (ask GitHub first). No check is loosened, skipped or removed.
4. New checks in `test-round-helpers.ps1` with stand-ins: turned away, slowed down, wrong account, missing mark, a path outside the run's folder, left-over folders, every planted example, a report that must not go out.
5. A decision in `DECISIONS.md`, the README, and the steps below in `HUMAN_TODO.md`.

It comes as one pull request, with the three commits of 26 Dec. The workflow can only be started once it is on main (read), so the order is: build, your "yes, merge", your steps, *Look only*, a stop to report, then the checks once.

## The owner's steps

**Not yet.** First when the pull request is merged and the agent says so. About 10 minutes. Two things to keep in mind: the token goes from Drime straight into GitHub, never into a chat, a file or an email; and it is the **throwaway** account, not your own.

GitHub and Drime sometimes rename a button. If one isn't there, stop and say what you see (no picture of the token).

### Part 1: a place for the token on GitHub

1. Open https://github.com/seantoler/Arborclone and sign in.
2. Click **Settings**, in the row of tabs at the top of the page, on the right. (Not there? Click the **...** at the end of that row, then **Settings**.)
3. In the list on the left, click **Environments**.
4. Click **New environment**.
5. In the name field, type `drime-trial`. Click **Configure environment**.
6. Find **Deployment branches and tags**. Open its menu and choose **Selected branches and tags**.
7. Click **Add deployment branch or tag rule**.
8. Leave **Ref type** on **Branch**. In the name field, type `main`. Click **Add rule**.
9. The page now lists one rule: `main`. Leave this page open.

### Part 2: the token on Drime

10. Open a **private window** in your browser, so that your own Drime account isn't used by mistake (Edge and Chrome: Ctrl+Shift+N).
11. In it, go to https://app.drime.cloud and sign in with the **throwaway** account.
12. Check that it is the right one: its files show `synclone-throwaway-account.txt` and the folder `_synclone-test`. If not, stop.
13. Open **Settings**, then **Developers**. (Or go to https://app.drime.cloud/account-settings#developers.)
14. Under **API access tokens**, click **Create token**.
15. As its name, type `arborclone-github-trial`.
16. Under **Permissions**, choose **Restricted**. Set **Files** to **Write**, **Folders** to **Write** and **Analytics** to **Read**. Leave everything else on **No Access**.
17. Click **Create**. Drime shows the token once. Copy it, and leave that window open.

### Part 3: the token into GitHub

18. Go back to the GitHub page from step 9.
19. Under **Environment secrets**, click **Add environment secret**.
20. As its name, type `DRIME_TRIAL_TOKEN`.
21. Click into the value field and paste the token (Ctrl+V). No space or empty line after it.
22. Click **Add secret**. GitHub now lists the name, never the value.
23. Close the private window. Copy any other word, so that the token is no longer on the clipboard.
24. Tell the agent "the token is in". It checks, without seeing the token, that the rule and the name are right.

### Part 4: start it

25. On the repository's page, click **Actions**.
26. In the list on the left, click **Drime trial**.
27. On the right, click **Run workflow**. A small box opens.
28. Leave **Branch** on **main**. Choose **Look only**.
29. Click the green **Run workflow** in the box. Tell the agent it is started; it watches and reports.
30. Later, when the agent has reported and you agree: the same again, with **Look and run the checks**.

### When the trial is over, or if the token was ever seen by anyone

31. On Drime (steps 11 and 13), delete `arborclone-github-trial` from the list under **API access tokens**. It stops working at once.
32. On GitHub (steps 1 to 3), click the bin beside `drime-trial`, then **I understand, delete this environment**.

## Sources

Read on 26 Dec 2026. Drime: https://docs.drime.cloud/authentication.md, https://docs.drime.cloud/oauth/scopes.md, https://docs.drime.cloud/oauth/errors-and-limits.md, https://drime.cloud/pricing. GitHub: its pages on managing environments, deployments and environments, GitHub-hosted runners, workflow cancellation, concurrency, secrets and running a workflow by hand (https://docs.github.com/en/actions). rclone: `backend/drime/drime.go` of v1.76.0. Also this repository's settings and the reports of the rounds of 25 and 26 Dec.

# The updater: "Update now"

Asked 30 Dec 2026. The card and its behavior are the owner's (`Feel batch - rules.md`, section 4). This plan says how it works underneath, what can go wrong at each step, and which test shows it. Windows only: there is no published Mac version to update.

## In short

1. The weekly check that exists finds a newer version. The panel shows the card, About shows **Update now**. Nothing else happens without a click.
2. After the click, running uploads and downloads finish and nothing new begins. **Cancel** works until then.
3. The installer we publish on GitHub is downloaded to a new folder in Arborclone's own data, and checked (below).
4. A small helper starts the installer with only its progress window, waits for it, looks at what is there afterward, writes that down and starts Arborclone.
5. Arborclone says "Updated to …" once, or that it didn't work.

## Is the signature enough, or is a separate key needed?

**The signature is enough. No separate key is needed**, on one condition: the updater must not ask only "does Windows accept this signature?" and "is the name right?". Anybody can buy a certificate, and names can be alike. It asks three things of the signature:

- Windows accepts it, revoked certificates included (`WinVerifyTrust`, with the whole chain checked).
- The certificate carries **our identity number**. Microsoft Artifact Signing gives each verified publisher a number of its own, `1.3.6.1.4.1.311.97.852484196.749645911.453060017.867961599`. It is in the certificates of alpha.3 and alpha.4, which are different ones: they last three days each, so a certificate itself can't be remembered, but the number stays.
- The chain ends at **Microsoft's own root** for such certificates (Microsoft Identity Verification Root Certificate Authority 2020). A root that somebody added to this computer can't make a certificate that passes.

The private key is in Microsoft's hardware; neither GitHub nor this repository has it. A second key would help in one case only: somebody takes over the GitHub account and lets our own workflow build and sign a bad version. It would help only if that key were kept off GitHub and every release were signed by hand with it. A key in GitHub's secrets would fall together with the account. For an alpha that is a poor trade. What does help in that case is cheaper and is written in HUMAN_TODO as advice: a required approval on GitHub's `release` environment, and two-factor sign-in.

**If the identity ever changes** (a new validation at Microsoft, or a company instead of a person), the number changes and older versions refuse the new installer. They then say that the update didn't work, and the person installs by hand. To avoid that, a version signed with the old identity has to know the new number first. MAINTAINING says so, and the release workflow checks each signed installer with the updater's own code before it is published.

## The checks, before anything runs

All of them, in this order. The first that fails ends the update, and the download is deleted.

| Check | How |
|---|---|
| From our own GitHub release | GitHub's list is asked again; the release has the wanted version, is no draft, and has a file with exactly the name `Arborclone-<version>-windows-x64-setup.exe` at `https://github.com/seantoler/Arborclone/releases/download/v<version>/`. Redirects only over HTTPS and only to `*.githubusercontent.com`. |
| The checksum | SHA-256 of the file is the one in the published `.sha256` file, and GitHub's own `digest` when the list has one. The size is the listed one; a longer answer is cut off. |
| Windows accepts the signature | `WinVerifyTrust` on the open file. |
| The publisher is ours | Identity number and root, above. |
| It is Arborclone, and that version | The product name and version in the file itself, which the signature covers. The version is exactly the wanted one and newer than the one that runs. So an old installer of ours, which is signed as well, can't be passed off as a new one. |

The file is opened so that nobody can write, rename or delete it, before the first of the last three checks, and stays open until the installer has been started. The helper does the last three checks again itself: what is checked is what runs.

**No switch turns a check off.** Which release list, publisher and root are expected are constants. A build for the test machine has others compiled in (a Cargo feature, `update-stand-in`, that no release uses): it does every check, against a throwaway publisher. The release workflow stops if the feature's mark is in the program.

## The installer

The published one, started with `/P /UPDATE`: only its small progress window.

- **Just for me:** started as it is. No question from Windows.
- **For everyone:** started with administrator rights and `/ALLUSERS`; Windows asks. **No** there: the installer never ran, nothing has been closed or changed, and the card is back at "Update ready".

Which of the two applies comes from the uninstall entry that belongs to the running program's folder. A copy without one (a developer build, a copied folder) gets no Update now.

**Changed in the installer:** today it closes Arborclone and then writes its files one after another over the old ones. Stopped halfway, that leaves a half-written program. From now on it first writes every new file beside the old one (`….update-new`) while Arborclone still runs. Then it closes Arborclone, and swaps the files one by one with a single step of Windows each, `Arborclone.exe` last. The old files stay beside them (`….update-old`) until all are swapped. If a swap is refused, the ones before it are taken back. This also serves people who start the installer themselves. During an update its window closes by itself when it gives up, because the helper waits for it.

| Stopped or failed … | What is there |
|---|---|
| while it writes the new files | the old version, still running |
| after Arborclone was closed, before the swap | the old version; the helper starts it |
| between two swaps (milliseconds) | the helper puts the old files back. For a copy for everyone it has no right to: then the old `Arborclone.exe` runs with a new rclone beside it, and the card doesn't say "Nothing was changed" |
| after `Arborclone.exe` was swapped | the new version |

Settings, sign-ins, records and the folder's registration aren't touched by an update, as before (`/UPDATE`, D-044).

## Who says what happened

The installer closes the service and the app, so neither can wait for it. The helper is a copy of the running `Arborclone.exe` in the update's folder, started with `--finish-update`. Before the installer starts it writes down the versions and the checksums of the program files. Afterward it compares:

- the program is the wanted version: **done**;
- every file is as before: **failed, nothing changed**;
- anything else: **failed**, with other words on the card: "Version … is still in use."

Files that the installer had swapped are put back first, when the old ones are still beside them and are, by their checksums, the ones from before.

If the helper is stopped too (the power fails), the next start of the service finds the written job without an answer and compares the same way.

## Uploads and files

- Running uploads and downloads finish first; no new ones begin meanwhile. This is the same hold as for moving the folder (D-101).
- During the download of the installer everything goes on as usual. Before the installer starts, the hold comes back, and what has begun meanwhile finishes.
- What isn't uploaded yet is a waiting step in the records on disk. It is there after the update, as after every restart.
- While the Arborclone folder is being moved, Update now says so and does nothing.

## The card's states

| State | When |
|---|---|
| ready | a newer version is known, "A new version is available" is on, not put off with × |
| waiting | uploads or downloads finish; Cancel |
| downloading | percentage |
| installing | the helper is at work, or Windows asks |
| done | once after an update; gone when the panel was closed after showing it |
| failed | until × or Try again |

× on "ready" or "failed" puts the card away for a week, or until a newer version. About keeps Update now.

## Tests

No test publishes anything, and none asks the real GitHub.

- **Versions, assets, states, Later, Cancel, uploads first, restarts in the middle:** the service with a stand-in for GitHub on this computer and a stand-in for "check and run the installer". Among them: wrong name, wrong place, draft, wrong checksum, cut-off download, too long a download, silent server, refused question, installer that fails, files changed or not.
- **The signature check itself**, on real files: accepts a program with Microsoft's signature when Microsoft is expected; refuses the same one when we are; refuses an unsigned one, one with a changed byte, one with another root. Our published installers are checked with it by hand and in the release workflow.
- **The card:** the panel's window tests, each state, both themes, and that a click calls exactly one method.
- **In the test machine** (only with 13 GB free): a real update from one test build to a newer one; one that is refused; one stopped halfway.

## Not part of this

- No update by itself, no silent one, no delta downloads.
- No way back to the old version after a finished update.
- No Mac updater.

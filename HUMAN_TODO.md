# Things that need a human

Only what is still to be done, each with exact steps. Items are removed once done; numbers in older notes mean the list as it was then. How to publish a release and the signing setup: `docs/MAINTAINING.md`.

## 1. Get Arborclone's Google OAuth client verified (before public release)

**Not submitted yet, and not before all of these are done (1 Jan 2027):**

- the website and the privacy policy are online on the owner's own domain, and Google Search Console says that the domain is his;
- a version is published that encrypts the sign-ins on the PC and shows a notice before the cloud's sign-in page;
- the video for Google is made with that version, and the reason for full Drive access is written.

**The README, the website and the release notes say "Google hasn't reviewed Arborclone yet" until Google approves it,** also while it is reviewing (the owner, 1 Jan). Only then does that part come out.

The Google Cloud project is named **Arborclone**; its consent screen shows the app name **Arborclone**, with the old home page https://seantoler.github.io/Arborclone/ and the old privacy policy https://seantoler.github.io/Arborclone/privacy.html (set 14 Dec). The client is **Arborclone desktop** (same client ID as before). Builds get it from the repository secrets `ARBORCLONE_GOOGLE_CLIENT_ID` and `ARBORCLONE_GOOGLE_CLIENT_SECRET` (D-030, D-082).

The client has **two secrets, both enabled**: the one from 27 Nov, which the installs of Synclone 0.1.0-alpha.1 and alpha.2 carry, and the one added on 14 Dec, which Arborclone builds carry from alpha.3 on. **Keep the 27 Nov secret enabled**: turning it off would end Google Drive sign-in and token refresh in every alpha.1 and alpha.2 install still in use.

Until Google verifies the app, sign-in shows "Google hasn't verified this app" (Advanced, then "Go to Arborclone (unsafe)"), and the restricted Drive scope caps the app at 100 users in total.

1. In the Google Cloud console (project Arborclone), **Google Auth Platform**, **Branding**: change the home page and the privacy policy to the new addresses, and add the new domain under the authorized domains. Google doesn't accept an address that only sends people on. Check the app name, and add an app logo and a support email. Name, logo and domain can't change during the review.
2. **Verification center**: submit the app for verification, under the name Arborclone. The Drive scope is restricted. Google's security assessment is for data that reaches a server, and Arborclone has none, so it is probably not needed. Google decides.

## 2. Revoke the Drime API token made for the agent

A token was made early in December to measure what Drime's own API reports. Its file on this PC is gone, but only Drime's website can say whether the token still works.

1. On Drime's website, open the account's settings, then the API tokens, and delete that token if it is still listed. Keep the one your own Arborclone uses.
2. If you like, delete the folder `claude-api-probe` from Drime's trash.

## 3. Read each cloud service's logo guidelines

The tray panel shows eleven cloud service logos, bundled with the app. Where each came from and each brand's guidelines page are in `crates/arborclone-app/ui/logos/manifest.json`. Please read each brand's guidelines and say if any logo must be shown differently, or not at all, in an open-source app that names the service a drive connects to:

1. Drime: no published brand guidelines were found (its site is listed). The file is Drime's own 192 px symbol.
2. OneDrive (Microsoft trademarks page), Google Drive (Google brand resource center), Dropbox (dropbox.com/branding), Box (developer.box.com branding guidelines: it asks for its own logo files, unchanged), pCloud (no brand page found; its About page), MEGA (no brand page found; its terms), Proton Drive (proton.me/media/kit), Amazon S3 (AWS trademark guidelines), Backblaze B2 (its brand guidance PDF).
3. Koofr: the bundled file is its 32 px app icon only; its press page (linked from its blog post on the new logo) has larger logos. If you can, download the larger logo from there and tell the agent where it is.
4. Dropbox, Box, pCloud, MEGA and Backblaze come from the open dashboard-icons collection (Apache-2.0); Amazon S3 from gilbarbara/logos (CC0). Where a brand offers its own file, tell the agent and it will swap it in (the weekly logo check then follows the new source).

Nothing is replaced automatically: the weekly check (`Logo check (weekly)` in Actions) opens an issue when a source changes.

## 4. A second Windows account in the test machine

For the one uninstall case never run: one account has its own copy, a copy for everyone is installed as well, and uninstalling either must not touch the other account's Arborclone folder. The password is yours to choose.

1. Tell the agent first, so that no round is running. In the machine, create a standard local account (any name), sign in to it once, then sign out.
2. On this PC, save its credential in a file the way tester's is, in PowerShell: `Get-Credential | Export-Clixml "$env:USERPROFILE\.arborclone-vm-second.xml"`.
3. Tell the agent the account's name and where that file is. It takes the snapshot and runs the check.

## 5. Checks that need something only you have (nothing waits for them)

1. **A USB drive:** item 22 of `docs/MANUAL_CHECKLIST.md`, on a real USB drive. The test machine has none.
2. **Signing in again:** item 60 of `docs/MANUAL_CHECKLIST.md`, with a throwaway account whose access you revoke on the service's security page. It was tested against a stand-in only.
3. **Other accounts,** if you have or want one. For each, connect one folder named `_synclone-test` in the test machine and tell the agent, which runs the kit on it:
   - Koofr, as the first service from "Should work, not tested" (`docs/PROVIDERS.md`);
   - MEGA, which sets file times itself;
   - Nextcloud or ownCloud, before anything of `docs/plans/webdav.md` is built;
   - OneDrive for work or school (D-019).

## 6. Two locks on publishing, for the updater (advice, about 2 minutes)

"Update now" installs what your GitHub account publishes and your signing account signs. No separate key is needed (`docs/plans/updater.md` says why), but these two make it harder for somebody else to publish in your name:

1. https://github.com/settings/security: **Two-factor authentication** is on, best with a passkey or an app, not a text message.
2. Done: runs that sign wait for you. When one waits, open it in **Actions**, then **Review deployments**, tick **release**, **Approve and deploy**. Approve only a run that you or the agent said would come.

## 7. Before each release

1. Run **Windows release** on `main` and give the agent the path of the downloaded installer, for the round on the signed build. That round runs the large files and the desktop checks on both kinds of drives (`-BothModes`); other rounds take turns.
2. Go through `docs/RETEST_MANUAL.md`: part 1 every time, part 2 when the installer or the wizard changed.
3. Tag and publish: `docs/MAINTAINING.md`.

## 8. The token for the Drime trial

**Not yet: only when the agent says that the pull request is merged and the environment `drime-trial` is ready.** About 5 minutes. The agent does the rest (`docs/plans/drime-trial.md`). The token goes from Drime straight into GitHub, never into a chat, a file or an email. If a button isn't there, stop and say what you see, without a picture of the token.

1. Open a **private window** in your browser (Ctrl+Shift+N), so that your own Drime account isn't used by mistake. Go to https://app.drime.cloud/account-settings#developers and sign in with the **throwaway** account.
2. Check that it is the right one: its files show `synclone-throwaway-account.txt` and the folder `_synclone-test`. If not, stop.
3. Under **API access tokens**, click **Create token**. Name: `arborclone-github-trial`.
4. Under **Permissions**, choose **Restricted**. Set **Files** to **Write**, **Folders** to **Write** and **Analytics** to **Read**. Leave everything else on **No Access**.
5. Click **Create** and copy the token. Drime shows it only once.
6. In your usual window, open https://github.com/seantoler/Arborclone/settings/environments and click **drime-trial**.
7. Under **Environment secrets**, click **Add environment secret**. Name: `DRIME_TRIAL_TOKEN`. Paste the token as the value, with no space or empty line after it. Click **Add secret**.
8. Close the private window, and copy any other word, so that the token is no longer on the clipboard.
9. Tell the agent "the token is in". It can see the secret's name, never its value.

When the trial is over, or if anyone has ever seen the token: delete `arborclone-github-trial` on the Drime page of step 1. It stops working at once. The agent can remove the environment on GitHub.

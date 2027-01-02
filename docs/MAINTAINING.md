# Maintaining Arborclone

Steps for whoever publishes Arborclone. What is waiting to be done is in `HUMAN_TODO.md`.

## Tag and publish a release

1. In a terminal in the repository: `git fetch origin`, then `git tag v<version> <commit ID>`, then `git push origin v<version>`. Tag the tested commit by its ID, not "main's head". The tag's run builds and signs the same code again, so the published installer's checksum differs from the tested one; that is expected.
2. GitHub, **Actions**, **Windows release**: a run for the tag starts. Wait for it to finish (15 to 35 minutes). It signs `Arborclone.exe`, `rclone.exe`, the uninstaller and the installer, checks they are all signed and timestamped by one signer, checks the Google client is in the program, and creates a **draft** pre-release with the notes from `.github/release-notes.md`.
3. **Releases**, open the draft. Check: the title and version; the notes are the approved ones; the files are `Arborclone-<version>-windows-x64-setup.exe` and the same name with `.sha256`; **"Set as a pre-release"** is ticked. If `HUMAN_TODO.md` names something the owner tries first for this version, stop here until they say it went well. Then **Publish release**.
4. **Check the installer on the release page**, in PowerShell, in an empty folder:

   ```powershell
   gh release download v<version> -R seantoler/Arborclone
   Get-Content .\Arborclone-<version>-windows-x64-setup.exe.sha256
   (Get-FileHash .\Arborclone-<version>-windows-x64-setup.exe -Algorithm SHA256).Hash.ToLower()
   Get-AuthenticodeSignature .\Arborclone-<version>-windows-x64-setup.exe | Format-List Status, SignerCertificate, TimeStamperCertificate
   ```

   The two hashes must be the same; Status `Valid`, the owner's name as signer, and a timestamp.
5. **Renew the website's download button.** It leads straight to the installer of one version, because GitHub's "latest release" address leaves out pre-releases. In `website/index.html`, change the version in every download link (they are all the same address), in a pull request. Merge it after the release is public: the **Website** run refuses to put a button online that leads nowhere. Then download the installer once from https://arborclone.com.
6. Tell the agent it is published: it checks the public installer, makes a snapshot of the test machine with this release, where later rounds start (now 0.1.0-alpha.5, 31 Dec), and brings the kit's texts up to it (`scripts/retest/README.md`, "Where rounds start", and the help in `vm-run.ps1`).

## The website

The files of https://arborclone.com are in `website/`: three pages, one style sheet, three small scripts, pictures and fonts. There is no build step. After a merge, the **Website** run checks them and puts only that folder online, on GitHub Pages. To look at a change first: `python -m http.server -d website`, then open http://localhost:8000. The addresses without `.html` work only online.

The addresses `/help` and `/privacy` must stay as they are: the README and Google's settings lead there, and the app will too. When the privacy policy changes, change its date too.

## Code signing with Microsoft Artifact Signing

Set up and in use; kept here in case it has to be set up again. The release workflow signs when these exist (D-039); without them it builds unsigned and says so. It signs `Arborclone.exe`, `rclone.exe`, the uninstaller and the installer, timestamped by Microsoft. GitHub signs in to Azure with OIDC (a federated credential), so there is **no client secret** to create or store. Do these in order.

**In the Azure portal**

1. **Artifact Signing account**: once identity validation for the individual is **Completed**, open the account. Write down:
   - its **name** (for example `synclone-signing`);
   - its **Account URI** on the Overview page (the endpoint for its region, for example `https://eus.codesigning.azure.net/`).
2. **Certificate profile:** in the account, **Objects**, then **Certificate profiles**, then **Create**, then **Public Trust**. Choose the completed identity validation and give it a name (for example `synclone-public`). Write the name down.
3. **App registration** (what GitHub signs in as): **Microsoft Entra ID**, then **App registrations**, then **New registration**. Name it `arborclone-github-signing` (named `synclone-github-signing` until 14 Dec; same client ID), choose "Accounts in this organizational directory only" and leave the redirect URI empty, then **Register**. On its Overview page write down the **Application (client) ID** and the **Directory (tenant) ID**. Do not create a client secret.
4. **Federated credential:** in that app registration, **Certificates & secrets**, then **Federated credentials**, then **Add credential**.
   - Scenario: **GitHub Actions deploying Azure resources**.
   - Organization `seantoler`, repository `Arborclone`.
   - Entity type: **Environment**, name `release` (exactly; the workflow runs signing in that environment).
   - Credential name: `github-release`. **Add**. The subject must use GitHub's ID format, with the numeric owner and repository IDs: `repo:seantoler@24786854/Arborclone@1474765023:environment:release`. The older form `repo:seantoler/Arborclone:environment:release` does not match the token GitHub sends for this repository, and the Azure sign-in fails.
5. **Signing permission:** open the Artifact Signing account again, then **Access control (IAM)**, then **Add**, then **Add role assignment**.
   - Role: **Artifact Signing Certificate Profile Signer** (older portals call it "Trusted Signing Certificate Profile Signer").
   - **Members**: "User, group, or service principal", then **Select members**, then search for `arborclone-github-signing`. **Review + assign**.
6. **Subscription ID:** **Subscriptions**, then the subscription the Artifact Signing account is in. Write down its **Subscription ID**.

**In GitHub** (https://github.com/seantoler/Arborclone/settings)

7. **Environments**, then **New environment**, named `release`. Recommended: under **Deployment branches and tags**, choose "Selected branches and tags" and add the branch `main` and the tag pattern `v*`, so only those can sign.
8. **Secrets and variables**, then **Actions**, then the **Variables** tab (not Secrets). Add each with **New repository variable**:
   - `AZURE_CLIENT_ID`: the Application (client) ID from step 3;
   - `AZURE_TENANT_ID`: the Directory (tenant) ID from step 3;
   - `AZURE_SUBSCRIPTION_ID`: from step 6;
   - `ARTIFACT_SIGNING_ENDPOINT`: the Account URI from step 1;
   - `ARTIFACT_SIGNING_PROFILE`: the certificate profile name from step 2;
   - `ARTIFACT_SIGNING_ACCOUNT`: the account name from step 1. Add it **last**: it switches signing on.
9. **Check:** **Actions**, then **Windows release**, then **Run workflow** on `main`. The run's summary says "Signed with Artifact Signing." Download the installer, then in PowerShell: `Get-AuthenticodeSignature .\Arborclone-<version>-windows-x64-setup.exe | Format-List Status, SignerCertificate, TimeStamperCertificate`. Status must be `Valid`, with your name and a timestamp. If the signing step fails with 403, the role in step 5 is missing, or the endpoint in step 8 is for another region.

**The publisher's number (D-137).** "Update now" accepts an installer only with the number that Microsoft gave the verified publisher, `1.3.6.1.4.1.311.97.852484196.749645911.453060017.867961599` (`IDENTITY` in `crates/arborclone-daemon/src/update.rs`), and Microsoft's root for such certificates. A new certificate profile or a renewed certificate keeps the number. A new identity validation, or a company in place of the person, may get another one. The release workflow then stops at "The copies out there will take this installer as an update". In that case, first publish a version signed with the old identity that accepts both numbers, and only then sign with the new one. Copies older than that version say that the update didn't work, and have to be updated by hand.

Pull requests never sign: they run in a separate environment, `pull-request`, which GitHub creates by itself the first time; leave it without settings.

## A test registration that stays in the registry

Tests register folders with Windows under accounts named `test-...` and remove them when they end, also when they fail; each run sweeps what a crashed one left. One case stays: a registered folder deleted before it was unregistered leaves a record Windows no longer lists, which only an administrator can remove. In an **administrator** PowerShell:

```powershell
Get-ChildItem 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\SyncRootManager' |
  Where-Object { $_.PSChildName -like 'Synclone!*!test-*' } |
  Remove-Item -Recurse
```

Only accounts that start with `test-` are touched. An installed Arborclone uses the account `default`. "Synclone" is the ID Arborclone still registers under (D-078).

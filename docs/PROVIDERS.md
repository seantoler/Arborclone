# Which clouds work with Arborclone

Google Drive, OneDrive (personal accounts) and Drime are tested. Many others can be connected but haven't been tested, and a few don't suit this kind of app. This page says where each one stands, and why.

**If you try one that isn't tested, start with a test folder and keep other copies of your files.**

- [Clouds tested so far](#clouds-tested-so-far)
- [Should work, but not tested yet](#should-work-but-not-tested-yet)
- [Needs care](#needs-care)
- [Not suitable](#not-suitable)

Arborclone reaches every cloud through rclone, so it can connect almost anything rclone can. But a folder that stays in sync needs more from a cloud than copying files does. Arborclone has to tell a changed file from an unchanged one without downloading it, follow renames, and never mistake the cloud's own housekeeping for a change of yours. For clouds that aren't tested, this page relies on what rclone's own tests measured, and on reasoning.

[Every storage type of rclone](PROVIDER_AUDIT.md) has the full table, one row for each, with where each fact comes from.

## How Arborclone tells that a file changed

Arborclone decides this for each cloud drive when you connect it, from what the cloud reports. The drive's page in **Settings**, **Cloud storage** shows it under **How changes are found**.

1. **By content.** The cloud reports a checksum of each file. This is the best way: a change is never missed and never imagined.
2. **By size and modified time.** There is no checksum, but the cloud keeps the time a file is given. This is reliable in practice. The one thing it can't see is a file replaced by another of exactly the same size and time.
3. **By size, and by reading the file back when its time changes.** There is no checksum, and the cloud sets file times itself, so a new time may mean a change or nothing at all. Arborclone then reads the cloud's copy and compares it with what it last synced. This is safe, but it uses more data: expect a whole download whenever the cloud gives a file a new time. Drime is of this kind, with one advantage: Arborclone can ask it which content a file holds, so nothing is read back.

## Clouds tested so far

Before each release, these are tested on Windows 11 with real accounts made only for testing.

| Cloud | How changes are found | Good to know |
| --- | --- | --- |
| **Google Drive** | By content | Google Docs, Sheets and Slides are not ordinary files. |
| **OneDrive** (personal accounts) | By content | Work and school accounts aren't tested. They are compared by size and time, because SharePoint changes Office files after they upload. |
| **Drime** | By size, and by asking Drime which content a file holds | |

## Should work, but not tested yet

These have what a folder in sync needs: a checksum or kept file times, and renames that the cloud does itself. None of them has been tried with Arborclone.

By content: **Box**, **Dropbox**, **pCloud**, **Koofr** (and Digi Storage), **HiDrive**, **Yandex Disk**, **Mail.ru Cloud**, **OpenDrive**, **Filen**, **Files.com**, **kDrive**, **Pixeldrain**, **Dosya**, **PikPak**, **Huawei Drive**.

**Jottacloud** would belong here too, but its sign-in doesn't work in Arborclone yet.

By size and modified time: **SFTP**, **FTP**, **SMB** (a NAS or a Windows share), **Azure Files**, **HDFS**, **Quatrix**.

Good to know:

- Arborclone finds changes made elsewhere by looking: every few minutes, and sooner in a folder you open. Some clouds can announce changes (Box, Dropbox, pCloud, Pixeldrain, Huawei Drive, OneDrive and Google Drive). Arborclone doesn't use that yet.
- SFTP, FTP and SMB servers differ, so Arborclone asks each one when you connect it. An FTP server that can't keep file times is handled the third way above.
- PikPak and kDrive report no checksum for some files. Those files are compared the next way down.

## Needs care

You can connect these, but something about them doesn't fit a folder in sync well. Read the reason before you trust one with files that matter.

| Clouds | Why |
| --- | --- |
| **MEGA**, **Seafile**, **Zoho WorkDrive**, **SugarSync**, **premiumize.me**, **Internxt**, **FileLu**, **Shade** | There is no checksum, and the cloud sets file times itself. Changes are found the third way, by reading files back when in doubt. This is safe, but it can use a lot of data. |
| **MEGA**, **1Fichier**, **Gofile**, **put.io**, **Uloz.to** (and Google Drive) | They allow two files with the same name in one folder, and a folder on a PC doesn't. Arborclone shows one of them. |
| **Amazon S3 and services like it** (Wasabi, Cloudflare R2, MinIO and others), **Backblaze B2**, **Azure Blob Storage**, **Google Cloud Storage**, **OpenStack Swift**, **Oracle Object Storage**, **Storj**, **QingStor** | This kind of storage has no real folders and no rename. An empty folder isn't kept, and renaming a file or folder means copying everything in it and deleting the old copies. Fine for archives that seldom change, but slow and costly for a working folder with large files. |
| **WebDAV** (Nextcloud, ownCloud, and any other WebDAV server) | It depends entirely on the server, and on telling Arborclone which kind it is. See [the WebDAV plan](plans/webdav.md). |
| **Proton Drive**, **File Fabric**, **Citrix ShareFile** | rclone calls its own support for these experimental, or has no test account for them. When you sign in to ShareFile, your browser also passes through a page of the rclone project, `oauth.rclone.org`, which leads back to your PC. |
| **Internxt** | It can't rename a file for Arborclone. Renaming one here uploads it under the new name and deletes the old one. |

**iCloud Drive** can't be added yet. Signing in needs a code from an Apple device, and runs out.

## Not suitable

rclone can reach these, but they aren't a place for a folder you work in: **Google Photos** (a photo library: files are converted and can't be changed in place), **Internet Archive**, **Cloudinary** and **ImageKit** (publishing and image delivery), **HTTP** and **DOI** (read-only), **Linkbox**, **Sia**, **Akamai NetStorage**, and rclone's own **memory** and **local** types.

## Storage that wraps other storage

rclone can put one kind of storage on top of another: **crypt** (encrypts another one), **alias** (a short name for a folder), **union** and **combine** (several shown as one), **chunker**, **compress**, **hasher**. Arborclone connects these if they are already set up in your own rclone, and asks rclone what the combination can do. What Arborclone knows about the cloud underneath doesn't count there. An encrypted Drime, for instance, is handled the third way, by reading back when in doubt, not by asking Drime.

## Where Arborclone could help most

Some clouds have no app of their own that shows files in File Explorer without downloading them. Those are the ones Arborclone could help most. [A list of them](plans/missing-sync-clients.md) says what each one needs.

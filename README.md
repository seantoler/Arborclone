<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/header-dark.svg">
    <img src="docs/images/header-light.svg" width="460" alt="Arborclone">
  </picture>
</h1>

<p align="center">
  <strong>Every cloud drive, rooted in one folder on your PC.</strong><br>
  Arborclone keeps your files in sync and downloads only what you open.
</p>

<p align="center">
  <a href="https://arborclone.com/">Website</a> ·
  <a href="https://github.com/seantoler/Arborclone/releases">Download</a> ·
  <a href="https://arborclone.com/help">Help</a> ·
  <a href="https://arborclone.com/privacy">Privacy</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/arborclone-dark.png">
    <img src="docs/images/arborclone-light.png" width="880" alt="A File Explorer window with three cloud drives in the Arborclone folder, and Arborclone's panel in front of it. The file names are made up.">
  </picture>
</p>

**Early test version, for Windows only.** Try it with one folder first, and back up files that matter. A Mac version comes later.

## Install

1. Download the newest installer from the [Releases page](https://github.com/seantoler/Arborclone/releases). You need Windows 11. Windows 10 (version 22H2) should work too, but hasn't been tested.
2. Windows may say "Windows protected your PC". Click **More info**, check that the publisher says **Sean Toler**, then click **Run anyway**.
3. Choose where your Arborclone folder should be, then pick a cloud and sign in.
4. Choose **Just one folder** and pick a test folder.

Google Drive shows a warning when you sign in, because Google hasn't reviewed Arborclone yet. Until it has, only 100 people in total can connect Google Drive. [Help shows what to click.](https://arborclone.com/help#google)

Coming from Synclone, Arborclone's old name, or from an older version? [Read this first.](docs/UPGRADING.md)

## What it does

Each cloud becomes a folder in File Explorer. Files take up almost no space until you open them, and your changes upload by themselves.

<table>
  <tr>
    <td width="50%" valign="top">
      <h3>One search for everything</h3>
      <p>Find a file by name in all your clouds at once, even if it isn't on your PC.</p>
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/images/search-dark.png">
        <img src="docs/images/search-light.png" width="400" alt="Arborclone's panel, with search results from OneDrive, Google Drive and Drime.">
      </picture>
    </td>
    <td width="50%" valign="top">
      <h3>More than one account</h3>
      <p>Connect two Google Drives, or as many as you have. Each gets its own folder.</p>
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/images/accounts-dark.png">
        <img src="docs/images/accounts-light.png" width="400" alt="Arborclone's panel, with two Google Drives, two OneDrives and a Drime.">
      </picture>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3>Just the folder you need</h3>
      <p>Connect a whole cloud, or only one folder of it. Arborclone leaves the rest alone.</p>
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/images/one-folder-dark.png">
        <img src="docs/images/one-folder-light.png" width="400" alt="The step where you choose between the whole cloud and just one folder.">
      </picture>
    </td>
    <td width="50%" valign="top">
      <h3>Room for second thoughts</h3>
      <p>Deleted files stay in your cloud until you empty Arborclone's Trash.</p>
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/images/trash-dark.png">
        <img src="docs/images/trash-light.png" width="400" alt="The Trash in Arborclone's panel, with three deleted files that can be restored.">
      </picture>
    </td>
  </tr>
</table>

It also keeps both versions when a file was changed in two places. There is no server, no account and no tracking.

The finer points, from install folders to sync rules, are in [Arborclone in detail](docs/DETAILS.md).

## Clouds tested so far

Google Drive, OneDrive (personal accounts) and Drime are tested. Dropbox, Box, pCloud, Koofr and others should work, but haven't been tested yet. [See the full list.](docs/PROVIDERS.md)

## Troubleshooting and feedback

[Help](https://arborclone.com/help) answers most questions, from installing to uninstalling. If Windows says "The cloud file provider is not running", or the uninstaller couldn't release a folder, see [Troubleshooting](docs/DETAILS.md#troubleshooting).

Found a problem or have an idea? [Open an issue.](https://github.com/seantoler/Arborclone/issues) [What to include](docs/DETAILS.md#reporting-a-problem) says what helps.

## How it is built

I wanted a lovely, modern app that connects to all my clouds, well known or not, and doesn't use any confusing technical jargon. I made it for myself, then realized I could share it.

I decide what Arborclone does and how it looks, and I test each release on my own PC. The code is written with Claude, an AI made by Anthropic. Automatic tests run with every change, and before each release the app is tested with a real account for each tested cloud, made only for testing. [More about how it is tested.](https://arborclone.com/help#built)

Sean Toler

## For developers

Arborclone is written in Rust, with [rclone](https://rclone.org) for the clouds and [Tauri](https://tauri.app) for its windows. On Windows, the folders are native cloud folders (the Cloud Files API).

- [Building, testing and the command line](docs/BUILDING.md)
- [What changed in each version](CHANGELOG.md)
- [All documents](docs/README.md), with the plan, the design and every decision

## Credits and license

Arborclone is built on rclone and is not affiliated with or endorsed by the rclone project. It also builds on ideas and designs from [OpenCfDrive](https://github.com/dkgs2000/OpenCfDrive) by dkgs2000. Arborclone is not affiliated with odrive. [Third-party notices](THIRD-PARTY-NOTICES.md) has the details.

Free to use under the [Apache 2.0](LICENSE-APACHE) or [MIT](LICENSE-MIT) license, whichever you prefer.

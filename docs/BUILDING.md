# Building Arborclone

For developers. The user-facing pages are the [README](../README.md) and [Arborclone in detail](DETAILS.md).

## What you need

- Rust, stable
- `bash`, `curl` and `unzip`

```bash
scripts/fetch-rclone
cargo build --workspace
cargo test --workspace
```

`scripts/fetch-rclone` downloads the pinned rclone release from GitHub and checks its SHA-256 against `scripts/rclone-checksums.txt`.

Before you push, run these too, as the automatic checks do:

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
```

## A build of your own beside an installed Arborclone

A build of your own keeps away from an installed Arborclone. It stops with an error until it has names of its own, so set these first:

| Variable | What it names |
| --- | --- |
| `ARBORCLONE_SOCKET` | How the parts talk to each other. On Windows a pipe, for example `\\.\pipe\arborclone-dev` |
| `ARBORCLONE_STATE_DIR` | The folder for settings and sync history |
| `ARBORCLONE_ROOT` | The Arborclone folder. This one isn't checked, so don't forget it |
| `ARBORCLONE_SYNC_ROOT_ACCOUNT` | Windows only: any name but `default` |

**rclone settings.** Arborclone's rclone runs on a settings file of its own, `rclone.conf` in the state folder. `ARBORCLONE_RCLONE_CONFIG` names another one, for tests. `RCLONE_CONFIG` names the person's own file, which is only read, for **Cloud drives from your own rclone setup** (D-090). A developer build reads no person's file unless `RCLONE_CONFIG` is set.

**Google Drive.** Arborclone's own Google client is in the published builds only. Your build uses rclone's shared client, and needs nothing from you (D-030).

## The command-line tool

`arborclonectl` runs the main operations from the command line: connecting clouds, downloading, freeing space, the Trash, and files changed in two places. `arborclonectl --help` lists it all. Write paths as they appear in the Arborclone folder: `"<cloud drive>/<path>"`.

```bash
arborclonectl daemon
arborclonectl drive add drive --name "Google Drive"
arborclonectl download "Google Drive/Audiobooks"
arborclonectl trash list
```

The first command starts the background service and keeps running, so use a second terminal for the others.

## The app (Windows)

`Arborclone.exe` (crate `arborclone-app`) is the app in the tray area: the panel, Settings, and the steps for adding a cloud. It starts the background service itself (`Arborclone --service`) and stops it when you quit.

```bash
cargo build -p arborclone-app
```

**Testing its windows.** These tests need `tauri-driver` and `msedgedriver`. `scripts/webdriver-setup.ps1` puts both in `target/tools`. Then, in `bash`:

```bash
ARBORCLONE_WEBDRIVER=1 cargo test -p arborclone-app --test webdriver -- --include-ignored
```

Tests that need a switch like this one count as "ignored" without `--include-ignored`. `scripts/test-totals.py` says how many tests passed, failed and were skipped.

**The installer.** [The test kit's page](../scripts/retest/README.md#the-test-machine) has the commands. Installers made for everyone are built and signed on GitHub: see [Maintaining Arborclone](MAINTAINING.md).

## On each system

- **Windows:** the Arborclone folder is a native cloud folder in File Explorer (the Cloud Files API). Files that are only in the cloud show a cloud icon, and opening one downloads it.
- **Linux:** for development and tests only. The folders are ordinary ones, and a file that isn't downloaded is an empty `*.sclstub` file.
- **macOS:** comes later, with Apple's File Provider. For now it builds and runs the tests.

## How it fits together

| Crate | What it does |
| --- | --- |
| `arborclone-core` | The sync engine and its database |
| `arborclone-rclone` | Starts rclone and talks to it |
| `arborclone-daemon` | The background service |
| `arborclone-app` | The app in the tray area, and the installer |
| `arborclone-cli` | `arborclonectl` |
| `arborclone-provider-windows`, `-macos`, `-stub` | The folders on each system. The stub is the plain layout for Linux and tests |
| `arborclone-name` | The product's name, in one place |
| `arborclone-testdir` | Folders for tests |

The reasons behind it are in [PLAN.md](../PLAN.md) and [DECISIONS.md](../DECISIONS.md).

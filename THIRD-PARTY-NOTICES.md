# Third-party notices

## rclone

Arborclone bundles and runs [rclone](https://rclone.org) (pinned version in `scripts/rclone-version.txt`). rclone is distributed under the MIT license; its full notice is in [`licenses/rclone-COPYING.txt`](licenses/rclone-COPYING.txt) and must ship with every package that includes the rclone binary.

Arborclone is built on rclone and is not affiliated with or endorsed by the rclone project.

## Every other library

The libraries built into Arborclone and into its copy of rclone are listed with their versions and license texts in the app (Settings, About, Licenses and credits, All other open-source libraries) and in `THIRD-PARTY-LICENSES.txt` next to the program. The list is made by `scripts/third-party-licenses.py`.

A few are under the MPL-2.0, and one in rclone (`github.com/cloudsoda/sddl`) is under the LGPL-3.0. All are used unchanged. The list links to the source of each, and rclone itself is the project's own published build, whose complete source is at <https://github.com/rclone/rclone> under the version in `scripts/rclone-version.txt`.

## Tauri

The app's windows and tray icon are built with [Tauri](https://tauri.app), under the MIT license or the Apache License 2.0 (full texts in [`licenses/Tauri-LICENSE-MIT.txt`](licenses/Tauri-LICENSE-MIT.txt) and [`licenses/Tauri-LICENSE-APACHE-2.0.txt`](licenses/Tauri-LICENSE-APACHE-2.0.txt)).

## OpenCfDrive

Parts of Arborclone's rclone integration are adapted from [OpenCfDrive](https://github.com/dkgs2000/OpenCfDrive) by dkgs2000, under the MIT license (full text in [`licenses/OpenCfDrive-LICENSE.txt`](licenses/OpenCfDrive-LICENSE.txt)). Adapted designs are listed in `DECISIONS.md` (D-006) and marked in source comments:

- `crates/arborclone-rclone/src/daemon.rs`: rclone rcd supervision (random port and per-launch login passed through the environment, restart with growing delays).
- `crates/arborclone-rclone/src/api.rs`, `types.rs`: fs/remote splitting rules, listing options and the remote-capabilities logic (`FsInfo::preferred_hash`, time tolerance).
- `crates/arborclone-core`: the version comparison rules (size, then remote hash, then time within the remote's precision) and conflict-copy name truncation.

Copyright (c) 2026 dkgs2000

Nimbus and Cascade were studied for design ideas only. None of their code is used.

## Fonts: Figtree and Besley

The app comes with two typefaces, both under the SIL Open Font License, Version 1.1:

- [Figtree](https://github.com/erikdkennedy/figtree) (Regular, Medium, SemiBold, Bold), Copyright 2022 The Figtree Project Authors. License: [`licenses/Figtree-OFL.txt`](licenses/Figtree-OFL.txt).
- [Besley](https://github.com/indestructible-type/Besley) (SemiBold), Copyright 2020 The Besley Project Authors. License: [`licenses/Besley-OFL.txt`](licenses/Besley-OFL.txt).

The font files are in `crates/arborclone-app/ui/fonts/`, unchanged.

## Cloud service logos

The logos in `crates/arborclone-app/ui/logos/` are trademarks of their owners (Drime, Microsoft, Google, Dropbox, Box, pCloud, MEGA, Proton, Koofr, Amazon Web Services, Backblaze). They are shown only to name the cloud service a drive connects to; they are not covered by Arborclone's license, and their use does not mean that any of these companies endorses Arborclone. Where each file came from and each brand's guidelines are listed in `crates/arborclone-app/ui/logos/manifest.json`. Some files come from open icon collections: [dashboard-icons](https://github.com/homarr-labs/dashboard-icons) (Apache-2.0) and [gilbarbara/logos](https://github.com/gilbarbara/logos) (CC0-1.0).

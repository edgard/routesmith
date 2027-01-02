<p align="center"><img src="docs/screenshots/icon.png" width="88" height="88" alt=""></p>

# Routesmith

Organize your planned Komoot rides on macOS, Windows or Linux. Compare tracks
and elevation profiles, group rides into folders, and review changes to
titles, descriptions and stops before saving them to Komoot.

![Routesmith library showing sample rides](docs/screenshots/library.png)

## Download

Get the [latest release](https://github.com/edgard/routesmith/releases/latest).
Download the file for your platform together with `SHA256SUMS` and
`SHA256SUMS.sigstore.json`. [Verify the download](docs/release.md#verify-a-download)
before opening it.

| Platform | File |
| --- | --- |
| macOS 26 or later, Apple silicon | `Routesmith_<version>_arm64.zip` |
| Windows x64 | `Routesmith_<version>_x64-setup.exe` |
| Ubuntu 24.04 amd64 | `Routesmith_<version>_amd64.deb` |

Mac builds use ad hoc signatures. See [first launch on macOS](docs/release.md#install-on-mac)
or [installation on Windows and Ubuntu](docs/release.md#install-on-windows-or-ubuntu).

## Quick start

1. Choose **Connect Komoot**. The first refresh reads your planned rides without changing them.
2. Choose **Open library**. Search for a ride or select several to compare.
3. Choose **Update → Review before applying** and [select the edits to save](docs/screenshots/update.png).
   **History** can restore eligible edits. Deleting a duplicate is permanent.

Map backgrounds send the visible area to OpenStreetMap. Turn them off during
setup or on the map. See the [user guide](docs/guide.md) for
[optional services and privacy](docs/guide.md#services-privacy-and-cost).

Back up your profile before replacing an installation. Komoot holds your
routes, while folders and recovery history live on your computer.
See [profile recovery](docs/recovery.md).

## Build and test

Install the [development tools](docs/development.md), then run these commands
from the repository root.

```sh
task setup
task check
task test
```

Use `task preview` to explore sample rides offline without an account.
**`task run` opens your real profile.** Use sample data when sharing screenshots.

[Contributing](https://github.com/edgard/.github/blob/master/CONTRIBUTING.md) · [Native checks](docs/verification.md) · [Security](https://github.com/edgard/.github/blob/master/SECURITY.md) · [Report a vulnerability privately](https://github.com/edgard/routesmith/security/advisories/new) · [MIT license](LICENSE) · [Asset notices](crates/desktop/assets/README.md)

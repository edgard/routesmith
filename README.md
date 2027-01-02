<p align="center"><img src="docs/screenshots/icon.png" width="88" height="88" alt=""></p>

# Routesmith

A native desktop library for planned Komoot rides. Search and organize routes, compare tracks and elevation profiles, and review updates before saving them to Komoot.

## Quick start

1. Open Routesmith and choose **Connect Komoot**. Sign in with your Komoot email and password. The first refresh reads your planned rides without editing them.
2. Choose any optional services or go straight to **Open library**. AI helps name rides. Map headers and expanded maps use OpenStreetMap by default, sharing the visible area. You can turn it off here or on the map.
3. Select a ride and choose **Update → Review before applying**. Inspect the proposed changes before saving. Use **History** to restore eligible edits.

Building from source? See [Build and test](#build-and-test). Try the offline Preview with `task preview` to explore sample rides without an account.

[User guide](docs/guide.md) · [Recovery](docs/recovery.md) · [Contributing](https://github.com/edgard/.github/blob/master/CONTRIBUTING.md) · [Security](https://github.com/edgard/.github/blob/master/SECURITY.md) · [Native verification](docs/verification.md)

![Routesmith Library with the offline sample rides](docs/screenshots/library.png)

## Download

[Latest stable download and release notes](https://github.com/edgard/routesmith/releases/latest)

Choose the installer for your computer and download both checksum files from the same release. `<version>` is the release number without the leading `v`. [Verify the download and install](docs/release.md#verify-a-download) before opening the app.

| Platform | File |
| --- | --- |
| macOS 26 or later, Apple silicon | `Routesmith_<version>_arm64.zip` |
| Windows x64 | `Routesmith_<version>_x64-setup.exe` |
| Ubuntu 24.04 amd64 | `Routesmith_<version>_amd64.deb` |

New Mac releases require Apple silicon. For older packages, check the platform list in the corresponding release notes. Mac builds use ad hoc signatures and may require [first-open approval](docs/release.md#install-on-mac).

## How it works

- Start in the Library. Add folders and tags with **+**, save a search as a smart folder, or archive routes to exclude them from updates.
- Select one route or all matching routes and choose **Update**. The app checks Komoot first. Choose **Review before applying** or **Apply automatically** for that selection.
- Inspect verified edits and restore eligible fields in **History**. Permanent duplicate removal has its own confirmation.
- Settings save automatically. Daily sync starts off and uses a separate Rust worker. Scheduled deletion requires independent permission.

![Checking the selected routes and edit categories](docs/screenshots/update.png)

## Build and test

On an Apple silicon Mac with [Task](https://taskfile.dev/installation/), Rust, Xcode and Metal tools installed, run the following from the repository root.

```sh
task setup
task check
task test
task run
```

**The default app opens the real desktop profile.** Use `task preview` to try the same interface with disposable sample data. See the [build guide](docs/development.md) for native packaging, OS dependencies and automated checks.

For desktop changes, include the OS and architecture you tested. Use the offline sample for screenshots and reproduction steps.

## Privacy and recovery

[Report a vulnerability privately](https://github.com/edgard/routesmith/security/advisories/new).
Use the offline Preview with sample rides when possible. Remove account
details, tokens, private profile data and precise locations. Check screenshots
and route files for identifying landmarks or coordinates.

Komoot owns the planned tracks. Downloads are a cache. Local organization and the recovery journal belong to your profile. Credentials use OS secure storage. Read [Services, privacy and cost](docs/guide.md#services-privacy-and-cost) before enabling providers and [Recovery](docs/recovery.md) before replacing the app or deleting local data.

[MIT license](LICENSE) · [Asset notices](crates/desktop/assets/README.md)

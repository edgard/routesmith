<p align="center"><img src="docs/screenshots/icon.png" width="88" height="88" alt=""></p>

# Routesmith

A native desktop library for planned Komoot rides. Search and organize routes, compare tracks and elevation profiles, and review updates before saving them to Komoot.

## Quick start

1. Open Routesmith and choose **Connect Komoot**. Sign in with your Komoot email and password. The first refresh reads your planned rides without editing them.
2. Choose any optional services or go straight to **Open library**. AI helps name rides. Map headers and expanded maps use OpenStreetMap by default, sharing the visible area. You can turn it off here or on the map.
3. Select a ride and choose **Update → Review before applying**. Inspect the proposed changes before saving. Use **History** to restore eligible edits.

Building from source? See [Build and test](#build-and-test). Try the offline Preview with `make preview` to explore sample rides without an account.

[User guide](docs/guide.md) · [Recovery](docs/recovery.md) · [Contributing](CONTRIBUTING.md) · [Native verification](docs/verification.md)

![Routesmith Library with the offline sample rides](docs/screenshots/library.png)

## Download

The [GPUI Kit desktop 1.1.0-rc.1](docs/releases/v1.1.0-rc.1.md) is an internal candidate for Apple silicon Macs running macOS 14 or later. [Published releases](https://github.com/edgard/routesmith/releases) have their own release notes. The native candidate has not been published. Mac builds use ad hoc signatures. See [download verification and first launch](docs/release.md#install-on-mac). Intel Mac, Windows and Linux builds are best-effort CI targets.

## How it works

- Start in the Library. Add folders and tags with **+**, save a search as a smart folder, or archive routes to exclude them from updates.
- Select one route or all matching routes and choose **Update**. The app checks Komoot first. Choose **Review before applying** or **Apply automatically** for that selection.
- Inspect verified edits and restore eligible fields in **History**. Permanent duplicate removal has its own confirmation.
- Settings save automatically. Daily sync starts off and uses a separate Rust worker. Scheduled deletion requires independent permission.

![Checking the selected routes and edit categories](docs/screenshots/update.png)

## Build and test

On an Apple silicon Mac with Rust, Xcode and Metal tools installed, run the following from the repository root.

```sh
make setup
make test
make run
```

**The default app opens the real desktop profile.** Use `make preview` to try the same interface with disposable sample data. See the [build guide](CONTRIBUTING.md) for native packaging, OS dependencies and automated checks.

## Privacy and recovery

Komoot owns the planned tracks. Downloads are a cache. Local organization and the recovery journal belong to your profile. Credentials use OS secure storage. Read [Services, privacy and cost](docs/guide.md#services-privacy-and-cost) before enabling providers and [Recovery](docs/recovery.md) before replacing the app or deleting local data.

[MIT license](LICENSE) · [Asset notices](crates/desktop/assets/README.md)

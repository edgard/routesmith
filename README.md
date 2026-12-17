<p align="center">
  <img src="src-tauri/icons/128x128.png" width="88" height="88" alt="">
</p>
<h1 align="center">Routesmith</h1>
<p align="center"><strong>A desktop library for your planned Komoot rides.</strong><br>
Find a route, compare the climbs and organize your collection on macOS, Windows and Linux.</p>

<p align="center">
  <a href="#download">Download</a> ·
  <a href="docs/guide.md">User guide</a> ·
  <a href="docs/releases/v1.0.0.md">What’s new</a> ·
  <a href="CONTRIBUTING.md">Contribute</a>
</p>

<p align="center">
  <a href="https://github.com/edgard/routesmith/actions/workflows/check.yml"><img alt="Desktop checks" src="https://github.com/edgard/routesmith/actions/workflows/check.yml/badge.svg?branch=master"></a>
  <a href="https://github.com/edgard/routesmith/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/edgard/routesmith?color=0b594b"></a>
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-0b594b"></a>
</p>

[![Routesmith Library with planned rides, folder counts, tags, distances and elevation profiles](docs/screenshots/library.png)](docs/screenshots/library.png)

## Download

| Platform | Installer | Getting started |
| --- | --- | --- |
| macOS 14+ · Apple silicon and Intel | [Universal DMG](https://github.com/edgard/routesmith/releases/download/v1.0.0/Routesmith_1.0.0_universal.dmg) | Drag Routesmith into Applications and open it there. |
| Windows 11 · x64 | [Windows setup](https://github.com/edgard/routesmith/releases/download/v1.0.0/Routesmith_1.0.0_x64-setup.exe) | Install for your user. Setup can download WebView2 if needed. |
| Ubuntu 24.04 · x86-64 | [Debian package](https://github.com/edgard/routesmith/releases/download/v1.0.0/Routesmith_1.0.0_amd64.deb) | Open the package in your software installer. Use a graphical session with Secret Service. |

[All releases](https://github.com/edgard/routesmith/releases) · [Verify your download](docs/release.md#verify-a-download) · [Platform test coverage](docs/verification.md)

The checksum manifest has a Sigstore signature. The installers lack platform code signing and macOS notarization. If your system blocks installation, keep its protections enabled and [build from source](#build-and-test).

> [!IMPORTANT]
> **Moving from the 0.x CLI?** Routesmith 1.0 starts with a new desktop profile. Sign in again to load your plans from Komoot. The app leaves older settings, files and scheduled jobs alone. Disable any old automation separately to avoid overlapping changes.

Already installed a desktop build with a higher version number? [Follow the reinstall steps](docs/recovery.md#replace-an-earlier-desktop-build) to keep your data.

## From a saved route to a weekend ride

**Connect Komoot** to load the routes you own. Signing in and refreshing are read-only. You can browse, organize and export GPX without an AI key.

- **Find a ride.** Search by name, place or tag. Save a smart folder for gravel rides under 50 km, then compare the elevation profiles of your favorites.
- **Organize locally.** Move a selection into a folder, tag it or archive it. An archived route stays on Komoot and leaves the active queue.
- **Choose what changes.** Review a proposed title, description or stop before saving. History shows what Komoot confirmed and which edits you can restore.

| Compare tracks | Review a ride | Full Auto |
| :---: | :---: | :---: |
| [![Three favorite rides overlaid on the map with elevation profiles](docs/screenshots/map.png)](docs/screenshots/map.png) | [![Suggested title, description and stop with individual controls](docs/screenshots/review.png)](docs/screenshots/review.png) | [![Full Auto settings with daily sync and automatic deletion off](docs/screenshots/full-auto.png)](docs/screenshots/full-auto.png) |

*Screenshots use fictional rides in the offline app. Select an image to enlarge it.*

**Full Auto** applies the categories you enable across all active routes, regardless of the current filter. Daily sync and automatic removal of exact duplicates are separate opt-ins. Both start off. **Deletion is permanent.** You can keep exact copies for manual review while automating other edits.

## Services, privacy and cost

Komoot holds your plans. Routesmith stores folders, tags, favorites, Archive and History locally per account. Credentials use the system vault. Optional analysis can send route facts to an AI provider and incur charges. Review [what each service receives](docs/guide.md#services-privacy-and-cost) before connecting it.

Routesmith is an independent project. Komoot [does not provide a public API](https://support.komoot.com/hc/en-us/articles/10805168381210-komoot-API-for-partners). The integration can change or stop working. Review [Komoot’s terms](https://www.komoot.com/terms-of-service) before use.

## Protect your data

Use **Settings → Library & data** to [back up local organization](docs/guide.md#protect-your-data). Export GPX separately for route files. If a save is interrupted, use **History → Check status** before retrying. See [recovery and uninstall](docs/recovery.md).

## Build and test

Routesmith uses Rust, Tauri 2, Svelte 5 and TypeScript. With the [build prerequisites](CONTRIBUTING.md#prerequisites) installed, try a disposable offline library without a Komoot account.

```sh
npm ci
cargo fetch --locked
npm run demo
```

[Development and tests](CONTRIBUTING.md) · [Product specs](openspec/specs) · [Report an issue](https://github.com/edgard/routesmith/issues/new)

## License

[MIT](LICENSE). Bundled notices cover [DM Sans](ui/public/licenses/dm-sans.txt), [IBM Plex Mono](ui/public/licenses/ibm-plex-mono.txt) and [Lucide](ui/public/licenses/lucide.txt).

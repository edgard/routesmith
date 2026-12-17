# Routesmith

Routesmith is a desktop library for the planned Komoot routes you own. Find a ride, compare tracks, organize a collection or review changes before saving. **Full Auto** can maintain the active library on demand or once a day. Exact duplicate deletion has its own permission, off by default.

This is a new application built with Rust, Tauri 2, Svelte 5 and TypeScript. It starts with a fresh Komoot sign-in, its own storage and no active jobs. It has no public CLI, migration or compatibility layer. **Check any independent jobs you already run.** Routesmith cannot see, disable or prevent them from changing your Komoot library.

## Install

**3.0.0-rc.1 is the first desktop release candidate.** The installers have no platform code-signing certificate or macOS notarization. On the verification branch, the candidate job uses Cosign to sign `SHA256SUMS`. Follow the [release guide](docs/release.md) to verify the signature and the installer before opening it.

| System | Installation | Daily sync |
| --- | --- | --- |
| macOS 14.0 or later, Apple silicon and Intel | Open the universal DMG and drag Routesmith into Applications. Launch the installed copy. | A LaunchAgent for the signed-in user |
| Windows 11 x64 | Run the per-user setup program. It can download WebView2 if missing. | A Task Scheduler task for your interactive session |
| Ubuntu 24.04 x86-64 | Install the local `.deb` with the software installer or `sudo apt install ./Routesmith_3.0.0-rc.1_amd64.deb`. The package declares WebKitGTK 4.1 and GTK 3. Use a graphical session with Secret Service. | A systemd user timer when available |

The [verification record](docs/verification.md) lists completed checks and remaining platform tests. Publishing a release requires a separate manual run from `master`. If your system blocks an installer, use the local source build for development.

## Try it without an account

Open **Routesmith Preview → Open offline library**. The disposable account uses an isolated folder and simulated provider. Review the eight decisions, change a field, stop a run, restore a title or remove a sample duplicate. Daily scheduling is simulated. Quitting discards this session. Files explicitly exported to another folder stay there.

## Use your library

**The standard app and unsigned installers can change your real Komoot library.** Review can save selected titles, descriptions and supported stops. History can restore eligible fields. Removing an older exact duplicate is permanent. Use Preview for practice.

1. **Connect Komoot** and sign in. The first read-only refresh loads your planned routes, including private and friends-only rides. It performs no maintenance or paid analysis. If a later refresh fails, the last complete library stays available with a retry action.
2. In **Library**, search by name, place, folder or tag. Save a filter as a smart folder. Actions apply to selected IDs across the filtered results. Archive excludes a ride from maintenance and duplicate decisions. Restoring it to the active library can make it eligible again.
3. Switch between List, Grid and Map. Open a ride for its elevation profile, or compare it against the current results. Map area and visibility controls change the comparison. Tracks render locally with no tile requests. For an optional background, choose an attributed raster MBTiles package in Settings. Missing coverage falls back to tracks.
4. **Analyze routes** checks active rides and proposes edits. Inspect the location and price disclosure before starting. **Review** lets you select individual fields or an alternate title. Keeping a title, skipping a ride or leaving the queue submits no change. An approval expires if its account, evidence, candidates or policy changes.
5. In **History**, inspect verified changes and any outstanding decisions. Restore an eligible field from its original run. Already verified portions of a stopped restore stay applied. Use **Check status** for uncertain changes before resuming or ending remaining work. A permanently deleted route has no restore operation.

### Full Auto

**Settings → Automation** controls titles, descriptions and stops separately. Full Auto uses the saved choices across all active routes. Library filters, map visibility and Review skips do not narrow it. It protects first-seen nonempty names from unattended replacement. Later manual and restored titles stay protected until the track or sport changes. Restoring a description or stop pauses both categories for that track.

With all three categories off, Full Auto checks the library without paid editing analysis. If you have separately allowed automatic deletion, it may still remove verified older copies. **Review the affected pairs and losses before granting permission.** Local tags, notes, shared links and undo history may be lost. Manual removal always requires its own confirmation. Withdrawing permission prevents further dispatches. A request already sent still needs verification.

Daily sync is off initially. Its default time is 08:00 local. Save the settings and verify the actual next run. The private worker can run with the app closed while you are signed in. Missed times are skipped. A locked vault, stale registration or changed service profile can prevent a run. Recheck Automation after moving or updating the app or changing services. A job registered by an earlier checks-only worker needs to be set up again. Notifications use status and aggregate counts only. The details stay in History.

The [Komoot verification guide](docs/komoot-verification.md) distinguishes verified live operations from controlled tests. See the [verification record](docs/verification.md) for installer checks.

## Services, privacy and cost

- Komoot supplies the authoritative inventory and tracks. Sign-in exchanges your password for a session. The password is discarded. The session and optional service keys use Keychain, Windows Credential Manager or Secret Service. A blank key edit keeps the saved key. Remove a key explicitly for its destination. Changing accounts or signing out retires the previous grant and scheduled binding.
- An OpenAI-compatible provider can receive sport, rounded distance and ascent, verified place names and generated proposals. These facts can reveal a location. Account IDs, recorded coordinates, home, rider notes and private waypoint labels are excluded from AI messages. Configure the endpoint, model, optional analyst model and per-million-token prices in Connections. Providers may bill even for stopped or failed analysis. An unavailable estimate does not mean zero cost.
- Place checks use approximate map cells with Overpass and identifiers with Wikidata. The optional NextGIS fallback needs separate consent. Its personal HTTPS link contains a key. Enter it only in **Settings → Connections → NextGIS**. Routesmith rejects NextGIS addresses in ordinary service settings and keeps the link in secure storage.
- Reverse geocoding starts off. A custom destination needs explicit consent for precise private points, which is reset on destination change. Public Nominatim is restricted to public rides during small manual analyses. Automatic runs skip it. The saved home centre is excluded.
- If another window changes your settings while you edit them, revert the draft or reopen the service dialog to review the latest values. Recheck the account and destination before entering a key again.
- Title, description and stop checks have independent 30-day freshness. Missing or ambiguous evidence can defer a field. Opening a route, existing suggestion or History entry makes no paid request.

## Protect your data

Folders, smart folders, tags, favorites and Archive belong to this device and account. Use **Settings → Library & data** to save an organization backup. Review named changes before replacing local organization for the same account. Backups exclude credentials, permissions, route geometry and History. Export GPX separately to keep route files. Treat both kinds of file as private.

Clearing downloads affects all desktop accounts on the device. It preserves organization, recovery evidence, History, credentials, local map packages and exports. Refresh to download tracks again. Sign-out removes only the current Komoot session and retains private data for fresh sign-in.

See [recovery and removal](docs/recovery.md) for private paths, interrupted work, a failed release and uninstall.

## Build and test

Install Node.js 24 or 26 with npm, Rust with Cargo and your system's desktop build tools. Use the Apple command line developer tools on macOS, Visual Studio C++ Build Tools with Windows SDK and WebView2 on Windows, or the Linux packages in [check.yml](.github/workflows/check.yml). For local Mac development, Homebrew's `rust` formula includes Cargo, Clippy and rustfmt. Cross-compiling the universal installer also needs both Apple Rust targets. Run these commands from the repository root.

```sh
npm ci
cargo fetch --locked
npm run demo
```

For a connected development build use `npm run tauri -- dev`. For a macOS offline app use `npm run bundle:preview -- --bundles app`. The isolated preview is built in `target/debug/bundle/macos/Routesmith Preview.app`. A standalone installation includes its own frontend, fonts, icons and artwork.

```sh
npm run check
npm test
npm run build
npm run test:ui
cargo fmt --all -- --check
cargo test --frozen --workspace
cargo test --frozen --workspace --features synthetic
cargo clippy --frozen --workspace --all-targets -- -D warnings
cargo clippy --frozen --workspace --all-targets --features synthetic -- -D warnings
npm run test:native
```

Browser tests use installed Chrome, bundled assets and an offline host fixture. The native smoke test uses a real WebView and the disposable Rust account. It needs a graphical session or Xvfb on Linux. No personal credentials are required.

The [OpenSpec checklist](openspec/changes/replace-cli-with-desktop-app/tasks.md) and Doop canvas describe the behavior and visual identity. See bundled notices for [DM Sans](ui/public/licenses/dm-sans.txt), [IBM Plex Mono](ui/public/licenses/ibm-plex-mono.txt) and [Lucide](ui/public/licenses/lucide.txt). Source is distributed under the [MIT license](LICENSE).

# Riding with Routesmith

[Install Routesmith](../README.md#download) · [Services and privacy](#services-privacy-and-cost) · [Backups](#protect-your-data) · [Recovery](recovery.md)

## Get started

**The standard app and unsigned installers can change your real Komoot library.** Review can save selected titles, descriptions and supported stops. History can restore eligible fields. Removing an older exact duplicate is permanent. Use the [offline Preview](../CONTRIBUTING.md#run-the-app) for practice.

1. **Connect Komoot** and sign in. The first read-only refresh loads your planned routes, including private and friends-only rides. It performs no maintenance or paid analysis. If a later refresh fails, the last complete library stays available with a retry action.
2. In **Library**, search by name, place, folder or tag. Save a filter as a smart folder. Actions apply to selected IDs across the filtered results. Archive excludes a ride from maintenance and duplicate decisions. Restoring it to the active library can make it eligible again.
3. Switch between List, Grid and Map. Open a ride for its elevation profile, or compare it against the current results. In Map, drag a rectangle to find rides through that area. Hiding a track keeps your bulk selection intact. Map area and visibility controls change the comparison. Tracks render locally with no tile requests. For an optional background, choose an attributed raster MBTiles package in Settings. Missing coverage falls back to tracks.
4. **Analyze routes** checks active rides and proposes edits. Inspect the location and price disclosure before starting. **Review** lets you select individual fields or an alternate title. Keeping a title, skipping a ride or leaving the queue submits no change. An approval expires if its account, evidence, candidates or policy changes.
5. In **History**, inspect verified changes and any outstanding decisions. Restore an eligible field from its original run. Already verified portions of a stopped restore stay applied. Use **Check status** for uncertain changes before resuming or ending remaining work. A permanently deleted route has no restore operation.

**Track unavailable** means Routesmith could load the route but could not verify its track. If the route details and GPX disagree, Routesmith checks that route once more during refresh. You can still browse and organize it. Use **Refresh** to check again before editing, restoring, exporting or removing it as a duplicate. **Reconnect** is only for sign-in problems.

### Full Auto

**Settings → Automation** controls titles, descriptions and stops separately. Full Auto uses the saved choices across all active routes. Library filters, map visibility and Review skips do not narrow it. It protects first-seen nonempty names from unattended replacement. Later manual and restored titles stay protected until the track or sport changes. Restoring a description or stop pauses both categories for that track.

With all three categories off, Full Auto checks the library without paid editing analysis. If you have separately allowed automatic deletion, it may still remove verified older copies. **Review the affected pairs and losses before granting permission.** Local tags, notes, shared links and undo history may be lost. Manual removal always requires its own confirmation. Withdrawing permission prevents further dispatches. A request already sent still needs verification.

Daily sync is off initially. Its default time is 08:00 local. Save the settings and verify the actual next run. The worker can run with the app closed while you are signed in. Routesmith uses a LaunchAgent on macOS, Task Scheduler on Windows and a systemd user timer on Linux. Missed times are skipped. A locked vault, stale registration or changed service profile can prevent a run. Recheck Automation after moving or updating the app or changing services. Notifications use status and aggregate counts only. The details stay in History.

The [Komoot verification guide](komoot-verification.md) distinguishes verified live operations from controlled tests. See the [verification record](verification.md) for installer checks.

## Services, privacy and cost

- Komoot supplies the authoritative inventory and tracks. Sign-in exchanges your password for a session. The password is discarded. The session and optional service keys use Keychain, Windows Credential Manager or Secret Service. A blank key edit keeps the saved key. Remove a key explicitly for its destination. Changing accounts or signing out retires the previous grant and scheduled binding.
- An OpenAI-compatible provider can receive sport, rounded distance and ascent, verified place names and generated proposals. These facts can reveal a location. Account IDs, recorded coordinates, home, rider notes and private waypoint labels are excluded from AI messages. Configure the endpoint, model, optional analyst model and per-million-token prices in Connections. Providers may bill even for stopped or failed analysis. An unavailable estimate does not mean zero cost.
- Place checks use approximate map cells with Overpass and identifiers with Wikidata. The optional NextGIS fallback needs separate consent. Its personal HTTPS link contains a key. Enter it only in **Settings → Connections → NextGIS**. Routesmith rejects NextGIS addresses in ordinary service settings and keeps the link in secure storage.
- Reverse geocoding starts off. A custom destination needs explicit consent for precise private points, which is reset on destination change. Public Nominatim is restricted to public rides during small manual analyses. Automatic runs skip it. The saved home centre is excluded.
- If another window changes your settings while you edit them, revert the draft or reopen the service dialog to review the latest values. Recheck the account and destination before entering a key again.
- Title, description and stop checks have independent 30-day freshness. Missing or ambiguous evidence can defer a field. Opening a route, existing suggestion or History entry makes no paid request.

## Native candidate on Apple silicon

In the internal build, open **Organize** in the Library toolbar to create a folder or tag. Select a collection to rename or remove it. Select routes to move, tag, archive or export them. GPX export verifies tracks and keeps existing files. Cancel the picker or the preview to leave the destination unchanged. **Settings → Back up organization** writes a new private JSON file. **Replace organization** previews changes, including Archive membership, before replacing local assignments. Refresh first if the inventory has changed.

Use **Full Auto** to set local time and notifications. Review the saved categories, account and service destinations before enabling daily sync. The independent worker can run while the native app is closed. Removing a schedule and withdrawing deletion permission are separate actions.

## Protect your data

Folders, smart folders, tags, favorites and Archive belong to this device and account. Use **Settings → Library & data** to save an organization backup. Review named changes before replacing local organization for the same account. Backups exclude credentials, permissions, route geometry and History. Export GPX separately to keep route files. Treat both kinds of file as private.

Clearing downloads affects all desktop accounts on the device. It preserves organization, recovery evidence, History, credentials, local map packages and exports. Refresh to download tracks again. Sign-out removes only the current Komoot session and retains private data for fresh sign-in.

See [recovery and removal](recovery.md) for private paths, interrupted work, a failed release and uninstall.

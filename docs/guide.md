# Riding with Routesmith

[Install Routesmith](../README.md#download) · [Services and privacy](#services-privacy-and-cost) · [Backups](#protect-your-data) · [Recovery](recovery.md)

## Get started

**The connected app can change your Komoot library.** Review can save selected titles, descriptions and supported stops. History can restore eligible fields. Removing an older exact duplicate is permanent. Use the [offline Preview](../CONTRIBUTING.md#run-the-app) for practice.

1. **Connect Komoot** and sign in. The first read-only refresh loads your planned routes, including private and friends-only rides. It performs no maintenance or paid analysis. If a later refresh fails, the last complete library stays available with a retry action.
2. In **Library**, search by name, place, folder or tag. Save a filter as a smart folder. Actions apply to selected IDs across the filtered results. Archive excludes a ride from maintenance and duplicate decisions. Restoring it to the active library can make it eligible again.
3. Switch between List, Grid and Map. Open a ride for its elevation profile, or compare it against the current results. In Map, drag a rectangle to find rides through that area. Hiding a track keeps your bulk selection intact. Map area and visibility controls change the comparison. Tracks render locally with no tile requests. For an optional background, choose an attributed raster MBTiles package in Settings. Missing coverage falls back to tracks.
4. Select one or more active routes and choose **Update**. **Select all matching routes** uses your current filter. Choose titles, descriptions and stops for this run, then **Review before applying** or **Apply automatically**. Inspect the location and price disclosure before starting. **Review** lets you select individual fields or an alternate title. Keeping a title, skipping a ride or leaving the queue submits no change. An approval expires if its account, evidence, candidates or policy changes.
5. In **History**, inspect verified changes and any outstanding decisions. Restore an eligible field from its original run. Already verified portions of a stopped restore stay applied. Use **Check status** for uncertain changes before resuming or ending remaining work. A permanently deleted route has no restore operation.

![Map and elevation profile in the offline library](screenshots/map.png)

**Track unavailable** means Routesmith could load the route but could not verify its track. If the route details and GPX disagree, Routesmith checks that route once more during refresh. You can still browse and organize it. Use **Refresh** to check again before editing, restoring, exporting or removing it as a duplicate. **Reconnect** is only for sign-in problems.

### Update selected routes

**Settings → Update preferences** sets default categories and the initial approval choice. Review is the default. You can override these choices each time without changing your settings. Closing the dialog starts nothing. Automatic approval still requires you to confirm the displayed route count. To update the entire active library, open **All routes**, clear search and filters, then select all matching routes.

Routesmith checks the whole library for title conflicts and exact copies. It restricts paid analysis and edits to the selected routes and enabled fields. A changed or missing selection requires a new decision. Automatic updates protect existing rider titles. Later manual and restored titles stay protected until the track or sport changes. Restoring a description or stop pauses both categories for that track.

With all three categories off, Update checks inventory and duplicates without paid analysis or writes. Update never deletes routes. Review a pair in **Duplicates** to remove a copy with a separate confirmation.

![Reviewing proposed changes in the offline library](screenshots/review.png)

### Scheduled updates

Daily sync runs automatically for all active routes with the saved categories. It ignores the interactive approval default, current filters and one-off overrides. A separate deletion permission lets daily sync permanently remove verified older copies, even with all edit categories off. Review the affected pairs and possible loss of local tags, notes, shared links and undo history before granting permission. Withdrawal prevents further sends. A request already sent still needs verification.

Daily sync is off initially. Its default time is 08:00 local. Settings save automatically. Verify the next run after enabling it. The worker can run with the app closed while you are signed in. Routesmith uses a LaunchAgent on macOS, Task Scheduler on Windows and a systemd user timer on Linux. Missed times are skipped. A locked vault, stale registration or changed service profile can prevent a run. Recheck Update preferences after moving or updating the app or changing services. Notifications use status and aggregate counts only. The details stay in History.

The [Komoot verification guide](komoot-verification.md) distinguishes verified live operations from controlled tests. See the [verification record](verification.md) for installer checks.

## Keychain access on Mac

When Update reports a Keychain issue, open **Settings → Connections**. For Komoot choose **Manage → Check**. For a provider choose **Configure → Check**. Confirm that macOS names the expected app and saved item. **Allow Once** covers the check itself. **Always Allow** permits future reads for that app and item. Only grant ongoing access to a build you trust. A locally signed rebuild may require fresh permission.

Return to the Library and choose **Update** again. A failed place lookup can be retried later. If no place name can be verified, the title stays unchanged and no AI request is sent for that route.

## Services, privacy and cost

- Komoot supplies the authoritative inventory and tracks. Sign-in exchanges your password for a session. The password is discarded. The session and optional service keys use Keychain, Windows Credential Manager or Secret Service. A blank key edit keeps the saved key. Remove a key explicitly for its destination. Changing accounts or signing out retires the previous grant and scheduled binding.
- An OpenAI-compatible provider can receive sport, rounded distance and ascent, verified place names and generated proposals. These facts can reveal a location. Account IDs, recorded coordinates, home, rider notes and private waypoint labels are excluded from AI messages. Configure the endpoint, model, optional analyst model and per-million-token prices in Connections. Providers may bill even for stopped or failed analysis. An unavailable estimate does not mean zero cost.
- Place checks use approximate map cells with Overpass and identifiers with Wikidata. The optional NextGIS fallback needs separate consent. Its personal HTTPS link contains a key. Enter it only in **Settings → Connections → NextGIS**. Routesmith rejects NextGIS addresses in ordinary service settings and keeps the link in secure storage.
- Reverse geocoding starts off. A custom destination needs explicit consent for precise private points, which is reset on destination change. Public Nominatim is restricted to public rides during small manual analyses. Automatic runs skip it. The saved home centre is excluded.
- If saving a setting fails, reload the saved values or reopen the service dialog. Recheck the account and destination before entering a key again.
- Title, description and stop checks have independent 30-day freshness. Missing or ambiguous evidence can defer a field. Opening a route, existing suggestion or History entry makes no paid request.

## Organize and export

Use **+** beside Folders or Tags to create a collection. The **Organize** menu is also available on the Library toolbar. Select a collection to rename or remove it. Select routes to move, tag, archive or export them. GPX export verifies tracks and keeps existing files. Cancel the picker or the preview to leave the destination unchanged. **Settings → Back up organization** writes a new private JSON file. **Replace organization** previews changes, including Archive membership, before replacing local assignments. Refresh first if the inventory has changed.

Use **Settings → Update preferences** to set local time and notifications. Review the saved categories, account and service destinations before enabling daily sync. The independent worker can run while the native app is closed. Removing a schedule and withdrawing deletion permission are separate actions.

## Protect your data

Folders, smart folders, tags, favorites and Archive belong to this device and account. Use **Settings → Library & data** to save an organization backup. Review named changes before replacing local organization for the same account. Backups exclude credentials, permissions, route geometry and History. Export GPX separately to keep route files. Treat both kinds of file as private.

Clearing downloads affects all desktop accounts on the device. It preserves organization, recovery evidence, History, credentials, local map packages and exports. Refresh to download tracks again. Sign-out removes only the current Komoot session and retains private data for fresh sign-in.

See [recovery and removal](recovery.md) for private paths, interrupted work, a failed release and uninstall.

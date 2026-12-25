# Riding with Routesmith

[Install Routesmith](../README.md#download) · [Services and privacy](#services-privacy-and-cost) · [Backups](#protect-your-data) · [Recovery](recovery.md)

## Get started

**The connected app can change your Komoot library.** Review can save selected titles, descriptions and supported stops. History can restore eligible fields. Removing an older exact duplicate is permanent. Use the [offline Preview](../CONTRIBUTING.md#run-the-app) for practice.

1. **Connect Komoot** and sign in. The first read-only refresh loads your planned routes, including private and friends-only rides. It performs no maintenance or paid analysis. If a later refresh fails, the last complete library stays available with a retry action.
   After sign-in, **Choose your services** walks through optional features. Choose **Open library** to skip them. Reopen this step from **Settings → Connections → Service setup**. See [how to configure each service](#services-and-keys).
2. In **Library**, search by name, place, folder or tag. Save a filter as a smart folder. Actions apply to selected IDs across the filtered results. Archive excludes a ride from maintenance and duplicate decisions. Restoring it to the active library can make it eligible again.
3. Switch between List, Grid and Map. Open a ride for its elevation profile, or compare it against the current results. In Map, drag a rectangle to find rides through that area. Hiding a track keeps your bulk selection intact. Map area and visibility controls change the comparison. Streets appear behind tracks in the Library map, track inspector, Update review and duplicate comparisons, even before you expand the map. Small thumbnails show the track alone. Choose **Turn off street map** to stop online maps for this account. The layers button lets you choose an attributed raster MBTiles file. An offline file takes priority, including when a tile is missing. Removing it leaves online maps off.
4. Select one or more active routes and choose **Update**. **Select all matching routes** uses your current filter. Choose titles, descriptions and stops for this run, then **Review before applying** or **Apply automatically**. Inspect the location and price disclosure before starting. **Review** lets you select individual fields or an alternate title. Keeping a title, skipping a ride or leaving the queue submits no change. An approval expires if its account, evidence, candidates or policy changes.
5. In **History**, inspect verified changes and any outstanding decisions. Restore an eligible field from its original run. Already verified portions of a stopped restore stay applied. Use **Check status** for uncertain changes before resuming or ending remaining work. A permanently deleted route has no restore operation.

![Sample routes over the street map in the native Library](screenshots/map.png)

[Map data © OpenStreetMap contributors](https://www.openstreetmap.org/copyright). The offline preview shows these sample tracks without loading streets.

**Track unavailable** means Routesmith could load the route but could not verify its track. If the route details and GPX disagree, Routesmith checks that route once more during refresh. You can still browse and organize it. Use **Refresh** to check again before editing, restoring, exporting or removing it as a duplicate. **Reconnect** is only for sign-in problems.

### Update selected routes

**Settings → Update preferences** sets default categories and the initial approval choice. Review is the default. You can override these choices each time without changing your settings. Closing the dialog starts nothing. Automatic approval still requires you to confirm the displayed route count. To update the entire active library, open **All routes**, clear search and filters, then select all matching routes.

Routesmith checks the whole library for title conflicts and exact copies. It restricts paid analysis and edits to the selected routes and enabled fields. A changed or missing selection requires a new decision. Automatic updates protect existing rider titles. Later manual and restored titles stay protected until the track or sport changes. Restoring a description or stop pauses both categories for that track.

The first explicit title review after an upgrade can refresh older results and incur new AI charges. The upgrade alone does not trigger a scheduled recheck. If map evidence already protects the title, Routesmith skips precise geocoding for that title. A title that simply reverses the same two names is excluded from alternate suggestions.

If a title is skipped, check **Left unchanged** in the result or open **History → Run details** for the reasons by route. Place selection, drafting and final review each require at least 80/100. When a score falls short, Routesmith shows the stage, score and any recognized reason. A draft can also fail local checks, for example if another route already uses the title. Final review scores the main title and alternate separately. A weak alternate cannot disqualify the main title.

With all three categories off, Update checks inventory and duplicates without paid analysis or writes. Update never deletes routes. Review a pair in **Duplicates** to remove a copy with a separate confirmation.

![Reviewing proposed changes in the offline library](screenshots/review.png)

### Scheduled updates

Daily sync runs automatically for all active routes with the saved categories. It ignores the interactive approval default, current filters and one-off overrides. A separate deletion permission lets daily sync permanently remove verified older copies, even with all edit categories off. Review the affected pairs and possible loss of local tags, notes, shared links and undo history before granting permission. Withdrawal prevents further sends. A request already sent still needs verification.

Daily sync is off initially. Its default time is 08:00 local. Settings save automatically. Verify the next run after enabling it. The worker can run with the app closed while you are signed in. Routesmith uses a LaunchAgent on macOS, Task Scheduler on Windows and a systemd user timer on Linux. Missed times are skipped. A locked vault, stale registration or changed service profile can prevent a run. Recheck Update preferences after moving or updating the app or changing services. Notifications use status and aggregate counts only. The details stay in History.

The [Komoot verification guide](komoot-verification.md) distinguishes verified live operations from controlled tests. See the [verification record](verification.md) for installer checks.

## Keychain access on Mac

When Update reports a Keychain issue, open **Settings → Connections**. For Komoot choose **Manage → Check**. For a provider choose **Configure → Check**. Confirm that macOS names the expected app and saved item. **Allow Once** covers the check itself. **Always Allow** permits future reads for that app and item. Only grant ongoing access to a build you trust. Each ad hoc Mac release may require fresh permission. If access is restricted, reconnect before the next scheduled update.

Return to the Library and choose **Update** again. A failed place lookup can be retried later. If no place name can be verified, the title stays unchanged and no AI request is sent for that route.

## Services and keys

![Choosing optional services after Komoot sign-in in the offline preview](screenshots/setup.png)

**Komoot** is the only required account. Use your usual email and password. Routesmith keeps a session in secure storage. It never needs a Komoot API key.

| Service | When to use it | How to connect |
| --- | --- | --- |
| AI provider | Suggest titles using route facts and place names. Requests may incur charges. | Create an [OpenAI API key](https://platform.openai.com/api-keys). Choose **Set up AI → Set API key**. New profiles use [GPT-6.3 Astra](https://developers.openai.com/api/docs/models/gpt-6.3-astra). For another provider, edit the endpoint and model first. |
| OpenStreetMap | Streets and place names in map headers and expanded maps. The provider can infer the visible area, including areas around private routes. | No key. On by default. Switch it off during setup or in **Settings → Connections** before opening a map or review if you prefer local tracks only. Visible tiles are cached privately for seven days. [Map data © OpenStreetMap contributors](https://www.openstreetmap.org/copyright). |
| Overpass and Wikidata | Find features near a route and verify place names during analysis. | The defaults require no credentials. Use **Advanced → Service addresses** for custom HTTPS destinations. |
| NextGIS | A fallback when Overpass fails, independent of the street map. | In [NextGIS ID](https://docs.nextgis.com/docs_ngcom/source/services.html#overpass), open **Software and services → Overpass API → Create API key**. Choose **Add link → Connect NextGIS** and paste the full personal HTTPS link. Keep it secret. |
| Nominatim | Identify nearby places using precise route points. This is separate from the map background. | Off by default. Choose **Enable** for [public Nominatim](https://operations.osmfoundation.org/policies/nominatim/), which needs no key. Routesmith limits it to public rides in manual reviews of up to five selected routes. Custom reverse geocoders use **Advanced → Service addresses**. |

## Services, privacy and cost

- Komoot supplies the authoritative inventory and tracks. Sign-in exchanges your password for a session. The password is discarded. The session and optional service keys use Keychain, Windows Credential Manager or Secret Service. A blank key edit keeps the saved key. Remove a key explicitly for its destination. Changing accounts or signing out retires the previous grant and scheduled binding.
- An OpenAI-compatible provider can receive sport, rounded distance and ascent, verified place names and generated proposals. These facts can reveal a location. Account IDs, recorded coordinates, home, rider notes and private waypoint labels are excluded from AI messages. Configure the endpoint, model, optional analyst model and per-million-token prices in Connections. Providers may bill even for stopped or failed analysis. An unavailable estimate does not mean zero cost. Blank rates have no automatic fallback. Enter zero only for an explicitly free rate. Missing usage or a missing rate for a model actually used makes the total unavailable. A partial subtotal covers known charges only.
- Place checks use approximate map cells with Overpass and identifiers with Wikidata. For titles on rides of 30 km or more, the same request can include up to six additional rounded areas along the track. Those areas can reveal the approximate course of a private ride. Routesmith checks the returned features against the track locally. An unlinked waterway can help keep a name you already use but cannot supply a new title. These additional results never create stops. The optional NextGIS fallback needs separate consent. Its personal HTTPS link contains a key. Enter it only in **Settings → Connections → NextGIS**. Routesmith rejects NextGIS addresses in ordinary service settings and keeps the link in secure storage.
- Reverse geocoding starts off. A custom destination needs explicit consent for precise private points, which is reset on destination change. Public Nominatim is restricted to public rides during manual reviews of up to five selected routes. Automatic runs skip it. The saved home centre is excluded.
- If saving a setting fails, reload the saved values or reopen the service dialog. Recheck the account and destination before entering a key again.
- Title, description and stop checks have independent 30-day freshness. Missing or ambiguous evidence can defer a field. Opening a route, existing suggestion or History entry makes no paid request.

## Organize and export

Use **+** beside Folders or Tags to create a collection. The **Organize** menu is also available on the Library toolbar. Select a collection to rename or remove it. Select routes to move, tag, archive or export them. Choose **Export GPX** to preview the file list, route count and total distance. Select **Choose folder**, pick a destination, then confirm **Export GPX**. Routesmith verifies tracks and keeps existing files. Choose **Keep both** to save a numbered copy when a name is taken. Each route keeps its preview name reserved, even if skipped. If a file appears after preview, the export report shows the preview name → actual filename. Cancel the picker or the preview to leave the destination unchanged. **Settings → Back up organization** writes a new private JSON file. **Replace organization** previews changes, including Archive membership, before replacing local assignments. Refresh first if the inventory has changed.

Use **Settings → Update preferences** to set local time and notifications. Review the saved categories, account and service destinations before enabling daily sync. The independent worker can run while the native app is closed. Removing a schedule and withdrawing deletion permission are separate actions.

## Protect your data

Folders, smart folders, tags, favorites and Archive belong to this device and account. Use **Settings → Library & data** to save an organization backup. Review named changes before replacing local organization for the same account. Backups exclude credentials, permissions, route geometry and History. Export GPX separately to keep route files. Treat both kinds of file as private.

**Settings → Library & data → Clear downloads** removes cached GPX files, route data and street maps for all desktop accounts on the device. If the total changes or downloads are busy, review the current size and confirm again. An incomplete clear shows the remaining usage. It preserves organization, recovery evidence, History, credentials, local map packages and exports. Refresh to download tracks again. Sign-out removes only the current Komoot session and retains private data for fresh sign-in.

See [recovery and removal](recovery.md) for private paths, interrupted work, a failed release and uninstall.

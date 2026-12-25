# Riding with Routesmith

[Install Routesmith](../README.md#download) · [Services and privacy](#services-privacy-and-cost) · [Backups](#protect-your-data) · [Recovery](recovery.md)

## Get started

**The connected app can change your Komoot library.** Review can save selected titles, descriptions and supported stops. History can restore eligible fields. Removing an older exact duplicate is permanent. Use the [offline Preview](../CONTRIBUTING.md#run-the-app) for practice.

1. **Connect Komoot** and sign in. The first read-only refresh loads your planned routes, including private and friends-only rides. It performs no maintenance or paid analysis. If a later refresh fails, the last complete library stays available with a retry action.
   After sign-in, Routesmith reads your routes from Komoot and opens Library. You can browse immediately. To configure optional features later, open **Settings → Connections → Service setup**. See [how to configure each service](#services-and-keys).
2. In **Library**, search by name, place, folder or tag. Save a filter as a smart folder. Actions apply to selected IDs across the filtered results. Archive excludes a ride from maintenance and duplicate decisions. Restoring it to the active library can make it eligible again.
3. Switch between List, Grid and Map. Open a ride for its elevation profile, or compare it against the current results. In Map, drag a rectangle to find rides through that area. Hiding a track keeps your bulk selection intact. Map area and visibility controls change the comparison. Streets appear behind tracks in the Library map, track inspector, Update review and duplicate comparisons, even before you expand the map. Small thumbnails show the track alone. Choose **Turn off street map** to stop online maps for this account. The layers button lets you choose an attributed raster MBTiles file. An offline file takes priority, including when a tile is missing. Removing it leaves online maps off.
4. Select one or more active routes and choose **Update**. **Select all matching routes** uses your current filter. With no selection, **Update all active routes** includes active routes outside that filter but never Archive. It leaves the filter and view intact. Choose **Find improvements** for analysis, **Check N routes** for checks only or **Update N routes** to allow automatic changes. Choose titles, descriptions and stops for this run, then **Review before applying** or **Apply automatically**. Inspect the location and price disclosure before starting. **Review** lets you select individual fields or an alternate title. Keeping a title, skipping a ride or leaving the queue submits no change. An approval expires if its account, evidence, candidates or policy changes.
5. In **History**, inspect verified changes and any outstanding decisions. Restore an eligible field from its original run. Already verified portions of a stopped restore stay applied. Use **Check status** for uncertain changes before resuming or ending remaining work. A permanently deleted route has no restore operation.

![Sample routes over the street map in the native Library](screenshots/map.png)

[Map data © OpenStreetMap contributors](https://www.openstreetmap.org/copyright). The offline preview shows these sample tracks without loading streets.

**Track unavailable** means Routesmith could load the route but could not verify its track. If the route details and GPX disagree, Routesmith checks that route once more during refresh. You can still browse and organize it. Use **Refresh** to check again before editing, restoring, exporting or removing it as a duplicate. **Reconnect** is only for sign-in problems.

Open a route in Library to read its description and stops in order, even when it has suggestions or is archived. Focus the details and use ↑/↓ or Home/End to scroll. **Changes** shows what will change; **Add stop** keeps the existing stops. **Inspect** shows the route, supporting information and sources.

### Sources and map credits

- Route suggestions use the recorded Komoot route. Inspect a suggestion for its sources. A verified Komoot Highlight, NextGIS fallback or reverse lookup is identified when recorded; these notices are retained rather than assuming a custom provider permits removal.
- [OpenStreetMap attribution guidance](https://osmfoundation.org/wiki/Licence/Attribution_Guidelines) applies to map data, not just street tiles. Keep the contributor notice next to attributed suggestions. Street maps have their own visible [tile attribution](https://operations.osmfoundation.org/policies/tiles/); offline maps retain the package credit, including on expanded maps. A suggestion credit never replaces a map credit.
- [Wikidata structured data](https://www.wikidata.org/wiki/Wikidata:Licensing) is CC0. Its name is optional provenance in route inspection, not a required prefix on every edit. This does not cover third-party text or images.

### Update selected routes

**Settings → Update preferences** sets default categories and the initial approval choice. Review is the default. You can override these choices each time without changing your settings. Closing the dialog starts nothing. Automatic approval still requires you to confirm the displayed route count. To update the entire active library, clear the selection and choose **Update all active routes**. Your filter stays in place.

Review opens as a list, not a series of confirmations. **Changes** expands a route’s differences. **Inspect** opens the map, profile and individual controls. **Needs attention** and **Duplicate pairs** take you to exceptions. With nothing to review, you stay in Library. With no ready edits, Save stays disabled.

Review starts with eligible empty or Routesmith-managed titles, empty descriptions and new stops selected. A personal title stays unchecked: compare the original and replacement, then select **Title** on that route if you want to replace it. Changing the proposed name requires a new choice. Protected or unverified titles cannot be selected.

Turning off a checked category hides its choices from the save. Turn it back on to restore them. A mixed checkbox selects the remaining eligible ordinary edits. **Skip** excludes a route; **Include** restores its choices. **Select all** includes excluded routes and ordinary edits, including offscreen ones, but never chooses a personal replacement for you. **Clear all** forgets all choices, including personal replacements.

**Save N edits to Komoot** approves exactly the ready changes on the displayed number of routes. In inspection, **Save & next** saves only this route, then advances after verification. **Save changes** saves the final route. Under **Compare titles**, use **Save title only** for just that replacement or **Done** to return to all fields. Ordinary navigation never saves. In the offline sample, try River meadows (1000): check Title, uncheck Description and Stop, then save one edit. Use History to restore that title.

With the review list focused, use ↑/↓ to move, Space to toggle and Enter to inspect. Use ←/→ on the focused route picker to browse, and Escape to go back. Cmd+Enter on Mac or Ctrl+Enter elsewhere invokes the enabled Save for the focused list or inspection. Check the scope before using it.

Routesmith checks the whole library for title conflicts and exact copies. It restricts paid analysis and edits to the approved routes and enabled fields. If discovery changes an all-active scope, review the added, removed and changed routes and confirm again. Nothing is automatically retried. Losing a selection never widens the request. If the AI key is missing, choose **Set up AI** or **Skip titles this time**. With no categories left you can check routes without AI or edits. These choices do not change your saved defaults. Automatic updates protect existing rider titles. Later manual and restored titles stay protected until the track or sport changes. Restoring a description or stop pauses both categories for that track.

The first explicit title review after an upgrade can refresh older results and incur new AI charges. The upgrade alone does not trigger a scheduled recheck. If map evidence already protects the title, Routesmith skips precise geocoding for that title. A title that simply reverses the same two names is excluded from alternate suggestions.

If a title is skipped, check **Left unchanged** in the result or open **History → Run details** for the reasons by route. Place selection, drafting and final review each require at least 80/100. When a score falls short, Routesmith shows the stage, score and any recognized reason. A draft can also fail local checks, for example if another route already uses the title. Final review scores the main title and alternate separately. A weak alternate cannot disqualify the main title.

With all three categories off, Update checks inventory and duplicates without paid analysis or writes. Update never deletes routes. **Duplicates** opens the pair’s shared track and differences directly. Check both route IDs, personal notes, stops and local losses before **Review deletion**. Only **Delete older copy** approves permanent removal of that copy. **Next pair** opens a comparison, never another deletion. **Keep both for now** is temporary: if automatic deletion is permitted, a later daily run can still delete the older copy. Turn off deletion to prevent that.

![Reviewing proposed changes in the offline library](screenshots/review.png)

### While work is running

Keep browsing, filtering or inspecting routes. **View progress** shows the current account and phase without switching workspaces. Other changes may have to wait. **Stop requested** means Routesmith is still finishing checks; it does not mean all changes were cancelled. Wait for verification or use **Check status** in History. Closing the window ends the foreground session, not an independent daily worker.

### Scheduled updates

Daily sync runs automatically for all active routes with the saved categories. It ignores the interactive approval default, current filters and one-off overrides. A separate deletion permission lets daily sync permanently remove verified older copies, even with all edit categories off. Review the affected pairs and possible loss of local tags, notes, shared links and undo history before granting permission. Withdrawal prevents further sends. A request already sent still needs verification.

Daily sync is off initially. Its default time is 08:00 local. Settings save automatically. Verify the next run after enabling it. The worker can run with the app closed while you are signed in. Routesmith uses a LaunchAgent on macOS, Task Scheduler on Windows and a systemd user timer on Linux. Missed times are skipped. A locked vault, stale registration or changed service profile can prevent a run. Recheck Update preferences after moving or updating the app or changing services. Notifications use status and aggregate counts only. The details stay in History.

The [Komoot verification guide](komoot-verification.md) distinguishes verified live operations from controlled tests. See the [verification record](verification.md) for installer checks.

## Keychain access on Mac

When a profile opens, Routesmith quietly checks access to its saved credentials without contacting providers. **Settings → Connections** shows each result separately. **Available** means the app can read the saved credential, not that the provider accepted it. **Not set** means there is no saved item for this account and destination. If access is unavailable, choose **Check all** to request access for all three services, or **Manage → Check** or **Configure → Check** for just one. This does not start an update. The operating system may ask about each saved item separately. Confirm that macOS names the expected app and saved item. **Allow Once** covers the check itself. **Always Allow** permits future reads for that app and item. Only grant ongoing access to a build you trust. Each ad hoc Mac release may require fresh permission. If access is restricted, reconnect before the next scheduled update.

Return to the Library and choose **Update** again. A failed place lookup can be retried later. If no place name can be verified, the title stays unchanged and no AI request is sent for that route.

## Services and keys

![Optional service setup from Settings in the offline preview](screenshots/setup.png)

**Komoot** is the only required account. Use your usual email and password. Routesmith keeps a session in secure storage. It never needs a Komoot API key.

| Service | When to use it | How to connect |
| --- | --- | --- |
| AI provider | Suggest titles using route facts and place names. Requests may incur charges. | Create an [OpenAI API key](https://platform.openai.com/api-keys). In **Connections**, choose **AI provider → Configure**, enter the key and choose **Set API key**. New profiles use [GPT-6.3 Astra](https://developers.openai.com/api/docs/models/gpt-6.3-astra). For another provider, use **Configure → Advanced → Edit provider** first. Each endpoint needs its own key. **Advanced → Analyst and pricing** is optional. Leaving a key blank keeps the saved one. |
| OpenStreetMap | Streets and place names in map headers and expanded maps. The provider can infer the visible area, including areas around private routes. | No key. On by default. Switch it off in **Settings → Connections** before opening a map or review if you prefer local tracks only. Visible tiles are cached privately for seven days. [Map data © OpenStreetMap contributors](https://www.openstreetmap.org/copyright). |
| Overpass and Wikidata | Find features near a route and verify place names during analysis. | The defaults require no credentials. Use **Advanced → Service addresses** for custom HTTPS destinations. |
| NextGIS | A fallback when Overpass fails, independent of the street map. | In [NextGIS ID](https://docs.nextgis.com/docs_ngcom/source/services.html#overpass), open **Software and services → Overpass API → Create API key**. In **Connections**, choose **NextGIS → Connect** (or **Configure**), paste the full personal HTTPS link and choose **Connect NextGIS**. Keep it secret. |
| Nominatim | Identify nearby places using precise route points. This is separate from the map background. | Off by default. Choose **Enable** for [public Nominatim](https://operations.osmfoundation.org/policies/nominatim/), which needs no key. Routesmith limits it to public rides in manual reviews of up to five selected routes. Custom reverse geocoders use **Advanced → Service addresses**. |

## Services, privacy and cost

- Komoot supplies the authoritative inventory and tracks. Sign-in exchanges your password for a session. The password is discarded. The session and optional service keys use Keychain, Windows Credential Manager or Secret Service. A blank key edit keeps the saved key. Remove a key explicitly for its destination. Changing accounts or signing out retires the previous grant and scheduled binding.
- An OpenAI-compatible provider can receive sport, rounded distance and ascent, verified place names and generated proposals. These facts can reveal a location. Account IDs, recorded coordinates, home, rider notes and private waypoint labels are excluded from AI messages. Configure the endpoint, model, optional analyst model and per-million-token prices in Connections. Providers may bill even for stopped or failed analysis. An unavailable estimate does not mean zero cost. When a run reports **rates missing**, open **Connections → AI provider → Configure → Advanced → Analyst and pricing** and enter your provider’s USD prices per million input and output tokens. If you use a different analyst model, enter its rates too. Prices apply to future requests only. Blank rates have no automatic fallback. Enter zero only for an explicitly free rate. Missing usage or a missing rate for a model actually used makes the total unavailable. A partial subtotal covers known charges only.
- Place checks use approximate map cells with Overpass and identifiers with Wikidata. For titles on rides of 30 km or more, the same request can include up to six additional rounded areas along the track. Those areas can reveal the approximate course of a private ride. Routesmith checks the returned features against the track locally. An unlinked waterway can help keep a name you already use but cannot supply a new title. These additional results never create stops. The optional NextGIS fallback needs separate consent. Its personal HTTPS link contains a key. Enter it only in **Settings → Connections → NextGIS**. Routesmith rejects NextGIS addresses in ordinary service settings and keeps the link in secure storage.
- Reverse geocoding starts off. A custom destination needs explicit consent for precise private points, which is reset on destination change. Public Nominatim is restricted to public rides during manual reviews of up to five selected routes. Automatic runs skip it. The saved home centre is excluded.
- If saving a setting fails, reload the saved values or reopen the service dialog. Recheck the account and destination before entering a key again.
- For skipped stops, Review and History distinguish failed providers from incomplete map coverage, no suitable visit, an unverified name or an ambiguous stop. Retry a failed service later; if NextGIS access is unavailable, check Connections first. A successful lookup does not guarantee a stop. A new stop must match a unique interior visit within 10 m of an original track point, away from existing stops, and fit the existing stop order. Stop checks request a count and up to 256 named points in the same approximate map cells. Routesmith won’t infer a stop from a truncated response or reuse an existing stop name. At most 40 candidates go to Wikidata. An exact alias on the linked item can confirm a map name for a stop when the item also has a label in that language. Alias-only point matches do not supply names for AI titles.
- Before offering a new stop, Routesmith reads the Komoot planner and GPX and checks locally that the change would preserve the route. This sends no edit. If Komoot flags a possible route update, review the route in Komoot before trying again. Routesmith never accepts a reroute for you. Save repeats the safety checks; an earlier proposal is not permission to change the route.
- Title, description and stop checks have independent 30-day freshness. Missing or ambiguous evidence can defer a field. Opening a route, existing suggestion or History entry makes no paid request.

## Organize and export

Use **+** beside Folders or Tags to create a collection. The **Organize** menu is also available on the Library toolbar. Select a collection to rename or remove it. Select routes to move, tag, archive or export them. **Tag** shows All, Some or None for each tag. Cycle a mixed tag through All and None to return to its original mixed state. **Apply tags** saves every choice together; **Undo** restores each route’s previous tags. You can move those routes without selecting them again.

Tagging, moving, creating a collection with assignment, changing favorites, refreshing and inspecting suggestions keep still-matching selections. Filtering, archiving or returning routes from Archive drops routes that leave the results. Undo and widening filters don’t reselect them. Clear, switching collections or accounts, and restarting reset selection.

Analysis and inspection alone keep your selection. A completed check, automatic update or verified save removes only completed approved routes from the original selection. Excluded and unrelated routes stay selected, as do routes with failed, skipped, unresolved or unissued work. A late result cannot replace a newer selection. Whole-library and scheduled runs never select routes for you.

Choose **Export GPX** to preview the file list, route count and total distance. Select **Choose folder**, pick a destination, then confirm **Export N GPX files** in the same preview. A folder choice alone never writes files. Only a verified native **Export GPX** action could replace this last step; current pickers all use explicit confirmation. Routesmith verifies tracks and keeps existing files. Choose **Keep both** to save a numbered copy when a name is taken. Each route keeps its preview name reserved, even if skipped. If a file appears after preview, the export report shows the preview name → actual filename. Cancel the picker or the preview to leave the destination unchanged. **GPX details** keeps the latest report for this account session, even after another command. Only still-visible skipped routes remain selected. Check their tracks and start a fresh preview to retry.

**Settings → Library & data → Save backup** writes a new private JSON file. Choose **Preview restore** to check the account and changes, including Archive membership. Only **Replace organization** applies the changes. Refresh first if the inventory has changed.

Use **Settings → Update preferences** to set local time and notifications. Review the saved categories, account and service destinations before enabling daily sync. The independent worker can run while the native app is closed. Removing a schedule and withdrawing deletion permission are separate actions.

## Protect your data

Folders, smart folders, tags, favorites and Archive belong to this device and account. Use **Settings → Library & data** to save an organization backup. Review named changes before replacing local organization for the same account. Backups exclude credentials, permissions, route geometry and History. Export GPX separately to keep route files. Treat both kinds of file as private.

**Settings → Library & data → Clear downloads** removes cached GPX files, route data and street maps for all desktop accounts on the device. If the total changes or downloads are busy, review the current size and confirm again. An incomplete clear shows the remaining usage. It preserves organization, recovery evidence, History, credentials, local map packages and exports. Refresh to download tracks again. Sign-out removes only the current Komoot session and retains private data for fresh sign-in.

See [recovery and removal](recovery.md) for private paths, interrupted work, a failed release and uninstall.

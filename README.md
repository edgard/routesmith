# Routesmith

Routesmith maintains the planned tours you own in Komoot. Run one command to choose distinctive titles, add short ride descriptions, mark useful stops and remove exact duplicates.

```sh
routesmith
```

**This runs a live sync immediately, without confirmation.** It includes private and friends-only tours. Completed activities stay untouched. Komoot is the source of truth. You don't need a local GPX collection.

**Deletion is permanent.** For an exact match, Routesmith keeps the highest numeric tour ID. Older sharing links, notes and other metadata can be lost. Routesmith saves a private snapshot first, but [Komoot cannot restore the deleted tour](https://support.komoot.com/hc/en-us/articles/10384661449626-Planning-Routes-FAQ).

[Setup](#setup) · [Undo](#undo) · [Daily sync](#daily-sync-on-macos) · [Troubleshooting](#troubleshooting) · [How sync works](#how-sync-works) · [Privacy](#providers-and-privacy) · [Development](#development-and-benchmarks)

## Setup

Use Python 3.11 or later on macOS or Linux. Download and extract the source archive from the [latest GitHub release](https://github.com/edgard/routesmith/releases/latest) or clone the repository. From the project folder, run

```sh
python3 -m venv .venv
source .venv/bin/activate
python -m pip install .
routesmith login
```

For the CLI alone, download the release wheel into an empty folder. From that folder with a virtual environment active, run `python -m pip install ./routesmith-*-py3-none-any.whl`, then `routesmith login`. The Makefile, scheduler setup and benchmark scripts are in the source archive.

Sign in to Komoot and enter your AI provider key. NextGIS is an optional backup map service. Press Enter to skip it. The system keyring stores the Komoot account ID and token, plus any provider keys you enter. AI requests can incur charges.

For a custom AI service, set the [endpoint and model](#providers-and-privacy) **before** saving its key. Each endpoint has a separate keyring entry. Keep the same settings in future sessions.

In a new terminal, run `source .venv/bin/activate` from the project folder. Use `routesmith` when you're ready to sync. Avoid editing your tours in Komoot during a run.

| Task | Command |
| --- | --- |
| Sync every planned tour you own | `routesmith` or `routesmith sync` |
| Update the Komoot login | `routesmith login --komoot` |
| Update the AI key | `routesmith login --ai` |
| Update the optional map backup key | `routesmith login --nextgis` |
| Restore the latest batch of reversible edits | `routesmith undo` |
| Clear downloaded data for all accounts | `routesmith cache clear` |
| Read command help without connecting | `routesmith --help` |

You can combine login options. Pressing Enter at a provider key prompt keeps any existing key. Sync needs no options. For a read-only check of your saved tours, see [Development and benchmarks](#development-and-benchmarks).

## What changes in Komoot

- **Titles** can replace a name you typed. If you manually rename a tour after Routesmith has accepted a title, the next sync normally restores the accepted one. Use undo to protect a restored title.
- **Descriptions** summarize the ride in up to 250 characters. Routesmith fills blank descriptions and can revise its own text. It preserves your handwritten descriptions.
- **Stops** can include native Komoot places, existing community Highlights and custom labels. Routesmith preserves manually edited stops. Anyone who can view the tour may see the new notes.
- **Retained tours** keep their IDs, tracks, sport and visibility. Routesmith never submits a tour for replanning.

The summary shows verified changes, any problems and a run ID for reversible edits. When AI is used, it also shows request counts and an estimated cost if available. A repeat sync with unchanged tours and current checks needs no Komoot writes or AI requests. New routes, naming conflicts, changed rules or a scheduled recheck can trigger more work.

## Undo

`routesmith undo` restores titles, descriptions and stops from the latest verified rename or enrichment batch. To restore just one part, choose **one** of these commands.

| Command | Restores |
| --- | --- |
| `routesmith undo last:titles` | Previous titles |
| `routesmith undo last:descriptions` | Previous tour descriptions |
| `routesmith undo last:waypoints` | Stops, labels, stop notes, native places and Highlight links |

To choose a batch, replace `last` with the 16-character run ID from the sync summary. Omit the field suffix to restore all reversible edits in that batch. Routesmith selects the latest batch **before** filtering by field. If it has no matching changes or has already been restored, use the specific earlier run ID.

Routesmith skips tours that have changed since the batch and avoids restoring conflicting titles. Restoring a title protects it. Restoring either a description or a waypoint pauses **both** description and stop updates on that tour. These protections last until the track or sport changes. Undo cannot recover deletions.

## Daily sync on macOS

Scheduling is off by default. To enable it, first save your Komoot login and AI key with `routesmith login`. Then run `make schedule-install` as your logged-in macOS user. This installs a LaunchAgent for **08:00 local time**. Installation doesn't start a sync.

- To stop scheduling, run `make schedule-remove`. This removes the job, its settings and its dedicated runtime. Your logins, cache and history remain.
- To update the job after changing source code, account, model, endpoints or storage paths, run `make schedule-remove`, then `make schedule-install` with the desired settings. Updating the project's virtual environment alone leaves the scheduled copy unchanged.
- The job uses a separate installation under `~/Library/Application Support/Routesmith`. It saves the selected account and configuration at installation and retrieves secrets from Keychain at run time. It doesn't load shell profiles. Custom XDG paths must be absolute. An account mismatch stops the job.

The job requires a logged-in session and access to Keychain. It sends aggregate notifications for changes or failures. See [Apple's scheduling documentation](https://developer.apple.com/library/archive/documentation/MacOSX/Conceptual/BPSystemStartup/Chapters/ScheduledJobs.html) for sleep and shutdown behavior.

## Troubleshooting

| What you see | What to do |
| --- | --- |
| Interrupted sync or uncertain save | Run `routesmith` again. It checks pending operations against Komoot and holds back tours it can't verify. When it confirms a previous enrichment save, the summary includes the earlier run ID. |
| Interrupted undo | The next run resumes the undo first and then exits. Run `routesmith` again for normal maintenance. |
| Limited map data | Let the next sync retry. Routesmith can use cached areas, add verified Highlights and fill a blank description from route facts. It preserves existing notes when the required map evidence is missing. |
| Unclear stop data | Routesmith skips edits that require a reliable timeline. Check the affected route in Komoot if this persists. |
| Missing AI key | Run `routesmith login --ai` for the configured endpoint. A missing key can stop a run before writes when new titles need AI. |
| AI service error | Routesmith keeps current titles when it can't verify replacements. It can still compose descriptions from measured facts. Retry on the next sync. |
| Another operation is running | Wait for the active sync, undo or cache operation to finish. |
| Login fails despite saved credentials | Check for incomplete or stale environment credentials, then use the relevant `routesmith login` option. |

## How sync works

### Discovery and duplicate removal

Routesmith checks ownership, pagination and track completeness. It reuses route details only when they match the listing and revision. Incomplete discovery or analysis blocks new remote changes. Before applying a plan, it checks that the library still matches the listing.

Deletion requires a known matching sport and identical geographic coordinates in the same order, direction and GPX segments. Routesmith keeps reversed rides, detours, different sampling and routes for different sports. Similarity and AI scores have no role in deletion.

Immediately before each deletion, Routesmith reads both tours and both GPX exports again. It checks the exports against each other and the tours, saves a local snapshot, records the operation and verifies that the older tour disappeared and the newer one remains.

### Titles and ride descriptions

Routesmith measures distance, elevation, sustained climbs, terrain and surface composition. It compares related rides and uses mapped places to find distinguishing features. A river crossing alone doesn't establish riverside riding.

An AI analyst ranks the evidence, an editor proposes five titles and a curator reviews supported candidates. A grounded, unique current name can compete. Routesmith requires a score of at least 80/100, native place-name spelling and a maximum of 50 characters. It checks titles across the library, favors distinctive landmarks over generic suffixes and can add sport labels to distinguish closely matched rides. It reuses accepted titles and can reassess weaker ones when naming rules change.

For descriptions, AI selects and reviews measured facts. Local code assembles the wording and checks the result. A shorter location claim needs separate review if the original combined sentence is rejected. Route warnings such as ferries, restrictions and unsuitable sections take priority. When a dismount section reaches 300 m, the reported count includes shorter sections too. Surface percentages describe the whole route unless a specific interval is identified.

Generated descriptions and stops are due for review after 30 days, after relevant track, sport, title or writing-rule changes, or when missing map evidence needs another check. Valid saved text and icons can be reused.

### Places, waypoints and Highlights

On short rides, Routesmith favors distinctive landmarks. On longer rides, it looks for gaps between drinking water, food, bike repair and rail access. A café or a generic water point doesn't qualify as drinking water. The target is roughly one stop per 20 km, with some room for missing services and a budget of up to ten stops per pass. Existing useful stops count toward coverage.

- **Native places.** Routesmith matches an OpenStreetMap object against nearby Komoot map tiles and checks the place card independently. The place retains its mapped location. The route uses the original track sample. The saved timeline must confirm the same reference, name, category and location.
- **[Custom waypoints](https://support.komoot.com/hc/en-us/articles/10268757747738-Advanced-route-planning).** A verified label can stand in for an uncertain native match or carry an immediate climb cue or sourced cultural fact. Labels fit within 30 characters. An obvious label needs no extra note. Removing a generated label leaves the planner stop in place.
- **Highlights.** Routesmith keeps existing links and can link same-sport point Highlights from the library. It can also search up to four areas per eligible tour, rounded to a 0.02° grid. Dense or incomplete results are skipped. A new area match needs a single visit within 10 m, adequate quality and fresh verification. Sync never publishes a community Highlight.

New stops use unique interior points already on the saved track. Routesmith splits only plain routed planner legs, skips ambiguous points and avoids adding pins at planner warnings. For a mapped place, both the planner position and the track sample must be within 25 m of the feature. A pin cannot establish access, opening times or water quality.

### Save and verification

Routesmith journals changes and checks the affected tour before and after each write. It uses partial updates for titles and standalone descriptions. When a place and a blank planner stop share an index, a verified match can allow a description-only edit while preserving both stops.

Changing stops requires saving the full planner document to the same tour ID. Routesmith compares the timeline and an independent GPX export. It allows for Komoot's one-millisecond elapsed-time truncation by checking both the submitted document and the exact conversion result. Coordinates, elevations, directions and planner legs must still match. Undo checks the version Komoot actually saved.

A rejected edit can be followed by other edits once the affected tour is confirmed unchanged. An uncertain planner save pauses remaining edits. The [Komoot integration](https://pypi.org/project/kompy/0.2.0/) is unofficial. Komoot accepted a stale revision during integration testing, so separate readbacks cannot rule out simultaneous edits. Display varies by Komoot client.

## Providers and privacy

Private and friends-only tours use the configured services too. The following settings apply to manual runs. The [daily scheduler](#daily-sync-on-macos) uses its saved settings and Keychain credentials.

| Setting | Default or purpose |
| --- | --- |
| `KOMOOT_USERNAME` and `KOMOOT_TOKEN` | Account identifier and API token. Alternatively provide `KOMOOT_EMAIL` and `KOMOOT_PASSWORD` through a secret manager. |
| `OPENAI_API_KEY` | Key for the configured AI endpoint |
| `OPENAI_API_BASE` or `OPENAI_BASE_URL` | OpenAI SDK default endpoint. `OPENAI_API_BASE` takes precedence. Compatible endpoints need Chat Completions. Unsupported structured outputs fall back to locally validated JSON. |
| `OPENAI_MODEL` | `gpt-5.4-mini` for all stages unless overridden |
| `ROUTESMITH_ANALYST_MODEL` | Optional override for the title analyst only |
| `ROUTESMITH_PRICING` | Custom token rates for cost estimates |
| `ROUTESMITH_OVERPASS_URL` | [Private.coffee Overpass](https://overpass.private.coffee/) by default |
| `ROUTESMITH_NEXTGIS_KEY` | Optional [NextGIS](https://docs.nextgis.com/docs_ngcom/source/services.html) key for automatic map failover |
| `ROUTESMITH_NOMINATIM_URL` | Optional reverse-geocoding endpoint, disabled by default |
| `ROUTESMITH_WIKIDATA_URL` | [Wikidata Action API](https://www.mediawiki.org/wiki/Wikibase/API) by default. Set to `off` to disable or supply an HTTPS endpoint. |
| `ROUTESMITH_USER_AGENT` | Overpass and reverse-geocoder user agent. Defaults to the Routesmith version and project URL. Wikidata always uses the built-in identifier. |

Environment credentials take precedence over keyring entries. If you set any Komoot credential variables, supply a complete pair. An incomplete pair alone blocks keyring fallback.

**AI** receives extracted place names, route measurements, relative distances, validated titles and naming patterns. Prompts exclude account IDs, credentials, raw GPS tracks, private waypoint labels and existing free-text descriptions. Place names can still reveal the area of a ride.

**Overpass and NextGIS** receive batches of roughly 5 km map cells, which reveal an approximate area. Routesmith checks existing cells from either service first, then queries Overpass for missing areas. A configured NextGIS backup can take over immediately on primary server errors. Requests use pacing and bounded retries. Geographic data © [OpenStreetMap contributors](https://www.openstreetmap.org/copyright).

**Wikidata** receives public entity IDs and lookup options. Cultural notes require a direct Wikidata ID on the OSM object and a matching Polish or English name or alias. Routesmith checks structured facts such as a bridge's river, a fort's parent complex, architectural style, heritage designation or an unambiguous date. A park's inception date alone cannot establish its opening date. A temporary outage preserves existing cultural notes.

**Optional reverse geocoding** sends the start, end and farthest point to the selected endpoint at six decimal places. A custom endpoint can receive points from private tours. Routesmith skips the public Nominatim endpoint for non-public tours and makes no live public Nominatim requests during benchmarks. Review the [public usage policy](https://operations.osmfoundation.org/policies/nominatim/) before enabling it, especially for recurring runs.

### Cost estimates

The built-in rates in [usage.py](routesmith/usage.py) apply to `gpt-5.4-mini` and `gpt-6.2-sol` at the official OpenAI endpoint. These are stored estimates, with no automatic price updates or service-tier adjustments. Check [provider pricing](https://developers.openai.com/api/docs/pricing) and override the rates as needed. Missing rates or usage data produce an unavailable estimate.

Set `ROUTESMITH_PRICING` to a JSON object keyed by model name. Use USD per million tokens. If omitted, `cached_input` uses the input rate. For example, replace the model name and rates below with your provider's values.

```sh
export ROUTESMITH_PRICING='{"example-model":{"input":2,"cached_input":0.1,"output":10}}'
```

## Local data

Keep both SQLite files private. A single writer lock protects management operations across accounts.

| Default location | Contents |
| --- | --- |
| `~/.cache/routesmith/cache.sqlite3` | Downloaded routes, profiles, geographic lookups and candidate drafts. Set `XDG_CACHE_HOME` to change the cache root. |
| `~/.local/state/routesmith/state.sqlite3` | Accepted titles, supporting evidence, field ownership, paused updates, operation history, verification data and deletion snapshots. Set `XDG_STATE_HOME` to change the state root. |

Profiles and geographic lookups are eligible for reuse for 30 days. Older rows can remain on disk. `routesmith cache clear` clears derived data for **all accounts** and preserves the public geocoder pacing timestamp. It keeps logins, undo history, accepted decisions and deletion snapshots.

Keep the state file if you move machines or change storage paths. Deletion snapshots include route metadata and segmented GPX coordinates stored as JSON. Subsequent maintenance expires snapshots and resolved history after 365 days. Unresolved actions and the records that protect accepted titles and managed fields persist.

## Development and benchmarks

Run these commands from the checkout. The Makefile uses `.venv`.

```sh
make dev
make check
make benchmark
```

`make check` runs Ruff, formatting checks, basedpyright and offline pytest tests. [CI](.github/workflows/check.yml) also checks installed CLI help and runs the offline benchmark on Python 3.11 and 3.14. `make help` lists all targets.

| Command | Data and side effects |
| --- | --- |
| `make benchmark` | Offline simulation of 60 synthetic tours and separate regression cases. Checks exact matches, title diversity, evidence, briefings, model-stage counts and a second run with no per-tour reads, writes, AI, map calls or SQLite changes. |
| `make benchmark-saved` | Reads the live Komoot library and a local state snapshot. Verifies the listing before and after reading every planned tour. Prints aggregate JSON without AI, map requests, Komoot edits or persistent history changes. |
| `.venv/bin/python -m scripts.benchmark_live` | **Paid, read-only evaluation.** Reads the live library and reassesses up to five representative tours with fresh in-memory state, map services and AI. Reports proposed edits, evidence, scores, usage and estimated costs. Add `--all` to assess the full library. |

The saved-library report counts validated titles only when a matching, unprotected local decision passes validation. It measures repeated four-word openings with numbers normalized, place mentions and selected route facts. These checks cover only part of each description. Service coverage for rides over 50 km counts native cards and unchanged managed labels. Gaps include the start and finish. A ride with no matching marker contributes its full length.

The paid evaluation ignores saved decisions, pauses and caches. Its proposals can differ from the next sync. Its output can contain private locations, so keep it out of version control. Both live-library scripts accept `--help` without connecting to Komoot.

`make run` and `python -m routesmith` run **live sync** from the checkout by default. Use `make install` to update the installed command after source changes. The scheduler requires a separate reinstall.

Sync and undo exit with `0` for success, `1` for errors or postponed operations, `2` for invalid arguments and `130` for interruption. Limited map coverage or an unclear stop timeline alone can still return `0`. Check the summary for skipped work.

[MIT license](LICENSE)

# Verifying Komoot writes

**The standard desktop and worker can write to Komoot.** Signing in and refreshing the library only read the account. Use Preview for practice. Automated tests exercise the real request preparation and dispatch code with simulated responses, including irreversible duplicate removal.

The authorized live trial at [39cabba](https://github.com/edgard/routesmith/commit/39cabba59c88db771cbb44f54bf715fae62fca7a) changed one private planned route's title and restored it. Both name-only PATCH requests returned HTTP 200. Independent reads confirmed the requested names, two new revisions on the same route and unchanged metadata, planner evidence and GPX. The trial ended there. Description, combined text, stop and deletion requests have fixture coverage only. No live Full Auto or scheduled run was exercised.

## 1. Verify offline

Use the [development setup](../README.md#build-and-test) and the locked dependencies. Run these commands from the repository root.

```sh
cargo test --frozen -p routesmith-adapters --lib komoot::
cargo test --frozen -p routesmith-application --features synthetic
node --test scripts/ci/acceptance.test.mjs
```

[Check](../.github/workflows/check.yml) exercises PATCH, PUT and DELETE using an injected sender. Check its results on both Mac architectures, Windows and Ubuntu for the same commit. A passing fixture run cannot demonstrate what the provider will accept.

## 2. Verify an authorized account with reads only

Use a disposable OS profile and a dedicated Komoot account containing only test rides. Create a private planned tour with an exportable track. Disable scheduling and automatic deletion. Close other editors. Sign in through **Routesmith** and finish the first refresh. Quit without starting maintenance or signing out. Preview uses a simulated account and cannot supply this session.

Set `ROUTESMITH_QA_ACCOUNT` and `ROUTESMITH_QA_ROUTE` locally to the expected decimal account and tour IDs. Keep those IDs private. For a profile with just one disposable account and one private tour the [GET-only probe](../crates/adapters/src/komoot/controlled.rs) also accepts the selectors `active` and `first-private`. Run this outside CI on the same OS user with the vault unlocked.

```sh
cargo test --frozen -p routesmith-adapters --lib komoot::controlled::read_only_preflight -- --ignored --exact --nocapture
```

Require **one test passed**, unchanged membership, revision, fields and geometry, and a matching independent GPX export. The probe reads the account listing and inspects the selected private tour. It builds a title-only patch in memory. It never submits one. A false **Complete planner** result blocks stop edits even if the basic legs decoded. A pending route update, unsupported waypoint or unmatched timeline is a reason to block a stop edit. Use a newly planned private test ride with no pending update and a plain routed leg for the planner trial. A true result still requires a unique interior sample and an eligible routed leg.

If the probe fails, preserve only the failing stage and sanitized error. Correct the adapter and add an offline fixture before retrying. Never share credentials, authorization headers, vault contents, raw provider responses, track files or screenshots of private routes.

## 3. Establish the write contract

### What carries over from the CLI

The [CLI at 95652c6](https://github.com/edgard/routesmith/blob/95652c6/routesmith/komoot.py) used `kompy` 0.2.0 for renaming and deletion, and sent its own metadata requests. The [Rust transport](../crates/adapters/src/komoot/transport.rs) targets the same `https://api.komoot.de/v007/tours/{id}` endpoint using the signed-in account and its session. The desktop has no dependency on the Python client or its data. [Komoot offers no public API](https://support.komoot.com/hc/en-us/articles/10805168381210-komoot-API-for-partners). Treat the observed request shapes as unverified until tested with authorized access.

| Change | CLI behavior | Desktop verification |
| --- | --- | --- |
| Name | One PATCH with `name` | Verified in the local adapter trial above, including the inverse change. |
| Description | Separate PATCH with `description` | Verify standalone and combined text updates separately. A combined PATCH was not the CLI rename path. |
| Waypoint | Full planner PUT | The [CLI](https://github.com/edgard/routesmith/blob/95652c6/routesmith/edits.py) anticipated a millisecond conversion on save. It also matched timeline events by coordinate index. The desktop requires exact timing and a verified event for every path row. Investigate differences on disposable fixtures before any planner change. |
| Duplicate | DELETE on the older ID | Prove absence and preservation of the newer route independently. A rename trial grants no deletion authority. |

### Run an isolated title trial

The [manual Rust test](../crates/adapters/src/komoot/transport/trial.rs) is compiled only into the adapter unit-test binary. It refuses CI. It is separate from the desktop and worker and requires explicit authorization for each trial.

Use a disposable private planned route whenever possible. Obtain the rider's permission for the temporary rename and its inverse. Quit the desktop without signing out, close other editors and disable scheduled sync and automatic deletion. Leave other sync tools idle. This test takes the desktop writer lock, checks the active account and keeps a separate private SQLite checkpoint under `title-trial` in the desktop data directory. The trial does not appear in desktop History.

**The following command makes live changes.** Set `ROUTESMITH_QA_ROUTE` to an approved numeric tour ID. Only when the rider has explicitly authorized selection of any eligible private ride, use `choose-private` to pick the shortest suitable one. It excludes archived and favorite routes, unknown sports, and collisions with either name. If supplied, `ROUTESMITH_QA_ACCOUNT` must match the numeric active account. The selectors `active` and `first-private` belong only to the earlier GET-only probe.

```sh
ROUTESMITH_QA_TITLE=once ROUTESMITH_QA_ROUTE="$APPROVED_PRIVATE_TOUR_ID" \
  cargo test --frozen -p routesmith-adapters --lib komoot::transport::trial::private_title -- --ignored --exact --nocapture
```

The first invocation can select, pin and verify the route, then append ` (QA)` and restore the original title using one session lookup. Each PATCH can contain only `name`. Before either send the test reloads the exact target and verifies its account, revision, visibility, planner, metadata, GPX and name reservations. It saves pending intent before dispatch. Look for both **Renamed** and **Restored** with verified readbacks. Komoot may retain a later modification timestamp. A second `once` invocation cannot start another trial after a pin exists.

Each inspection compares full tour details before and after the independent GPX download. A change to instructions, surfaces or timing blocks the next request even if the revision and map look identical. The comparison ignores regenerated previews, creator profile details and temporary navigation URLs. Ownership is checked separately.

Use the same test name with the following operations for staged execution or recovery. Remove the route selector for all operations except `pin` and `once`.

| `ROUTESMITH_QA_TITLE` | Effect |
| --- | --- |
| `pin` | GET only. Save a private snapshot. Can replace an unsent pin or a completed restoration. |
| `round-trip` | Submit the temporary name on the saved pin, then restore after independent verification. |
| `check` | GET only. Reconcile the existing record. A matching late commit can be verified without another send. |
| `restore` | Submit only the inverse after a verified rename. The exact renamed revision must still match. |

If interrupted or uncertain, use **check** first. Never repeat a pending PATCH, change the target, delete the private record or assume an unchanged early read excludes a late commit. A rejected request cannot authorize another write. If the test still cannot verify the result, inspect the pinned ride through Komoot before deciding how to recover. Never share credentials, private snapshots or tour details.

### Remaining trials

| Trial, in order | Evidence required before proceeding |
| --- | --- |
| Description alone and both text fields together | Each PATCH includes only the selected keys, `name` or `description`. Verify a new revision on the original ID, the exact new text, unchanged unselected fields and track. Restore each field separately and confirm the rider's original values. |
| One custom point, then one existing point Highlight | Verify the [planner projection](../crates/adapters/src/komoot/transport/document.rs) on a plain routed leg. PUT must preserve coordinates, times, elevation, directions, surfaces, way types, existing visits and unrelated metadata. Check the stop's position, label and reference in a fresh timeline and independently exported GPX geometry. Undo must rejoin the original leg exactly. |
| A separately authorized disposable duplicate | Use two private test copies with identical sport, direction, samples and segment boundaries. Confirm the older numeric ID and losses before DELETE. Require two complete consistent inventories, a direct 404 for the removed ID and unchanged fresh detail and GPX for the higher ID. Deletion is permanent. |
| Foreground and scheduled Full Auto | In isolation verify that deletion is off by default, withdrawal stops unsent removals, stale jobs cannot run and History distinguishes verified, rejected and unresolved operations. Exercise timeouts, delayed commits and crashes with controlled responses. |

The current planner supports a single continuous track, one reversible split, ordinary points, custom Info markers and matched point Highlights. Segment Highlights, other linked places, multi-segment tracks, incomplete timelines, ambiguous visits, unrecognized document fields and missing resources block a planner save. An unavailable or low-quality Highlight cannot be silently replaced with a custom point.

Leave stops unchecked if saving would lose even one millisecond or if route annotations refer to invalid samples. Text changes can still be checked separately. For a text-only save, verify all unedited route data even when the planner cannot be decoded.

Do not approve changed metadata or rerouting. For ordinary desktop operations, stop editing and use **History → Check status** after any uncertain result. An unchanged early read cannot exclude a late commit. See [recovery](recovery.md).

## 4. Record the results

Keep a private report of the full commit, target OS and architecture, build checksum, operation category, observed result and recovery outcome. Omit account and route identifiers. Record only the operations actually exercised. Keep [installer results](verification.md#connected-installers) separate from live provider evidence.

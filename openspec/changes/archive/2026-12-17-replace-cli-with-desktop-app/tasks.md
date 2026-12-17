# Tasks

## 1. Start a new desktop product

- [x] 1.1 Create a new Cargo workspace with domain, application and adapter crates plus a Tauri 2 host and private worker. Verify both binaries build from the new sources alone, with no inherited application code, public CLI or compatibility layer.
- [x] 1.2 Bundle the Svelte, TypeScript and Vite frontend locally. Confirm that launch opens first connection for a new profile and that the installed app needs no development runtime.
- [x] 1.3 Define typed commands, opaque tokens for plans and ordered account and job events. Test reattachment and stale events. Reject renderer-supplied mutation bodies and arbitrary file, network, SQL or shell commands.
- [x] 1.4 Set up independent macOS, Windows and Linux test jobs with synthetic account, service and track fixtures. Require deterministic offline runs with outbound writes disabled.
- [x] 1.5 Create reusable Doop layouts, the vector hairpin mark, slanted wordmark, type and color tokens, controls and dialogs. Check licensed local assets, 16 and 24 px icons and the 1440 × 940 sidebar, cover, title and footer coordinates across sections.

## 2. Keep desktop state private

- [x] 2.1 Create separate per-user desktop roots and account markers for organization and journal, summary and download databases. Test clean startup, owner-only permissions including sidecars and temporary files, and isolation from other software.
- [x] 2.2 Add integrity checks for established state. Simulate missing and damaged stores. Permit disposable data rebuilds and block remote writes on missing or unreliable ownership or recovery evidence.
- [x] 2.3 Coordinate conflicting operations with one cross-process writer lock. Test two accounts, window and worker contention, cache clearing and organization changes. Confirm inspections never prune or update records.
- [x] 2.4 Implement separate account-bound deletion policy storage and revision checks. Prove withdrawal can complete while the writer is occupied and a stale grant cannot be reused.
- [x] 2.5 Provide read-only paths and all-account download size, confirmation and clear controls. Verify cancellation, zero state, refetch and survival of organization, pacing, undo, local map packages, backups and exports.

## 3. Connect a fresh account and load the library

- [x] 3.1 Use Keychain, Windows Credential Manager and Secret Service under the new product identity. Test verified secret storage, a locked vault and redacted events and logs without persisting passwords or using plaintext fallbacks.
- [x] 3.2 Build fresh Komoot sign-in, scope disclosure and optional separate provider setup. Check that first use neither scans other installations nor starts paid analysis, maintenance or daily jobs.
- [x] 3.3 Create independent connection editors and reconnect controls. Test preserving blank keys, isolating secrets by endpoint and changing one service without resetting others.
- [x] 3.4 Add advanced model, analyst, pricing, evidence endpoint, user agent and local map settings. Validate destinations and rates, clear overrides and show effective destinations, paths and unavailable estimates.
- [x] 3.5 Stage and verify account changes with worker exclusion and confirmed schedule suspension. Test busy, canceled, failed and successful switches, returning to the first account, revocation of prior authority and isolation of drafts, plans, progress and records.
- [x] 3.6 Read the complete paginated owned planned inventory including private and friends-only tours. Test missing pages, inconsistent revisions, account changes, foreign tours, completed activities and verified absence of a route.
- [x] 3.7 Add read-only Refresh, freshness and retry to Library. Exercise first load, a verified empty account, an incomplete refresh and offline reopening with cached results. Assert no paid requests or remote writes.
- [x] 3.8 Connect the shared navigation and Library & data editor. Test default List, saved opening view, home and unit previews, Save, Revert, unsaved navigation and return to All routes on relaunch.
- [x] 3.9 Exercise independent Komoot sign-out, cancellation, busy refusal, failed suspension and failed vault removal. Verify Back is cleared, only the matching session is removed and fresh sign-in restores private organization and unresolved evidence with both opt-ins off.
- [x] 3.10 Test explicit AI and NextGIS credential removal separately from a blank edit. Verify readback, unrelated services, affected schedules and setup prompts. Exercise a failed refresh, same-account reconnection and verified empty results after dismissing each banner.

## 4. Browse and organize routes

- [x] 4.1 Build one account and route ID index for the sidebar, details, List and Grid. Check collection counts independently of temporary searches, route facts, consistent selection styling, missing evidence and truncated long names with accessible full text.
- [x] 4.2 Combine folded name, place, folder and tag search with sport, distance, ascent, Near home and review status. Test Polish letters, threshold boundaries, all status choices, stable sort ties, totals and no matches in Archive.
- [x] 4.3 Add the offline home chooser and segment proximity predicate. Verify ambiguous and unknown places, clearing home, crossings from outside and equivalent radii of 5, 10, 20, 30 and 50 km in both unit systems.
- [x] 4.4 Implement the three built-in smart folders and saved queries bound to scope and stable IDs. Verify dynamic membership after a refresh, unit change, move, tag edit, home change and Archive search.
- [x] 4.5 Build Organize and sidebar creation for folders, tags and smart folders. Test rename, criteria changes, deletion preview and cancellation, unfiling and assignment removal including archived members, protected built-ins, cycles and dependent queries.
- [x] 4.6 Apply favorites, single-folder moves and multi-tag additions and removals atomically. Check all affected views, persistence and account isolation without changing Komoot or contacting AI.
- [x] 4.7 Implement explicit selection, select all matching, partial and clear states and selection footers. Test filters narrowing a selection, collection changes clearing it, view switches, cancellation and commands limited to selected IDs.
- [x] 4.8 Confirm Archive and Restore locally. Verify counts, preserved organization and history, omission from all ordinary maintenance, stale plan invalidation and return to active membership without running sync.
- [x] 4.9 Export only current-account organization and preview replacement from a same-format backup. Check missing routes, unaffected Archive and favorite flags on newer routes, remaining valid assignments and the resulting automation scope. Reject wrong account, invalid references, malformed content, cycles and stale preview without partial changes.
- [x] 4.10 Preview GPX filenames and totals and export to a native destination. Test cancellation, safe names, collisions, partial failure, missing elevations, exact point and segment preservation and rejection of changed source evidence.
- [x] 4.11 Page and virtualize the library with revision and query generation checks. Benchmark 10,000 routes in all views, recording memory and refresh cost. Verify 95th percentile filter response under 200 ms on a documented machine and reject out-of-order results.
- [x] 4.12 Exercise Archive changes to a keeper and a copy separately in every view, detail, saved search, status filter and queue. Check that badges and eligibility follow active IDs, including after an equal-count backup exchange with named routes moving both ways.

## 5. Compare routes and inspect evidence

- [x] 5.1 Render recorded tracks on one aspect-preserving projection with a track-only default. Test an optional attributed local map package, missing coverage, invalid files, unavailable tracks and zero implicit tile requests.
- [x] 5.2 Implement visibility, isolate, show all and keyboard-accessible area selection. Check segment crossings, hidden routes, no visible traces, displayed totals and unchanged bulk selection.
- [x] 5.3 Connect named reference comparison from details, per-route differences and eligible Review and duplicate actions. Verify hiding the reference recomputes labels and values and Back restores the originating scope and focus.
- [x] 5.4 Link the distance cursor, stop annotations, overlay and profile by pointer and keyboard. Verify segment gaps, missing samples, unit conversions, marker clearance and expansion and return.
- [x] 5.5 Compare Library Map, Review and Duplicates against Doop. Measure equal 1120 × 412 px panels, 24 px insets and a separate 94 px Review profile at reference size. Check resized alignment and non-color cues.
- [x] 5.6 Follow a filtered, reordered comparison from details, hide its named reference and return. Verify ordered visible matches, differences, focus, selection and scroll in both unit systems. Reopen a locally changed favorite and check its actions and facts.

## 6. Analyze and protect rider contributions

- [x] 6.1 Build new read models for details, planner legs, ordered segmented coordinates, visibility, sport, elevation and independent GPX exports. Test missing evidence, signed coordinates and revision drift before planning.
- [x] 6.2 Separate all owned routes, active routes and displayed results. Verify archived titles and retained copies still affect uniqueness and incomplete discovery blocks every new write.
- [x] 6.3 Implement paced, attributed map and Wikidata evidence collection with retry, freshness and coverage states. Test approximate NextGIS fallback only with consent and deduplicate affected-tour counts across deferred fields.
- [x] 6.4 Default reverse geocoding off. Test public Nominatim exclusions, explicit private point consent per custom endpoint, revocation on change and exclusion of the saved home center.
- [x] 6.5 Allowlist AI route facts and place names. Assert no secrets, identifiers, private labels, raw tracks or free text leave through requests or diagnostics. Test model selection, usage, missing rates and provider failures.
- [x] 6.6 Validate analyst, editor and curator suggestions for evidence, uniqueness, 80/100 minimum and 50-character maximum. Test an unselected or archived name collision, a rename cycle and changed dependencies.
- [x] 6.7 Track title ownership from desktop verification. Test first-seen nonempty names, blanks, desktop-managed names, later manual edits including clearing, restored names, Keep current and track or sport changes.
- [x] 6.8 Generate grounded descriptions up to 250 characters and stop labels up to 30. Verify rider edits, warnings and measured evidence survive. Reject a description that depends on a skipped stop.
- [x] 6.9 Validate stop attachment and existing same-sport point Highlights. Test bounded discovery, a unique interior visit within 10 m, stale, low-quality, dense or ambiguous evidence and preservation of existing links without publishing.
- [x] 6.10 Track 30-day freshness and retries independently by field. Test disabling and re-enabling a category, the shared pause after a description or stop restore and a warm unchanged run with no per-tour calls or maintenance database churn.
- [x] 6.11 Test stopped, failed, empty and retried analysis with provider setup and partial charges. Reconcile checks, skipped routes, billable requests and proposals with Library and History.

## 7. Choose review or automation

- [x] 7.1 Add Analyze routes with active count, provider and cost disclosure, setup link, progress, cancellation and retry. Exercise first suggestions, no suggestions and partial or failed analysis. Verify no remote edits or changes to accepted ownership.
- [x] 7.2 Create one ordered Review queue with one entry per eligible route. Verify account, position, picker, direct entry, filtered-library scope, Back, Next and terminal return with invalid or completed entries removed.
- [x] 7.3 Show current and proposed fields with reasons, map evidence and persistent per-route drafts. Test protection, Keep current, checkbox counts, zero selection, all seven nonempty field combinations and Apply title only.
- [x] 7.4 Bind plan tokens to account, evidence, inventory, archive, category and policy revisions. Test drift, restart, cross-account use, rejected dependencies, double submission and reopening the affected proposal without silently expanding it.
- [x] 7.5 Connect Automation and Full Auto to saved categories, daily schedule and notification preferences. Test defaults, Save, Revert, pending drafts and accurate scope, cost, last run and next run displays.
- [x] 7.6 Run the same policy for foreground and worker jobs over all active routes. Test missing required credentials, unrelated filters, unapproved pairs, every category subset and checks-only and deletion-only operation with no paid editing analysis.
- [x] 7.7 Show actual phases, totals, verification and stop or close behavior. Verify results link to the correct History run and that successful Review offers the next eligible route or a return to the originating detail.
- [x] 7.8 Verify the eight-entry example and seven remaining entries after removing only the older copy. Traverse every entry in both units with Next, Back and the picker. Check protected titles, evidence and preserved drafts.
- [x] 7.9 Exercise all seven nonempty title, description and stop selections, the alternate title and a partial revisit. Check verified fields cannot repeat, unresolved submissions stay blocked and changed remaining proposals return for approval.
- [x] 7.10 Check all eight saved edit subsets with daily sync on and off and deletion separately allowed or withheld. Compare launch disclosure, worker policy, filters, Review skips, resulting operations and matching History.

## 8. Review and authorize exact removals

- [x] 8.1 Match known sport and exact ordered segmented coordinates across the inventory. Test reverse, near, split, unknown-sport and three-copy examples, highest numeric keeper and archived keeper or copy exclusions.
- [x] 8.2 Connect pending pairs to all views and History. Check quick and expanded comparisons, actual metadata and losses, active pair return, accurate remaining badges and an empty queue.
- [x] 8.3 Confirm manual removal once per identified pair. Verify cancellation and Keep both for now leave it pending, show future scheduled exposure and allow withdrawal of permission. Automatic consent must never skip manual confirmation.
- [x] 8.4 Implement independent account-specific opt-in and withdrawal across Settings, Full Auto and progress. Test all four schedule and permission states, unsaved drafts, switch and return, mid-run revocation and no mid-run grant escalation.
- [x] 8.5 Bound foreground removal to the displayed candidate and keeper identities and versions. Test zero shown, changed IDs at equal count and changed revisions. Verify scheduled jobs derive their own fresh candidate set.
- [x] 8.6 Preflight required providers and both fresh details and exports. Verify a private snapshot and journal exist before authorization and dispatch, check revocation races and fail closed on insufficient evidence.
- [x] 8.7 Verify disappearance and an unchanged keeper before advancing inventory or dependent edits. Test failed and uncertain responses, restart, partial groups and removal of stale badges and restore links without copying local metadata.
- [x] 8.8 Change only a local favorite, tag, folder or undo checkpoint after manual confirmation, including via backup replacement. Require a fresh loss preview and approval under the writer lock. Race withdrawal before and after sending and verify the outcome separately from the grant.

## 9. Verify writes and recover interrupted work

- [x] 9.1 Use one journaled mutation path with preflight per dependency group. Test pending intent before each dispatch, private checkpoint persistence, cancellation boundaries and independent work after a confirmed rejection.
- [x] 9.2 Use narrow title and description updates and full original-ID planner saves only for stop changes. Verify a reversible plain-leg split and exact inverse join with unchanged geometry, elevation, direction, sport, visibility and unrelated fields.
- [x] 9.3 Compare timeline and planner readback with the expected state and independent GPX. Test explicit second and millisecond conversion, unexpected differences and absence of replanning.
- [x] 9.4 Reconcile interrupted requests by readback. Inject failure before dispatch, after dispatch and before checkpoint commit. Classify applied, unchanged and unresolved outcomes without replay, and block affected dependent work.
- [x] 9.5 Build account-specific History summaries and run details. Check actual before and after values, unique route counts, per-field outcomes, live pair links, usage and unavailable cost for analysis, unchanged, stopped, failed and successful work.
- [x] 9.6 Preview restore by original run, route and field, persist exact approved operations and verify each inverse without AI. Test skipped conflicts, unavailable deletions, unrelated fields and distinct route and field counts.
- [x] 9.7 Exercise title-only and mixed restores on one and four routes in different orders. Keep original checkpoints immutable, advance expected state only on verified readback and reject later external drift. Verify remaining edits link to their source.
- [x] 9.8 Require explicit History resolution after a stopped or crashed restore. Test Check status, narrowed resume, archived-route confirmation and ending remaining work. Assert no Review, Full Auto or worker path resumes edits automatically.
- [x] 9.9 Expire resolved records and deletion snapshots after 365 days. Confirm unresolved evidence and protections survive and removed history leaves no broken links.
- [x] 9.10 Inject a timeout with unchanged first readback and a late commit for edits, restores and removal. Verify no replay or dependent write, repeated status checks, proof of non-application and exactly one verified result on the original run.
- [x] 9.11 Exercise chains, unauthorized predecessors, cycles and dependent titles in both directions. Check the order of successful writes, retained name collisions and absence of temporary renames.
- [x] 9.12 Check retained text against restored stops and restored text against missing stops at preview, dispatch and resume. Test explicit combined approval, partial History, cancellation, ending unissued work and a mixed run containing a permanent deletion.

## 10. Schedule optional daily runs

- [x] 10.1 Register and verify a per-user LaunchAgent, Task Scheduler task or systemd user timer. Test default off, 08:00 local default, edited times, disabled or unavailable scheduling and removal without invoking maintenance.
- [x] 10.2 Run the private worker in a signed-in session with the window closed. Test locked vault, stale account or profile, ambient overrides, writer contention, destination rebinding and absence of prompts, credential arguments or interactive drafts.
- [x] 10.3 Enforce one scheduled run per local date. Verify clock changes, repeated triggers, missed days, real next run and recorded outcomes with no catch-up writes.
- [x] 10.4 Limit notifications to fixed status and aggregate counts when changes or attention warrant them. Check muted, unavailable and unchanged cases and full private History in each case.
- [x] 10.5 Verify repair, suspension and removal affect only this product’s registration. Test failed OS operations, switching accounts while scheduled and returning without automatic reactivation.
- [x] 10.6 Test retired registration revisions after time, account and service changes, failed cancellation and rebinding. Race duplicate triggers and crash after claiming a date. Verify no provider access for stale launches, one durable claim across clock changes and correct next-run display.

## 11. Verify installed desktop releases

- [x] 11.1 Build the unsigned universal macOS DMG, Windows x64 per-user installer with WebView2 handling and Ubuntu 24.04 x86-64 Debian package with WebKitGTK dependencies. Check package contents, clean launch, removal and retained data on both Mac architectures, Windows Server 2025 and Ubuntu. Provide a separate disposable Windows 11 x64 verification kit.
- [ ] 11.2 Exercise the named Doop flows on all three platforms at 1440 × 940, 1280 × 800 and 1024 × 720, with 150% text, both unit systems, keyboard, screen reader and reduced motion. Verify drawer, focus, scrolling, maps, covers and dialogs.
- [x] 11.3 Run a fresh synthetic account through refresh, organize, analyze, selective save, partial restore and restart. Include archive during review, offline reopen, clear downloads, backup replacement and an account round trip. Check every count and surviving permission.
- [x] 11.4 Run foreground and signed-in scheduled scenarios against controlled fixtures. Include withdrawal during dispatch, pending duplicates, stale bindings and interrupted restore. Gate live mutations on passing evidence, verification and consent checks on every target.
- [x] 11.5 Document supported systems, new installation, service privacy, costs, local organization backup, independent external jobs, scheduling and recovery. Verify uninstall and failed-release procedures preserve remote routes and recovery evidence and distribute only the new desktop product.
- [x] 11.6 Check the compact Doop references at 1280 × 800 and 1024 × 720 and test 150% text on all three platforms. Measure aligned covers, equal map heights, visible focused controls, long dialog scrolling, keyboard return and destructive cancellation.
- [x] 11.7 Keep platform window controls native. Verify the Mac overlay against the brand, drawer, map actions and compact headers. Check desktop contrast handling and keep client measurements independent of system captions.
- [x] 11.8 Run the local GET-only Komoot preflight. Compare both elevation sources, build an in-memory title-only request and verify unchanged membership, revision, fields and geometry. Keep this probe read-only.
- [x] 11.9 Enable all supported Komoot changes in the standard desktop, worker and unsigned packages. Verify text, planner and deletion requests with an injected sender, exercise the connected UI with fixtures and retain consent, recovery and Preview isolation.

Deferred verification is recorded in the [platform checks](../../../../docs/verification.md) and [Komoot trials](../../../../docs/komoot-verification.md).

## 12. Prepare the first desktop release candidate

- [x] 12.1 Align the package versions, use upgradeable native versions, declare the macOS minimum and exercise reopening a retained desktop profile with its job, history and organization.
- [x] 12.2 Review saved credentials, endpoint privacy, stale approvals and cancellation at dispatch. Add regression tests and check the locked npm and Rust dependencies.
- [x] 12.3 Gate future publication on a separate manual decision, an existing matching tag and tests of the exact installers. Test the version and checksum guards. Provide free verifiable checksum signatures without paid platform credentials.
- [x] 12.4 Document the candidate, integration risks, verification and recovery. Keep provider evidence separate from installer checks.
- [x] 12.5 Verify standalone and combined text changes and their inverses on explicitly identified disposable private plans.
- [ ] 12.6 Verify a custom waypoint and an eligible point Highlight, including exact restoration, on disposable private plans with complete planner evidence.
- [x] 12.7 Verify removal of just the older disposable private duplicate, prove absence independently and reread the unmodified keeper.
- [x] 12.8 Exercise live foreground and scheduled Full Auto in isolation from real rides. Do not start account-wide automation in a mixed library.

## Deferred at archive

- **11.2** Automated layout and accessibility checks cover the hosted targets. A full spoken walkthrough and an interactive Windows 11 pass remain open.
- **12.6** A custom Info waypoint was added and restored on a disposable private route. The account had no eligible point Highlight, so a linked Highlight insertion and restore remain unverified.

# native-desktop-preview Specification

## Purpose

Give maintainers a disposable native Routesmith workspace to test the library, map, review and recovery workflows and compare both desktops under reproducible conditions. Local evaluation covers Apple silicon macOS only. Requirement I defines how to report secondary CI results.

## Requirements

### Requirement: A. Isolated offline desktop
The preview SHALL run as a separately identified Rust desktop application using only disposable synthetic account data and local assets. Its build and execution MUST leave the production desktop, worker, profiles, credentials and schedules untouched.

#### Scenario: Launch and remove the preview beside the installed app
- **WHEN** the automated check launches Routesmith Native Preview offline, exercises all preview actions, exits and removes it
- **THEN** the preview has its own identity, indicates offline operation and makes zero provider, geocoding, AI, telemetry or tile network requests
- **AND** there are zero reads or writes to production account data, vaults or scheduler registrations
- **AND** the next fresh process starts with the original fixture and the installed app still uses its original profile

#### Scenario: Verify native independence
- **WHEN** automation builds the preview from a clean checkout and inspects its dependencies and running processes
- **THEN** it needs no Node, npm, JavaScript runtime, Tauri, Wry, WebKitGTK, WebView2 or embedded browser
- **AND** the production desktop and worker retain their original release features and dependency graphs

### Requirement: B. Consistent Routesmith layouts
The preview SHALL use the cycling artwork, hairpin mark, pine and yellow palette, typefaces, action hierarchy and shared geometry of the existing desktop across Library, Review, Duplicates, Full Auto, History and Settings.

#### Scenario: Compare equivalent surfaces at normal text size
- **WHEN** each implemented surface is measured in logical pixels at 100% text
- **THEN** navigation, cover height and map height match the following values within one logical pixel

| Client size | Navigation | Cover | Map |
| --- | --- | ---: | ---: |
| 1440 × 940 | 320 rail | 168 | 412 |
| 1280 × 800 | 264 rail | 144 | 328 |
| 1024 × 720 | 304 drawer with no permanent rail | 144 | 295.2 |

- **AND** at 1440 × 940 the Library List and Grid, Full Auto, History and Settings headings use 44 px type at (360, 60) with 84 px bottom action bars
- **AND** Library Map, Review and Duplicates share a 1120 × 412 viewport at that size, with Review's 94 px profile outside it
- **AND** map controls share a 24 px top inset, increasing to 36 px on compact or expanded macOS maps

#### Scenario: Change units and text scale
- **WHEN** automated layout checks measure each implemented surface on the local Apple silicon Mac at all three sizes with metric and imperial units at 100% and 150% text
- **THEN** all 12 combinations per surface show aligned equivalent headers, consistent units and reachable actions without overlaps or clipped controls
- **AND** longer content scrolls into view, compact navigation returns focus, and truncated titles expose their full accessible names

### Requirement: C. Library and reversible review
The preview SHALL preserve the rider's library context through browsing, comparison, review, verified title editing and restoration in the offline account.

#### Scenario: Switch views and inspect a route
- **WHEN** a rider chooses a smart folder, searches, filters, sorts, selects routes, opens details and switches among List, Grid and Map
- **THEN** all views share ordered matches, folder counts and explicit selection, and returning restores the focused route and scroll position when still present
- **AND** favorites, the comparison reference and visibility on the map can change independently of bulk selection

#### Scenario: Verify the nine-step offline workflow
- **WHEN** the automated workflow completes the following sequence on a fresh fixture
- **THEN** each checkpoint succeeds in order

| Step | Action | Expected result |
| ---: | --- | --- |
| 1 | Open the offline library | 9 active and 2 archived routes |
| 2 | Favorite Lakeside gravel | Its favorite state changes |
| 3 | Refresh | The favorite survives |
| 4 | Analyze the nine active routes and open consolidated Review | 8 unique entries, including River meadows with its personal title unchecked |
| 5 | Inspect route 1000, deselect Description and Stop and explicitly select its proposed title | The individual preview covers only the chosen title of River meadows, not selections on other routes |
| 6 | Activate the displayed single-route save once | Only that title is verified and recorded, with no second confirmation or result dismissal |
| 7 | Open History and preview restore | One field on one route, run and account visible, Cancel initially focused |
| 8 | Confirm restore | The original title is verified |
| 9 | Revisit History and reopen the same disposable library | The restore links to the original run and the favorite survives |

- **AND** IDs, track segments, coordinates, elevations, planner data and unrelated fields survive both operations, allowing revision changes
- **AND** subsequent ordinary analysis leaves the restored title protected until the route changes or an explicit override applies

#### Scenario: Retain a draft through comparison and cancel removal
- **WHEN** a rider edits a partial proposal, navigates the queue, opens the exact pair once, inspects the summary and full differences on the same surface and cancels removal
- **THEN** both copy 994 and keeper 1000 remain, no removal is dispatched, and focus returns to the invoking control
- **AND** the draft survives for the same account, route, revision and proposal and is invalidated when any of those identities change

#### Scenario: Refuse obsolete authority
- **WHEN** a confirmation is cancelled, reused, presented in a reopened session or made stale by a changed account, version or relevant permission
- **THEN** it authorizes zero further writes and the rider must obtain a fresh preview

### Requirement: D. Correct results at library scale
The preview SHALL compute totals and explicit selection over the complete matching library and reject obsolete results regardless of page size, result count or query repetition.

#### Scenario: Select all and narrow after refresh
- **WHEN** the 10,000-record query fixture is searched for krakow with Near home, Gravel and distance below 50 km, then all matches are selected
- **THEN** 2,500 routes including ID 9948 total 60,000 km and 1,250,000 m of ascent
- **WHEN** ID 0 is removed, the others reversed, ID 10000 added and the distance narrowed to below 30 km
- **THEN** 1,500 routes match and 1,499 remain selected, including 9928 and excluding 0, 10000 and 9930

#### Scenario: Receive results out of order
- **WHEN** a refresh swaps equal-sized sets, a query is reissued identically or another account opens while older work is pending
- **THEN** only the latest valid results, totals, folder counts, geometry, drafts and status messages are visible
- **AND** no late page, tile, job event or dialog can restore previous account state

### Requirement: E. Interactive performance
The preview SHALL meet the mandatory limits on the reference host using correct displayed results. Desired values guide evaluation. Each workload is assessed independently.

#### Scenario: Exercise release builds on fixed fixtures
- **WHEN** both release builds are measured at 1440 × 940 and 100% text on the reference 16 GiB Apple M4 using the display's current refresh rate
- **AND** the same positive refresh rate is recorded for both builds across the matched runs
- **THEN** the following limits apply to the median of per-run p95 timings unless another statistic is named

| Workload | Mandatory | Desired |
| --- | ---: | ---: |
| 10,000 overview routes, List filter | ≤ 50 ms | ≤ 20 ms |
| 10,000 overview routes, Grid filter | ≤ 50 ms | ≤ 20 ms |
| 10,000 overview routes, Map area apply or clear | ≤ 100 ms | ≤ 50 ms |
| 10,000 mixed-detail routes, List and Grid filters separately | ≤ 100 ms | ≤ 50 ms |
| Mixed-detail area apply or clear | ≤ 200 ms | ≤ 100 ms |
| 50,000-point elevation cursor | ≤ 33 ms | ≤ 16.7 ms |
| Continuous scroll frame interval | ≤ 25 ms | ≤ 16.7 ms |
| Launch to interactive standard library, median | ≤ 1.5 s | ≤ 750 ms |
| Settled idle CPU, mean as a share of one core | ≤ 1% | ≤ 0.5% |
| Maximum live route rows or cards in each view | < 80 | < 50 |

- **AND** each view reaches the first, last and first record again with correct positions and counts
- **AND** missing, stale or incorrect frames cannot count as successful samples

#### Scenario: Preserve the display configuration
- **WHEN** the benchmark records the active display rate for each run
- **THEN** any matching rate, including 144 Hz, satisfies the refresh-rate condition without changing display settings or rescaling the timing limits
- **AND** if the rate is missing, invalid or inconsistent, the affected comparison remains unverified and the raw runs are retained

### Requirement: F. Faithful offline cartography
The preview SHALL display and query the original route geometry consistently across Library, Review and Duplicates, including disconnected segments, missing elevations and offline backgrounds.

#### Scenario: Select intersecting tracks and compare traces
- **WHEN** a rectangle spans 4 through 8 on both axes
- **THEN** the segment from (10, 6) to (2, 6) matches even with both endpoints outside
- **AND** separate segments spanning 0 through 2 and 9 through 12 at y = 6 do not match or gain connecting distance
- **AND** a route crossing the date line fits the short span, and aligned control points on a calibrated background differ by at most one logical pixel after pan, zoom, resize and scale changes

#### Scenario: Inspect elevation and expand the map
- **WHEN** a rider chooses the same sample by pointer and keyboard, expands the map and returns with Escape
- **THEN** the marker, cumulative distance, elevation and sample agree across views, and the sample and original focus are restored
- **AND** missing elevations remain unknown and track gaps have no invented line or distance

#### Scenario: Use local raster tiles safely
- **WHEN** a valid, partial, missing, oversized or corrupt local raster package is exercised
- **THEN** available valid tiles display with readable attribution, unavailable areas retain usable tracks and a rejected package falls back to tracks alone
- **AND** no request exceeds 64 tiles, 1 MiB per compressed tile or 12 MiB total compressed data, and no location is sent externally
- **AND** repeated repaint of an unchanged, settled viewport triggers zero additional snapshot or tile reads

### Requirement: G. Safe background operations
The preview SHALL remain responsive during work, preserve account and job boundaries, and distinguish a stop request from a confirmed outcome.

#### Scenario: Observe and stop work from a second session
- **WHEN** an analysis pauses after two completions and another session requests Stop
- **THEN** wrong-account and stale job requests fail, the matching request succeeds, and History records exactly two completions and a stopped run
- **AND** progress never moves backwards within a phase or supersedes a terminal result, and a fresh run can start
- **AND** search and navigation remain usable during a delayed refresh, with only the latest valid filter applied afterward

#### Scenario: Withdraw automatic removal permission
- **WHEN** all three edit categories are off, a synthetic Full Auto run has explicit removal permission and permission withdrawal is acknowledged before the pair is dispatched
- **THEN** the permission is off, zero removals occur and both routes remain
- **AND** ordinary preferences never enable deletion, start a run or register a schedule

#### Scenario: Close normally during work
- **WHEN** a rider closes the window or quits while browsing, searching or running an operation
- **THEN** the standard platform action proceeds without an exit prompt, veto or wait for the job
- **AND** closing does not authorize, stop, replay or resume any mutation

#### Scenario: Reconcile an interrupted operation independently of the UI
- **WHEN** a process ends before handoff, after provider acceptance or after verification before History publication and another process opens the same disposable test account
- **THEN** the original journal identifies the run and its affected fields without relying on a shutdown callback
- **AND** proven unsent work has zero changes, a verified edit is credited exactly once and uncertain outcomes stay unresolved with dependent work blocked
- **AND** reopening and repeated read-only status checks cause zero new sends, preserve unrelated edits and never silently resume the batch

#### Scenario: Recover from interrupted persistence
- **WHEN** journal persistence is interrupted before handoff or after the simulated provider accepts a change, and the same disposable storage is reopened
- **THEN** checking status reconciles the original run without replay, with zero changes before handoff or exactly one verified change after acceptance

### Requirement: H. Keyboard navigation and native window behavior
The preview SHALL support keyboard and pointer input and follow macOS window conventions in a real desktop session on the local Apple silicon Mac.

#### Scenario: Operate the workflow by keyboard
- **WHEN** automation navigates the primary workflow using only keyboard events in the preview window on that Mac
- **THEN** every primary action is reachable, controls have clear labels and visible states, and keyboard focus is visible
- **AND** after each committed filter or selection change, the displayed match and selection counts reflect the current results
- **AND** slash focuses search outside editable controls, Polish text, paste and IME composition survive input, and resize preserves valid focus
- **AND** Escape dismisses only the innermost surface, restores focus and never confirms a change
- **AND** destructive and restore dialogs initially focus Cancel and keep it reachable while details scroll

#### Scenario: Exercise OS window controls
- **WHEN** automation exercises real window controls, keyboard quit, dragging, resizing and continuous scrolling with momentum using native events
- **THEN** macOS traffic lights, draggable regions, scrolling and Quit behave as on the existing desktop
- **AND** map and button gestures never drag the window and system reduced motion and high contrast settings remain effective where supported

### Requirement: I. Reproducible evaluation
The preview SHALL support a repeatable comparison with the existing desktop across responsiveness, memory, architecture and maintenance, and native experience. Apple silicon macOS SHALL be the sole local test and acceptance target for A–I.

#### Scenario: Run acceptance checks unattended
- **WHEN** the evaluation runs locally or in CI
- **THEN** every required test runs and determines its result without manual setup, user input, permission prompts, physical gestures or human review of screenshots
- **AND** automated native events count as evidence for the behaviors exercised, with physical trackpad testing excluded from acceptance and scoring
- **AND** if a required check cannot run in the available environment, record the reason as unverified, continue independent checks and never request user intervention

#### Scenario: Build and launch independently
- **WHEN** automation builds from a clean checkout on the local Apple silicon Mac targeting macOS 14+
- **THEN** the preview has one documented Cargo launch command and one test command, with the presentation and geometry tests runnable headlessly
- **AND** the standalone preview opens offline in a clean Apple silicon macOS environment without developer tools or a required browser runtime

#### Scenario: Report secondary platform coverage
- **WHEN** the prototype is evaluated for Intel macOS 14+, Windows 11 x64 and Ubuntu 24.04 x64
- **THEN** testing on these targets runs only in CI on a best-effort basis, with no local runs required or requested
- **AND** the report distinguishes passed, failed and unverified checks by target and records why a runner or check was unavailable
- **AND** build and headless results alone cannot establish native window, input or packaging behavior

#### Scenario: Decide whether to propose migration
- **WHEN** the evaluation is reviewed
- **THEN** the report distinguishes mandatory results, desired improvements, missing evidence and per-platform failures, with reproducible inputs and raw measurements for both release builds
- **AND** a complete comparison weights responsiveness at 30%, memory at 30%, architecture and maintenance at 20% and native experience at 20%, summing each weight times the rating out of five with Tauri as 3/5 in every category
- **AND** build time and package size are reported with zero weight while mandatory build, isolation, packaging and clean-launch checks still apply
- **AND** with all mandatory checks passing, a score of at least 80 recommends a separate migration proposal, 65 to below 80 calls for targeted repeats and below 65 retains the current desktop
- **AND** any failed mandatory Apple silicon check blocks a positive recommendation and missing mandatory evidence makes the affected result inconclusive
- **AND** secondary CI failures, skips and unavailable runners are reported separately and do not affect the score, block completion or require local retesting
- **AND** no outcome authorizes a production change or release

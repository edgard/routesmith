# Design

## Context

The [proposal](proposal.md) asks whether Routesmith would benefit from a Rust desktop. [Requirements A–I](specs/native-desktop-preview/spec.md) define the evidence needed to answer it. Run local tests only on the Apple silicon Mac. Apply the mandatory checks and desired thresholds to that target. Intel macOS, Windows and Linux receive best-effort CI coverage only. The [P0 results](../../../prototypes/gpui/P0.md) record the initial shell measurements and outstanding platform checks.

The shipped path runs from the web UI through Tauri into [Desktop](../../../crates/application/src/service.rs). That service already owns account scoping, journaled writes, settings, refresh, analysis and recovery. The web UI also owns substantial behavior, particularly [library queries](../../../ui/src/library.ts) and [geography](../../../ui/src/geo.ts). Those are the two major ports. Keep the existing desktop available throughout as the behavioral and cost baseline.

## Goals / Non-Goals

**Goals**

- Prove a direct, typed desktop client of the existing engine with a library-first interface. Make the Rust presentation and cartography logic testable without a window or GPU.
- Expose the hardest failure modes early, especially controls unreachable by keyboard, unsupported OS versions, input latency, broken track alignment and ambiguous results after an interrupted write.
- Produce comparable data for all four objectives, including costs introduced by maintaining native platform code.

**Non-goals**

- Real sign-in, provider or AI requests, credentials, worker execution, schedule installation, account migration and live edits are excluded. Full Auto uses the actual workflow on disposable data only.
- Leave complete screen and dialog parity, export, backup, production installers, signing, updates, public distribution and removal of the Tauri desktop to future work. A successful preview proves only the tested slice.

## Decisions

### 1. Isolate the executable and its dependency graph

Give `prototypes/gpui/` its own Cargo package and `[workspace]`, lockfile, target directory and separate build invocation. Use `routesmith-native-preview` and `org.routesmith.desktop.gpui-preview` to distinguish it from both the app and its existing offline Preview. Path-depend on `routesmith-domain` and `routesmith-application` with the latter's `synthetic` feature enabled unconditionally. Keep the root workspace and release jobs independent. Adding another root member risks [unifying synthetic features](https://doc.rust-lang.org/cargo/reference/resolver.html#features) into a multi-package build.

Use `gpui-kit = "~1.0"`, initially locked to [1.0.0 with upstream GPUI 0.3.0](https://github.com/longbridge/gpui-kit/releases/tag/v1.0.0). Start with [default features and reexports](https://gpui-kit.com/docs/installation/). Use Base for custom composition and Component for inputs, checkboxes, overlays and virtual lists. Defer GPUI Fast and independent GPUI dependencies to keep one backend under test. Exclude GPUI Shell, WebView and script runtimes. Enable test support only for tests. Check the resolved dependency graph and loaded modules on the local Mac. An inactive target in a lockfile or an installed system browser does not demonstrate a runtime dependency.

The intended developer entry points from the repository root are

```sh
cargo run --locked --manifest-path prototypes/gpui/Cargo.toml
cargo test --locked --manifest-path prototypes/gpui/Cargo.toml
```

Keep the native preview runnable with Cargo and platform SDKs alone. The comparison build retains its own existing tools. Verify separate `cargo tree -e features` outputs for the preview and the default production desktop and worker before and after the change. No GPUI dependency enters the four existing Rust crates or Tauri.

### 2. Give the application ownership of long-lived state

```text
Native window and GPUI views
       | typed intents                       ^ visible state and focus
       v                                     |
Application-owned controller and event loop --+
       |               |                  |
       v               v                  v
Presentation model   Cartography        Engine adapter
queries, selection   geometry, tiles     bounded workers and controls
       |               |                  |
       +---------------+                  v
       immutable snapshot <---------- Desktop (synthetic)
                                          |
                                   disposable store
```

Keep these as modules in one prototype package. A separate library per screen would add boundaries before the useful interfaces are known. Use an application-owned [GPUI entity](https://gpui.rs/docs/concepts/entities/) for the controller. Attach child views through observed state, explicit events and weak handles. Views own focus, input and scroll handles. Neither a route row nor a modal owns a running command. Update UI entities on the foreground thread only.

| Plain Rust state | Responsibility and invalidation |
| --- | --- |
| Session | Own the engine handle, immutable `Arc<Snapshot>`, account, version and a monotonically increasing session generation. On account change invalidate pending work, selections, overlays, drafts, caches and status messages before publishing another account. |
| Workspace | Track destination, return path, modal stack and logical focus origin. Restore by route ID or nearest valid successor. Keep Full Auto separate from contextual Review. |
| Library | Index normalized text, tags, folder membership, status, numeric filters and geometry bounds by stable ID and snapshot position. Store an ordered match vector, selected IDs, exact totals and a per-view scroll anchor. |
| Map | Keep viewport, area, reference, visible IDs and inspected sample independent of bulk selection. Derive compact and expanded views from the same state. |
| Review and Settings | Key partial drafts by account, route, revision and proposal fingerprint. Preserve them across navigation only while valid. Keep settings drafts separate from saved units, view and automatic categories. Save and Revert affect only the intended settings. |
| Operations | Track command generation, job, phase, sequence, stop request, returned run ID and reconciliation state. Publish terminal outcomes independently of transient progress. |

Build indexes off-thread, without cloning tracks into rows. Intersect selected IDs with the complete new match set, never the current page. Every query, even an identical reissue, advances its generation. Accept pages only for the active session, snapshot and query generation. Compare membership as well as counts on archive or pair changes. Keep row and card construction proportional to the viewport plus bounded overscan, including the list below Map. Use precomputed overview paths for thumbnails.

### 3. Preserve the engine's authority and keep Stop reachable

Open the [synthetic service](../../../crates/application/src/service.rs) once, connect with empty offline credentials, refresh under the current `Scope(account, version)` and publish its snapshot. Retain the owning `Arc<Desktop>` while testing `reopen()`. A reopened handle shares storage but has a fresh pending-plan slot. A new process starts a fresh sandbox. Exercise cross-account delivery with two isolated synthetic scopes and delayed events, without fabricating a production account.

- Use a bounded worker pool for synchronous engine calls, SQLite, file access, decoding, indexing and geometry. Serialize mutating intents, preserving the engine's writer lock. Keep an independent control path to `stop(account, job)` and `revoke(account)`. A single FIFO or global mutex around the engine would strand both controls behind the job.
- Coalesce advisory progress by account, job and increasing sequence. Reserve reliable completion delivery per accepted command. Check `stamp()` and `progress()` off-thread for other-session changes and refresh after completion. Treat a changed stamp as an invalidation hint. Recheck scope and local generations on publication. Never infer a final write from progress, or assume job ID equals run ID.
- Use the engine's [prepare operations](../../../crates/application/src/service/jobs.rs) for edits, restores, grants and removal previews. Bind the single pending token to the displayed scope and intent. Cancel on dismissal or invalidation. Disable repeat submit, consume once through `confirm_with_progress` and reconcile the returned run against fresh History. Never retry a send to resolve ambiguity.
- Distinguish opted-in deletion from the three ordinary categories. Use a second handle to model contention and external activity. The synthetic timer and worker are outside the evidence for real scheduler support.

### 4. Keep recovery in the engine

Use normal OS close and Quit behavior in every phase. Let the process end immediately, including during work. No exit prompt, veto, custom Dock handler, shutdown timer or background daemon is needed. Stop remains an explicit operation control. Dismissing a window never sends Stop, revokes permission, confirms a plan or starts a retry.

The existing [recovery contract](../../../openspec/specs/history-and-recovery/spec.md) and [mutation engine](../../../crates/application/src/mutations/execution.rs) own the durable boundary. Make the UI a replaceable observer. A lost window or process can lose a progress event without losing the evidence required to determine the outcome.

```text
Confirm once --> Persist intent and evidence --> Hand off --> Verify --> Publish History
                           |                         |           |
                           +-------------------------+-----------+
                                         interrupted
                                             |
Reopen account --> Inspect original run --> Read back --> Verified or unresolved
```

- If the required pre-dispatch record cannot be committed, send nothing. A pending record alone never proves that a send happened or that it failed.
- On opening the same account, surface incomplete runs from local evidence. Use the existing read-only Check status path to reconcile affected routes and fields before dependent work. Keep ambiguous or unavailable results unresolved. An unchanged readback alone cannot rule out a late commit.
- Preserve the original run ID, ownership, restoration linkage and field protections. A later verified commit counts exactly once. Rebuild stale History from stronger evidence through the engine. Never replay a mutation or resume an interrupted batch as a side effect of launch.
- Ordinary preview launches always start fresh. For P4, let an integration-test parent own a disposable fixture and its simulated provider state across short-lived engine child processes. Interrupt the child at controlled boundaries and inspect the same store from a fresh child. Restrict this entry point to the test harness. A same-process `reopen()` check alone cannot establish crash recovery.

Use deterministic barriers tied to [engine checkpoints](../../../crates/application/src/mutations/execution.rs), following the [workflow tests](../../../crates/application/tests/workflows.rs).

| Barrier | Action and evidence |
| --- | --- |
| Analysis with two completed | Hold the callback, issue wrong and right Stop requests through a reopened handle, then release. Verify two checked, no leaked progress and successful retry. |
| Checking both tracks | In fresh Full Auto with ordinary edits off and explicit permission, await revocation before release. Verify increased policy revision, zero removals and both IDs. A separate withdrawal after Removal sent must reconcile the dispatched fixture change exactly once, keep the keeper and prevent further dispatch. |
| Process interruption | End the synthetic child before handoff, after acceptance before durable verification, and after verification before History publication. Drop UI observers independently. Confirm the original run, exact dispatch count and no additional sends across repeated status checks. Simulate delayed readback and an unrelated user edit. |
| Pending or Applied journal write | Interrupt the matching disposable SQLite write, remove the fault and reopen while retaining the owner. Use `resolve(scope, run_id, false)` to check status. Verify the same run and zero or one changes respectively, without replay. |

### 5. Share one native map and one profile

Implement a custom GPUI element with pure Rust input geometry. A web map would invalidate A. A separate GPU engine adds a second rendering lifecycle before the simplest path has been measured. Reuse the same element, overlay controls, legend, profile cursor and expansion behavior in Library Map, Review and Duplicates.

- Port [geographic tests](../../../ui/src/geo.test.ts) first. Use full-precision segmented coordinates, short-span longitude unwrapping, Web Mercator and a single transform for tiles, traces, hit testing and markers. Precompute cumulative distance per valid sample without gap distance. Leave missing elevations blank.
- Use bounding boxes to reject candidates, then test original segments against the rectangle including edge contact. Simplify only paint paths. Tie keyboard and pointer inspection to the same original sample index. Test the date line at ±179.99°, a singleton, split tracks, irregular spacing and a moved rectangle.
- Cache measurement by account and track content fingerprint, including elevations and segment boundaries. Route ID and revision alone are insufficient. Key projected geometry by viewport, scale and content, and raster images by account, validated source identity and tile key. Discard old viewport results after pan, resize, source or scale changes. Coalesce identical requests and count reads on idle repaints.
- Preserve the [offline raster reader](../../../crates/application/src/maps.rs), native picker authorization, scope checks, read-only SQLite access, TMS conversion, image checks and sanitized attribution. Factor a narrow typed byte result behind the existing serialized data-URL adapter. Keep Tauri's wire format stable. Measure scope validation separately because `checked` rebuilds and hashes a snapshot. Batch work off-thread without bypassing that check.
- Enforce F's compressed limits before decoding. Start with a 64 MiB decoded tile cache and bounded concurrent decodes. Check image dimensions and decoded byte cost before allocation. Evict by least recent use and release textures. Test oversized dimensions, missing cells and invalid packages separately. Never call a remote tile service.

### 6. Preserve the desktop identity and test platform behavior early

Bundle DM Sans, IBM Plex Mono, Lucide icons, the original mark and cycling artwork with their licenses. Express [current visual tokens](../../../ui/src/style.css) in Rust. Compose shared headers, footers, action hierarchy, focus rings, dialogs and the compact drawer. Check selected rows and cards for the checkbox and yellow trace on pine. Pair screenshots with logical bounds from the [native acceptance suite](../../../src-tauri/tests/acceptance.js). Use automated assertions on geometry, visible content and control state for equivalent screens with the same route, state and units. Retain screenshots for diagnosis. Include long Polish names, changed Full Auto state, empty, loading and error surfaces.

Run the full layout matrix on Apple silicon macOS. Three window sizes, two unit systems and two text sizes give 12 captures per surface, or 96 across the eight P5 scenes. Use system decorations and compare traffic lights and draggable regions with the [existing contract](../../../openspec/specs/desktop-workspace/spec.md). Send native pointer and continuous scroll events with momentum to the preview. Assert that the cover, brand and top strip move the window, that map and button gestures leave its origin fixed, and that scrolling reaches the last route and returns to the first. Label simulated input explicitly. Record the actual macOS version separately from the macOS 14 deployment target. A deployment target alone cannot demonstrate runtime compatibility.

Use three layers of evidence. Headless tests cover query, state, geometry and command ordering. GPUI tests and the optional [Kit driver](https://gpui-kit.com/docs/driver/) cover widget actions and bounds. Automate real macOS windows for keyboard and pointer input, IME composition, focus, readable labels and Quit. Exercise reduced motion and high contrast through isolated test settings or an already configured session. Screen-reader walkthroughs and spoken announcements are outside the prototype evaluation.

Run all checks unattended. Use existing permissions and probe session availability before opening a window. Never ask the user to unlock the Mac, connect hardware, change preferences, interact with a window or judge a capture. If automation lacks a prerequisite, record the affected check as unverified with the reason and continue the other checks. Physical trackpad use and manual review carry no weight in the decision.

Use best-effort CI for Intel macOS 14+, Windows 11 x64 and Ubuntu 24.04 x64. Prioritize compilation and headless tests, then attempt standalone packaging, offline launch and window checks where the runner supports them. Check Intel rendering, Windows buttons, snap and Alt+F4, and Ubuntu header controls and button order under Wayland and X11 when available. Record the actual runner and session. Treat emulation, Windows Server and Xvfb smoke tests as limited evidence. Do not schedule local cross-builds, VMs or manual sessions for secondary targets.

### 7. Freeze fixtures before comparing shells

| Fixture | Definition and use |
| --- | --- |
| Standard | [Rust offline account](../../../crates/application/src/synthetic.rs) with 11 × 97 points. Use for launch, [nine-step smoke](../../../src-tauri/tests/smoke.js), history and permissions. Eight Review entries include protected or duplicate decisions. |
| Query correctness | Port the [10,000-record selection test](../../../ui/src/library.test.ts#L344) exactly, including string ID 0. Keep it in memory only. Persisted organization IDs must be positive. |
| Overview | Reproduce the [large fixture](../../../ui/e2e/fixtures.ts#L129) with IDs 100000–109999, titles Route 0000 through Route 9999 and 13 points each, totaling 130,000. |
| Mixed detail | Keep the same IDs and titles. Every tenth route has 1,001 points. The other 9,000 have 13, totaling 1,118,000. Include explicit gaps, missing elevations and varying sample spacing. |
| Long route | One 50,000-point route with deterministic sample targets for pointer and keyboard inspection. |

Seed both release shells through a common synthetic-only data path for the timed workloads. Generate once with fixed inputs and preserve canonical fixture hashes, ordered expected IDs, totals, map bounds, cursor samples and action scripts. Compare actual displayed results to the independent expectations. Keep the existing standard fixture unchanged. The [Chromium test](../../../ui/e2e/performance.spec.ts) uses a mocked host. Its [historical times and JS heap](../../../docs/verification.md#library-performance) are context only.

### 8. Measure matched release builds

1. **Control the environment.** Use optimized synthetic Tauri and GPUI builds at the same revision on the local Apple silicon Mac, with matching fixture hashes, window bounds, text, units, display scale and power mode. Record OS, CPU, GPU, RAM, toolchains, dependency locks and build flags. Read the active display rate for every run and leave the display configuration unchanged. Require one finite, positive rate across the matched runs. Retain mismatches as unverified evidence. Apply E's absolute timing limits unchanged. Existing 144 Hz runs satisfy the rate condition when matched. Assess their revision, coverage and other validity checks independently.
2. **Measure a visible result.** Use the same timestamped input and presented-frame capture method for both windows. Start at dispatch and stop at the first displayed frame with the expected rows, counts and overlay or cursor. Check exact IDs separately for that generation. Record capture resolution. A callback, queued paint or polling delay cannot substitute for presentation. Mark missing or insufficiently precise timing inconclusive. Keep wrong results and timeouts as failures.
3. **Repeat per workload.** Alternate which desktop goes first across at least three paired fresh-process runs. In each view check first → last → first and maximum live rows. Then use two warm-ups and 30 measured actions. Alternate search prefixes Route 0 through Route 9 and clear (1,000 or 10,000 matches). Time Map from applying a fixed preview rectangle or clearing it. Measure drawing the rectangle separately. Use 30 predetermined cursor moves. Replay the same ten-second continuous scroll path in each view and collect every presented frame interval. Report raw samples, nearest-rank p95 per run (29th of 30) and median p95 per workload.
4. **Separate launch, refresh and idle.** Run ten interleaved fresh launches per desktop with the same automatic offline open. Measure from process start until the correct standard Library accepts input. Use the median for E. Record cold and warm cache conditions separately. Time a complete synthetic refresh through usable repaint on each large fixture, including transfer, snapshot, indexing and map preparation. Record phase costs separately from end-to-end time.
5. **Account for the whole application.** Attribute the app and associated web content, GPU and helper processes with the same OS-specific memory counter and sampling cadence per pair. Document shared-page treatment. Sample peak refresh memory at 50 ms intervals. After cache warm-up and 30 seconds settling, average idle memory and CPU over 60 seconds with no input. Repeat after 100 List → Grid → Map → List cycles on mixed detail. Retain raw per-process figures. Never compare JS heap to total process memory.
6. **Measure developer and distribution costs.** On a clean Apple silicon Mac with dependencies fetched, record three clean release builds and three incremental rebuilds of the same visible label edit per shell. Report median times, required commands and SDKs, files and contracts touched, resolved dependencies, matched Apple silicon CI wall time, compressed package size and installed footprint. Distinguish toolchain setup from compilation and identify omitted production features when interpreting package size.

The relative goals below inform the recommendation. They do not relax any mandatory limit in E. Compare paired figures on the reference host and report any secondary CI observations separately.

| Measure | Desired change versus Tauri |
| --- | --- |
| Interactive launch and settled mixed-detail memory | Each at least 20% lower |
| Peak memory during refresh | At most 110% of baseline on both large fixtures |
| List and Grid filters | At most one refresh interval slower for each fixture, calculated as 1,000 ms divided by the recorded rate in Hz (about 6.94 ms at 144 Hz) |
| Mixed-detail area selection | At least 20% faster |
| Settled memory growth after 100 cycles | Under 10% of the preview's own warmed baseline, with Tauri growth alongside |

### 9. Decide from the evidence

Report each mandatory A–I scenario on the Apple silicon Mac as pass, fail or unverified, with the fixture, evidence path and reproduction steps. A mandatory failure blocks a migration recommendation. Missing mandatory evidence or an unmeasured objective leaves the decision inconclusive. Keep a negative finding even when other evidence is missing. A well-documented negative outcome is a valid result of this experiment.

Report secondary CI results separately by platform and check. Retain failures as portability risks and mark skipped or unavailable checks unverified with the reason. These results have no weight and cannot block prototype completion or make the macOS decision inconclusive. A positive macOS result establishes feasibility only for the tested configuration.

Only score complete Apple silicon comparisons. Use the existing desktop as 3 in each category. Assign 0 for unusable, 1 for a major regression, 2 for a smaller regression, 3 for parity, 4 for a clear measured gain and 5 for substantial gains across multiple measures without a material regression. Cite measurements and justify the rating, including measured regressions. Record partial feature coverage alongside the result.

| Category | Weight | Evidence |
| --- | ---: | --- |
| Responsiveness | 30% | Launch, filter, area, cursor, scroll, refresh and idle CPU measurements against E and the paired goals |
| Memory | 30% | Whole-app peak RSS on both refresh fixtures, settled Mixed RSS and growth after 100 navigation cycles |
| Architecture and maintenance | 20% | Independent graph, typed service reuse, testability, duplicate behavior, change surface and platform-specific code |
| Native experience | 20% | Automated layout comparisons, keyboard navigation, visible control states, window behavior, simulated native gestures and focus |

Report build and distribution costs from decision 8 separately. Clean and incremental build times, CI duration, package size and installed footprint carry zero weight. Isolation, independent builds, standalone packaging and clean launch remain mandatory. A missing cost measurement alone cannot make the score inconclusive.

Compute the total out of 100 by summing each percentage weight multiplied by its rating divided by five. At 80 or above with all mandatory checks passing, recommend preparing a separate migration proposal. From 65 to below 80, identify specific gaps and repeat affected measurements. Below 65, retain the current desktop. Record any toolkit blocker separately from engine or presentation costs so the evidence remains useful if another Rust toolkit is considered.

The [P5 reassessment](../../../prototypes/gpui/P5.md#weighted-assessment) uses the same 66 runs. Ratings of 5, 5, 3 and 3 give 30 + 30 + 12 + 12 = **84/100** against Tauri's 60. All mandatory Apple silicon checks passed. The original 62/100 used superseded weights and remains historical evidence.

## Risks / Trade-offs

- **Unsupported system or control unreachable by keyboard** → Probe a real branded window, text field, confirmation and ordinary window controls on the local Mac in P0. Record secondary platform limitations for any future migration proposal.
- **Two UIs drift during the experiment** → Freeze the baseline commit and reuse the acceptance cases. Keep native additions out of the production graph and time the same change in both shells.
- **Large snapshots dominate end-to-end cost** → Report hashing, pair detection, serialization, query, tile and paint costs separately. Preserve engine validation even if a faster engine API becomes a follow-up.
- **A disposable app masks production complexity** → Report sign-in, user storage, real scheduler behavior, real-account restart, signing, updates and all untested screens explicitly as unproven.

## Migration Plan

There is no production deployment or data conversion in this change. Each phase in [tasks.md](tasks.md) leaves a runnable preview and records its results. Investigate platform, safety or usability failures as soon as they appear. Continue local work regardless of secondary CI availability. Stop expanding the prototype if a confirmed mandatory blocker makes further work uninformative.

For rollback, remove the isolated workspace and preview packages, revert only prototype-specific fixture or adapter additions, then compare the production feature graphs and rerun existing checks. A future migration proposal must address the untested production boundaries and include its own rollout and rollback plan.

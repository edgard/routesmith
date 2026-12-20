# Apple silicon native desktop readiness

**86/100. All mandatory Apple silicon checks passed. Keep the candidate internal pending a release decision.** The Library now uses the same Update dialog for one active route, a filtered selection and all active routes. Review is the initial default. The user can authorize automatic application for the selection. Duplicate removal requires separate authorization. Daily updates remain opt-in.

The local source revision is `8bddebf462155aae52e3a822aba83b8f7175a870`. The connected `Routesmith-native-internal.zip` has SHA-256 `8868d39ddabf788df127d5eb5f401ea940b6db0be69f33a5ab2bab34c6b008fb`. [Installed hashes](measurements/migration/installation.txt) identify the app and worker individually. The offline Preview used for input checks and the instrumented build used for timing have their own hashes.

## What passed

The [inventory](parity.md) maps all 211 named scenarios from daily sync, the desktop workspace, duplicate review, History and recovery, the route library and tour maintenance. The evidence covers 90 native controller or widget cases, 87 shared Rust cases, 18 installed cases, 13 window cases and two decision rules. The one deferred scenario concerns Windows and Linux decorations. A scenario can depend on several tests and one test can support several scenarios.

- [Test results](measurements/migration/checks.json) include 103 native tests, 184 shared service and adapter tests and four frozen fixture tests. Tests used disposable profiles and simulated providers and scheduling. Four live Komoot tests were intentionally excluded. No rider account, paid request or live registration was needed.
- [Installation](measurements/migration/installation.txt) exercised direct startup into Welcome and a returning Library, preserved saved records on reopen and exposed Retry for locked and damaged profiles. The installed app persisted a favorite. The [profile test](../../crates/application/tests/upgrade.rs) checks the wider organization, schedule, permissions and journal across restarts.
- [Keychain checks](bench/vault.py) exercised service-specific failure with an unavailable vault, then used one disposable login keychain. The installed app saved a dummy AI key, reopened, preserved it when the field was blank, opened request History, removed the key and verified absence on a new launch. Preview left the connected database and test key intact. The preliminary empty-domain probe found no default keychain. The successful run verified the sole search entry and default inside the temporary home. Production signing and existing riders’ Keychain access remain distribution risks.
- [Recovery](../../crates/application/src/recovery/process.rs) interrupted simulated work before dispatch, after acceptance and after verification. The original send counts were 0, 1 and 1. Installed reopen preserved evidence and reconciliation added no send or duplicate credit. Both journal persistence failures and an interrupted restore were exercised. Stop is explicit. Closing the window does not request Stop or wait for completion.
- [Layout assertions](measurements/migration/layouts.txt) covered nine scenes at 1440 × 940, 1280 × 800 and 1024 × 720, with both unit systems and 100% and 150% text. All 108 real-window layouts passed. The headless matrix also checked Welcome and 19 dialog shapes at each of the 12 settings. Shape coverage exercises shared geometry, with individual workflows tested separately. The [capture hashes](measurements/migration/captures.sha256) and three retained samples support diagnosis.
- [Native events](measurements/migration/events.txt) covered matching and selected counts, window movement, minimize and restore, dead-key input, Escape, scrolling with momentum and ordinary close, Cmd-W and Quit while browsing, searching and refreshing. GPUI tests exercised marked text and candidate replacement, focus, destructive confirmation and keyboard navigation. There was no physical gesture or screen-reader walkthrough.

### Unified Update

[Update](src/library/update.rs) opens for an explicit selection. The [GPUI tests](src/library/operations/tests.rs) exercise a single route with a warm cache, filtered Select All, all nine active routes, defaults, cancellation, a changed selection, recovery and both approval choices. The [service checks](../../crates/application/src/recovery/authority.rs) reject archived, unknown, missing and stale targets, keep newly discovered routes outside the request and verify foreground updates cannot exercise scheduled deletion permission. [Evidence tests](../../crates/application/src/analysis/tests.rs) retain library-wide name conflicts while limiting requests to selected fields.

## Runtime on Apple silicon


The [host record](measurements/migration/resources/build.json) identifies an Apple M4 with 16 GiB of RAM, macOS 27.3 (26C62), arm64 and low power mode off. The display stayed at 144 Hz and 2× scale. [Source and fixture hashes](measurements/migration/p2/environment.json) pin the optimized GPUI Preview driver. It uses the native presentation with disposable providers. These measurements exclude real network and provider latency. Installed startup, profile and credential checks used the separate connected package.

All 34 trials came from this revision. Earlier partial traces from before the Update change were excluded. The [full results](measurements/migration/results.txt) include per-trial values and refresh phases. Replay checks ordered results, counts, totals, frame markers, capture rate and build identity. The [filter traces](measurements/migration/p2) and [map and cursor traces](measurements/migration/p3) use the median of three p95s per workload. Each trial discards two warmups and checks 30 inputs in a 1440 × 940 window. A skipped intermediate scroll position extends the next measured interval.

| Workload | p95 ms | Required ms | Goal ms | Scroll p95 ms | Peak live | Unobserved scroll positions |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Overview List | 21.781 | 50 | 20 | 7.922 | 22 | 0 |
| Overview Grid | 22.213 | 50 | 20 | 7.694 | 27 | 0 |
| Mixed List | 23.277 | 100 | 50 | 7.716 | 22 | 0 |
| Mixed Grid | 25.974 | 100 | 50 | 7.705 | 27 | 0 |
| Overview area | 46.933 | 100 | 50 | 8.198 | 10 | 0 |
| Mixed area | 52.981 | 200 | 100 | 8.164 | 10 | 0 |
| 50,000-point cursor | 24.783 | 33 | 16.7 | — | 1 | — |

Scroll p95 must stay at or below 25 ms, with a 16.7 ms goal. Fewer than 80 rows or cards may be live at once, with a goal of fewer than 50. Median launch to the nine-route Library with working search focus took 378.301 ms across ten launches. The limit is 1,500 ms and the goal is 750 ms.

### Refresh and memory

The [resource traces](measurements/migration/resources) use three 10,000-route libraries. Overview has 130,000 points and Mixed has 1,118,000. [Touring](../../crates/application/src/synthetic/fixtures.rs) varies track lengths, segment gaps, missing elevations and visibility. After warming Grid, Map and List, each stress run settles for 30 seconds and samples 60 seconds of idle time. It repeats that measurement after 100 view cycles.

| Library | Refresh ms | Peak RSS MiB | Warm MiB | After 100 MiB | Growth | Idle CPU before → after | Largest sample gap ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Overview | 381.05 | 240.23 | — | — | — | — | 59.82 |
| Mixed | 2022.73 | 642.36 | 450.67 | 439.19 | -2.548% | 0.067% → 0.067% | 61.45 |
| Touring | 3156.32 | 969.36 | 655.34 | 653.74 | -0.244% | 0.067% → 0.184% | 109.7 |

RSS sums the app and associated processes, which can count shared pages more than once. Each run observed one Preview PID throughout, so the per-process and whole-app figures coincide. The [machine-readable results](measurements/migration/qualification.json) include the PID breakdown. No scheduled job ran alongside these measurements. Idle CPU uses one core, with a 1% limit and a 0.5% goal. The goal for warmed RSS growth is below 10%. The specification sets no absolute RSS limit.

The sampler targets 50 ms, so observed peaks are lower bounds. The 109.7 ms gap on Touring occurred 184.6 seconds after refresh began, during the second idle window. The same process was present on both sides, with an RSS difference under 0.2 MiB. All samples were retained. Touring peaked 2.43 seconds into refresh, during service work. The service and snapshot together took 3.08 of 3.16 seconds. This is the largest transient memory and latency cost to investigate for large libraries. One run per library cannot establish long-term memory behavior. For historical context, the [P5 Mixed run](P5.md) went from 438.1 to 437.5 MiB. This run used a new revision and independent trials.

## Weighted assessment

| Priority | Weight | Rating | Points | Evidence and limitations |
| --- | ---: | ---: | ---: | --- |
| Responsiveness | 30% | 4/5 | 24 | Launch, scrolling, both map areas and both Mixed filters met the desired goals. Overview List and Grid missed 20 ms by 1.8 and 2.2 ms. Cursor missed 16.7 ms by 8.1 ms. All required limits passed. |
| Memory | 30% | 5/5 | 30 | Neither stress test showed warmed growth and all idle CPU goals passed. The rating reflects steady use and recovery after refresh. Large track collections can still need nearly 1 GiB during refresh. |
| Architecture and maintenance | 20% | 4/5 | 16 | One native app and one worker share the Rust service, profile, selection checks and recovery journal. Separate builds keep fixture features isolated. The GPUI Kit integration and macOS event harness will need upkeep as SDKs evolve. |
| Native experience | 20% | 4/5 | 16 | One selection workflow, visible counts, ordinary exit, focus return and keyboard and window controls passed on the Mac. Longer forms need scrolling in compact layouts with enlarged text. Automated coverage leaves physical input and assistive technology behavior unverified. |

Each contribution equals weight × rating ÷ 5. The total is 24 + 30 + 16 + 16 = **86**. The four ratings are engineering judgments. The replay verifies the arithmetic and checks mandatory runtime limits independently.

## Distribution and recovery

Keep this build internal. The [staging commands](README.md#stage-the-internal-candidate) produce a locally ad hoc signed arm64 Routesmith.app containing the connected executable and exactly one adjacent routesmith-worker. The app opens GPUI directly with the existing bundle identity, profile and registration path. Packaging checks verify the deployment target, linked frameworks, executable contents, notices and signatures. Keep Preview and its synthetic driver out of the connected build by using separate Cargo invocations.

Publication, distribution signing and notarization require a separate release decision. Verify the signed artifact’s Keychain and worker access before distribution. The deployment target is macOS 14.0. Only the recorded Apple silicon host was exercised. Intel macOS, Windows and Linux remain outside this decision.

If installation or startup fails, hold distribution. Preserve the current private profile and journal in place. Resolve a lock or credential error and retry with a verified build. Avoid restoring stale data over newer evidence. Open History and use **Check status** for read-only reconciliation. Only authorize **Resume** after checking the remaining work. An independent scheduled job can continue after the window closes. Use the job’s **Stop** action to prevent further sends. See [recovery guidance](../../docs/recovery.md).

### Reproduce the decision

Run from the repository root with Python assertions enabled. [Collection instructions](bench/README.md) describe the separate live-window checks. Replay reads the recorded traces without opening the app.

~~~sh
python3 -B prototypes/gpui/bench/test_report.py
python3 -B prototypes/gpui/bench/qualification.py prototypes/gpui/measurements/migration
~~~

The [assessment](measurements/migration/assessment.json) records the four engineering ratings and evidence decisions. The [replay](bench/qualification.py) derives the runtime gate and applies the weights. [Result data](measurements/migration/qualification.json) record the computed score, mandatory failures and missed goals. Missing evidence, a failed mandatory check or a score below 80 withholds qualification. Build time and package size carry no weight.

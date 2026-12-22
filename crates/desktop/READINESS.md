# Apple silicon readiness for Routesmith 1.1.0

**The Apple silicon build scored 86/100 and passed the mandatory local checks.** The app launches into GPUI Kit. Its Rust worker shares the connected executable and profile. The offline preview and measurement driver are separate builds.

## Candidate and coverage

The [code audit](../../docs/native-audit.md) records the changes to landmark verification, provider use, title alternatives and History. The [test inventory](measurements/migration/checks.json) binds the runtime and packaging checks to revision `28e8fbb02a74dac16c014605f2ea32e38c4dae57`. The deployment target is macOS 14.

The [installation checks](measurements/migration/installation.txt) covered startup, upgrade from the previous native 1.0.0 build, the worker and credential handling. The locally built ZIP has SHA-256 `47e0b5781bfd612edbd3a0c9fe08262f102f3a0b5ecfe58dbd4298f3c394b0bb`. Its eight application files match the installed and upgrade test bundles by content and mode. For downloads, use the signed manifest from the release workflow. The app and worker passed ad hoc signature verification.

[Scenario coverage](parity.md) maps all 211 scenarios from the six product specs. The strongest evidence for 90 is a native widget or controller test, for 87 a shared Rust test, for 18 an installed app check, for 13 a window check and for two a decision rule. Windows and Linux window decoration is deferred. The separate preview specification records the original experiment.

- **Tests.** The standard run passed 424 Rust test executions. The sandboxed desktop run and two large fixtures covered three additional cases, for 427 across configurations. These include 142 desktop tests, 83 connected application tests, four fixtures and one worker test. All 25 reporting tests passed. The installed upgrade and eleven recovery tests repeated selected cases using a disposable native profile.
- **First use and maps.** The [setup walkthrough](src/library/tests.rs) covered Komoot sign-in, optional services, geocoding and the street-map switch. [Map tests](../application/src/maps/osm.rs) used fixture images. With networking blocked, the installed app kept the tracks visible and applied one opt-out to both header and expanded views. A [previous sample run](https://github.com/edgard/routesmith/blob/475abcf940688e39df0f2ea2ab6ce82d4ba250b3/crates/desktop/measurements/migration/installation.txt) loaded 44 visible OpenStreetMap tiles and used the cache offline. [Earlier live provider checks](../../docs/native-audit.md#live-provider-check) used previous builds. The release candidate replayed 15 title decisions with cached evidence. The stable version runs the same title logic.
- **Update.** [Native controls](src/library/operations/tests.rs) handle one route, a filtered selection and all active routes. Review is the default. Automatic approval applies to the selected IDs and fields. [Service checks](../application/src/recovery/authority.rs) reject missing, stale or archived targets. Library-wide context informs naming. New arrivals stay out of an existing selection. Duplicate removal requires separate approval. Daily updates remain opt-in.
- **Startup and data.** The [installed app](measurements/migration/installation.txt) opened Welcome and a returning Library, raised one existing window on relaunch and handled concurrent startup after exit. Locked and damaged records stayed unchanged. The same-path upgrade used a native 1.0.0 test ZIP. It did not exercise the published 1.0.0 DMG. The test preserved the favorite and all SQLite digests on first open. Reversing the edit survived a second restart. The [upgrade test](../application/tests/upgrade.rs) checked organization, schedule binding, approvals and journal continuity.
- **Credentials.** The [vault check](bench/vault.py) used a disposable Mac Keychain. It distinguished missing credentials from restricted access, verified saving, reading after restart and removing a dummy AI key, and checked isolation from Preview. The installed worker passed only its registration ID to the native executable in headless mode. Stale and malformed triggers exited without a window or new catalog. The credential read and worker handoff were tested separately. No real schedule was registered.
- **Recovery.** [Interrupted runs](recovery.md) sent zero requests before dispatch, one after acceptance and one after verification. Reopening and reconciling added no sends. The suite also exercised persistence failures and interruption during restore. Closing a window leaves the journal intact. Use Stop to request cancellation.
- **Windows.** The [108 layout checks](measurements/migration/layouts.txt) cover nine scenes at 1440 × 940, 1280 × 800 and 1024 × 720, with both unit systems and 100% and 150% text. [Capture hashes](measurements/migration/captures.sha256) include another 50 workflow images. Five examples appear in the [overview](../../README.md) and [guide](../../docs/guide.md).
- **Input.** [Automated events](measurements/migration/events.txt) covered visible counts, movement, minimize and restore, dead keys, Escape, scrolling with momentum and ordinary close, Cmd-W and Quit during browsing, search and refresh. GPUI tests covered focus, marked text and candidate replacement. No physical gesture or screen-reader walkthrough was required.

## Responsiveness

All 34 trials ran on the [Apple M4 host](measurements/migration/resources/build.json) with 16 GiB of RAM, macOS 27.3 and the 144 Hz display at 2× scale. The optimized driver renders the native interface with an offline provider. Live network time is outside this measurement.

[Filter traces](measurements/migration/p2) and [map traces](measurements/migration/p3) use the same binary and recorder. Each row gives the median of three p95 measurements from 30 checked inputs after two warmups. The recorder tracks presentation in a 1440 × 940 window. Missing intermediate scroll positions extend the next interval. Every result must match the [expected fixture](fixtures.md).

| Workload | p95 ms | Limit ms | Goal ms | Scroll p95 ms | Peak live | Unobserved positions |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Overview List | 22.056 | 50 | 20 | 7.746 | 22 | 0 |
| Overview Grid | 21.852 | 50 | 20 | 7.702 | 30 | 0 |
| Mixed List | 22.143 | 100 | 50 | 7.705 | 22 | 0 |
| Mixed Grid | 23.383 | 100 | 50 | 7.667 | 30 | 0 |
| Overview Map | 47.207 | 100 | 50 | 8.089 | 10 | 0 |
| Mixed Map | 50.589 | 200 | 100 | 8.076 | 10 | 0 |
| 50,000-point cursor | 22.077 | 33 | 16.7 | — | 1 | — |

Scroll p95 must stay at or below 25 ms, with a 16.7 ms goal. Fewer than 80 rows or cards may be live at once, with a goal of fewer than 50. Median launch to the nine-route Library with working search focus took 364.349 ms across ten launches. The limit is 1,500 ms and the goal is 750 ms.

## Memory and refresh

The three [resource workloads](measurements/migration/resources) each contain 10,000 routes. Overview has 130,000 points, Mixed has 1,118,000 and Touring has 1,780,714. The two stress runs warm Grid, Map and List, settle for 30 seconds and measure a minute of idle time. They repeat this measurement after 100 view cycles.

| Library | Refresh ms | Peak RSS MiB | Warm MiB | After 100 MiB | Growth | Idle CPU before → after | Largest sample gap ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Overview | 381.63 | 244.62 | — | — | — | — | 60.7 |
| Mixed | 2026.93 | 645.08 | 441.15 | 440.33 | -0.187% | 0.067% → 0.067% | 60.02 |
| Touring | 3128.06 | 964.7 | 645.42 | 643.81 | -0.25% | 0.067% → 0.067% | 60.06 |

RSS sums the app and associated processes, which can count shared pages more than once. Each workload had one measured process throughout. [Results](measurements/migration/qualification.json) include the per-process peaks. Idle CPU uses one core, with a 1% limit and a 0.5% goal. Warmed RSS growth has a goal below 10%. The specification sets no absolute RSS limit.

The sampler targets 50 ms, so observed peaks are lower bounds. The [replay](measurements/migration/replay.txt) breaks down refresh phases. A single stress run per library provides limited evidence about long-term memory use. The [older diagnostics](measurements/migration/diagnostics) describe the earlier 1.0.0 investigation and have no weight in this decision.

## Decision

| Priority | Weight | Rating | Points | Reason |
| --- | ---: | ---: | ---: | --- |
| Responsiveness | 30% | 4/5 | 24 | Launch, scrolling, Mixed filtering and both map selections met their goals. Overview filtering and the elevation cursor passed their required limits and missed their goals. |
| Memory | 30% | 5/5 | 30 | Both stress libraries met the warmed growth and idle CPU goals. The largest refresh still needed about 965 MiB. |
| Architecture and maintenance | 20% | 4/5 | 16 | The app and worker share one Rust service, profile and recovery journal. The native integration and event harness require upkeep as SDKs evolve. |
| Native experience | 20% | 4/5 | 16 | Selection, focus return, keyboard navigation, window controls and ordinary exit passed. Longer forms require scrolling with large text in compact layouts. |

The [ratings](measurements/migration/assessment.json) are engineering judgments. Replay checks the raw trace hashes, weighted sum and mandatory limits independently. Each contribution equals weight × rating ÷ 5. The minimum score is 80. Build time and package size carry no weight.

## Distribution and recovery

The [release workflow](../../docs/release.md) checks qualification before preparing a distribution ZIP. Mac releases use ad hoc signatures and a Sigstore-signed checksum manifest. Users may need to approve first launch and renew Keychain access after an upgrade. The unattended qualification used no live provider writes, paid requests or real schedule registration. [Earlier account checks](../../docs/komoot-verification.md) apply only to the builds and actions described there. Publishing requires successful installer checks on Apple silicon, Intel macOS, Windows and Linux. Hosted checks are separate from this local score.

If startup fails, preserve the current private profile and journal. Resolve the lock or credential error and retry with a verified build. Avoid restoring stale data over newer evidence. Open History and use **Check status** for read-only reconciliation. Only authorize **Resume** after checking the remaining work. An independent scheduled job can continue after the window closes. See [recovery guidance](../../docs/recovery.md).

Replay from the repository root without launching the desktop or publishing anything.

~~~sh
python3 -B crates/desktop/bench/qualification.py crates/desktop/measurements/migration --release
~~~

# Native desktop readiness on Apple silicon

**86/100. All mandatory local checks passed. The build remains internal.** Routesmith now launches directly into GPUI Kit. The installed app contains the connected executable and its Rust worker. The disposable Preview and its measurement driver are separate builds.

## Candidate and coverage

The [test inventory](measurements/migration/checks.json) identifies source revision `3b69cfaf468ad5f28105dcb6f4d123f273592926`, the source file hashes and both local archives. The [installed test archive](measurements/migration/installation.txt) and the independently packaged ZIP contain byte-identical app and worker executables. Both use local ad hoc signatures. The deployment target is macOS 14.

[Scenario coverage](parity.md) maps all 211 scenarios from the six product specs. The strongest evidence for 90 is a native widget or controller test, for 87 a shared Rust test, for 18 an installed app check, for 13 a window check and for two a decision rule. Windows and Linux window decoration is deferred. The separate preview specification records the original experiment.

- **Tests.** Across configurations, 387 Rust test executions passed, including 139 desktop tests, 52 application tests with the connected feature set, four frozen fixtures and one worker test. The totals include overlapping tests in different configurations. All 21 report tests passed. The installed upgrade and ten recovery tests repeated selected cases using a disposable native profile.
- **Update.** [Native controls](src/library/operations/tests.rs) handle one route, a filtered selection and all active routes. Review is the default. Automatic approval applies to the selected IDs and fields. [Service checks](../application/src/recovery/authority.rs) reject missing, stale or archived targets. Library-wide context informs naming. New arrivals stay out of an existing selection. Duplicate removal requires separate approval. Daily updates remain opt-in.
- **Startup and data.** The [installed app](measurements/migration/installation.txt) opened Welcome and a returning Library, raised one existing window on relaunch and handled concurrent startup after exit. Locked and damaged records stayed unchanged. A favorite survived restart. The [upgrade test](../application/tests/upgrade.rs) checked organization, schedule binding, approvals and journal continuity.
- **Credentials.** The [vault check](bench/vault.py) used a disposable Mac Keychain. It distinguished missing credentials from restricted access, verified saving, reading after restart and removing a dummy AI key, and checked isolation from Preview. The test did not require a rider account or a system permission prompt.
- **Recovery.** [Interrupted runs](recovery.md) sent zero requests before dispatch, one after acceptance and one after verification. Reopening and reconciling added no sends. The suite also exercised persistence failures and interruption during restore. Closing a window leaves the journal intact. Use Stop to request cancellation.
- **Windows.** The [108 layout checks](measurements/migration/layouts.txt) cover nine scenes at 1440 × 940, 1280 × 800 and 1024 × 720, with both unit systems and 100% and 150% text. [Capture hashes](measurements/migration/captures.sha256) include another 48 workflow images. Four examples appear in the [overview](../../README.md) and [guide](../../docs/guide.md).
- **Input.** [Automated events](measurements/migration/events.txt) covered visible counts, movement, minimize and restore, dead keys, Escape, scrolling with momentum and ordinary close, Cmd-W and Quit during browsing, search and refresh. GPUI tests covered focus, marked text and candidate replacement. No physical gesture or screen-reader walkthrough was required.

## Responsiveness

All 34 trials ran on the [Apple M4 host](measurements/migration/resources/build.json) with 16 GiB of RAM, macOS 27.3 and the existing 144 Hz display. The optimized driver renders the native interface with an offline provider. Live network time is outside this measurement.

[Filter traces](measurements/migration/p2) and [map traces](measurements/migration/p3) use the same binary and recorder. Each row gives the median of three p95 measurements from 30 checked inputs after two warmups. The recorder tracks presentation in a 1440 × 940 window. Missing intermediate scroll positions extend the next interval. Every result must match the [expected fixture](fixtures.md).

| Workload | p95 ms | Limit ms | Goal ms | Scroll p95 ms | Peak live | Unobserved positions |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Overview List | 22.315 | 50 | 20 | 7.873 | 22 | 0 |
| Overview Grid | 27.837 | 50 | 20 | 7.663 | 30 | 0 |
| Mixed List | 22.745 | 100 | 50 | 7.755 | 22 | 0 |
| Mixed Grid | 22.678 | 100 | 50 | 7.652 | 30 | 0 |
| Overview Map | 47.627 | 100 | 50 | 8.122 | 10 | 0 |
| Mixed Map | 47.812 | 200 | 100 | 8.111 | 10 | 0 |
| 50,000-point cursor | 21.833 | 33 | 16.7 | — | 1 | — |

Scroll p95 must stay at or below 25 ms, with a 16.7 ms goal. Fewer than 80 rows or cards may be live at once, with a goal of fewer than 50. Median launch to the nine-route Library with working search focus took 371.067 ms across ten launches. The limit is 1,500 ms and the goal is 750 ms.

## Memory and refresh

The three [resource workloads](measurements/migration/resources) each contain 10,000 routes. Overview has 130,000 points, Mixed has 1,118,000 and Touring has 1,780,714. The two stress runs warm Grid, Map and List, settle for 30 seconds and measure a minute of idle time. They repeat this measurement after 100 view cycles.

| Library | Refresh ms | Peak RSS MiB | Warm MiB | After 100 MiB | Growth | Idle CPU before → after | Largest sample gap ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Overview | 389.57 | 239.86 | — | — | — | — | 54.63 |
| Mixed | 2060.64 | 640.69 | 438.8 | 438.01 | -0.179% | 0.067% → 0.067% | 64.19 |
| Touring | 3208.46 | 963.3 | 653.88 | 644.03 | -1.507% | 0.067% → 0.067% | 60.01 |

RSS sums the app and associated processes, which can count shared pages more than once. Each run had one measured process throughout. [Results](measurements/migration/qualification.json) include the per-process peaks. Idle CPU uses one core, with a 1% limit and a 0.5% goal. Warmed RSS growth has a goal below 10%. The specification sets no absolute RSS limit.

The sampler targets 50 ms, so observed peaks are lower bounds. The largest gap was 64.19 ms in the first Mixed idle period, with unchanged RSS across it. Touring's 60.01 ms gap occurred during settling, also with unchanged RSS. No interval overlapping a refresh exceeded 54 ms. Touring peaked 2.43 seconds into refresh, during service work. Service and snapshot together took 3.12 of 3.21 seconds. The [replay](measurements/migration/replay.txt) breaks down refresh phases. A single stress run per library provides limited evidence about long-term memory use.

### Foreground retry

The first run gave a final Mixed average of 365.14 MiB with a range of 132.11–422.86 MiB. Touring lost focus, paused during view changes and averaged only 83.63 MiB after activation. These values cannot establish a reduction in allocated memory. The [first Mixed](measurements/migration/diagnostics/resources-gpui-0.json.gz) and [first Touring](measurements/migration/diagnostics/touring-gpui-0.json.gz) traces remain separate for diagnosis. A second attempt had repeated focus changes and was stopped.

All 13 resource trials were repeated together on the same binary. Only that final suite contributes to the score. The [passive focus log](measurements/migration/diagnostics/focus.txt) records state changes by timestamp and preview PID. Both stress windows were in front through both idle samples and the view switches. The last minute ranged from 437.98 to 438.03 MiB for Mixed and 619.39 to 651.62 MiB for Touring.

## Decision

| Priority | Weight | Rating | Points | Reason |
| --- | ---: | ---: | ---: | --- |
| Responsiveness | 30% | 4/5 | 24 | Launch, scrolling, both map areas and Mixed filtering met their goals. Overview filtering and the elevation cursor passed required limits and missed their goals. |
| Memory | 30% | 5/5 | 30 | Both libraries met the warmed growth and idle CPU goals. The largest refresh still needed about 963 MiB. |
| Architecture and maintenance | 20% | 4/5 | 16 | The app and worker share one Rust service, profile and recovery journal. The native integration and event harness require upkeep as SDKs evolve. |
| Native experience | 20% | 4/5 | 16 | Selection, focus return, keyboard navigation, window controls and ordinary exit passed. Longer forms require scrolling with large text in compact layouts. |

The [ratings](measurements/migration/assessment.json) are engineering judgments. Replay verifies the weighted sum and mandatory limits independently. Each contribution equals weight × rating ÷ 5. The minimum score is 80. Build time and package size carry no weight.

## Distribution and recovery

Separate [release approval](../../docs/release.md), Developer ID signing, notarization and signed-upgrade verification of Keychain and worker access remain outstanding. This run used no live provider writes, paid requests or real schedule registration. [Earlier account checks](../../docs/komoot-verification.md) apply only to the builds and actions described there. Intel macOS, Windows and Linux remain best-effort CI targets. No hosted job ran for this local decision.

If startup fails, preserve the current private profile and journal. Resolve the lock or credential error and retry with a verified build. Avoid restoring stale data over newer evidence. Open History and use **Check status** for read-only reconciliation. Only authorize **Resume** after checking the remaining work. An independent scheduled job can continue after the window closes. See [recovery guidance](../../docs/recovery.md).

Replay from the repository root without launching the desktop or publishing anything.

~~~sh
python3 -B crates/desktop/bench/qualification.py crates/desktop/measurements/migration --release
~~~

# Apple silicon readiness for Routesmith 1.2.0

**Local assessment: 86/100. All mandatory gates passed.** The [test inventory](measurements/migration/checks.json) binds the installed checks and measurements to `9a6a019d579cc8818ff6e6510bcd8760be5f7b19`. This is not a published release or a substitute for installer checks on all supported platforms. Earlier CI on `b24ab8f` predates the version change.

## Installed app and upgrade

The locally built Apple silicon ZIP had SHA-256 `2d371d0ac82f4db47974a2dc7cd4948d512d8da5e41aff2eae21f4f9c29f7e3d`. This identifies the local test archive only. For downloads, follow the [signed manifest instructions](../../docs/release.md).

- [Installation](measurements/migration/installation.txt): verified worker handoff, rejection of stale registrations, first and repeated launches, concurrent restart, saved, locked and damaged profiles, offline map fallback and shared opt-out. The worker did not register a real task.
- **Upgrade:** verified the published 1.1.0 Apple silicon ZIP against its signed manifest. Replaced it at the same path in a disposable home. The favorite survived with identical SQLite digests on first open. Its reversal survived restart. A separate profile test covered organization, scheduling, approvals and journal continuity.
- **Credentials:** a disposable Keychain distinguished missing and restricted credentials. A dummy AI key survived restart and was removed successfully. Preview stayed isolated. No live provider writes, paid calls or personal scheduling were part of qualification.
- **Recovery:** 12 recovery tests with native reopening enabled covered interrupted writes, independent verification, failed persistence and restoration without replaying submissions.
- **Tests:** 516 standard Rust test executions and 26 Python tests passed. Two large fixtures and the sandboxed desktop suite (193 tests including ignored cases) also passed. These suites overlap and are not additive.
- **Interface:** [120 layouts](measurements/migration/layouts.txt) cover ten scenes at three window sizes, two unit systems and 100% and 150% text. [Capture hashes](measurements/migration/captures.sha256) include 47 workflow images. [Native events](measurements/migration/events.txt) covered window controls, dead keys, Escape, momentum scrolling and three exit methods. This was not a spoken VoiceOver or physical trackpad walkthrough.

## Performance

All 34 [interaction, launch and resource trials](measurements/migration/replay.txt) used the same optimized offline driver on an Apple M4 with 16 GiB RAM, macOS 27.3, 144 Hz and 2× scale. The client area was 1440 × 940. Interaction times are the median of three per-trial p95 values, each from 30 inputs after two warmups. Live network time is excluded.

| Workload | p95 ms | Limit ms | Goal ms | Scroll p95 ms | Peak live |
| --- | ---: | ---: | ---: | ---: | ---: |
| Overview List | 31.373 | 50 | 20 | 7.501 | 22 |
| Overview Grid | 31.816 | 50 | 20 | 7.478 | 30 |
| Mixed List | 31.564 | 100 | 50 | 7.574 | 22 |
| Mixed Grid | 31.719 | 100 | 50 | 7.444 | 30 |
| Overview Map | 60.183 | 100 | 50 | 7.703 | 10 |
| Mixed Map | 60.006 | 200 | 100 | 7.741 | 10 |
| 50,000-point cursor | 21.571 | 33 | 16.7 | — | 1 |

All scroll positions were observed. Scroll p95 stayed below the 25 ms limit and 16.7 ms goal. Median launch to the nine-route Library with working search focus took 346.313 ms over ten launches (1,500 ms limit, 750 ms goal).

Six additional [batch Review trials](measurements/migration/review/report.json) passed all budgets with at most 26 live rows. Times below are in milliseconds. Ready means the Save action was usable, not that a remote write completed.

| Routes | Open | Category | Field | Detail | Ready | Scroll |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1,000 | 38.76 | 26.77 | 14.46 | 28.30 | 174.29 | 7.61 |
| 10,000 | 38.73 | 27.17 | 37.58 | 28.17 | 628.27 | 7.33 |

### Refresh and memory

Each [resource fixture](fixtures.md) contains 10,000 routes. Mixed and Touring warmed Grid, Map and List, settled for 30 seconds and measured a minute of idle time before and after 100 view cycles.

| Library | Refresh ms | Peak RSS MiB | Warm MiB | After 100 MiB | Growth | Idle CPU before → after |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Overview | 374.73 | 245.28 | — | — | — | — |
| Mixed | 2018.44 | 644.59 | 438.47 | 438.70 | +0.053% | 0.050% → 0.050% |
| Touring | 3198.22 | 962.02 | 641.38 | 639.14 | −0.349% | 0.067% → 0.050% |

Idle CPU is relative to one core (1% limit, 0.5% goal). Warmed growth has a 10% goal; there is no absolute RSS limit. Sampled peaks are lower bounds. One stress run per library does not establish long-term memory behavior.

## Decision

The [ratings](measurements/migration/assessment.json) are engineering judgments. The [release replay](measurements/migration/qualification.json) checks the source, evidence hashes, timing limits, mandatory gates and weighted score against a minimum of 80.

| Priority | Weight | Rating | Points | Reason |
| --- | ---: | ---: | ---: | --- |
| Responsiveness | 30% | 4/5 | 24 | Overview List, Grid, Map and the elevation cursor passed required limits but missed preferred goals. |
| Memory | 30% | 5/5 | 30 | Both stress libraries met idle and warmed growth goals. Touring peaked around 962 MiB. |
| Architecture and maintenance | 20% | 4/5 | 16 | Shared Rust service, profile and recovery journal. Native test drivers require maintenance as controls change. |
| Native experience | 20% | 4/5 | 16 | Selection, focus, keyboard, window and exit checks passed. Compact forms require scrolling at larger text sizes. |

[Reproduce the checks](../../docs/verification.md) or replay from the repository root without launching the desktop:

```sh
python3 -B crates/desktop/bench/qualification.py crates/desktop/measurements/migration --release
```

# Tasks

## 1. Privacy and interrupted usage

- [x] 1.1 W01: Normalize equivalent home locations before precise geocoding. In fake transport tests exercise ±180°, both poles, points inside, exactly at and outside the 0.00001° threshold on each axis and private sharing both ways; assert excluded coordinates never reach the request builder.
- [x] 1.2 H01: Add private account/run/sequence checkpoints around each billable request. Inject failures before intent and after a response. Verify no unrecorded handoff, no subsequent billable call or new mutation after failure, durable uncertainty, no private payloads, and compatibility with a pre-checkpoint profile.
- [x] 1.3 H01: Project active, interrupted and finalized usage into History. Kill a synthetic child before and after each intent, response, summary and retirement commit. Test a matching live worker, an unrelated replacement writer, failed lease inspection and a second desktop. Verify exactly one run, no automatic sends, correct uncertainty, later reconciliation and unchanged mutation recovery. Document in docs/recovery.md.
- [x] 1.4 H02: Derive restoration labels from verified inverse outcomes. Test mixed restored, applied, skipped, failed, unresolved and permanent rows; verify denominators, complete undo, external drift, zero reversible fields and reopening with no eligible actions.

## 2. Discovery and idle state

- [x] 2.1 R01: Propagate Stop to ordinary Komoot discovery boundaries. Race local and external Stop against first transport poll in both orders with deterministic barriers, including replacement jobs. Use a counting fake reader to prove no later page, detail, GPX, retry or second pass starts after stop; verify the previous inventory and mandatory post-send readback survive.
- [x] 2.2 R03: Retain listing description presence through cache checks. Test omitted, null, explicitly cleared and unchanged notes with reused revisions. Simulate conflicting and offline detail reads; verify stale fallback, retained protections and no dependent work.
- [x] 2.3 R02: Schedule field expiry invalidation outside rendering. Advance a fake clock across 30 days and sleep/wake; verify counts, selection and zero paid calls. Hold Review and confirmation open past expiry and delay the timer; assert stale submission fails and unaffected drafts require fresh approval.
- [x] 2.4 D01: Recheck daily status on inspection, wake and elapsed slots. Simulate timezone changes, spring gaps, repeated fall minutes, repeated wake, an unchanged file stamp, external removal and a competing writer; verify stale responses cannot overwrite a newer account or claim a date.
- [x] 2.5 W04: Refresh cache totals independently of route snapshots and coordinate tile writers with clearing. Use two temporary accounts and a delayed tile batch to verify reconfirmation on changed totals, zero after success and preservation of non-cache files. Race two processes in the documented lock order. Verify timeout within the two-second acquisition budget, no late writes after clearing, and remeasurement after partial failure. Update the clear dialog and guide.

## 3. Daily operations and disclosures

- [x] 3.1 W02–W03: Share effective AI and geocoder eligibility between disclosures and request policy. Test distinct analyst models, missing rates or usage, partial subtotals, explicit zero rates, unused models, offline provider failure, manual selection sizes 5 and 6, automatic and daily modes. Verify result and History agree; correct pricing help and docs/guide.md.
- [x] 3.2 D02, W05: Enumerate categories and use correct device language on confirmation, status and sign-out. Verify all eight category combinations, both deletion settings, cancellation and non-Mac messages; retain check-only behavior under both approval defaults.
- [x] 3.3 D03: Include actionable dispatch skips in daily attention. Inject two skips and a gap on one member of a pending pair; verify one affected route plus one pair, separate failure status, mute, quiet clean no-ops and no sensitive OS text.
- [ ] 3.4 D04: Run the offline task definition script in the Windows package job. Verify the fixture count is logged and a failed assertion fails qualification without touching Task Scheduler.

## 4. GPX interaction (after L01 in fix-library-filter-and-export-issues)

- [x] 4.1 R04: Resolve selected IDs using indexed membership; test duplicate and missing IDs, exact totals and stable order for 10,000 selected routes. Measure the design's release fixture: median ≤250 ms and ≤3× the 5,000-route median.
- [x] 4.2 R04: Show the frozen preview before opening the folder picker. Test cancellation at both stages, account and selection changes, conflict confirmation and single-use completion. Update docs/guide.md to match.
- [x] 4.3 R05: Consume L01 outcomes. Test all-skipped, partial and full success; retain only matching failed IDs, never reselect filtered IDs, require a new token for retry and verify no overwrite or fabricated track.

Release preview benchmark on macOS arm64 (`ROUTESMITH_CHECK_PREVIEW_BUDGET=1`, one warm-up, ten measured trials): 5,000 median 3.81 ms, maximum 6.52 ms; 10,000 median 4.82 ms, maximum 5.14 ms. Windows task fixture execution remains pending; workflow lint and static 35-case count passed.

## 5. Integration and release evidence

- [x] 5.1 Run `make check`, `make test` and `cargo clippy --locked --workspace --all-targets --no-deps`. Repeat the three large fixture tests recorded in audit.md and compare index and export timings with baseline.
Integration on macOS arm64: check, test (463 Rust test executions passed, 11 ignored; 25 Python tests passed), Clippy and all three explicitly selected large fixtures passed. `mixed_home_rebuild` median 84.65 ms versus 86.74 ms baseline. Preview rerun: 5,000 median 2.40 ms, max 2.46 ms; 10,000 median 4.75 ms, max 4.97 ms, versus the first measured 4.82 ms and the 250 ms budget.

- [ ] 5.2 Verify keyboard-only confirmation, dismissal and result access at 1024×720 and 150% text. Check accessible names, focus return and single announcements for new status and error messages. Record macOS, Windows and Linux smoke results on disposable hosts, including offline use, older profile reopen and concurrent worker inspection, and regenerate source-bound qualification before release; do not publish as part of this change.

Partial 5.2 evidence on macOS arm64: offline window smoke, `--workflow`, `--layouts`, calibrated `--map-walk`, synthetic profile reopen and concurrent worker inspection passed. GPUI at 1024×720 and 150% text verified preview names, Tab/Enter to choose a folder, Space to confirm conflicts, End to read results, Escape to dismiss and focus return to search. Enter on Cancel returned focus to Export GPX without prompting. Tests checked a single matching status and blocker alert in the accessibility tree, not spoken VoiceOver output. Workspace checks, Clippy and workflow lint passed again. Windows and Linux execution is delegated to the package CI matrix, including `--test upgrade`.

Standalone resource collection and replay passed all 13 runs at 144 Hz (`target/local-verification/resources-retry`): median launch 373.3 ms, Overview/Mixed/Touring refresh 376.6/2039.9/3201.8 ms. An earlier timed-out run was excluded. Capture access subsequently passed preflight. Two independent 144 Hz, 2× P2/P3 and resource runs (`target/native-qualification.9c9F9c` and `target/native-qualification.KavQis`) passed all mandatory timing limits. Both missed preferred targets for Overview List, Grid, Map and Long Cursor (second run: 31.646, 31.813, 57.855 and 21.764 ms respectively). Full source-bound release approval still requires fresh installed-build evidence and assessment. Stored `qualification.py ... --release` replay rejected the old hashes (`Native source changed since qualification`). Do not reuse the previous assessment or mix unmatched trials. No release or scheduler registration performed.

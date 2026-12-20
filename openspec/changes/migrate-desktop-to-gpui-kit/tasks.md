# Tasks

Follow the [workspace delta](specs/desktop-workspace/spec.md) and [design](design.md). Keep each phase runnable. Use unattended Apple silicon macOS tests, disposable profiles, simulated external services and automatic assertions. Never require a rider's credentials, physical input, system setting changes or human review of captures. Record unavailable checks as unverified with reasons and continue independent work. Defer native work on all secondary targets.

## 1. M0 — Isolate the connected entry point

- [x] 1.1 Map each scenario in the six [desktop specifications](../../specs/) and the delta to a phase, current evidence and missing checks. Verify the inventory against the requirement and scenario names, applying the modified workspace requirement once.
- [x] 1.2 Extract shared native views, model, assets and controller from the preview. Document separate locked Cargo commands. Run the existing preview suite, check its identity and confirm its app opens offline with a fresh fixture.
- [x] 1.3 Add the internal arm64 connected entry point and separate build invocations. Check resolved features and linked libraries for synthetic code, benchmark drivers and web runtimes. Confirm the worker retains its expected dependencies.
- [x] 1.4 Open the existing service and render Welcome, returning Library or a recoverable error. Test empty, existing, locked and damaged profiles with isolated adapters. Assert zero bootstrap credentials, remote writes, paid requests and schedule changes.
- [x] 1.5 Exercise generation checks and separate job controls with delayed reads, account swaps and equal-sized replacements. Verify stale results are discarded and the current search remains responsive.

## 2. M1 — Connect accounts and complete the Library

- [x] 2.1 Implement Welcome and first Komoot sign-in with read-only refresh. Simulate valid, failed and incomplete discovery. Verify only owned plans appear and provider setup remains optional.
- [x] 2.2 Implement account switch, sign-out and partial cleanup recovery. Test cancellation, busy refusal, failed suspension and return to an earlier account. Verify account isolation, stale draft invalidation and no revived grants.
- [x] 2.3 Implement independent Connections and advanced provider settings. Test vault failures, blank and removed keys, endpoint changes, pricing, location consent and private points. Check logs and saved preferences for secret exposure.
- [x] 2.4 Complete List, Grid, Map, Library details, filters, sorting, smart folders and explicit selection. Compare ordered IDs, counts, totals, focus and scroll against the expected fixture through a 10,000-route refresh and a changed query.
- [x] 2.5 Add collection management, bulk actions and Archive. Reopen a temporary native profile and verify stable IDs, tag membership, protected references and reversible exclusions.
- [x] 2.6 Complete map comparison, profile inspection and local MBTiles selection. Verify segment gaps, data attribution, tile limits, original elevation samples and preserved selection across expansion and return.
- [x] 2.7 Complete Library & data settings, offline home search, automatic preference saving and cache clearing. Verify failure feedback, separate confirmation for sensitive actions, persistence after native restart and preservation of records outside the cache.
- [x] 2.8 Implement GPX export and organization backup and replacement through native pickers. Test cancellation, filename conflicts, track fidelity, changed inventory, wrong accounts and Archive impact. Document the file and recovery boundaries in the guide.

## 3. M2 — Review, verify and recover

- [x] 3.1 Implement the selected Update dialog and contextual Review for one, many or all matching routes. Bind the account, version, route IDs and field choices at the service boundary. Reject stale or archived targets. Preserve library-wide naming checks. Compare queue order, route evidence, coverage, cost reporting, drafts and protected titles against the deterministic fixture. Verify inspection never dispatches an edit.
- [x] 3.2 Complete field selection, alternate titles, dependencies and partial saves. Simulate changed tracks, planner mismatches and stale or reused confirmations. Assert zero unauthorized requests and independent verification of accepted fields.
- [x] 3.3 Complete exact duplicate review and manual removal. Test highest-ID keeper selection, archived members, loss disclosures, changed evidence and cancellation. Verify a removal only after independent absence and survivor checks.
- [x] 3.4 Complete History, Check status, selective restore, Resume and End remaining work. Verify approvals, skipped fields, protections, original run links and unresolved outcomes survive reopening in the native app.
- [x] 3.5 Test explicit Stop separately from ordinary native close and Quit. Interrupt native work at all three journal checkpoints and both persistence failures. Assert original send counts of 0, 1 and 1, zero replays and no double credit. Update recovery guidance.

## 4. M3 — Update preferences and the existing worker

- [x] 4.1 Replace the Full Auto destination with Update preferences. Test category combinations, review and automatic approval, temporary overrides, Archive exclusions and payment disclosure under restrictive filters. Verify saving preferences alone starts no run.
- [x] 4.2 Verify foreground Update never removes duplicates. Exercise the independent scheduled deletion grant and withdrawal. Verify no approval transfers to replacement pairs and no unsent removal proceeds after revocation.
- [x] 4.3 Connect daily sync, notifications and verified registration status. With an isolated scheduler, test local time changes, stale triggers, concurrent claims, account and endpoint rebinding, locked vaults, repair and removal. Assert at most one claim per local date.
- [x] 4.4 Run concurrent desktop and worker sessions against one temporary store. Verify busy refusal, consistent reads, targeted Stop, live progress, independent withdrawal and worker survival after window exit. Document ownership and recovery in the native app.

## 5. M4 — Install the native app

- [x] 5.1 Stage the arm64 native app with one worker. Verify identity, version, macOS 14 target, signatures, notices, restricted clean install and cleanup.
- [x] 5.2 Verify direct native launch into Welcome and a returning Library, with no switcher or web runtime.
- [x] 5.3 Reopen the installed app on interrupted and damaged profiles. Verify preservation, no replay and no automatic restart.
- [x] 5.4 Verify installed profile and vault continuity using isolated accounts and test entries. Compare organization, worker binding, history, approvals, credential access and outstanding evidence across native restarts. Prove Preview isolation.
- [x] 5.5 Run the automated layout and native event matrix in design decision 6. Check keyboard, accessible status events, visible counts, IME, focus, destructive dialogs, gestures and window behavior. Retain machine-readable results and diagnostic captures.
- [x] 5.6 Reconcile the six-capability inventory with executed native results, record candidate hashes and withhold release for missing or failed evidence.

## 6. M5 — Qualify the replacement

Run performance trials last, after functional, recovery and installed checks on the unified workflow.

- [x] 6.1 Freeze the additional synthetic library. Run 34 native-only trials as defined in design decision 6. Replay the archive and verify hashes, rates, frame correctness and whole-process attribution.
- [x] 6.2 Record absolute limits and desired native targets. Justify the 0–5 ratings and verify the 30/30/20/20 calculation. Build time and size have zero weight.
- [x] 6.3 Verify the staged app retains current data, worker identity and read-only reconciliation after an interrupted save without restoring a stale backup.
- [x] 6.4 Deliver an Apple silicon readiness report with raw evidence, known risks, distribution implications and recovery instructions. Require all mandatory checks and at least 80/100. Leave publication for separate approval.

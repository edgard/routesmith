# Tasks

Use the [acceptance scenarios A–I](specs/native-desktop-preview/spec.md) and [design decisions](design.md) throughout. Each phase ends with a runnable build and a record of what passed, failed or remains unverified. Keep all data and operation tests offline.

Run every check unattended, including setup and result verification. Use automated input and assertions for all workflows. Exclude physical trackpad testing and manual screenshot review from acceptance. If a prerequisite is unavailable, record the affected check as unverified with the reason and continue without requesting user action.

Run local tests only on the Apple silicon Mac. Intel macOS, Windows and Linux are secondary CI-only targets. Use available runners on a best-effort basis for builds and headless tests, then packaging, offline launch and native checks where supported. Record failures and unavailable checks without holding up any phase or requiring local follow-up.

## 1. P0 — Native shell and platform feasibility

- [x] 1.1 Freeze the comparison commit, OS and hardware matrix, display settings and release features. Save reproducible production desktop and worker dependency trees for A.
- [x] 1.2 Create the isolated `prototypes/gpui/` workspace, locked Kit backend and distinct application identity. Document both Cargo commands and run them from a clean checkout without Node or npm.
- [x] 1.3 Bundle licensed fonts, icons, artwork and shared theme values. Render the Library shell, search field and confirmation and compare the reference screenshot and logical bounds with B.
- [x] 1.4 Exercise keyboard navigation, input composition, Escape and reduced motion in real windows. Record control labels, initial Cancel focus and restored focus for H.
- [x] 1.5 Use system window decorations and ordinary close and Quit behavior. Verify that native window close and application Quit exit without prompting, delaying or managing an operation.
- [x] 1.6 Verify the shell build and launch on the local Apple silicon Mac. Record the deployment target, tested OS, rendering, window and input blockers and the P0 feasibility decision against A, H and I.

## 2. P1 — Offline engine and Library List

- [x] 2.1 Open the disposable account through the existing application service. Test the standard fixture counts, a retained-owner reopen and a clean new process. Verify zero live requests, profile access, vault use and schedule registration.
- [x] 2.2 Connect the application-owned controller, bounded workers, reliable completions and independent control path. Inject late events and drop a child view to prove an accepted command still reaches reconciliation.
- [x] 2.3 Implement the Library sidebar, smart folders, active counts, compact drawer and virtual List. Check navigation, focus and correct row positions from first to last and back.
- [x] 2.4 Connect favorite, refresh, loading, empty and error states. Automate steps 1–3 of C and verify prior data survives a failed refresh.
- [x] 2.5 Add synthetic-only seed support for overview, mixed-detail and long-route fixtures in both comparison builds. Check canonical hashes, point counts and expected results against the documented fixture table.
- [x] 2.6 Document how to reproduce P1 and measure first launch, idle and List on the reference host. Check the row bound and compare release feature graphs with P0.

## 3. P2 — Library behavior at scale

- [x] 3.1 Port the query index, Polish text folding, filters, Near home and stable ordering. Run headless tests for unit boundaries, saved searches and equal-count membership changes.
- [x] 3.2 Implement explicit selection, Select all and totals. Reproduce D's exact 2,500 and 1,499 selections and reject delayed, reordered and identically reissued results.
- [x] 3.3 Add virtual Grid, route details, shared view state and return anchors. Test switching views, favorite independence, compact two-column layout and restoration by route ID.
- [x] 3.4 Add representative Settings and Full Auto forms with separate draft, save and revert behavior. Verify both unit systems, aligned headers, independent categories and zero implicit runs or grants.
- [x] 3.5 Implement the paired input and presentation measurement harness. Confirm that a deliberately stale result fails and that raw samples, expected IDs, fixture hashes and per-run p95 values are reproducible.
- [x] 3.6 Record the automated P2 workflow and matched List and Grid results for both large fixtures. Check scroll, filter, live row and card limits from E and document any bottleneck.

## 4. P3 — Shared maps and elevation

- [x] 4.1 Port projection, segment intersection, distance and elevation calculations. Run F's headless cases for date-line wrapping, gaps, boundaries, singleton points and missing samples.
- [x] 4.2 Render a shared map and profile in Library and comparison surfaces. Test reference choice, visibility, pointer and keyboard inspection, area selection, expansion and Escape without changing bulk selection.
- [x] 4.3 Expose scoped local raster bytes while retaining the existing desktop response. Run old and new reader tests with valid, partial, missing, oversized, malformed and unauthorized sources and verify attribution and zero network fallback.
- [x] 4.4 Add bounded decoding, cache eviction and request coalescing. Check the F limits, alignment after resize and scale changes, same-ID changed geometry, stale source results and zero reads on idle repaint.
- [x] 4.5 Document the map fixtures and record P3 comparison captures and paired measurements. Check both area workloads, live Map rows and 50,000-point cursor latency against E.

## 5. P4 — Review, recovery and background work

- [x] 5.1 Wire Analyze and the Review queue into the shared map. Test eight entries, partial field choices, navigation and draft invalidation on changed account, route, revision or proposal.
- [x] 5.2 Add quick and full duplicate comparison and a cancellable removal preview. Verify focus, scrolling warnings, retained drafts, both route IDs and zero removal sends after Cancel.
- [x] 5.3 Connect one-use edit and restore confirmations to History. Automate all nine C checkpoints, including unchanged geometry, restored title protection, linked history and the same-sandbox reopen.
- [x] 5.4 Exercise cancelled, reused, reopened, revoked and stale confirmations. Count dispatches and verify zero additional sends, including after double submit.
- [x] 5.5 Add external-session progress, refresh invalidation and Stop. Use the two-completion barrier to prove G, including stale Stop rejection, successful retry and filtering while refresh is held.
- [x] 5.6 Exercise synthetic Full Auto with independent grants and withdrawal. Verify zero removals before handoff and exactly one reconciled fixture removal when withdrawal follows dispatch.
- [x] 5.7 Interrupt a synthetic engine process before handoff, after acceptance and before History publication. Reopen the same test-owned store in a fresh process. Verify exact dispatch counts, one original run, blocked ambiguous work and no replay after repeated status checks.
- [x] 5.8 Inject both journal failures from the design, reopen and check status. Verify original run identity and exact change counts. Document the P4 recovery procedure, evidence and limits of in-process reopening.

## 6. P5 — Integrated comparison and decision

- [x] 6.1 Verify B on the local Apple silicon Mac. Retain 12 layout combinations per implemented surface (96 captures for eight scenes), measured bounds and automated layout checks.
- [x] 6.2 Complete H on the local Mac with automated keyboard-only navigation, native window controls, simulated drags and continuous scrolling with momentum. Verify window movement, visible focus, labels, control states and final match and selection counts for the integrated workflow.
- [x] 6.3 Produce a standalone Apple silicon macOS preview bundle. Verify offline clean launch and removal, inspect loaded processes and dependencies, and repeat isolation checks with the existing desktop installed.
- [x] 6.4 Run the full matched release protocol on the reference M4 at the display's current refresh rate, including ten launches per shell, three paired runs, refresh peaks and 100 navigation cycles. Record and compare rates across runs. Update the benchmark report and instructions to accept any matching positive rate. Retain raw data, environment, hashes, invalid results and mandatory versus desired outcomes.
- [x] 6.5 Report matched Apple silicon build, label edit, CI and package costs as informational measurements with zero weight. Verify the documented launch and headless test commands, compare production graphs with P0 and run the existing desktop and worker regression checks.
- [x] 6.6 Update the P5 decision record using only the required Apple silicon evidence for A–I and design decision 9. Score responsiveness (30%), memory (30%), architecture and maintenance (20%) and native experience (20%). Retain the historical result and report secondary CI results, failures and reasons for gaps separately. Leave production migration and release unchanged.

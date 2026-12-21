# Design

## Context

The [replacement](proposal.md) uses the [workspace delta](specs/desktop-workspace/spec.md) and the existing Rust Desktop service. [P5](../../../prototypes/gpui/P5.md) is historical evidence from an offline slice. Qualify the completed native app independently.

Use GPUI Kit directly for the connected desktop. There is one product entry point and one independently scheduled worker. Offline Preview remains a separate disposable build.

## Goals / Non-Goals

**Goals**

- Deliver the full connected Library-first desktop on Apple silicon, macOS 14+ deployment target. Retain the cycling identity, selection-based Update, deliberate authorization and ordinary native exit.
- Preserve the current profile, service authority and original journal evidence across restarts.
- Verify usability and runtime gains on the completed interface, independently of build cost.

**Non-goals**

- No CLI migration, new data format, parallel service, new scheduler, changes to Komoot rules, or public release in this change.
- Defer Intel macOS, Windows and Linux until Apple silicon is complete. Do no work on the outgoing desktop or paired comparisons.

## Decisions

### 1. Share the Rust presentation and isolate the entry points

Extract the reusable controller, model, map, tiles, theme, views and licensed assets from the preview into one native presentation package with separate connected and disposable entry points. Keep the existing preview commands, identity, test drivers and benchmark archive usable. Use a separate Cargo invocation for each product. The connected dependency graph must exclude `routesmith-application/synthetic`, test drivers and fixture selection. Check resolved features and linked binaries in CI. A runtime flag cannot undo Cargo feature unification.

The connected entry opens `Desktop::open()` once. No account opens Welcome. A returning account loads its snapshot, checks progress and opens All routes in the saved view. First sign-in explicitly calls the existing connect and read-only refresh flow. Never run the preview bootstrap against the real service.

### 2. Keep authority in the shared service

Retain the preview's app-owned controller, bounded background commands, independent Stop and revoke path, and immutable snapshots. Drive the service directly with typed intents. Use the existing bridge as a coverage checklist. Reimplementing the serialized request protocol would duplicate scope validation. Native pickers supply paths for maps, backup, replacement and export. Use the scoped [raster reader](../../../crates/application/src/maps.rs) and retain batch, decode and cache bounds.

Bind results to the account, session, generation and relevant snapshot version. Observe progress by account, job and sequence. A changed stamp invalidates stale views even when counts match. Discard old-account drafts, previews, selections, tiles and queued events. Preserve the latest valid query and intersect explicit selection with current IDs. Credentials stay in the existing [vault](../../../crates/adapters/src/vault.rs). Never persist UI drafts containing secrets, log provider payloads or forward a key to another endpoint.

Use the current [private store](../../../crates/adapters/src/store.rs), credential slots, writer lock and journal in place. Never overwrite recent evidence with a stale backup. Block release on unverified continuity.

### 3. Prove behavior before enabling connected use

Use the six installed capability specs as the parity checklist. Track each scenario by name, automated test and result. Test connected startup and account lifecycle with temporary production-format profiles and test-only provider, vault and scheduler boundaries. The synthetic preview alone cannot exercise these paths. Keep fakes and fixture overrides out of release binaries. Run package checks against the actual candidate in an isolated home with outbound access and real profile access denied. Never enroll a real schedule, spend provider credits or mutate a rider's account in acceptance.

| Phase | Deliverable and exit evidence |
| --- | --- |
| M0 · Separate startup | Independently runnable preview and internal Apple silicon shell. Clean, returning, locked and damaged profiles open the correct state. Zero implicit logins, maintenance or schedule changes. |
| M1 · Account and Library | [Workspace](../../specs/desktop-workspace/spec.md) and [Library](../../specs/route-library/spec.md) parity for Welcome, connections, safe switching and disconnection, refresh, saved queries, bulk organization, Archive, details, map and elevation, settings, GPX, backup and replacement. Verify stable IDs on native reopen. |
| M2 · Review and recovery | [Maintenance](../../specs/tour-maintenance/spec.md), [duplicates](../../specs/duplicate-review/spec.md) and [History](../../specs/history-and-recovery/spec.md) match across analysis, contextual queues, partial changes, permanent loss decisions, verification, selective restore, resume and reconciliation. Test interruption across native restarts. |
| M3 · Update preferences and daily sync | [Daily sync](specs/daily-sync/spec.md) uses saved categories for the whole active library. Only the scheduled job may use automatic deletion permission. Exercise worker contention, invalid bindings, locked credentials, missed triggers and withdrawal. |
| M4 · Installed product | Stage the native executable and one adjacent worker. Exercise installed startup, profile continuity, independent recovery and native window checks. |
| M5 · Readiness | Qualify native runtime, memory and required capabilities. Report release blockers without publishing. |

Capture the account, version and selected IDs when opening Update. Require a matching selection on submit. Revalidate owned active routes against fresh discovery before paying for evidence or writing. Check naming conflicts across the whole library. Keep an individual request’s field choices and review scope separate from cached suggestions, saved defaults and scheduled work. The foreground update never accepts a deletion grant. Duplicate removal requires a separate decision.

### 4. Separate Stop from process exit

GPUI handles ordinary close and Quit immediately, without a quit controller, delay or implicit cancellation. Explicit Stop prevents further writes and preserves verification. Keep withdrawal of deletion permission usable even while another writer holds the lock.

Persist intent before handoff. Kill a disposable process before dispatch, after provider acceptance and after verification before History publication, then reopen in the installed native app. Expect exactly 0, 1 and 1 original sends, zero replays and at most one credit under the original run ID. Exercise both journal write failures and ambiguous results. Check status can read back evidence. Only a fresh explicit decision can resume eligible remaining work. A separately scheduled job does not depend on either window.

### 5. Install the native executable and worker

Stage one arm64 Routesmith.app containing the connected GPUI executable and Contents/MacOS/routesmith-worker. Keep the existing app identity, path, version and minimum deployment target. Open the GPUI binary directly. Exclude all web assets, runtime selectors and Preview code.

Test a disposable installation and reopen seeded accounts after edits and interruptions. Verify saved permissions, approval scope, journal and worker binding. Validate Preview isolation separately.

Keep the existing worker arguments, registration identity, local date claims and independent authorization checks. Native reopen never changes the registration. Test the actual sibling lookup, version metadata, licenses, minimum OS, signature integrity, installer contents and cleanup. Verify keychain continuity using isolated test entries where unattended access is available. Report missing evidence honestly. A shared service name alone cannot prove access after a binary change.

### 6. Qualify against the finished product

Complete functional and installed checks before collecting performance traces. Run required checks unattended on the local Apple silicon Mac. Preflight permissions, display and session. A missing prerequisite records an unverified result, blocks the affected promotion and leaves independent checks running. Use no manual gestures, permission prompts, global preference changes, required screenshot review or live provider account. Keep actual macOS version separate from the deployment target.

- Run all six capability suites. Cover Welcome and new dialogs as well as P5's eight scenes at 1440 × 940, 1280 × 800 and 1024 × 720, both unit systems and 100% and 150% text. Assert bounds, alignment, focus, labels, accessible status events, visible counts, IME handling, Escape, Cancel, drags, momentum scrolling, window controls and ordinary exit. Use automated event and semantic assertions without a screen-reader walkthrough.
- Measure only optimized native builds from one revision. Verify direct startup with the packaged app. Use ten launches, three trials each for seven interaction workloads, one Overview refresh and two 100-cycle memory runs. Use the existing display rate and verify ordered IDs, counts, totals, frames, hashes and presentation timing. Keep failed attempts and host metadata.
- Require the P5 mandatory limits. Overview List/Grid p95 ≤50 ms each and area ≤100 ms. Mixed List/Grid ≤100 ms each and area ≤200 ms. Cursor ≤33 ms, scroll ≤25 ms, median launch ≤1.5 s, settled CPU ≤1% of one core and fewer than 80 live rows per view. A wrong result fails even if fast.
- Record whole-app refresh peak and settled RSS including helpers. Repeat the 100-cycle Mixed test on the native app and use a second deterministic, representative synthetic library with varied tracks and gaps. Freeze inputs before measurement. Retain the 30-second settle and 60-second idle windows. Report per-process figures, shared-page treatment and sampling gaps. Investigate outliers without discarding them.
- Rate responsiveness and memory at 30% each, architecture and maintenance and native experience at 20% each. Use ratings from 0 to 5 and sum weight × rating / 5. Report native absolute targets and warmed growth separately. Build duration and footprint carry zero weight. Require all mandatory evidence and at least 80/100. Do not run any other desktop for comparison.

## Risks / Trade-offs

- **Feature drift** → Check stable IDs and outcomes against the six specifications and deterministic Rust fixtures.
- **Synthetic improvements overstate real gains** → Separate service and presentation timing. Report the single P5 memory run as a baseline, without claiming a leak or production savings.
- **Packaging affects credentials or worker paths** → Exercise the actual installed native bundle with isolated accounts.
- **Incomplete evidence** → Keep the build internal and list missing checks.

## Migration Plan

M0–M3 implement the product. M4 verifies native installation. M5 records the decision. No work on the outgoing product belongs in these phases.

Publication requires separate authorization. On failure, hold distribution and preserve the current private profile and journal for the next verified build.

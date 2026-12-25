# Proposal

## Why

The desktop sometimes reports what was eligible or cached rather than what actually happened. This matters when a rider trusts a restore result, reviews possible charges, stops discovery or approves a daily job.

## What Changes

- Preserve usage evidence across interruption and distinguish partial restoration from edits that became ineligible.
- Stop new discovery reads after cancellation, refresh expired review state, and recheck explicitly cleared descriptions instead of reusing stale text.
- Correct AI disclosures, download totals and platform wording. Keep the existing check-only behavior covered by regression tests. Respect the home exclusion across equivalent geographic coordinates.
- Revalidate daily activity and registration at display time, enumerate enabled edits on confirmation, and surface skipped work. Exercise the existing Windows scheduler checks in CI.
- Honor the specified GPX preview order without removing the destination conflict check; scale selection lookup to large libraries and retain failed entries for retry.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `history-and-recovery`: Preserve interrupted analysis usage and report recovery by verified field outcome.
- `daily-sync`: Timely schedule status, effective policy confirmation, attention for skipped dispatches and registration checks.
- `desktop-workspace`: Consistent disclosures, results, cache accounting, geographic privacy and device language.
- `route-library`: Cancellation, freshness, description clearing and selection-bound GPX preview.

## Impact

Changes span native views and controller, application orchestration, the Komoot reader, private run records and hosted checks. No wider mutation permissions, automatic retries, new providers or destructive database migration. See audit.md for evidence and coverage. The separate `fix-library-filter-and-export-issues` change owns filename reservation, proximity matching and collection guidance; land its L01 manifest and result contract before implementing R04–R05. Other tasks can proceed independently.

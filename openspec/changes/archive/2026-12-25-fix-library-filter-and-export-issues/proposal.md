# Proposal

## Why

A GPX export can write one route under another route’s previewed name, then report that same name as skipped. The library can also exclude nearby tracks, misdiagnose empty saved searches and reveal only one of several blockers when removing a collection.

## What Changes

- Freeze each route ID and preview filename together, reserve case and Unicode equivalents throughout the batch and report each actual output or skip. Preserve existing files and track verification.
- Use spherical distance for Near home across the accepted coordinate range.
- Explain missing home settings through nested smart folders and distinguish empty saved Archive searches from an empty Archive.
- Identify all direct smart-folder dependencies when removal is blocked.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `route-library`: Define export identity under collisions, radius semantics, scoped empty states and complete deletion guidance.

## Impact

Desktop library index and empty states, domain organization validation, application GPX export and related tests. No changes to Komoot writes, authorization, backup formats or stored queries. Land the GPX batch contract (L01) before the export interaction work (R04–R05) in `fix-desktop-state-and-run-reporting`. Other work can proceed independently. Gravel under 50 km stays removed from the sidebar; existing saved searches retain their original scope.

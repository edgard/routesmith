# Proposal

## Why

Riders need a desktop home for finding, comparing and organizing their planned Komoot routes. A fresh product can keep everyday browsing independent of paid analysis and make every change to Komoot deliberate.

## What Changes

- **BREAKING** Build an entirely new desktop product for macOS, Windows and Linux with a new Rust engine shared by the app and its private worker. No public CLI, reused application code, compatibility layer, migration or access to previous installations. Each rider connects afresh.
- After connecting Komoot, open **Library → All routes**. Refresh from Komoot without paid analysis. Let riders search, filter and sort, switch between List, Grid and Map, compare tracks and elevation, and inspect a route without starting maintenance.
- Keep folders, tags, favorites, smart folders and a reversible Archive on this device for each Komoot account. Support creating, editing and removing collections, bulk actions, same-account organization backup and GPX export. Komoot remains authoritative for owned planned routes. Archived routes stay in Komoot and out of ordinary maintenance.
- Request read-only analysis separately. Open Review from the library for a route or queue. Protect manual and restored names. Compare suggestions against current values, choose a title or individual edits and verify only the approved changes. Keep Full Auto one action away for enabled edits across all active routes, regardless of browsing filters.
- **BREAKING** Keep exact duplicates for review by default. Confirm the specific copy and all current losses for each manual removal. Only a separate, revocable opt-in for the current account allows unattended deletion in Full Auto, including scheduled runs.
- Bring library preferences, automation and independent service connections together in Settings. Let riders edit the daily schedule, disconnect Komoot or remove individual provider credentials. Keep organization and recovery evidence private across sign-out. Verify each outcome in History and allow selective restoration only within the approved scope and field dependencies.
- Follow the Routesmith cycling identity and library-first prototype across all screens and dialogs. Keep native window controls on macOS, Windows and Linux. Preserve the reference layout inside the window.
- Deliver unsigned verification packages with a read-only Komoot connection. Separate offline editing practice from live accounts and keep remote changes disabled until a single revision has platform and provider evidence. Defer signing and notarization to release preparation.

## Capabilities

### New Capabilities

- `route-library` covers collections, queries, views, map comparison, local organization, selection and GPX export.
- `desktop-workspace` covers installation, shared navigation and appearance, Settings, accessibility and job feedback.
- `tour-maintenance` covers active route scope, contextual Review, Full Auto, provider boundaries and verified saves.
- `duplicate-review` covers exact matches, comparison, manual confirmation, unattended consent and verified removal.
- `history-and-recovery` covers durable desktop state, exclusive access, run details, reconciliation and selective restore.
- `daily-sync` covers optional background Full Auto, notifications and account-safe schedule management.

### Modified Capabilities

None. This is the first OpenSpec change in the repository.

## Impact

The release delivers new desktop packages, local storage, provider connections, user-scoped scheduling and an independent test suite. Komoot supplies the initial library. Organization, permissions, credentials, history and schedules start fresh. The app never reads, alters or disables older installations or their jobs. Installation guidance must explain that independently configured jobs can still change Komoot. This change is planning only.

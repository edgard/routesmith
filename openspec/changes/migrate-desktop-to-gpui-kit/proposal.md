# Proposal

## Why

Routesmith will replace the desktop presentation with GPUI Kit. The [native prototype](../../../prototypes/gpui/P5.md) demonstrated responsive browsing and lower memory use on Apple silicon. The next step is a complete, independently runnable native product with durable accounts, verified edits and recovery.

## What Changes

- Build one Rust desktop executable that opens directly into Welcome or the returning rider’s Library. Package it with one independently registered Rust worker.
- Preserve the existing profile, credentials, permissions, organization, History and outstanding evidence in place. Keep offline Preview separate.
- Replace the separate foreground maintenance modes with one Update action for selected routes. Preserve library-wide safety checks and optional daily work.
- Cover the six desktop capabilities using native automation, disposable profiles and simulated external services. Treat ordinary close and Quit separately from explicit Stop.
- Qualify the Apple silicon build unattended. Prioritize responsiveness and memory, then architecture and native usability. Keep release approval separate.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workspace` requires direct native startup, profile continuity, independent recovery and native qualification before release.

- `route-library` binds Update to explicit membership.
- `tour-maintenance` scopes analysis, review and automatic edits to chosen routes and fields.
- `duplicate-review` keeps irreversible decisions separate.
- `history-and-recovery` records and protects scoped work.
- `daily-sync` retains its independent account-wide scope.

## Impact

Work is confined to the native product, shared Rust services and tests, its packaging and documentation. No work on the outgoing app, compatibility switch, parallel installation, comparative build or paired run is required. Secondary platforms follow after Apple silicon. Publication and retirement of released artifacts require a separate release decision.

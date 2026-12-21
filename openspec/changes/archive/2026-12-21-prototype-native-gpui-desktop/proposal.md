# Proposal

## Why

Routesmith already runs its route and recovery logic in Rust, but its desktop experience spans Tauri, a WebView and a separate frontend toolchain. An isolated GPUI Kit preview can show how a single Rust stack affects responsiveness, memory use, maintenance and native interaction on Apple silicon macOS while preserving the library and visual identity. The shipped desktop keeps its existing platform support.

## What Changes

- Build **Routesmith Native Preview** as a separate, offline executable with a disposable account and the existing Rust application service.
- Exercise the Library in List, Grid and Map, with shared filters and selection, route details, offline maps, elevation, Review and duplicate comparison. Include representative Full Auto and Settings controls.
- Verify one reversible title edit through History and test cancellation, external changes and interruption recovery through the existing account journal. Keep window close and Quit immediate and free of prompts.
- Run all acceptance checks unattended. Local tests use only the Apple silicon Mac with its current display settings. Compare both release builds at the same recorded refresh rate on common fixtures for latency, memory, native usability, visual consistency, clean builds and packaging.
- Use best-effort CI only for Intel macOS, Windows and Linux. Report failures and gaps as portability risks without blocking the prototype decision.
- Give responsiveness and memory 30% each. Give architecture and maintenance 20% and native experience 20%. Report build time and package size separately with zero weight. Keep the mandatory isolation, packaging and launch checks. Any production migration requires a separate proposal.

## Capabilities

### New Capabilities

- `native-desktop-preview` provides a disposable native workspace for exercising representative route workflows and comparing their behavior and cost with the shipped desktop.

### Modified Capabilities

## Impact

The preview gets its own Cargo workspace under `prototypes/gpui/` and reuses `routesmith-domain` and `routesmith-application`. Limited additions may include synthetic fixtures, a typed offline tile reader and benchmark hooks for both test shells. The existing desktop, worker, data formats, provider integrations, release graph and six production capability contracts stay intact. The preview has no access to live accounts, credential stores or system schedules and is excluded from distribution.

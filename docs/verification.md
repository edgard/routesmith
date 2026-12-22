# Native desktop verification

[Latest Apple silicon assessment](../crates/desktop/READINESS.md) · [Scenario inventory](../crates/desktop/parity.md) · [Recovery tests](../crates/desktop/recovery.md)

[Final native code audit](native-audit.md) · [Mac upgrade procedure](release.md#check-an-upgrade)

## Reproduce the checks

Run `make setup`, `make check`, then `make verify-mac` in an existing unlocked Apple silicon desktop session. Native input checks require already available Accessibility and event access. Benchmarks require existing screen capture access for the offline window. The tools do not change permissions, display settings or input sources. Unavailable checks remain unverified.

- Sign in with the offline fixture and inspect the optional services at both text sizes. Verify that blank credentials remain unchanged and disabling online maps persists.
- Check street-map XYZ alignment, scope, opt-out, tile limits, cache expiry and account isolation using fixture tiles. With the installed app’s network blocked, check the tracks-only fallback in both the map header and expanded view. Verify that turning off the background in one view also turns it off in the other. These checks do not measure public tile availability.
- Check both the connected executable and the worker for unintended test features. Inspect signatures, architecture, minimum OS, dependencies and the bundle contents.
- Exercise a fresh home, saved Library, restricted profile, damaged records and repeated launch. Reopen interrupted operations after each journal checkpoint and verify that no request is replayed.
- Test unavailable storage, a missing session, a restricted item and dummy credentials in a disposable Keychain. Verify the default and sole search entry belong to the temporary home. Verify Preview cannot see the connected profile.
- Check keyboard navigation, focus, cancellation, visible counts, native window controls, marked text and momentum scrolling. Check nine layouts at three window sizes, two unit systems and two text sizes.
- Use a dedicated temporary directory for the workflow, layout and benchmark drivers. On this Mac the preview can leave synthetic profile databases behind after exit. Remove only the disposable run directory once the drivers have exited and the evidence is saved.
- Run `make benchmark` last. [Measurement details](../crates/desktop/bench/README.md) explain the traces and replay. Network latency and live providers are outside this score.

Local Apple silicon qualification covers performance and the full interaction suite. Release builds additionally require the [installer checks](../.github/scripts/check-install.py) on both Mac architectures, Windows Server 2025 and Ubuntu 24.04. Each runner opens the installed app and checks the worker. Windows and Ubuntu also test removal. Windows uses a hosted desktop and Ubuntu uses Xvfb. A new ad hoc build may need fresh Keychain permission. The upgrade test checks profile continuity and restricted access. A disposable hosted runner separately checks scheduling.

## Desktop profile reopen

The [upgrade check](../crates/application/tests/upgrade.rs) reopens a temporary library containing saved organization, permissions, a daily registration and a recoverable change. The installed binary saves and reverses a favorite. The test verifies that Preview leaves the connected records alone and that active approvals cannot survive restart.

On Mac, launchd still starts the sibling worker with an opaque registration ID. The worker replaces its process with the native executable in headless mode. This keeps credential reads under the same executable identity as interactive saves. The [installed checks](../crates/desktop/bench/candidate.py) verify the handoff and rejection of malformed and stale invocations before a window or database is created. The [vault check](../crates/desktop/bench/vault.py) verifies access to a dummy credential on restart, including a noninteractive read. These checks do not register a real task or authorize a live edit.

## Live checks

[Komoot verification](komoot-verification.md) records separate, explicitly authorized testing. Live actions are never part of unattended verification.

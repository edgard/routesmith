# Native desktop verification

[Historical Apple silicon migration assessment](../crates/desktop/READINESS.md) · [Scenario inventory](../crates/desktop/parity.md) · [Recovery tests](../crates/desktop/recovery.md)

[Final native code audit](native-audit.md) · [Mac upgrade procedure](release.md#check-an-upgrade)

## Reproduce the checks

Before merging code, run `make setup`, `make check` and `make test` locally. For native integration checks run `make verify-mac` in an existing unlocked Apple silicon desktop session. Native input checks require already available Accessibility and event access. Benchmarks require existing screen capture access for the offline window. The tools do not change permissions, display settings or input sources. Unavailable checks remain unverified.

- Sign in with the offline fixture and inspect the optional services at both text sizes. Verify that blank credentials remain unchanged and disabling online maps persists.
- Check street-map XYZ alignment, scope, opt-out, tile limits, cache expiry and account isolation using fixture tiles. With the installed app’s network blocked, check the tracks-only fallback in both the map header and expanded view. Verify that turning off the background in one view also turns it off in the other. These checks do not measure public tile availability.
- Check both the connected executable and the worker for unintended test features. Inspect signatures, architecture, minimum OS, dependencies and the bundle contents.
- Exercise a fresh home, saved Library, restricted profile, damaged records and repeated launch. Reopen interrupted operations after each journal checkpoint and verify that no request is replayed.
- Test unavailable storage, a missing session, a restricted item and dummy credentials in a disposable Keychain. Verify the default and sole search entry belong to the temporary home. Verify Preview cannot see the connected profile.
- Check keyboard navigation, focus, cancellation, visible counts, native window controls, marked text and momentum scrolling. Check ten scenes at three window sizes, two unit systems and two text sizes.
- Use a dedicated temporary directory for the workflow, layout and benchmark drivers. On this Mac the preview can leave synthetic profile databases behind after exit. Remove only the disposable run directory once the drivers have exited and the evidence is saved.
- Optionally run `make benchmark` last. [Measurement details](../crates/desktop/bench/README.md) explain the traces and replay. Network latency and live providers are outside this score.

Local measurements and historical readiness scores are not release gates. There is no need to refresh migration evidence when changing versions. A new ad hoc build may need fresh Keychain permission. The upgrade test checks profile continuity and restricted access.

## Release checks

Only the [manual workflow](../.github/workflows/release.yml) packages the app on GitHub. All four targets must pass [installer checks](../.github/scripts/check-install.py) on disposable runners. Each opens the installed app, checks its visible window, licenses and worker, then stops the app. No Preview build or general regression suite runs here.

- Apple silicon and Intel Macs: check ZIP architecture and signatures. Apple silicon also exercises a temporary launchd registration.
- Windows x64: validate all 35 daily task definitions without registering a task, install and remove the per-user NSIS package.
- Ubuntu 24.04 amd64: install and verify the Debian package, launch under Xvfb and check removal.

See [release preparation and retries](release.md#prepare-a-release).

## Desktop profile reopen

The [upgrade check](../crates/application/tests/upgrade.rs) reopens a temporary library containing saved organization, permissions, a daily registration and a recoverable change. The installed binary saves and reverses a favorite. The test verifies that Preview leaves the connected records alone and that active approvals cannot survive restart.

On Mac, launchd still starts the sibling worker with an opaque registration ID. The worker replaces its process with the native executable in headless mode. This keeps credential reads under the same executable identity as interactive saves. The [installed checks](../crates/desktop/bench/candidate.py) verify the handoff and rejection of malformed and stale invocations before a window or database is created. The [vault check](../crates/desktop/bench/vault.py) verifies access to a dummy credential on restart, including a noninteractive read. These checks do not register a real task or authorize a live edit.

## Live checks

[Komoot verification](komoot-verification.md) records separate, explicitly authorized testing. Live actions are never part of unattended verification.

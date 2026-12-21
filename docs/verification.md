# Native desktop verification

[Latest Apple silicon assessment](../crates/desktop/READINESS.md) · [Scenario inventory](../crates/desktop/parity.md) · [Recovery tests](../crates/desktop/recovery.md)

## Reproduce the checks

Run `make setup`, `make check`, then `make verify-mac` in an existing unlocked Apple silicon desktop session. Native input checks require already available Accessibility and event access. Benchmarks require existing screen capture access for the offline window. The tools do not change permissions, display settings or input sources. Unavailable checks remain unverified.

- Check both the connected executable and the worker for unintended test features. Inspect signatures, architecture, minimum OS, dependencies and the bundle contents.
- Exercise a fresh home, saved Library, restricted profile, damaged records and repeated launch. Reopen interrupted operations after each journal checkpoint and verify that no request is replayed.
- Test unavailable storage, a missing session, a restricted item and dummy credentials in a disposable Keychain. Verify the default and sole search entry belong to the temporary home. Verify Preview cannot see the connected profile.
- Check keyboard navigation, focus, cancellation, visible counts, native window controls, marked text and momentum scrolling. Check nine layouts at three window sizes, two unit systems and two text sizes.
- Run `make benchmark` last. [Measurement details](../crates/desktop/bench/README.md) explain the traces and replay. Network latency and live providers are outside this score.

Hosted jobs run connected and offline checks appropriate to their runners. Only the local Apple silicon run qualifies the app. A successful build alone cannot certify Keychain continuity or scheduled jobs on a signed upgrade.

## Live checks

[Komoot verification](komoot-verification.md) records separate, explicitly authorized testing. Live actions are never part of unattended verification.

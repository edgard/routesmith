# Final native code audit for 1.1.0-rc.1

Routesmith lets a rider organize planned Komoot rides, review proposed edits and recover interrupted work. The reference workload is one rider with up to 10,000 routes, a foreground window and a daily worker sharing the same profile. The audit followed those paths from the GPUI controls through Rust services, storage and packaging. It also checked the boundary between testing a build and releasing it.

## Must fix before a candidate

1. **Keep Update inside its selection.** The current UI already sent a selection. The [service](../crates/application/src/service/jobs.rs) still exposed an older whole-library command and the [planner](../crates/application/src/mutations.rs) relied on its caller to filter IDs. Restricted the old command to tests and fixtures, kept the scheduled entry point internal in production and bound the plan to the selected IDs and operation type. Review cannot remove a route. Duplicate review accepts one removal and no edits. [Regression tests](../crates/application/src/recovery/authority.rs) cover mismatched operations, stale selections, changed targets and unselected routes.
2. **Publish complete files.** Backups and scheduler registrations previously wrote directly to the final name. An interruption could leave a partial backup or an unrecognizable scheduler file. The [shared writer](../crates/adapters/src/store/private.rs) now writes privately in the same directory, syncs the file and publishes without overwriting. The test injects a failure after writing partial content and checks retry and collision behavior. A hard kill can leave a private temporary file.
3. **Check the archive that users receive.** A local package could skip the CI feature check. The [packager](../crates/desktop/package.py) now checks the connected dependency graph for both executables and verifies the extracted, stapled app before replacing the output. [Regression coverage](../crates/desktop/bench/test_report.py) includes a synthetic dependency rejection.
4. **Separate signing from publication.** The [workflow](../.github/workflows/release.yml) used to require publication to exercise hosted signing. A candidate can now be signed separately. Publication checks provenance, version, tag, reviewed ZIP digest and exact contents before signing the manifest. Offline fixtures exercised valid and invalid dispatches, wrong run metadata, changed content, a symlink and an extra file. A hosted candidate is publicly accessible.

## Additional fixes

5. **Account for outbound attempts.** Disabled implicit HTTP retries in the [analysis client](../crates/application/src/analysis/remote.rs). The application retains its explicit request accounting, pacing and backoff.
6. **Keep isolated tests predictable.** The [scheduler test](../crates/application/src/schedule/tests.rs) now closes input and waits for the child even when a service call returns an error. The [offline provider](../crates/application/src/mutations/provider.rs) stores its large request indirectly. Both production and all-target Clippy checks run cleanly with warnings denied.

## Verification boundary

The [assessment](../crates/desktop/READINESS.md) records the source, test inventory, local archives and runtime evidence. The [release procedure](release.md) covers Developer ID signing, notarization and the signed-to-signed Keychain check. Local ad hoc verification cannot establish signing continuity, Apple acceptance or hosted scheduler behavior. The final audit used offline fixtures and no real provider writes. Intel Macs, Linux and Windows remain best-effort hosted targets.

# Proposal

## Why

PR #7 changed only agent skills and `.gitignore` but consumed about 167 runner-minutes building four installers twice before merge. Publishing also requires fresh migration evidence, a separate tag, and copying a candidate run ID and digest between runs, even though the maintainers want to test locally and review a finished draft.

## What Changes

- Run one lightweight Linux check on relevant pull requests, cancel superseded work, and skip changes limited to documentation, OpenSpec, agent skills and the root `.gitignore`. Do not build, test or package the desktop on routine pushes, merges or tags.
- Move functional and regression testing to the local development checklist. Keep local packaging, upgrade tests and optional performance measurements without requiring a score or fresh source-bound assessment.
- Run CodeQL weekly only, retaining Actions, Python, Rust and Swift analysis.
- **BREAKING** for release operators: replace `verify`, `candidate` and `publish` dispatches with one manual run on upstream `master`. Derive the version, tag and notes from the selected commit. Check the lockfile, tags and published releases before building. Build and verify all four installers, reject conflicting drafts in the final job, sign the checksums and prepare a GitHub draft. The maintainer verifies the draft against the run's commit before publishing it in GitHub Releases.
- Let maintainers retry failed targets without rebuilding successful ones. Reuse verified installers only within the same workflow run and commit. Require all four targets, a signed manifest and manual publication.
- Point the README to the latest stable release and its notes, with version-independent filename examples. Keep verification of published downloads tied to the selected release tag.

## Capabilities

### New Capabilities

- `desktop-releases`: Local-first validation, scheduled security scanning, release-only packaging and delivery of a verified draft for human publication.

### Modified Capabilities

- `desktop-workspace`: Replace migration-era qualification as a release prerequisite with verified installer and signing requirements. Preserve Mac installation and upgrade guidance.

## Impact

- Replace the current check, reusable package and release workflow arrangement with `check.yml`, `codeql.yml` and `release.yml`. Switch GitHub CodeQL from default to advanced setup as a coordinated repository setting change.
- Update the Makefile, README, contributor instructions, verification and release guides, and related tests. Keep local analysis tools and historical evidence; do not change app behavior, supported platforms, performance targets, Windows task validation or published download formats.

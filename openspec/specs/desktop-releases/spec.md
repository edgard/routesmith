# desktop-releases Specification

## Purpose

Give maintainers quick feedback during development and one manual way to prepare verified desktop installers for publication.

## Requirements

### Requirement: Local-first development checks
Routine desktop CI SHALL check formatting, locked workspace resolution, workflow safety, title format and dependency changes on every pull request. It SHALL run the domain library tests and offline release tests. Quality Gate SHALL require all these checks. Routine CI MUST NOT build the desktop, run the full application suite, install packages or run benchmarks. Contributors SHALL have documented local commands for development and regression testing.

#### Scenario: Update an application pull request
- **WHEN** a pull request includes source or build changes, even alongside documentation
- **THEN** one Linux job checks formatting and basic project validity without building the desktop or uploading installers
- **AND** a newer revision cancels unfinished checks for the same pull request without affecting other pull requests or releases

#### Scenario: Report a gate on documentation-only changes
- **WHEN** a pull request changes only documentation, OpenSpec artifacts, agent skills or the root `.gitignore`, including agent skills and `.gitignore` together
- **THEN** the same lightweight checks run and Quality Gate reports their result

#### Scenario: Avoid duplicate runs
- **WHEN** a branch is pushed, a change merges to master or a tag is pushed
- **THEN** the push itself starts neither the PR workflow nor a release build

### Requirement: Code scanning
CodeQL SHALL scan Actions, Python, Rust and Swift on pull requests targeting master, pushes to master, weekly scans and manual dispatches. All runs SHALL use the same language categories independently of desktop packaging.

#### Scenario: Scan a pull request
- **WHEN** a pull request targets master
- **THEN** CodeQL analyzes Actions, Python and Rust on Linux and builds only the Swift probes on macOS
- **AND** scans produce no desktop builds or installers

#### Scenario: Verify all languages
- **WHEN** a push to master, weekly schedule or manual dispatch starts a scan
- **THEN** CodeQL analyzes all four languages without creating installers or a release

### Requirement: One manual release request
A maintainer SHALL be able to request a release from upstream master without supplying a tag, operation, previous run identifier or checksum. The release SHALL use the dispatched commit for its workspace version, notes, installers, signature identity and automatic version tag.

#### Scenario: Prepare a stable release or release candidate
- **WHEN** the maintainer dispatches a release with a new `X.Y.Z` or `X.Y.Z-rc.N` workspace version and matching nonempty release notes
- **THEN** the release uses the version prefixed with `v` and the matching notes, marking only the release candidate as a prerelease
- **AND** later commits on master do not change the selected source or tag target

#### Scenario: Reject invalid or conflicting requests early
- **WHEN** the request is outside upstream master, the version is unsupported, the notes are missing or blank, or that version already has a tag or published release
- **THEN** the request fails before starting installer builds and leaves existing tags, drafts and releases unchanged

#### Scenario: Catch a stale release lockfile
- **WHEN** the dispatched commit lacks `Cargo.lock` or dependency resolution would change it, including after a workspace version bump
- **THEN** preflight reports the lockfile problem before starting installer builds and does not update the lockfile

### Requirement: Release-only installer checks
A release SHALL require one verified installer per supported target from the same workflow run and commit. A retry SHALL reuse verified installers for successful targets that were not rerun. Each installer MUST successfully install or extract and launch the connected app with a visible window and a working bundled worker on a disposable hosted runner. A missing, skipped or failed target MUST block release preparation.

#### Scenario: Verify all supported targets
- **WHEN** a valid release request runs
- **THEN** the checks exercise the Apple silicon ZIP for macOS 26 or later, Windows x64 setup EXE and Ubuntu amd64 Debian package
- **AND** Windows and Ubuntu removal checks and offline Windows daily task definition validation pass before the set is accepted

#### Scenario: Refuse incomplete or substituted output
- **WHEN** any required check fails or an installer is missing, unexpected, duplicated, misversioned, altered in transit or from another run
- **THEN** the workflow fails without offering a release for approval or substituting a previous build

#### Scenario: Retry only the unavailable platform
- **WHEN** Apple silicon is cancelled twice while the other two targets pass, then succeeds on a partial retry of the same run and commit
- **THEN** the release uses the newly verified Apple silicon ZIP and the two retained verified installers without rebuilding them
- **AND** signing still requires exactly one valid installer for each target

#### Scenario: Refuse stale retry output
- **WHEN** a rerun target fails or its replacement installer is unavailable, expired, ambiguous or invalid
- **THEN** the workflow stops before signing or creating a draft and identifies the affected target rather than falling back to an older result
- **AND** an installer from a different run is never accepted, even for the same commit

### Requirement: Verified draft and manual publication
Automation SHALL deliver a GitHub draft containing exactly the three checked installers, their `SHA256SUMS` and its Sigstore bundle. It MUST verify the signature against the release workflow and commit and compare uploaded files with the originals before reporting success. Only a maintainer publishing the reviewed draft in GitHub Releases SHALL make the release public.

#### Scenario: Bind evidence to verified installers
- **WHEN** all three uploaded installers have been validated
- **THEN** automation SHALL attest their build provenance and the source dependency inventory from Cargo.lock before creating a draft
- **AND** changed installers or missing attestations MUST fail verification

#### Scenario: Detect conflicts with draft visibility
- **WHEN** the final job finds a draft for the requested version, a tag or published release has appeared since preflight, or the job cannot verify that the version is available
- **THEN** the workflow fails without creating a duplicate draft, changing existing releases or moving a tag

#### Scenario: Review the prepared release
- **WHEN** draft verification succeeds
- **THEN** the maintainer receives the draft link, version and full source commit SHA for review
- **AND** the review instructions verify the draft target and signed manifest against the successful run's SHA and all three installers against that manifest without requiring a published tag
- **AND** publication requires no additional workflow, rebuild, manual tag creation or digest entry
- **AND** absent manual publication the release stays in draft

#### Scenario: Fail safely during delivery
- **WHEN** signing, signature verification, upload, readback or version target verification fails
- **THEN** the workflow reports failure, never publishes and identifies any incomplete draft for cleanup rather than presenting it as ready

### Requirement: Current stable download guidance
The README SHALL direct users to the latest published stable release and its notes without a per-version edit. Published download instructions SHALL verify the signed manifest against the commit for the selected release tag and check the chosen installer against that manifest.

#### Scenario: Find the current installers
- **WHEN** a new stable release is published, followed by a draft or prerelease
- **THEN** the README still leads to the latest stable download and notes, with version-independent filename examples for all three targets

#### Scenario: Verify a published download
- **WHEN** a user verifies a download from a published release after master has advanced
- **THEN** the instructions use that release's tag to resolve the expected commit without requiring access to the release workflow run

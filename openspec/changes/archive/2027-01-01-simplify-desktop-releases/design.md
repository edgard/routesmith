# Design

## Context

`check.yml` calls `package.yml` on every push and pull request. The release workflow calls it again, then transfers a candidate between dispatches. The new design separates cheap feedback from distribution. The existing macOS download instructions pin the Sigstore identity to `release.yml@refs/heads/master`; keep that path and ref.

## Goals / Non-Goals

**Goals:** Make ordinary changes cheap by avoiding work rather than optimizing four builds. Keep a single source commit and set of installers from dispatch through draft review. Make failures visible before anyone publishes.

**Non-Goals:** No platform cuts, self-hosted runners, new signing service, automatic publication, changes to application performance budgets or deletion of historical measurements. This is not a new preview evaluation.

## Decisions

### 1. Separate development, security and distribution

| Workflow | Only trigger | Work |
| --- | --- | --- |
| `check.yml` | Relevant pull requests | One read-only Linux job: `cargo fmt --all -- --check` and `cargo metadata --locked --no-deps --format-version 1` for manifest sanity, not dependency or build verification |
| `codeql.yml` | Weekly schedule on the default branch | Actions, Python and Rust on Linux; Swift on macOS using the existing `Package.swift` probes |
| `release.yml` | Manual dispatch on upstream `master` | Preflight, four required package jobs, signed draft |

Use PR-scoped cancellation and exclude known non-build paths such as `docs/`, `openspec/`, `.agents/`, the root `.gitignore` and documentation files. The combination of `.agents/skills/**` and `.gitignore` in PR #7 skips CI; adding source, build or workflow changes runs it. Avoid a dependency cache or `make check` in CI: the latter compiles both normal and instrumented code. No push or tag triggers, including on merge. The repository currently has no required branch checks; do not make a path-filtered workflow a required status without handling skipped runs.

GitHub's default CodeQL setup adds push and PR scans even with a weekly schedule. Replace it with advanced setup, not an additional schedule. Keep the existing languages, use Rust's no-build analysis mode and restrict Swift compilation to the probes. Scanning is independent of test and release status.

### 2. Retire the migration gate, not the checks

Use `make setup`, `make check` and `make test` locally before merge, with `make verify-mac` and upgrade checks for relevant changes. Retain `make benchmark` for optional investigation. Keep `make package` as the local packaging path and remove the redundant qualification-gated `make candidate` entry point. Do not remove `bench/candidate.py`: it is an installed-app test used by `verify-mac.sh`.

Do not replay `qualification.py --release` or require changes under `measurements/migration` for a new version. Historical assessments still describe their original builds. Preview evaluation and review latency targets remain meaningful when measured; neither governs production release eligibility. Windows daily task validation remains mandatory under `daily-sync`.

### 3. Build and verify once per target

```text
Manual dispatch at SHA
  --> preflight version, notes and conflicts
  --> package + install checks (Mac arm64, Mac Intel, Windows, Ubuntu)
  --> verify exact files, sign manifest, upload and check draft
  --> STOP: maintainer reviews and publishes in GitHub Releases
```

Keep the upstream repository and branch restriction. Serialize releases without canceling a running release. Resolve `v<workspace.package.version>` and `docs/releases/<tag>.md` at the event SHA. Before allocating native runners, use read-only access to reject unsupported versions, blank notes, an existing version tag or a published release for that version. Require a tracked `Cargo.lock` and run `cargo metadata --locked --format-version 1` with dependency resolution enabled. Unlike the cheap PR check, this catches a version bump without the matching lockfile update. Do not repair the lockfile in CI. Fail closed on lookup or validation errors; a read-only release listing cannot establish that no draft exists.

Fold `package.yml` into one release-only matrix with platform setup steps. Use the existing `crates/desktop/package.py` build and packaging path rather than a separate workspace build followed by another packaging build. Retain locked dependencies, connected-only feature checks, license checks, Mac ad hoc signing, `.github/scripts/check-install.py` and Windows task fixtures. Keep the disposable Mac scheduler check as a focused platform check. Move broad offline test suites and Preview window exercises out of the release matrix; the installed product window is what must launch. Disable matrix fail-fast so a single failure does not cancel other targets that could finish and be reused. All four targets still have to pass.

### 4. Use a verified draft instead of cross-run promotion

Only the final job needs release write and OIDC permissions. After all four targets pass, this job checks for a conflicting draft before signing. GitHub lists drafts only for callers with push access, so use the authenticated, paginated releases list, not the published-release lookup by tag. Immediately before creating the draft, recheck the tag and all releases for that version. Stop on any conflict or lookup error without modifying existing objects. Never execute downloaded installers or check out product code in this job.

Use **Re-run failed jobs** for transient failures. During the 1.2.0 release, two Apple silicon runner cancellations left the other three installers valid. Keep one artifact name per run ID, commit SHA and target, stable across attempts. Upload only after all checks for that target pass. A rerun replaces only its own target's artifact with a new immutable upload; untouched successes remain available. A failed or cancelled rerun must block delivery even if an older upload still exists.

Require the matrix to succeed and select exactly one artifact per expected target from the current run. Verify transport digests, expected versioned filenames and regular files before combining. Reject missing, expired, ambiguous or mismatched artifacts before signing; report which target to rerun rather than searching another run, even for the same SHA. A full rerun replaces all four; a fresh dispatch builds all four independently. Keep temporary artifacts short-lived and note they may be publicly accessible.

Generate `SHA256SUMS` for exactly the four versioned filenames. Sign and verify with Cosign against the existing workflow identity, GitHub issuer and dispatched SHA. Fetch reviewed notes at that SHA and preserve working documentation links. Create a draft with the derived tag name and explicit full commit target, letting GitHub create the new tag on publication instead of pushing one in advance. Preserve `-rc.N` prerelease status. Check the draft by release ID, including target, draft status and all six downloaded files, before reporting the review link and SHA. Never call a publish operation.

Manual publication is the approval boundary, not a second dispatch or a new required reviewer. The draft is mutable: verification covers its state at handoff, not edits afterward. Reviewers use the successful run's full SHA to check the draft target and verify the downloaded Sigstore bundle, then check all four installer hashes against the signed manifest. Do not resolve an unpublished tag or the current head of `master`. Identify incomplete drafts in the failed run; inspect and discard a failed or changed draft before retrying. Never overwrite a draft or move a tag.

### 5. Keep download instructions current

Link the README download and notes to `https://github.com/edgard/routesmith/releases/latest`, not a pinned version or a version-specific notes file. Show `Routesmith_<version>_` with each of the four platform suffixes and explain how to choose the actual filename. A new draft or prerelease must not replace the stable download. After publication, verify downloads against the commit resolved from the actual selected release tag, not the latest branch or a workflow summary. Both verification paths use the same Sigstore identity and issuer.

## Risks / Trade-offs

- **Later discovery of build or platform regressions** → document the local test checklist and fail the release if any target fails. Do not interpret a green PR as a successful build.
- **Security findings may wait a week** → keep all four languages and confirm the scheduled analyses actually run after the settings change.
- **Accidental publication of a failed or edited draft** → report success only after readback and document review and cleanup. GitHub manual publication does not re-run the workflow.
- **Manual dispatch from an old or wrong ref** → guard the repository and ref, pin all reads to the dispatched SHA and show it in the summary. Keep the existing master-only environment restriction for the write job without adding a separate approval.

## Migration Plan

1. Finish or abandon outstanding candidates before switching workflows. Validate event filters, matrix failures and delivery with local fixtures and mocked GitHub calls, without creating tags or releases.
2. Land the workflows and operator documentation together. Coordinate an authorized switch from CodeQL default setup to advanced setup as the scheduled workflow lands on `master`. Confirm settings and verify the next scheduled results separately from local checks.
3. Observe a relevant PR and a docs-only change. At the next intentional release, use the draft verification instructions before publication and test the tag-based download instructions afterward.
4. To roll back, revert the workflow and documentation changes together and restore default CodeQL instead of leaving two configurations active. Inspect and discard any incomplete draft first; never alter published tags or reuse stale candidate artifacts.

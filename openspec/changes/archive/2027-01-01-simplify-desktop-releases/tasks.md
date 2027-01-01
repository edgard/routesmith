# Tasks

## 1. Local-first development

- [x] 1.1 Replace `check.yml` with one read-only Linux PR job for formatting and manifest validation, scoped cancellation and path exclusions. Run both commands locally. Test PR #7's `.agents/skills/**` plus root `.gitignore` together, and docs/spec-only changes: all skip. Add a source, build or workflow file and expect one job. Confirm pushes and tags have no trigger.
- [x] 1.2 Remove the qualification-gated `make candidate` entry point while preserving local package, installed-app, regression and benchmark tooling. Check `make -n package test verify-mac benchmark` and confirm packaging needs no migration assessment.
- [x] 1.3 Update `CONTRIBUTING.md`, `docs/verification.md` and the local sections of `docs/release.md` with the pre-merge checklist, optional measurements and retained upgrade procedures. Check current instructions against Make targets and distinguish historical reports from release prerequisites.

## 2. Weekly security analysis

- [x] 2.1 Add a schedule-only `codeql.yml` for Actions, Python, Rust and Swift. Lint the workflow and verify the weekly schedule is its only trigger, Swift uses the Mac probes, and no job packages the app.
- [x] 2.2 Document the one-time default-to-advanced CodeQL switch, rollback and post-merge checks. Confirm the instructions distinguish GitHub repository settings from workflow triggers and list all four expected analyses.

## 3. Manual release and platform checks

- [x] 3.1 Replace operation and candidate inputs in `release.yml` with a serialized manual dispatch and read-only preflight on upstream master. Test stable and RC versions, wrong refs and repositories, invalid versions, missing or blank notes, API errors and conflicting tags or published releases. Verify missing `Cargo.lock` and a version bump with a stale lockfile fail before builds without modifying tracked files.
- [x] 3.2 Fold `package.yml` into the release matrix and remove the standalone packaging workflow. Disable matrix fail-fast and verify all four required targets use the dispatched SHA, one connected packaging path, required install/window/worker checks, applicable removal and scheduler checks, and no broad regression, preview or scoring gate.
- [x] 3.3 Scope short-lived verified artifacts by run, commit and target across attempts. Simulate two Apple silicon cancellations followed by a successful partial retry: verify the other three targets build once and exactly four installers reach signing. Confirm a full rerun replaces all four.
- [x] 3.4 Test failed or skipped targets, failed replacements with older uploads, expired, missing, duplicate, extra, wrong-version or altered files, a different commit and a different run at the same SHA. Verify rejection before signing with the affected target identified.
- [x] 3.5 Update the platform checklist in `docs/verification.md` and release preparation instructions in `docs/release.md`. Document committing the updated `Cargo.lock` with `Cargo.toml` and retrying failed jobs after any needed draft cleanup. Explain when to rerun an affected target or start a fresh build. Compare the instructions against preflight, the matrix and the Windows task test.

## 4. Signed draft and review

- [x] 4.1 Restrict release writes and OIDC to the final job. Check the paginated, draft-visible release list before signing; test a draft hidden from read-only preflight on a later page and a failed lookup. Generate, sign and verify `SHA256SUMS` with the existing master workflow identity and event SHA. Test tampered files and failed signing or verification with fixtures; confirm the job never runs downloaded code.
- [x] 4.2 Recheck tags, drafts and published releases immediately before creating a draft with the derived tag, pinned target SHA, reviewed notes and correct prerelease flag. Mock GitHub calls to verify a moving branch cannot change the target, late conflicts or lookup failures prevent creation without overwrites and publication needs no pre-created tag or second run.
- [x] 4.3 Check the draft by ID and compare all six uploaded files before reporting success. Simulate interrupted uploads, changed target and readback mismatches; verify failure identifies incomplete drafts, success links the verified draft, and no path publishes it.
- [x] 4.4 Replace the old promotion guide with the manual dispatch, review, publication and failed-draft cleanup procedure. Test review before a tag exists using the successful run's full SHA for the draft target and Sigstore verification, then check all four installer hashes. Test published stable and RC downloads using the selected tag's commit after master advances. Reject mismatched commits in both paths.
- [x] 4.5 Update `README.md` to link downloads and release notes to `/releases/latest` and show version-independent filenames. Verify the link resolves to the current stable release and all four filename patterns match its assets without relying on a fixed version.

## 5. Integration and handoff

- [x] 5.1 Lint all three workflows together, run the local workflow tests and `openspec validate simplify-desktop-releases --strict --no-interactive`. Confirm no dangling `package.yml` calls, routine installer uploads, automatic release triggers or active candidate/score prerequisites remain.
- [x] 5.2 With explicit repository-owner authorization, coordinate the CodeQL settings switch as the weekly workflow lands on master. Verify default setup is disabled and the active default-branch workflow has only its weekly trigger; report pending external work rather than claiming the switch from local validation alone.

## Workflow follow-up

- Observe the first scheduled scan for all four languages and check that ordinary pushes and PRs no longer trigger default CodeQL.
- On the next intentional release, review the target, six draft assets and signature against the successful run's SHA before manual publication. Afterward verify the published download against its tag and check stable link behavior. Do not trigger a real release just to test the change.

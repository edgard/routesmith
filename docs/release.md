# Native releases

## Verify a download

Download the installer for your platform, `SHA256SUMS` and `SHA256SUMS.sigstore.json` from the same GitHub release. The signed manifest covers every package for that version. Verify the signature before checking the installer. These commands use GitHub CLI, Cosign and Python 3 in a POSIX shell such as Git Bash. Use the actual release tag and the exact filename you downloaded.

```sh
set -eu
TAG=v1.2.0  # example: replace with your published tag
FILE=Routesmith_1.2.0_arm64.zip  # replace with your installer
COMMIT=$(gh api "repos/edgard/routesmith/commits/$TAG" --jq .sha)
cosign verify-blob --bundle SHA256SUMS.sigstore.json \
  --certificate-identity https://github.com/edgard/routesmith/.github/workflows/release.yml@refs/heads/master \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com \
  --certificate-github-workflow-sha "${COMMIT:?Missing release commit}" SHA256SUMS
python3 - "$FILE" <<'PYTHON'
import hashlib, pathlib, sys
file = pathlib.Path(sys.argv[1])
digest = hashlib.sha256(file.read_bytes()).hexdigest()
if f"{digest}  {file.name}" not in pathlib.Path("SHA256SUMS").read_text().splitlines():
    raise SystemExit("Incorrect installer or checksum")
print("Verified", file.name)
PYTHON
```

For releases marked **Immutable** on GitHub, also verify GitHub's attestation
for the exact installer. Older releases, including `v1.2.0`, predate this
setting. Continue to verify the signed manifest above for every version.

```sh
gh release verify-asset "$TAG" "$FILE" --repo edgard/routesmith
for predicate in https://slsa.dev/provenance/v1 https://spdx.dev/Document/v2.3; do
  gh attestation verify "$FILE" --repo edgard/routesmith --source-digest "$COMMIT" \
    --cert-identity https://github.com/edgard/routesmith/.github/workflows/release.yml@refs/heads/master \
    --predicate-type "$predicate"
done
```

The SPDX inventory describes the source dependencies in `Cargo.lock`.
It can include crates used on other platforms and excludes system libraries.
For a machine-readable inventory add `--format json` to the SPDX check and
read `verificationResult.statement.predicate` from the verified result.

See [recovery](recovery.md) for profile locations and removal. Back up your profile before replacing an older installation. Verify the installed app before enabling a schedule.

## Install on Windows or Ubuntu

On Windows x64, run the verified setup EXE for your account and open Routesmith from Start. The installer has no Authenticode signature. On Ubuntu 24.04 amd64, run `sudo apt install ./Routesmith_<version>_amd64.deb` from the download directory, replacing `<version>` with the downloaded version, and open Routesmith from Applications.

## Install on Mac

Routesmith uses ad hoc signatures for the app and worker. These let macOS check the bundle's integrity but provide no verified publisher identity. Apple has not notarized the app. Use the Sigstore and checksum checks above to verify a published release.

For new releases, use an Apple silicon Mac with macOS 26 or later. Extract the arm64 ZIP and move Routesmith.app to Applications before launching it. Keep the worker inside the app. If macOS cannot verify the developer, review [Apple’s first-open guidance](https://support.apple.com/en-us/102445). For a verified download you trust, try opening it once, then choose **System Settings → Privacy & Security → Open Anyway** for Routesmith if macOS offers that option. Keep system protections enabled. Stop if the checksum fails or macOS reports damage or malware.

## Build locally

`task package` creates an arm64 ZIP on Apple silicon, a per-user NSIS installer on Windows or an amd64 Debian package on Linux. Artifacts go to `target/packages`. Publication requires the Apple silicon ZIP, the Windows installer and the Debian package to pass the hosted checks in the same run.

The Mac jobs use `macos-latest`. When raising the minimum macOS version, update `.cargo/config.toml`, `crates/desktop/Info.plist` and `Package.swift` together and verify the hosted runner can launch that version.

On Mac, `task package` builds the app and its worker, signs them ad hoc and verifies the extracted archive. No benchmark or migration assessment is required. The ZIP and its local `.zip.sha256` file stay on the Mac. This requires no Apple account, certificate or submission to Apple. A local checksum helps detect file changes. Publication separately signs the checksum manifest.

## Check an upgrade

Use two trusted native archives. Verify the prior release as above. Use the replacement ZIP from your local build or a verified release draft. With the [local checks](verification.md) built, run the following unattended check.

~~~sh
python3 -B crates/desktop/bench/vault.py --upgrade "$PREVIOUS_ZIP" "$CANDIDATE_ZIP"
~~~

The previous build saves a favorite in a disposable library. Its replacement opens the same profile at the same path, preserves the records, reverses the favorite and checks the result after restart. The test checks the worker handoff and exercises the candidate with a disposable Keychain, including a restricted session. A new build may require [fresh Keychain permission](guide.md#keychain-access-on-mac). Scheduled work must stop safely if access is unavailable.

## Prepare a release

1. Set the workspace version in `Cargo.toml` to `X.Y.Z` or `X.Y.Z-rc.N`. Run `cargo metadata --format-version 1 > /dev/null` to refresh `Cargo.lock`, review the diff and commit both files with nonempty `docs/releases/v<version>.md`. Run the [local checks](verification.md) and merge to `master`.
2. On `edgard/routesmith`, choose **Actions → Release desktop → Run workflow** on `master`. Do not create a tag. Preflight checks the source, version, notes, tags, published releases and locked dependency resolution before allocating native runners. The final job also checks for unpublished drafts.
3. Wait for the three [installer checks](verification.md#release-checks) and signed draft. **Temporary build artifacts are publicly accessible** in this repository for up to seven days. Use local builds for private testing.

For a runner outage, use **Re-run failed jobs**. Other successful installers from this run and commit remain valid. If an upload expired, is missing or fails integrity checks, rerun its platform job. Rerun all jobs if needed. If a failure left an incomplete draft, inspect and discard that draft before retrying. Do not overwrite another draft or reuse a tag. For source fixes, merge the changes and dispatch a new run to rebuild all three targets.

## Review and publish

The [workflow](../.github/workflows/release.yml) stops after verifying the five draft assets. Open the **successful run's** draft link. Check the notes, `v` tag, three installer names and prerelease flag (`-rc.N` only). A draft can change after the job finishes. Download its three installers, `SHA256SUMS` and `SHA256SUMS.sigstore.json` into an empty directory.

On the maintainer Mac, use the numeric draft ID and full commit SHA from the run summary. The tag does **not** need to exist yet. Do not substitute the current head of `master`.

```sh
set -eu
DRAFT_ID='replace-with-draft-id'
COMMIT='replace-with-full-run-sha'
TARGET=$(gh api "repos/edgard/routesmith/releases/$DRAFT_ID" --jq 'select(.draft) | .target_commitish')
test "$TARGET" = "${COMMIT:?Missing run commit}"
cosign verify-blob --bundle SHA256SUMS.sigstore.json \
  --certificate-identity https://github.com/edgard/routesmith/.github/workflows/release.yml@refs/heads/master \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com \
  --certificate-github-workflow-sha "$COMMIT" SHA256SUMS
shasum -a 256 -c SHA256SUMS
```

Confirm all three installer checks. Before publication, also run the two
`gh attestation verify` checks above on each installer with the reviewed
run commit. The draft job validates the three uploads before attesting the
digests and rechecks the files before signing. If attestation fails before
draft creation, retry the failed job while the build artifacts are available.
If anything changed, failed or is missing, **do not publish**. Inspect and discard the affected draft before retrying. Otherwise click **Publish release** in GitHub Releases without changing the tag, target or assets. GitHub creates the tag at the reviewed commit. Never move or reuse a tag. After publication use [tag-based verification](#verify-a-download), including for prereleases.

Confirm that GitHub marks the release **Immutable** and that
[Verify published desktop release](../.github/workflows/verify-release.yml)
passes. This read-only workflow runs after manual publication, including for
release candidates. It checks the tagged commit, GitHub's attestations for
all five assets, the signing workflow, all three installer checksums and each
installer’s build provenance and SPDX inventory.

Repeat the read-only check from a checkout with Task, Python 3.11+, GitHub CLI
and Cosign. Set `TAG` to the published tag, including its leading `v`.
Older releases such as `v1.2.0` lack immutable release attestations and
require the individual signature check above.

```sh
task release:verify TAG="$TAG"
```

If GitHub's attestation is still pending, rerun the verification job later.
Publication locks the tag and all five assets. If an installer or checksum
needs correction, prepare a new version and repeat the complete release process.

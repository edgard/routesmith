# Native releases

## Verify a download

For the native Mac release, download the Apple silicon ZIP, SHA256SUMS and SHA256SUMS.sigstore.json from the same GitHub release. Compare the tag and commit to the release notes. In that directory, substitute the actual tag for TAG.

```sh
set -eu
COMMIT=$(gh api "repos/edgard/routesmith/commits/${TAG:?Set the release tag}" --jq .sha)
cosign verify-blob --bundle SHA256SUMS.sigstore.json \
  --certificate-identity https://github.com/edgard/routesmith/.github/workflows/release.yml@refs/heads/master \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com \
  --certificate-github-workflow-sha "${COMMIT:?Missing release commit}" SHA256SUMS
shasum -a 256 -c SHA256SUMS
```

Extract the archive and move Routesmith.app to Applications. Keep the worker inside the app. Verify the installed app before enabling a schedule. See [recovery](recovery.md) for profile locations and removal.

## Install on Mac

Routesmith uses ad hoc signatures for the app and worker. These let macOS check the bundle's integrity but provide no verified publisher identity. Apple has not notarized the app. Use the Sigstore and checksum checks above to verify a published release.

Move Routesmith.app to Applications before launching it. If macOS cannot verify the developer, review [Apple’s first-open guidance](https://support.apple.com/en-us/102445). For a verified download you trust, try opening it once, then choose **System Settings → Privacy & Security → Open Anyway** for Routesmith if macOS offers that option. Keep system protections enabled. Stop if the checksum fails or macOS reports damage or malware.

## Prepare a candidate

`make package` creates a ZIP on Mac, a per-user NSIS installer on Windows or an amd64 Debian package on Linux. Artifacts go to `target/packages`. Only the Apple silicon ZIP is eligible for publication.

On an Apple silicon Mac, `make candidate` checks the current [qualification](../crates/desktop/READINESS.md), then builds the app and its worker, signs them ad hoc and verifies the extracted archive. The ZIP and its local `.zip.sha256` file stay on the Mac. This requires no Apple account, certificate or submission to Apple. A local checksum helps detect file changes. Publication separately signs the checksum manifest.

## Check an upgrade

Use two trusted native archives. Verify the prior release as above and compare the candidate ZIP digest with the approved candidate record. With the [local checks](verification.md) built, run the following unattended check.

~~~sh
python3 -B crates/desktop/bench/vault.py --upgrade "$PREVIOUS_ZIP" "$CANDIDATE_ZIP"
~~~

The previous build saves a favorite in a disposable library. Its replacement opens the same profile at the same path, preserves the records, reverses the favorite and checks the result after restart. The test checks the worker handoff and exercises the candidate with a disposable Keychain, including a restricted session. A new build may require [fresh Keychain permission](guide.md#keychain-access-on-mac). Scheduled work must stop safely if access is unavailable.

## Publication

The [release workflow](../.github/workflows/release.yml) has three operations. Supply the workspace version with a leading v for all three.

1. **verify** is the default. It runs package checks.
2. **candidate** takes the Apple silicon ZIP from that run’s verification job and records its SHA-256 digest. It uploads the unchanged ZIP and SHA256SUMS without creating a tag or GitHub release. **Artifacts of this public repository can be downloaded by others.** Use the local path above for a private build.
3. **publish** requires separate approval, the successful candidate run ID, the verified ZIP SHA-256 in lowercase and an existing matching tag on the same master commit. The job checks the run, repository, branch, workflow, commit and latest attempt. It verifies the exact candidate archive, signs the manifest with Sigstore using GitHub OIDC, compares the downloaded draft with the originals and rechecks the tag before publication. It never rebuilds or executes the candidate. If the artifact expires, prepare and verify a new candidate.

Candidate preparation and publication require upstream master, matching release notes, current passing source-bound qualification and the protected desktop-release environment. Never move or reuse a release tag. Keep the workspace version, release notes and qualification together. Changing the version changes the binaries and requires fresh evidence. Secondary builds remain test artifacts.

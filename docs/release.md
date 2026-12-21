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

## Prepare a candidate

`make package` creates a local archive on Mac, a per-user NSIS installer on Windows or an amd64 Debian package on Linux. Local artifacts go to `target/packages`. A successful Mac distribution build writes to `target/distribution`. Only Apple silicon is eligible for publication in the current workflow. Mac local builds use ad hoc signatures. Never publish those archives. A rebuild can require new permission for existing Keychain entries.

For a private candidate on a trusted Apple silicon Mac, use an existing Developer ID Application certificate fingerprint in `ROUTESMITH_SIGN_IDENTITY` and the name of an existing notarytool profile in `ROUTESMITH_NOTARY_PROFILE`. After separate authorization, `make candidate` checks the qualification, signs both binaries, submits the app to Apple, staples the accepted result and verifies the extracted archive with codesign, stapler and Gatekeeper. This sends the app to Apple and leaves the ZIP locally. See [Apple’s notarization guide](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution).

## Check a signed upgrade

Use two trusted native archives. Verify the prior release as above and compare the candidate ZIP digest with the signing run. In a checkout of the candidate with the [local checks](verification.md) built, run the following unattended check.

~~~sh
python3 -B crates/desktop/bench/vault.py --upgrade "$PREVIOUS_ZIP" "$CANDIDATE_ZIP"
~~~

The check uses a disposable Mac home. It saves a dummy AI credential with the prior app, replaces that app at the same path, requires the same signing team and current candidate version, then checks the worker handoff, credential read and removal, History and unchanged profile data. The worker starts the native executable headlessly for credential access. This check neither installs a real schedule nor contacts Komoot. Verify registration on the disposable hosted Mac and inspect the [profile and recovery checks](verification.md#desktop-profile-reopen). Record missing evidence explicitly, including the absence of a signed predecessor.

## Publication

The [release workflow](../.github/workflows/release.yml) has three operations. Supply the workspace version with a leading v for all three.

1. **verify** is the default. It runs package checks without distribution credentials.
2. **candidate** runs verification, signs and notarizes on upstream master, then uploads the ZIP and SHA256SUMS as a workflow artifact. It creates no tag or GitHub release. **Artifacts of this public repository can be downloaded by others.** Use the local path above for a private build.
3. **publish** requires separate approval, the successful candidate run ID, the verified ZIP SHA-256 in lowercase and an existing matching tag on the same master commit. The job checks the run, repository, branch, workflow, commit and latest attempt. It downloads the signed artifact and checks its contents and digest without rebuilding or executing it. If the artifact expires, prepare and verify a new candidate.

Both signing and publication require matching release notes, current passing source-bound qualification and the protected desktop-release environment. Never move or reuse a release tag. Keep the workspace version, release notes and qualification together. Changing the version changes the binaries and requires fresh evidence.

For the protected Apple silicon signing job, provision the certificate fingerprint as MAC_SIGN_IDENTITY and supply MAC_CERTIFICATE_BASE64, MAC_CERTIFICATE_PASSWORD, MAC_NOTARY_KEY_BASE64, MAC_NOTARY_KEY_ID and MAC_NOTARY_ISSUER as environment secrets. Use a disposable hosted Mac. The signing job creates a temporary signing keychain and removes it on exit. The separate publishing job verifies the exact signed archive, signs the checksum manifest with Sigstore, compares the downloaded draft with the originals and rechecks the tag before publication. Secondary builds remain test artifacts.

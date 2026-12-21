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

Use a consistent Developer ID Application identity for signed upgrades. The local distribution path uses an existing certificate fingerprint in `ROUTESMITH_SIGN_IDENTITY` and an existing notarytool profile named by `ROUTESMITH_NOTARY_PROFILE`. After separate authorization, `python3 crates/desktop/package.py --distribution` signs both binaries, submits the app to Apple, staples the accepted result and verifies the archive. See [Apple’s notarization guide](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution).

Verify that the signed app and worker can read their intended test credentials across an upgrade. Check the installed worker path and registration, organization, History and outstanding edits. Resolve any discrepancy before approving release.

## Publication

The [release workflow](../.github/workflows/release.yml) defaults to verification only. Publication requires a separate explicit decision, an existing matching version tag on the selected upstream master commit, matching release notes, current passing source-bound qualification and the protected desktop-release environment. Keep the workspace version, release notes and candidate qualification together. Changing the version changes the binaries and requires fresh evidence. Never reuse an existing release tag.

For the protected Apple silicon signing job, provision the certificate fingerprint as MAC_SIGN_IDENTITY and supply MAC_CERTIFICATE_BASE64, MAC_CERTIFICATE_PASSWORD, MAC_NOTARY_KEY_BASE64, MAC_NOTARY_KEY_ID and MAC_NOTARY_ISSUER as environment secrets. Use a disposable hosted Mac. The signing job creates a temporary signing keychain and removes it on exit. The separate publishing job verifies the exact signed archive, signs the checksum manifest with Sigstore, compares the downloaded draft with the originals and rechecks the tag before publication. Secondary builds remain test artifacts.

# Routesmith 3.0.0-rc.1

This is the first desktop candidate after the 2.x command line product. It starts fresh and imports no prior accounts, jobs, credentials or files. Independent scheduled tools can still edit the same Komoot account. Review those tools before using the connected app. The offline Preview is separate.

## What to test

- Organize planned rides into folders, tags, favorites and Archive. Compare tracks and export GPX. Organization stays on this device. [Back it up](../README.md#protect-your-data) before replacing the app.
- Check proposed changes in Review and verify eligible restores in History. Full Auto uses all active plans. Daily sync and permanent automatic duplicate removal each require separate consent. Both start off.
- Read [what the services receive](../README.md#services-privacy-and-cost) before analysis. Keep credentials and personal NextGIS links in the secure fields. Use synthetic data for public reports and omit session contents, account IDs, tracks, private links and local databases.

Routesmith is independent of Komoot. Komoot [does not offer a public API](https://support.komoot.com/hc/en-us/articles/10805168381210-komoot-API-for-partners). Its [terms, section 12](https://www.komoot.com/terms-of-service) limit use to the described services and require account confidentiality. The observed endpoints can change. A successful account test establishes technical behavior only. Confirm that the intended third-party access and distribution are permitted before a public launch. No partnership or distribution permission is claimed.

## Build and verification

The [verification branch](https://github.com/edgard/routesmith/tree/codex-desktop-verification) runs **Check** and **Verify unsigned packages** in parallel. Require both to succeed on the same commit. Check the [live account evidence](komoot-verification.md) independently. Review any remaining [platform checks](verification.md), especially Windows 11, screen reader coverage and the difference between reopening a desktop profile and upgrading an older binary.

| Installer | Target | Native version |
| --- | --- | --- |
| `Routesmith_3.0.0-rc.1_universal.dmg` | macOS 14.0+, Intel and Apple silicon | 3.0.0 build 3.0.0fc1 |
| `Routesmith_3.0.0-rc.1_x64-setup.exe` | Windows 11 x64, per user with WebView2 | 3.0.0-rc.1 |
| `Routesmith_3.0.0-rc.1_amd64.deb` | Ubuntu 24.04 x86-64, WebKitGTK 4.1 | 3.0.0~rc.1 |

Use the [local checks](../README.md#build-and-test), `node --test scripts/ci/*.test.mjs`, `actionlint`, `npm audit` and `cargo audit` with current advisory data. Inspect unmaintained dependencies as well as vulnerabilities. Keep personal sessions out of CI. Clean install tests use empty profiles, and automation tests use disposable state.

### Verify the downloads

Download and extract the three installer artifacts, the checksum manifest and the signature bundle from one successful verification run. Compare the full commit on GitHub with the intended source. Set `COMMIT` to that 40-character SHA and run the following in a directory containing those five files using [Cosign](https://docs.sigstore.dev/cosign/verifying/verify/).

```sh
cosign verify-blob --bundle SHA256SUMS.sigstore.json \
  --certificate-identity https://github.com/edgard/routesmith/.github/workflows/package.yml@refs/heads/codex-desktop-verification \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com \
  --certificate-github-workflow-sha "${COMMIT:?Set the verified commit first}" SHA256SUMS
shasum -a 256 -c SHA256SUMS
```

On Linux use `sha256sum --check --strict SHA256SUMS`. On Windows use the same Cosign arguments and compare `Get-FileHash -Algorithm SHA256` for the setup file with the signed manifest. Reject any mismatch. For a future public release, require the identity `https://github.com/edgard/routesmith/.github/workflows/release.yml@refs/heads/master` and the commit of the approved tag. A candidate signature cannot authenticate a public release.

[Keyless signing](https://docs.sigstore.dev/cosign/signing/signing_with_blobs/) records the workflow identity and digest in a public log. The installer files remain without platform distribution signatures. macOS notarization and Developer ID distribution require [Apple developer membership](https://developer.apple.com/support/compare-memberships/). A free Windows certificate through [SignPath Foundation](https://signpath.org/terms) depends on project eligibility and approval. No paid credentials or external applications are part of this build. If the OS blocks installation, use a local development build and leave system protections enabled.

## Future publication

Verification pushes cannot publish. The [release workflow](../.github/workflows/release.yml) defaults to a rehearsal. Configure the GitHub environment `desktop-release` with protection rules and reviewers before use. The environment name alone does not enforce approval.

1. After separate approval, select the reviewed master commit, align versions and review the exact release notes, including unsupported use and irreversible deletion. A release candidate stays marked as a prerelease.
2. With publication separately authorized, require an existing version tag pointing at that commit. The workflow never creates or moves tags. Only an explicit manual dispatch with publication selected can run the publishing job on master.
3. Rerun checks and fresh installs. Sign and verify exactly the manifest for those three installers. Download the draft into a clean directory, compare all five assets byte for byte and recheck the tag before making it visible. Stop if anything changed.
4. Verify the public assets against the approved commit and signature, install them in clean test profiles, and inspect startup and removal. If a build fails, follow [recovery](recovery.md#if-a-build-fails). Keep the private journal and reconcile outstanding work before resuming automation.

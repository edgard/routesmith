# Desktop releases

## Verify a download

Find the version on [GitHub Releases](https://github.com/edgard/routesmith/releases). Download the installer for your platform, `SHA256SUMS` and `SHA256SUMS.sigstore.json` into one directory. The manifest covers all three installers. Its [Sigstore signature](https://docs.sigstore.dev/cosign/verifying/verify/) identifies the publishing workflow and source commit.

With Cosign and the GitHub CLI installed, verify the signature against the tagged commit. These commands use the lightweight v1.0.0 tag.

```sh
set -eu
COMMIT=$(gh api repos/edgard/routesmith/commits/v1.0.0 --jq .sha)
cosign verify-blob --bundle SHA256SUMS.sigstore.json \
  --certificate-identity https://github.com/edgard/routesmith/.github/workflows/release.yml@refs/heads/master \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com \
  --certificate-github-workflow-sha "${COMMIT:?Missing release commit}" SHA256SUMS
```

Check the installer hash against the signed manifest. Stop if signature verification fails, the filename is missing or the digest differs.

**macOS**

```sh
grep -F '  Routesmith_1.0.0_universal.dmg' SHA256SUMS | shasum -a 256 -c -
```

**Ubuntu**

```sh
grep -F '  Routesmith_1.0.0_amd64.deb' SHA256SUMS | sha256sum --strict --check -
```

**Windows PowerShell**

```powershell
$commit = gh api repos/edgard/routesmith/commits/v1.0.0 --jq .sha
if ($LASTEXITCODE -ne 0 -or $commit -notmatch '^[a-f0-9]{40}$') { throw 'Missing release commit' }
cosign verify-blob --bundle SHA256SUMS.sigstore.json `
  --certificate-identity https://github.com/edgard/routesmith/.github/workflows/release.yml@refs/heads/master `
  --certificate-oidc-issuer https://token.actions.githubusercontent.com `
  --certificate-github-workflow-sha $commit SHA256SUMS
if ($LASTEXITCODE -ne 0) { throw 'Signature verification failed' }
$file = 'Routesmith_1.0.0_x64-setup.exe'
$hash = (Get-FileHash -Algorithm SHA256 $file).Hash.ToLowerInvariant()
if ((Get-Content SHA256SUMS) -cnotcontains "$hash  $file") { throw 'Checksum mismatch' }
```

The installers do not carry platform distribution signatures or macOS notarization. Leave operating system protections enabled. If installation is blocked, see [building from source](../CONTRIBUTING.md#prerequisites).

## Maintainer checklist

1. Set the version in the Rust workspace, npm package and Tauri config. Regenerate both lockfiles. Write reviewed notes at `docs/releases/vX.Y.Z.md`. Update installer links, verification commands and the release notes link in the README. Check [service assumptions](#integration-scope), [coverage](verification.md) and [recovery](recovery.md).
2. Run the [local checks](../CONTRIBUTING.md#run-the-checks), `actionlint`, `npm audit` and `cargo audit`. Review maintenance warnings. Keep private data, credentials and live provider tests out of CI.
3. On `codex-desktop-verification`, require **Check** and **Verify unsigned packages** on the exact PR head. Check the draft, merge after review and verify the resulting `master` commit. A candidate signature identifies `package.yml@refs/heads/codex-desktop-verification`. Only the release identity above authenticates public installers.
4. Confirm the `desktop-release` environment is restricted to the intended branch and honor any configured approvals. Create a fresh version tag at the approved master commit. Never move an existing release tag.
5. The manual [release workflow](../.github/workflows/release.yml) defaults to a rehearsal. Select `master`, the matching tag and publication only for an authorized release. It runs checks again, builds three packages and tests those bytes on clean machines, including both Mac architectures. The publishing job signs the manifest, compares all five draft assets byte for byte and rechecks the tag before publication.
6. Verify that the release is public and the tag still resolves to the intended commit. For a stable release, confirm GitHub marks it as latest and the README links match the uploaded assets. Download all five assets into an empty directory, run the signature check above and verify all files with `shasum -a 256 -c SHA256SUMS`. Compare against the same run’s installers. Follow [recovery](recovery.md#if-a-build-fails) if verification fails.

## Integration scope

Routesmith is independent of Komoot. Komoot [does not offer a public API](https://support.komoot.com/hc/en-us/articles/10805168381210-komoot-API-for-partners). Its [terms](https://www.komoot.com/terms-of-service) cover permitted use and account confidentiality. Review them before using or distributing an integration. The [private route trials](komoot-verification.md) describe technical results only. Routesmith claims no partnership or endorsement.

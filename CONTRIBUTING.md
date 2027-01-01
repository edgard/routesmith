# Contributing to Routesmith

## Report a problem or suggest a change

Search [existing issues](https://github.com/edgard/routesmith/issues) first. Use the
[bug report or feature request form](https://github.com/edgard/routesmith/issues/new/choose)
for public feedback. For a suspected vulnerability, follow the
[security policy](SECURITY.md) and report it privately.

Follow the [code of conduct](CODE_OF_CONDUCT.md) in project discussions.

## Open a pull request

Use a [Conventional Commit](https://www.conventionalcommits.org/) title such as
`fix(api): handle missing inputs` or `docs: explain setup`. The title becomes the
squash commit subject. Choose `build`, `chore`, `ci`, `docs`, `feat`, `fix`, `perf`,
`refactor`, `revert`, `style` or `test`. A scope is optional. Put `!` before
the colon for a breaking change. CI checks the title again after edits.

Work on a branch based on `master`. Keep the change focused, explain why
it helps and link any related issue. Open the PR against `master`. In the PR
template, record what you tested and any checks you could not run.

Before merging, bring the branch up to date, resolve review conversations
and wait for the [required `Quality Gate`](.github/workflows/ci.yml) to pass.

Use the offline sample for screenshots and reproduction steps. For desktop changes,
include the operating system and architecture you tested.

## Run the app

Use Rust 1.100.1 with rustfmt, Python 3, Make and Git. The reference Mac uses Xcode with the Metal toolchain, Swift and jq. Run `make setup` once to cache locked dependencies. The release executable needs none of these developer tools.

| Command | Result |
| --- | --- |
| `make build` | Build the workspace in release mode, including the app and sibling worker |
| `make run` | Start the connected app from that build |
| `cargo run` | Start the default connected app in debug mode. Build the matching debug worker with `cargo build -p routesmith-worker` for scheduling |
| `make preview` | Open a fresh offline sample. Set `ROUTESMITH_PREVIEW_FIXTURE=mixed` to try 10,000 rides |
| `make check` | Check Rust formatting, normal builds, window instrumentation and report logic |
| `make test` | Run local tests with disposable profiles and simulated providers |
| `make smoke` | Exercise window startup, controls and focus with the offline sample |
| `make package` | Build a local native package in `target/packages` |
| `make verify-mac` | Run unattended native, package, input, Keychain and recovery checks on the reference Mac |
| `make benchmark` | Run performance trials last, keeping results in a new directory under `target` |

## Architecture

The [desktop crate](crates/desktop) owns presentation, native window events and the controller. [Application](crates/application) owns service boundaries and recovery. [Domain](crates/domain) contains route and selection rules. [Adapters](crates/adapters) provide storage, credentials and provider transport. The [worker](crates/worker) runs a registered job independently.

Build Preview in its own Cargo invocation. It enables synthetic providers. Do not combine Preview, window instrumentation or test support with a connected build. The package checks inspect both the dependency graph and the binaries. All product versions come from the root workspace.

## Scope of verification

Before merging code, run `make setup` for new dependencies, then `make check` and `make test` locally. For desktop, profile or packaging changes, also run `make verify-mac` on Apple silicon and the relevant [upgrade checks](docs/release.md#check-an-upgrade). See the [verification guide](docs/verification.md). Benchmarking is optional.

Every PR runs Rust formatting, locked workspace dependency resolution, dependency review, domain library tests and offline release tests on Linux. Run `cargo test --locked -p routesmith-domain --lib` to reproduce the domain checks. Quality Gate combines these results with the title and workflow checks. Run the full application suite locally. Only a [manual release](docs/release.md) builds and verifies all four installers. Keep real credentials, profiles, exported tracks and live operations out of CI.

For workflow changes, run `python3 -B -m unittest discover -s .github/scripts` with Python 3.11 or newer and run the [workflow checks](#check-workflows). The release tests use offline Cargo fixtures and simulated GitHub and signing operations. Use `openspec validate --all --strict --no-interactive` to check changes to the product specifications.

## Security scans

[CodeQL](.github/workflows/codeql.yml) scans GitHub Actions, Python and Rust on Linux for PRs targeting `master`. The Monday 04:23 UTC scan of `master` and manual runs also build and scan the Swift probes on macOS. Keep GitHub default setup disabled while this workflow handles code scanning. CodeQL runs independently of Quality Gate.

## Check workflows

Run `actionlint -shellcheck shellcheck` and
`zizmor --offline --min-severity medium .github` from the repository root.
Quality Gate requires both checks. The [PR workflow](.github/workflows/ci.yml)
pins the tool images by digest.

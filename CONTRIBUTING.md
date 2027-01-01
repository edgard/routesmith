# Contributing to Routesmith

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

PRs check only Rust formatting and workspace manifests on Linux. A green check does not mean the app builds or passes tests. Documentation, OpenSpec, agent skills and `.gitignore` alone do not trigger it. Only a [manual release](docs/release.md) builds and verifies all four installers. Keep real credentials, profiles, exported tracks and live operations out of CI.

For workflow changes, run `actionlint` and `python3 -B -m unittest discover -s .github/scripts` with Python 3.11 or newer. The release tests use offline Cargo fixtures and simulated GitHub and signing operations. Use `openspec validate --all --strict --no-interactive` to check changes to the product specifications.

## Weekly security scans

[Weekly CodeQL](.github/workflows/codeql.yml) scans GitHub Actions, Python, Rust and Swift on Mondays at 04:23 UTC. The schedule applies on `master` only. GitHub's **default setup** also scans pushes and PRs even when its schedule says weekly.

One-time owner action: when the workflow lands on `master`, go to **Settings → Advanced Security → CodeQL analysis** and switch from default to advanced setup. Disable default setup and use the committed workflow, not an additional generated workflow. Confirm default setup is off, a subsequent PR and push do not trigger CodeQL, and the next scheduled run reports all four languages under Security. If reverting, remove the scheduled workflow and re-enable default setup for the same languages.

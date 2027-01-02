# Routesmith development

Install [Task](https://taskfile.dev/installation/) (`brew install go-task` on macOS).
Run `task setup` to cache dependencies and `task check` to run the cross-platform Rust and release checks. Use `task fmt` to format Rust, `task lint` for formatting and dependency checks, and `make check` and `task test` for full local coverage. The existing Make targets remain available.
Use `task --list` for the available commands.

## Run the app

Use the Rust version set by `RUSTUP_TOOLCHAIN` in the [release workflow](../.github/workflows/release.yml) with rustfmt, ShellCheck, Python 3, Make and Git. The reference Mac uses Apple silicon, macOS 26 or later, Xcode with the Metal toolchain, Swift and jq. Run `make setup` once to cache locked dependencies. The release executable needs none of these developer tools.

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

The [desktop crate](../crates/desktop) owns presentation, native window events and the controller. [Application](../crates/application) owns service boundaries and recovery. [Domain](../crates/domain) contains route and selection rules. [Adapters](../crates/adapters) provide storage, credentials and provider transport. The [worker](../crates/worker) runs a registered job independently.

Build Preview in its own Cargo invocation. It enables synthetic providers. Do not combine Preview, window instrumentation or test support with a connected build. The package checks inspect both the dependency graph and the binaries. All product versions come from the root workspace.

## Scope of verification

Before merging code, run `make setup` for new dependencies, then `make check` and `make test` locally. For desktop, profile or packaging changes, also run `make verify-mac` on Apple silicon and the relevant [upgrade checks](release.md#check-an-upgrade). See the [verification guide](verification.md). Benchmarking is optional.

Every PR runs ShellCheck, Rust formatting, locked workspace compilation, domain, adapter, application and worker tests (including synthetic integration fixtures), and offline release tests on Linux. CI reads the Rust version from the release workflow. Desktop or build input changes also run `cargo test --locked -p routesmith-native --lib`. Windows PowerShell checks the 35 scheduled task fixtures without registering a task. Quality Gate combines these results with the shared workflow, Renovate and dependency checks. Only a [manual release](release.md) builds and verifies all three installers. Keep real credentials, profiles, exported tracks and live operations out of CI.

For workflow changes, run `python3 -B -m unittest discover -s .github/scripts` with Python 3.11 or newer and run the [workflow checks](https://github.com/edgard/.github/blob/master/CONTRIBUTING.md#check-workflows). The release tests use offline Cargo fixtures and simulated GitHub and signing operations. Use `openspec validate --all --strict --no-interactive` to check changes to the product specifications.

## Security scans

GitHub's [CodeQL default setup](https://docs.github.com/en/code-security/concepts/code-scanning/setup-types) scans GitHub Actions, Python, Rust and Swift. GitHub builds the three Swift probes from the [root package](../Package.swift) on macOS. Run `swift build --arch arm64` to check them on Apple silicon. After package or toolchain changes, verify that the managed Swift job builds all three probes.

CodeQL merge protection runs independently of Quality Gate. Confirm all four analyses on `master` and on same-repository pull requests. Default setup excludes pull requests from forks, so check the scan status before merging an outside contribution.

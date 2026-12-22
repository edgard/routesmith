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

Use the [verification guide](docs/verification.md) and [release guide](docs/release.md). Local qualification runs only on Apple silicon. The CI matrix tries the connected build, package, headless tests and offline window on secondary platforms. Secondary checks are best effort on ordinary pushes and pull requests. A release requires passing checks and a verified installer on all four targets. Keep real credentials, profiles, exported tracks and live operations out of CI.

Use `openspec validate --all --strict --no-interactive` to check changes to the product specifications.

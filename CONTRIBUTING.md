# Contributing to Routesmith

Use the [product specs](openspec/specs) to check expected behavior. See the [desktop design](openspec/changes/archive/2026-12-17-replace-cli-with-desktop-app/design.md) for the architecture and the [verification record](docs/verification.md) for remaining platform checks.

For a bug report, include the app version, operating system, steps, expected result and actual result. Reproduce in Preview where possible. Keep private route names, coordinates, GPX files, account IDs, share links, credentials, logs and databases out of public issues and pull requests.

## Prerequisites

Install Node.js 24 or 26 with npm, Rust with Cargo and your system's desktop build tools. Use the Apple command line developer tools on macOS, Visual Studio C++ Build Tools with Windows SDK and WebView2 on Windows, or the Linux packages in [check.yml](.github/workflows/check.yml). For local Mac development, Homebrew's `rust` formula includes Cargo, Clippy and rustfmt. Cross-compiling the universal installer also needs both Apple Rust targets. Browser tests use an installed copy of Google Chrome.

## Run the app

```sh
npm ci
cargo fetch --locked
npm run demo
```

Choose **Open offline library**. Preview uses generated rides, isolated storage, simulated writes and a simulated scheduler. Closing it discards the session. Files you explicitly export elsewhere remain on disk.

Use `npm run tauri -- dev` for the connected build. It can change real routes. Run automated tests with fixtures and keep live credentials out of CI. The [provider verification guide](docs/komoot-verification.md) covers separately authorized tests with disposable private plans.

## Run the checks

```sh
npm run check
node --test scripts/ci/*.test.mjs
npm test
npm run build
npm run test:ui
cargo fmt --all -- --check
cargo test --frozen --workspace
cargo test --frozen --workspace --features synthetic
cargo clippy --frozen --workspace --all-targets -- -D warnings
cargo clippy --frozen --workspace --all-targets --features synthetic -- -D warnings
npm run test:native
```

With Make installed, use `make setup`, `make check`, `make test` and `make smoke`. The native smoke test needs a graphical desktop or Xvfb on Linux. For layout changes, check the [native sizes, keyboard and screen reader walkthrough](docs/verification.md#reproduce-the-checks). Run `openspec validate --all --strict --no-interactive` after changing specifications.

## Update the screenshots

Run from the root in a POSIX shell. The capture uses one synthetic library for every screen and writes only the four README images. Inspect them before committing.

```sh
npm run build
ROUTESMITH_SCREENSHOTS=docs/screenshots npm run test:ui -- screenshots.spec.ts
```

## Repository layout

| Directory | Responsibility |
| --- | --- |
| [ui](ui) | Svelte workspace, bundled artwork and offline browser tests |
| [src-tauri](src-tauri) | Native window behavior, permissions and desktop command boundary |
| [crates/domain](crates/domain) | Organization, route comparisons and policy |
| [crates/application](crates/application) | Refresh, review, recovery, analysis and scheduling |
| [crates/adapters](crates/adapters) | Komoot, credential vault and local storage |
| [crates/worker](crates/worker) | Scheduled maintenance for the installed desktop |
| [scripts/ci](scripts/ci) | Native checks, packaging and release verification |

Maintainers can follow the [release guide](docs/release.md) to verify installers or publish a version.

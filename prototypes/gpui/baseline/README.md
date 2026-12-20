# P0 comparison baseline

The production reference is [d9aa5a45308b404cc52653db9adb56a860ba66c4](https://github.com/edgard/routesmith/commit/d9aa5a45308b404cc52653db9adb56a860ba66c4), the v1.0.0 release of the desktop app and worker. For later paired measurements, build both synthetic shells at the same recorded revision with identical fixture hashes. Check production against this fixed reference separately.

## Test environments

| Runtime | Hardware | Cargo target | Evaluation |
| --- | --- | --- | --- |
| macOS 14+ | Apple silicon, M4 with 16 GiB for timing | `aarch64-apple-darwin` | Required local desktop |
| macOS 14+ | Intel Mac | `x86_64-apple-darwin` | Best-effort CI only |
| Windows 11 | x64 PC | `x86_64-pc-windows-msvc` | Best-effort CI only |
| Ubuntu 24.04 | x64 PC | `x86_64-unknown-linux-gnu` | Best-effort CI only, Wayland and X11 where available |

Record the deployment target separately from the macOS version tested. Log CPU, GPU, RAM, exact OS, SDK, power mode, display scale and refresh rate for each pair. A resolved tree or cross-build provides no runtime evidence.

- **Reference host** — macOS 27.3 (26C62), Apple M4 with 10 CPU and 10 GPU cores, 16 GiB, macOS SDK 27.3. The 2160p display reported 1920 × 1080 logical at 144 Hz on 17 December 2026. Scenario E uses the current display rate, 2× scale, 1440 × 940 client area, metric units and 100% text. Leave display settings unchanged and verify the same finite positive rate across matched runs. No timings were taken during this capture.
- **Layout** — Measure logical client sizes 1440 × 940, 1280 × 800 and 1024 × 720, each at 100% and 150% text with metric and imperial units. Use 2× scale on the reference Mac. Keep display settings identical within a pair. This gives 12 cases per surface on Apple silicon, 96 across eight scenes. Run reduced motion and high contrast checks separately.

## Verify the production graphs

Use Rust and Cargo 1.100.1, the [packaging workflow](../../../.github/workflows/package.yml) toolchain, with the original commit available locally. From the repository root, populate Cargo's cache once and run the offline check.

```sh
cargo fetch --locked --manifest-path Cargo.toml
bash prototypes/gpui/baseline/check.sh
```

The [release build](../../../scripts/ci/package.mjs) uses separate optimized binaries with stripping enabled. The desktop enables `custom-protocol` with defaults. The worker uses defaults alone. Both exclude `synthetic` and `smoke`. Only the offline comparison desktop adds `synthetic` alongside `custom-protocol`.

The script extracts the pinned manifests and sources, then compares them with the current root using separate frozen Cargo feature trees for each binary and target. It keeps normal and build edges, skips dev edges and normalizes checkout paths and Windows separators. Find both sets under `prototypes/gpui/target/baseline/<cargo-host>/{production,current}/`. Diff the corresponding `.tree` files to investigate a changed digest. Host build dependencies can differ, so only Apple silicon macOS also checks the saved [SHA-256 fingerprints](SHA256SUMS). All eight trees matched on the reference host.

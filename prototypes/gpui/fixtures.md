# Offline comparison fixtures

Both desktop previews call [`Desktop::open_preview`](../../crates/application/src/synthetic/fixtures.rs). Set `ROUTESMITH_PREVIEW_FIXTURE` to `standard` (default), `overview`, `mixed` or `long` for one process. Other values return an error. The setting is absent from production code. The Tauri smoke driver and ordinary `Desktop::open()` tests always use the original sample.

Run from the repository root with dependencies cached. The Tauri comparison also requires the existing npm dependencies. Choose **Open offline library** there. Both shells connect and refresh using the same disposable provider. Start a new process to reset it.

```sh
ROUTESMITH_PREVIEW_FIXTURE=overview cargo run --release --frozen --manifest-path prototypes/gpui/Cargo.toml

npm run build
TAURI_CONFIG="$(cat src-tauri/tauri.preview.conf.json)" ROUTESMITH_PREVIEW_FIXTURE=overview \
  cargo run --release --frozen -p routesmith-desktop --features synthetic,custom-protocol
```

Verify [the expected data](../../crates/application/tests/fixtures.rs) after a real service refresh and SQLite reopen. The large cases are opt-in. The printed service timings exclude rendering and cannot establish interactive performance.

```sh
cargo test --release --frozen -p routesmith-application --features synthetic --test fixtures -- --include-ignored --nocapture --test-threads=1
```

## Frozen inputs

The digest covers compact UTF-8 `serde_json` for `[inventory.routes, organization]` in snapshot order. It excludes paths, timestamps and generated IDs outside those records. Coordinates use seven decimals and elevations use millimetres. Only the test rounds the standard fixture. The three additional inputs already use that precision. The expected hashes, totals and bounds were calculated independently from the fixture formulas.

| Fixture | Routes | Points | SHA-256 |
| --- | ---: | ---: | --- |
| Standard | 9 active + 2 archived | 1,067 | `95bfde788ef43bacf336526f7f15255fe7119a10058f9b38089834a1e366d1b0` |
| Overview | 10,000 | 130,000 | `e324a1b71f213c91b55fbb14c6d7d2f4d5a45cc08f1c330fa17f98ce242c5f31` |
| Mixed | 10,000 | 1,118,000 | `47a4397df5be9dca18b4cb55c67788540fb5ae21ea0f0bcdbea5375058f1a7c8` |
| Long | 1 | 50,000 | `5ef8b545eb05aea42978aeabe0880ffc0642692e2d737147beb0a922c26d93aa` |

| Fixture | South | West | North | East |
| --- | ---: | ---: | ---: | ---: |
| Standard | 50.0242324 | 19.6605518 | 50.3319953 | 20.0173259 |
| Overview | 49.9966987 | 19.8008002 | 50.3100000 | 22.0398000 |
| Mixed | 49.9943379 | 19.8008002 | 50.3196418 | 22.0398000 |
| Long | 49.9943374 | 19.8227093 | 50.1056626 | 20.0400000 |

Overview follows the [browser fixture](../../ui/e2e/fixtures.ts#L129), including its nominal distance and ascent. Mixed retains those values for fair filter comparisons. Every tenth ID starting with 100000 has two separated segments of 500 and 501 points, alternating sample spacing and ten missing elevations. The other tracks have 13 points each. Both sets start without favorites, assignments to collections or archived routes. The separate query correctness test with ID 0 stays in memory.

## Action sequence for paired measurements

The [paired harness](bench/README.md) runs List and Grid in P2, then Map and the elevation cursor in P3. The [map checks](P3.md) use additional local geometric and raster fixtures.

- **List and Grid** — Use default order, all routes, metric units. Warm up with `Route 0` and clear. For pairs 0 through 14, search `Route ` plus the last digit of the pair number and clear. Prefix digit `d` selects 1,000 ascending IDs starting at `100000 + 1000 × d`. The test fixes the ten separate totals. Clear restores IDs 100000 through 109999, 417,365.6 km and 4,666,216 m of ascent.
- **Scroll** — With the filter clear, traverse the entire available range linearly in five seconds and return in five. Verify first, last and first IDs, positions and total count.
- **Map** — Use the inclusive rectangle with latitude 49–51 and longitude 19–20.75. Warm up with one apply and clear, then repeat 15 times. The east edge alone cuts the library. Overview selects 4,693 routes, 195,531.7 km and 2,189,185 m. Mixed selects 4,695 routes, 195,612.4 km and 2,190,317 m. The test fixes SHA-256 over each compact JSON array of matching string IDs in inventory order.
- **Cursor** — Open route 100000 in Long. Warm up at zero-based indices 25000 and 49999. For moves `j = 0…29`, target zero-based sample `floor(j × 49999 / 29)` at its cumulative track distance. Check the actual resolved index before accepting a timing. The test fixes all 30 ordered tuples of index, latitude, longitude and elevation. Sample 12068 is at 10.590919 km and 234.111 m. The endpoint is at 45.612294 km and 165 m, with 822.980 m total ascent.

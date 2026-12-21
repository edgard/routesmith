# Verifying Komoot writes

**The standard desktop and worker can write to Komoot.** Signing in and refreshing the library only read the account. Use Preview for practice. Automated tests exercise the real request preparation and dispatch code with simulated responses, including irreversible duplicate removal.

The authorized live trial at [39cabba](https://github.com/edgard/routesmith/commit/39cabba59c88db771cbb44f54bf715fae62fca7a) changed one private planned route's title and restored it. Both name-only PATCH requests returned HTTP 200. Independent reads confirmed the requested names, two new revisions on the same route and unchanged metadata, planner evidence and GPX.

### Candidate evidence from 17 December 2026

The separate desktop test binaries ran on Apple silicon against two owner-designated disposable plans. The initial check refused friends-only visibility. After the owner set both to private, readback confirmed ownership, privacy, matching tracks and complete planners. The application session stayed signed in with Daily sync and automatic deletion off.

| Operation | Live result |
| --- | --- |
| Description, then title and description together | Four HTTP 200 PATCH responses including both inverses. Verified each new revision and exact restoration on the same older ID. |
| Custom Info waypoint | Both PUT requests returned HTTP 200. Verified the insertion and exact restoration, including planner, metadata, GPX and the unmodified keeper. |
| Existing point Highlight | The account listing was empty. Verified the zero-result case without a PUT. A positive linked insertion and restore still need a suitable existing Highlight. Never publish a community item for this trial. |
| Foreground and Daily Full Auto | Both ran in checks-only mode with fresh GETs for the two pinned plans in a temporary profile. Each History record showed two checks, one pair, zero paid requests and zero mutations. The Daily path used the production claim and runner with a simulated host and clock. No system task was registered. Unattended mutations remain covered by controlled tests only. |
| Permanent removal | One DELETE on the older disposable ID returned HTTP 200. A direct 404, two complete matching inventories and fresh unchanged detail, planner and GPX for the newer copy confirmed the outcome. |

## 1. Verify offline

Use the [development setup](../README.md#build-and-test) and the locked dependencies. Run these commands from the repository root.

```sh
cargo test --frozen -p routesmith-adapters --lib komoot::
cargo test --frozen -p routesmith-application --features synthetic
cargo test --frozen --release -p routesmith-native --lib
```

[Native checks](verification.md) exercise the provider boundary with a simulated sender and temporary profiles. The current build requires no account to qualify. Historical connected checks above describe earlier artifacts.

## Native Update and recovery

The native Library supports Review and automatic approval for the same selected IDs. In a connected test, a saved description was restored through History. A later one-route run found no verified name, made no AI request and respected the protected fields. That outcome gives no evidence of a fresh title or stop write. Network failures and an empty set of verified names now have different messages.

Live checks are optional. Keep them outside CI and obtain permission for the specific test route and operation. Never use a real account for the automated suite. A sign-in or read-only refresh does not authorize a write. Review the selected route and fields, verify the result in History and restore only the fields changed by that run. Preserve route ID, track, sport, visibility and any rider edits. Avoid duplicate deletion on rider data. Never retain credentials, private route details or raw provider responses in shared evidence.

# Verifying Komoot writes

**Keep connected writes disabled until the same revision passes both the platform checks and a controlled Komoot trial.** The offline provider exercises the journal. Only Komoot can confirm that a request is accepted and preserves the original tour. Signing, publishing a release and changing the default branch are unnecessary for these checks.

## 1. Verify offline

Use the [development setup](../README.md#build-and-test) and the locked dependencies. Run these commands from the repository root.

```sh
cargo test --frozen -p routesmith-adapters --lib komoot::
cargo test --frozen -p routesmith-application --features synthetic
node --test scripts/ci/acceptance.test.mjs
```

[Check](../.github/workflows/check.yml) separately compiles the enabled transport and exercises it with injected responses. Check its results on both Mac architectures, Windows and Ubuntu for the same commit. A passing fixture run grants no approval.

## 2. Verify an authorized account with reads only

Use a disposable OS profile and a dedicated Komoot account containing only test rides. Create a private planned tour with an exportable track. Disable scheduling and automatic deletion. Close other editors. Sign in through the read-only **Routesmith** desktop app and finish the first refresh. Quit the app without signing out. Preview uses a simulated account and cannot supply this session.

Set `ROUTESMITH_QA_ACCOUNT` and `ROUTESMITH_QA_ROUTE` locally to the expected decimal account and tour IDs. Keep those IDs private. For a profile with just one disposable account and one private tour the [GET-only probe](../crates/adapters/src/komoot/controlled.rs) also accepts the selectors `active` and `first-private`. Run this outside CI on the same OS user with the vault unlocked.

```sh
cargo test --frozen -p routesmith-adapters --lib komoot::controlled::read_only_preflight -- --ignored --exact --nocapture
```

Require **one test passed**, unchanged membership, revision, fields and geometry, and a matching independent GPX export. The probe reads the account listing and inspects the selected private tour. It builds a title-only patch in memory. It never submits one. A false **Complete planner** result blocks stop edits even if the basic legs decoded. A pending route update, unsupported waypoint or unmatched timeline is a reason to block a stop edit. Use a newly planned private test ride with no pending update and a plain routed leg for the planner trial. A true result still requires a unique interior sample and an eligible routed leg.

If the probe fails, preserve only the failing stage and sanitized error. Correct the adapter and add an offline fixture before retrying. Never share credentials, authorization headers, vault contents, raw provider responses, track files or screenshots of private routes.

## 3. Establish the write contract

The [transport](../crates/adapters/src/komoot/transport.rs) targets `https://api.komoot.de/v007/tours/{id}` on the existing tour. The candidate shapes use the protocol observed in revision `95652c6` and its pinned `kompy` 0.2.0 dependency. The desktop has no dependency on that client or its data. [Komoot offers no public API](https://support.komoot.com/hc/en-us/articles/10805168381210-komoot-API-for-partners). A successful read establishes neither permission nor support for automated writes. Confirm access for this use before any trial. The current write contract remains unverified.

Use only an explicitly authorized test mechanism restricted to the disposable account, exact tour IDs and selected operation. **Stop after the read-only probe if no such mechanism is available.** Never assign acceptance values to obtain a trial build. Do not retry an uncertain request, change its method or substitute another tour.

The current test client can only read. If Komoot authorizes a live trial, the next engineering step is a separate local test client excluded from desktop and worker builds. Pin a numeric account and route, reject `active` and `first-private`, check private ownership and disabled scheduling, and hold the account writer lock through verification. Record the original state and pending operation durably before sending. Start with one title change. Check the result independently before authorizing a separate restore. Leave any uncertain result pending for reconciliation.

| Trial, in order | Evidence required before proceeding |
| --- | --- |
| Title, description and both together | Each PATCH includes only the selected keys, `name` or `description`. Verify a new revision on the original ID, the exact new text, unchanged unselected fields and track. Restore each field separately and confirm the rider's original values. |
| One custom point, then one existing point Highlight | Verify the [planner projection](../crates/adapters/src/komoot/transport/document.rs) on a plain routed leg. PUT must preserve coordinates, times, elevation, directions, surfaces, way types, existing visits and unrelated metadata. Check the stop's position, label and reference in a fresh timeline and independently exported GPX geometry. Undo must rejoin the original leg exactly. |
| A separately authorized disposable duplicate | Use two private test copies with identical sport, direction, samples and segment boundaries. Confirm the older numeric ID and losses before DELETE. Require two complete consistent inventories, a direct 404 for the removed ID and unchanged fresh detail and GPX for the higher ID. Deletion is permanent. |
| Foreground and scheduled Full Auto | In isolation verify that deletion is off by default, withdrawal stops unsent removals, stale jobs cannot run and History distinguishes verified, rejected and unresolved operations. Exercise timeouts, delayed commits and crashes with controlled responses. |

The current planner supports a single continuous track, one reversible split, ordinary points, custom Info markers and matched point Highlights. Segment Highlights, other linked places, multi-segment tracks, incomplete timelines, ambiguous visits, unrecognized document fields and missing resources block a planner save. An unavailable or low-quality Highlight cannot be silently replaced with a custom point.

Do not approve changed metadata or rerouting. Stop editing and use **History → Check status** after any uncertain result. An unchanged early read cannot exclude a late commit. See [recovery](recovery.md).

## 4. Record the decision

Keep a private report of the full commit, target OS and architecture, build checksum, operation category, observed result and recovery outcome. Omit account and route identifiers. The [approval procedure](verification.md#installer-and-write-approval) applies to the whole connected build. A successful title edit alone cannot qualify planner saves, restores or permanent removal. Until all required evidence exists, keep using the read-only package.

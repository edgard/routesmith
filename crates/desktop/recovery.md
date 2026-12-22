# Engine recovery and confirmation evidence

## Reproduce

Run from the repository root with the locked Rust dependencies available locally. The first command runs the recovery tests and prints the actual interrupted automatic Update run IDs. Each invocation generates fresh IDs. The second includes the existing engine regression suites.

```sh
cargo test --frozen -p routesmith-application --features synthetic --lib recovery:: -- --nocapture
cargo test --frozen -p routesmith-application --features synthetic --lib --test mutations --test workflows
```

The [installed checks](measurements/migration/installation.txt) record the interruption tests. The [test inventory](measurements/migration/checks.json) includes the broader mutation and workflow suites.

The [harness](../../crates/application/src/recovery.rs) builds only with both `cfg(test)` and the `synthetic` feature. The parent owns a fresh account, disposable Data and Cache directories and a separate simulated provider. The [offline submit hook](../../crates/application/src/mutations/provider.rs) synchronizes a method and route ID to the request log before interpreting each request. Upon acceptance it saves the resulting provider routes independently of the application journal. This lets a fresh process read back a committed change even if the application never received the response. The log counts actual mutation attempts, including any rejected handoff to the fixture. The engine's analysis request counter measures something else.

## Process interruption

The [process tests](../../crates/application/src/recovery/process.rs) re-execute the Rust test binary with the parent's temporary directory as the working directory. Each child checks a fresh challenge, opens the same disposable storage with a new handle and checks for leaked progress. At a selected checkpoint the working child calls `std::process::exit` with a distinct exit code, skipping Rust stack unwinding. The parent requires that code and inspects the persisted evidence before starting the next child.

Each automatic Update scenario starts with five description changes for IDs 1000 through 996. The parent verifies all five original journal entries and field sets. At all three exits History still contains the original unresolved opening row and the cached routes are unchanged.

| Child exit and [engine boundary](../../crates/application/src/mutations/execution.rs) | Private state of 1000 | Provider sends | Outcome after Check status |
| --- | --- | ---: | --- |
| 81, Saving with five operations, before handoff | Prepared | 0 | Unchanged, all five skipped |
| 82, provider accepted the first PATCH before the local provider checkpoint or verification | Pending | 1 | Completed after conclusive readback, one verified description and four skipped |
| 83, Verification after the first durable checkpoint, before final History publication | Applied | 1 | Completed from stronger evidence, one verified description and four skipped |

At exit 82 the test first makes readback unavailable and then returns an unchanged earlier inventory. Each condition gets a separate child and two checks. Both retain unresolved status, block a dependent removal preview and leave the original cache intact. An unchanged response alone cannot rule out a late commit. Before exposing the accepted edit, the parent also simulates a rider renaming route 999. That name and revision survive reconciliation.

For every row above, two more fresh children each call `resolve(scope, original_run_id, false)` twice with renewed scope. The tests verify one History row, the same run ID, the exact applied and skipped fields, restoration eligibility, ownership, the complete inventory and unchanged request log. No process resumes the abandoned batch.

A separate title test drops the progress receiver before saving River meadows, then interrupts a fresh child's approved restore at exit 82. Another child checks the restore twice. The original title returns, History links the restore to the edit, and subsequent analysis keeps the restored title protected. The request log contains precisely two PATCH calls for 1000, one edit and one restore.

## Persistence faults and independent controls

The [SQLite test](../../crates/application/src/recovery.rs) installs a trigger on the disposable journal's records table that aborts the first update containing the selected operation state. After the failure it removes the trigger, closes the fault connection and keeps the owning Desktop alive while reopening a second handle. Both cases preserve the unresolved run ID. Two Check status calls confirm the following outcomes.

| Aborted write | Last committed state | Total mutation sends | Verified changes |
| --- | --- | ---: | ---: |
| Pending | Prepared | 0 | 0 |
| Applied | Pending | 1 | 1 |

The [authority tests](../../crates/application/src/recovery/authority.rs) use channel barriers on real progress callbacks so the operation cannot continue until the competing command returns.

- Cancelled, replaced, reopened, revoked, wrong-account and stale-version confirmations produced zero mutation sends. A second submit while the original edit or restore was in Preflight failed. Reusing the token after completion also failed. Each authorized operation dispatched once.
- At two completed analyses, a second handle rejected the wrong account and stale job, accepted the matching Stop, and observed two checked routes in stopped History. A fresh analysis checked all nine routes.
- With all three ordinary edit categories off, saving preferences left automatic deletion and scheduling off and History empty. A separate one-use grant enabled deletion without starting work. Withdrawal increased the policy revision and disabled deletion before the callback resumed.
- At Checking both tracks, withdrawal kept 994 and 1000 with zero sends. At Removal sent, the only request was DELETE 994. Repeated status checks counted that removal once and preserved 1000. An additional fixture with a second queued copy, 980, left it intact.

## Limits

These tests exercise local SQLite and the synthetic request interpreter. They do not measure live provider behavior, machine power loss, installed scheduling, native window controls or the delivery of real OS quit events. Ordinary previews always start fresh. A retained-owner `Desktop::reopen()` checks a new pending-plan slot against shared storage within one process. Only the separate child tests demonstrate recovery after process loss. Neither path requires a quit handler.

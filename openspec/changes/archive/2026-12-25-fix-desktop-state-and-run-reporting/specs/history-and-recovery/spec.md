## ADDED Requirements

### Requirement: Interrupted analysis accounting
Before a potentially billable request can leave the app, History SHALL have a durable account and run identity for it. History MUST distinguish confirmed usage from uncertain handoff or missing usage and MUST NOT replay work on restart.

#### Scenario: Exit between paid calls
- **WHEN** a process exits after recording one AI response and during a second request but before any mutation plan exists
- **THEN** reopening shows one interrupted run, the known usage once, possible additional charges and an unavailable overall estimate
- **AND** no automatic retry, approval or remote write occurs

#### Scenario: Progress becomes a verified run
- **WHEN** an analysis with saved usage proceeds to automatic edits or finishes with no edits
- **THEN** the same run is finalized once with the actual totals and no duplicate summary or lost recovery action

#### Scenario: Cannot record request intent
- **WHEN** private storage cannot record the impending request
- **THEN** the request is not issued and the rider sees a local recording error

#### Scenario: Response received but usage cannot be persisted
- **WHEN** a provider responds and its usage checkpoint fails to commit
- **THEN** the app stops further billable requests and new mutations for that run, reports a local recording failure and preserves earlier durable totals
- **AND** reopening treats any unconfirmed charge as uncertain, never as zero, and does not retry the request
- **AND** a later paid run for that account requires durable reconciliation of the interrupted record, which may retain an unknown cost

#### Scenario: Another writer after interruption
- **WHEN** the original job exits and an unrelated job acquires the writer lock
- **THEN** History marks the original job interrupted, never active under the new owner, and does not merge the jobs or duplicate known usage
- **AND** a live matching worker remains active while a second desktop inspects the profile

#### Scenario: Final summary committed before checkpoint cleanup
- **WHEN** the app exits after publishing the summary but before retiring its checkpoint
- **THEN** reopening shows one result with no duplicate usage, preserves journal recovery actions and does not write during inspection

### Requirement: Restore completion reflects verified inverses
History SHALL distinguish a verified inverse from loss of eligibility. It MUST NOT report all edits restored merely because no further undo actions are available.

#### Scenario: Changed second route
- **WHEN** an original batch changed two routes, another editor changes one and the rider successfully restores only the other
- **THEN** the original batch reports partial restoration, identifies the unreturned field and does not offer a stale inverse
- **AND** the restore run distinguishes actual restored fields from skipped fields after reopening

#### Scenario: Mixed outcomes in a source run
- **WHEN** two reversible edits succeeded, only one has a verified inverse, another edit failed, another was skipped and a duplicate was permanently removed
- **THEN** History reports one of two restored, retains the failure, skip and permanent removal separately and explains any unavailable remaining inverse
- **AND** an unresolved inverse is not credited, and a batch with zero applied reversible edits never receives a restored label

#### Scenario: All reversible edits restored
- **WHEN** all applied reversible fields have verified inverses
- **THEN** History identifies completed restoration and continues to show any permanent deletions separately

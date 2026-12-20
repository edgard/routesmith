# Spec Delta

## MODIFIED Requirements

### Requirement: Journal and reconcile
The system MUST record each mutation durably before sending it, link actual verified outcomes to the original batch and reconcile uncertain results against Komoot before further work. It SHALL distinguish applied, unchanged and unresolved outcomes and never blindly resubmit a pending change.

#### Scenario: Restart after an uncertain save
- **WHEN** fresh evidence confirms the prior change
- **THEN** history credits the original run exactly once and exposes eligible undo without another save

#### Scenario: Check an existing request without initiating a write
- **WHEN** the same signed-in rider opens an unresolved run and chooses Check status
- **THEN** Check status SHALL permit independent readback and reconciliation of the original request without preparing, resending or authorizing any remote change
- **AND** Refresh and Update SHALL preserve prior field ownership and analysis evidence on affected routes until the operation is resolved

#### Scenario: Local recording fails after starting an automatic run
- **WHEN** an automatic Update or Daily operation fails after registering its batch or after verifying a change
- **THEN** History SHALL keep the original run, outstanding evidence, verified changes and restore eligibility, counting its requests and estimated cost once
- **AND** the app SHALL distinguish an unresolved remote operation from a local failure after verification

#### Scenario: Evidence remains ambiguous
- **WHEN** readback cannot establish the expected or original state
- **THEN** the record remains unresolved, affected work stays blocked and the app explains how to check again

#### Scenario: Delayed response or late commit
- **WHEN** a title, planner, removal or restore request times out and an initial read still shows the original state
- **THEN** the app keeps the operation unresolved, records the observation and offers another read-only status check without replaying it or releasing dependent work
- **AND** only proof that dispatch never happened or a definitive rejection plus unchanged readback establishes non-application, while a later verified commit is credited exactly once to its original run

#### Scenario: Another editor makes the same change after a rejection
- **WHEN** Komoot rejects a request and the first independent read fails or the app closes before verification
- **THEN** the app retains the rejection across restart. A later matching title, restore or disappearance cannot count as this run's success or advance field ownership or undo.
- **AND** the request remains unresolved until the original state is independently confirmed. Checking status cannot replay the request.

#### Scenario: A route changes outside the fields shown in History
- **WHEN** a partial restore has succeeded and another editor changes route metadata without changing the displayed revision or geometry
- **THEN** the next inverse must compare the latest verified route and its metadata checkpoint before sending. A mismatch prevents dispatch and preserves the remaining restore choices.

#### Scenario: Interrupted restore discovered by Full Auto
- **WHEN** a foreground or scheduled run finds an intentionally stopped or interrupted restore
- **THEN** it may check already-sent requests by readback, distinguishes stopped from interrupted work and ends without issuing any new mutation
- **AND** History offers Check status for uncertain writes and Resume or end remaining work only when their outcomes are known

#### Scenario: End remaining work
- **WHEN** every issued operation has been reconciled and the rider ends an interrupted restore instead of resuming it
- **THEN** History leaves prior verified results intact, releases only unissued intent and makes untouched edits available for a new explicit review
- **AND** dismissing the decision leaves the pause in place, no additional restore or maintenance can proceed while paused and no work starts automatically on resolution

#### Scenario: Resume exactly the approved subset
- **WHEN** a rider explicitly resumes restoration of one title from a run containing four routes after interruption
- **THEN** History revalidates the original account, batch, route, operation, field and before/after checkpoints and offers only remaining approved edits
- **AND** changed fields are skipped, newly eligible edits and other titles stay excluded, and no unrelated maintenance follows

#### Scenario: Preserve skips across interrupted restores
- **WHEN** a restore preview skips a changed field and a different eligible field is interrupted
- **THEN** checking status, resuming or ending that restore keeps the original skip and its reason once in the run details
- **AND** the skipped field remains outside the approved work even if its value later changes back

#### Scenario: Archive while a restore is paused
- **WHEN** remaining approved work includes a now-archived route
- **THEN** only an explicit History confirmation naming the archived route and the verified field scope can authorize the remote restore and the route stays archived
- **AND** declining leaves it untouched and ending the paused operation never rolls forward or discards verified history

#### Scenario: Review discovers an interrupted restore
- **WHEN** an interactive apply or manual removal encounters an interrupted undo
- **THEN** the app discards the stale plan, writes nothing to Komoot and offers Resume in History followed by a fresh review

### Requirement: Run history and details
History SHALL show the active account's latest and earlier runs with time, source, status, checked, updated and deleted route counts, per-field outcomes, AI requests and estimated cost or its unavailability. Run details SHALL identify the batch, verified before and after values, pending pairs, skips, failures and unresolved actions. Reversible edits and permanent removals MUST remain distinguishable.

#### Scenario: Record an analysis or unchanged run
- **WHEN** review-first Update is canceled, fails or finishes, or an automatic run finds no work
- **THEN** a durable account-specific summary records actual requests, known costs and outcomes even with no remote writes, independently of the maintenance records
- **AND** checked counts reflect the requested scope, earlier run records remain readable, missing provider usage is identified as unavailable and no undo is offered for analysis or no-op checks

#### Scenario: Follow a completed run
- **WHEN** the rider opens History from a result, a route or Settings and selects a run
- **THEN** the correct run and matching usage details appear, each updated route counts once even with several edited fields, and a pending pair opens its current comparison

#### Scenario: Mixed run and single-field decisions
- **WHEN** the rider opens a historical or scheduled run with both edits and deletions or a Review result containing only some of the proposed fields
- **THEN** History identifies the exact run, source and usage and lists the actual verified edits separately from permanent removals
- **AND** the restore preview names the original values and eligible fields with accurate counts for that result, even if another run has affected the same route since

#### Scenario: Stop after a save
- **WHEN** a run stops after only some routes were verified
- **THEN** History marks it stopped, credits only verified work, distinguishes unprocessed routes from failed or uncertain saves and exposes only eligible recovery actions

#### Scenario: Revisit an old result
- **WHEN** the rider opens an unchanged run or one whose edits have already been restored or whose pair was resolved
- **THEN** original results remain legible alongside the current recovery status without stale restore or removal actions

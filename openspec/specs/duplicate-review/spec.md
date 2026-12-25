# duplicate-review Specification

## Purpose

Let riders control permanent deletion of exact copies while retaining every distinct route and verifying each removal.

## Requirements

### Requirement: Exact matches only
The system SHALL group only owned planned tours with the same known sport and identical geographic coordinates in the same order, direction and GPX segments. It MUST retain the highest numeric tour ID in each group. Approximate similarity, names and AI judgments MUST NOT authorize deletion.

#### Scenario: Similar rides
- **WHEN** a route is reversed, sampled differently, split differently, has a detour or lacks a matching known sport
- **THEN** the app keeps it and excludes it from all deletion actions

#### Scenario: More than two copies
- **WHEN** tour IDs 8, 10 and 11 are exact copies
- **THEN** the review identifies 11 as the keeper and offers 8 and 10 individually for removal

#### Scenario: An archived member belongs to the group
- **WHEN** an exact group contains an archived route
- **THEN** the highest ID is determined across the complete group before filtering, and neither a keeper nor a candidate in Archive can participate in removal
- **AND** if the highest ID is archived the app cannot substitute a lower keeper or offer deletion within that group

### Requirement: Pending pair navigation
The app SHALL show one pending pair for each reviewable older copy and its keeper. Library, Map, Review, History and the Duplicates badge SHALL agree on outstanding matches for the current account. The rider SHALL be able to open the corresponding comparison, expand the map and return to the same pair.

#### Scenario: Open a quick comparison
- **WHEN** a rider opens a pair from a route or run
- **THEN** one comparison presents the quick summary and full comparison together, including pair position, shared route facts, separate records, losses and Keep both for now without a second Compare copies action
- **AND** returning restores the originating route and draft; permanent deletion still requires a separate confirmation for that exact older copy and keeper

#### Scenario: Verify the last removal
- **WHEN** the final pending pair is resolved by verified deletion
- **THEN** the library, selected IDs, route totals, map, queue, pending badge and current actions no longer include the removed copy
- **AND** Duplicates shows no remaining matches, the keeper remains inspectable and History records the irreversible outcome

#### Scenario: No pending comparisons
- **WHEN** a rider opens Duplicates with no pending pair and complete evidence
- **THEN** the workspace explains that no exact copies await review, with a way back and no modal acknowledgement

#### Scenario: Evidence unavailable
- **WHEN** a refresh cannot verify the duplicate inventory
- **THEN** Duplicates distinguishes missing or stale evidence from a verified empty list, offers Refresh and disables removal until revalidated

#### Scenario: Continue comparing
- **WHEN** a deletion verifies and other pairs remain
- **THEN** the result identifies the retained route and offers the next valid comparison without requiring a success dismissal or approving another removal
- **AND** a stale pair or unresolved deletion stops the flow for that decision rather than substituting a different pair

### Requirement: Explicit duplicate review
By default the app SHALL queue duplicates for review and retain them in library-wide planning. It MUST display the copies' titles, IDs, visibility, metadata differences, match evidence, keeper and potential loss of notes and links. Review MUST require confirmation of the specific older copies and explain that deletion cannot be undone.

#### Scenario: Keep both
- **WHEN** the rider defers review, dismisses confirmation or leaves a copy unselected
- **THEN** this review grants no deletion authority for that copy, any existing independent grant is unchanged and any dependent title plan includes the retained copy

#### Scenario: Defer a pair with a scheduled run
- **WHEN** the rider chooses Keep both for now or Keep both and finish with automatic deletion already enabled
- **THEN** the app explains that the decision defers this review only, keeps the pending pair and badge visible and warns that a later authorized scheduled update run can still remove the older copy
- **AND** the rider can turn off deletion to keep reviewing, and closing or deferring never creates, renews or extends permission

#### Scenario: Local data belongs to the older copy
- **WHEN** a copy proposed for removal has local tags, a folder, a favorite or outstanding reversible edits
- **THEN** comparison and confirmation disclose what will disappear and that those edits cannot be restored after deletion, with no silent transfer to the keeper
- **AND** the automatic permission disclosure includes this consequence for scheduled updates

#### Scenario: Review deletion with automatic permission active
- **WHEN** the rider chooses Review deletion for a friends-only older copy with a distinct sharing link, a personal note and an extra stop
- **THEN** the confirmation identifies the account, both names and IDs, the copy kept and the specific link, note and stop that will be lost
- **AND** only an explicit permanent delete action authorizes removal and nothing is merged into the keeper

#### Scenario: Confirm one removal
- **WHEN** a rider confirms one older copy in a group
- **THEN** the authorization is limited to that account, copy, keeper, observed versions, track identities and disclosed losses for this operation and cannot authorize any other deletion

#### Scenario: Local losses change during confirmation
- **WHEN** a favorite, folder, tag, reversible checkpoint or other disclosed loss changes between preview and a manual removal, including through another window or backup replacement
- **THEN** the app recomputes losses under the writer lock, invalidates the approval, displays the changes and requires a fresh confirmation before sending a deletion
- **AND** the same check applies when the remote IDs, revisions and tracks have not changed

#### Scenario: A previously pending pair leaves scope
- **WHEN** either member is archived, removed or becomes ineligible during inspection
- **THEN** the pair leaves available actions, status filters and counts across all views, and an open comparison explains the change without authorizing another pair

### Requirement: Fail closed before and after deletion
Immediately before each removal the app MUST verify the current account, authorization, inventory, both tour details and both fresh GPX exports. It MUST durably save a private snapshot and journal entry before submitting one deletion. Only verified absence of the older tour and survival of the unchanged keeper SHALL count as success.

#### Scenario: Verify absence independently
- **WHEN** the removed tour is absent from the returned inventory
- **THEN** require two complete matching inventories, a direct not-found response for that exact ID and an unchanged keeper with fresh tour and GPX evidence
- **AND** a denied read, timeout or inconsistent result remains unresolved and never authorizes another deletion

#### Scenario: Review a run with automatic deletion
- **WHEN** a run with permission reaches a removal
- **THEN** progress distinguishes checking both tracks, removal sent and verified removal, and the result separates permanent removals from reversible edits

#### Scenario: Withdraw after dispatch
- **WHEN** the current removal has already been sent
- **THEN** withdrawal stops further automatic removals and leaves the issued request in verification, without claiming that the older copy was kept
- **AND** the final result preserves the verified or unresolved outcome and reports the new permission separately

#### Scenario: Stale match or missing protection
- **WHEN** either tour changes or enters Archive, the keeper no longer qualifies, exports disagree or private storage fails
- **THEN** no deletion is sent, dependent plans are invalidated and the app explains why a fresh check is needed
- **AND** every operation sharing a keeper must agree on its planner evidence before the first removal, even if the revision and exported track appear unchanged

#### Scenario: Restart during deletion
- **WHEN** the app closes after sending a removal and before readback
- **THEN** the durable record identifies the exact account, both IDs, both pre-delete revisions, track evidence and keeper metadata required to verify unchanged survival
- **AND** the check compares the keeper's planner against the saved evidence, including whether it was available, and applies the same check to the older copy if it still exists
- **AND** a missing older ID alone or ambiguous keeper evidence leaves the outcome unresolved with a read-only status check and no repeat deletion

#### Scenario: Unknown outcome
- **WHEN** a deletion times out or the keeper cannot be verified afterwards
- **THEN** the app stops further writes, retains the record for reconciliation and never replays the deletion on the strength of the old approval

### Requirement: Separate scheduled deletion consent
Automatic deletion SHALL be off on first use and after each account switch. Only a separate, explicit opt-in naming the account, irreversible consequences and impact on daily update runs SHALL enable unattended removal. This permission MUST NOT apply to Review or transfer between accounts. It MUST be visible in Update preferences and revocable independently of scheduling.

#### Scenario: Enabling automation
- **WHEN** a rider selects automatic Update or enables daily sync without confirming automatic deletion
- **THEN** neither action enables deletion and only reviewable active pairs appear in the queue, with all copies retained

#### Scenario: Keep reviewing
- **WHEN** the rider opens the separate permission decision from Update preferences and cancels
- **THEN** permission stays off, the schedule is unchanged and manual comparison is still available

#### Scenario: Consent enabled
- **WHEN** the rider confirms the separate setting and a scheduled update run verifies an authorized exact match for that account
- **THEN** the run may remove the older copy without another prompt and reports it as irreversible in History
- **AND** foreground Update never removes copies, while a scheduled run uses fresh discovery for the bound account under the current grant

#### Scenario: Revoke from a running job
- **WHEN** the rider opens a running scheduled job with a pending automatic removal
- **THEN** progress offers Turn off deletion without requiring the whole job to stop and distinguishes unsent from already-sent requests
- **AND** later reauthorization cannot add removal rights to the current job

#### Scenario: Permission revoked
- **WHEN** consent is withdrawn before another deletion is sent, including during an active run
- **THEN** the app checks revocation before each scheduled dispatch without waiting for the maintenance lock, withholds unsent deletions, verifies any in-flight result and leaves reversible automation enabled

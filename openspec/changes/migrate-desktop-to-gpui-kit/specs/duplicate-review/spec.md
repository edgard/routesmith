# Spec Delta

## MODIFIED Requirements

### Requirement: Pending pair navigation
The app SHALL show one pending pair for each reviewable older copy and its keeper. Library, Map, Review, History and the Duplicates badge SHALL agree on outstanding matches for the current account. The rider SHALL be able to open the corresponding comparison, expand the map and return to the same pair.

#### Scenario: Open a quick comparison
- **WHEN** a rider opens a pair from a route or run
- **THEN** the summary distinguishes the copies and offers Keep both for now or Compare copies, and full comparison shows the pair position, shared route facts and separate records

#### Scenario: Verify the last removal
- **WHEN** the final pending pair is resolved by verified deletion
- **THEN** the library, selected IDs, route totals, map, queue, pending badge and current actions no longer include the removed copy
- **AND** Duplicates shows no remaining matches, the keeper remains inspectable and History records the irreversible outcome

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

## ADDED Requirements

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

## REMOVED Requirements

### Requirement: Separate Full Auto consent
**Reason**: The unified Update workflow replaces this entry point.
**Migration**: Use Separate scheduled deletion consent with the existing account and saved data.

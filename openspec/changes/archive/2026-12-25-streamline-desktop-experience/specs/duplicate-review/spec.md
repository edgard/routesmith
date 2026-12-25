## MODIFIED Requirements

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

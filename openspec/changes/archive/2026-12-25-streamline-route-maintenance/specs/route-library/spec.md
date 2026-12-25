## MODIFIED Requirements

### Requirement: Update selected routes
The Library SHALL offer the same Update dialog for one or many explicitly selected active routes. Select all SHALL include only current matches. No selection, Archive, focus or map visibility alone MUST authorize a change. A separate, explicitly named all-active action SHALL let riders review a library-wide scope without editing the current query or selection.

#### Scenario: Freeze a filtered selection
- **WHEN** a rider selects all matching routes and opens Update
- **THEN** the account and count reflect those exact IDs and later arrivals cannot join the run
- **AND** cancellation preserves the selection without starting requests or changes

#### Scenario: Reject changed scope
- **WHEN** the current account, selection or snapshot changes before confirmation or a selected route changes or disappears during discovery
- **THEN** Update stops before paid work or writes and requires a fresh decision

#### Scenario: Routine update from a filtered workspace
- **WHEN** a configured rider with no selection opens Update all active routes from an active Library view with saved defaults
- **THEN** the dialog names the account, all-active count, exclusion of Archive and inclusion of active routes outside the current filter, alongside categories, approval mode, data sharing and possible charges
- **AND** starting takes two activations including opening the dialog and explicitly confirming the named count, with no automatic work on opening
- **AND** cancelling or returning preserves the original collection, filter, sort, view and valid scroll anchor

#### Scenario: No implicit widening
- **WHEN** routes are checked, a previously selected scope becomes empty or the active library is empty
- **THEN** with checked routes the normal Update is limited to those routes, losing them invalidates the decision and an empty library cannot start Update
- **AND** neither Archive nor an Archive-based saved search offers either entry; filtered Select all never means all active routes

#### Scenario: Membership changes after approval
- **WHEN** an all-active run discovers an addition, removal, changed revision or Archive change affecting its approved set
- **THEN** the app invalidates the old decision before paid work or edits, keeps Update open or returns directly to it, and shows the previous count, additions, removals, changed routes and revised active count, with inspectable differences even if counts match
- **AND** for the same account it preserves still-valid one-run choices and refreshes the disclosures without changing Library filters or requiring a second trip through Library
- **AND** only a fresh explicit confirmation of the displayed scope can proceed; account changes clear the draft and incomplete or empty scopes cannot proceed

#### Scenario: Confirm a refreshed scope without repeating setup
- **WHEN** Update all discovers three additions to 248 active routes with no other changes
- **THEN** Update shows 251 active routes and three additions with one action to confirm the revised scope and one to cancel; neither the prior approval nor cancellation authorizes a request for paid work or edits

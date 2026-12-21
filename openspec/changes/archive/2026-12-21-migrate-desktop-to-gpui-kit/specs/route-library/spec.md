# Spec Delta

## MODIFIED Requirements

### Requirement: Explicit selection and bulk actions
Selection SHALL start empty. List and Grid SHALL support individual checkboxes, select all matching routes, an indeterminate state and clear selection. The action bar SHALL identify the selection count and offer Tag, Move, Archive or Restore, Export GPX and, for active routes, Update for that selection. No filtered-out or merely focused route SHALL receive a bulk action.

#### Scenario: Idle and selected footers
- **WHEN** the library has no selection
- **THEN** the footer shows last successful refresh or its absence and, in active views, an available review queue with the current count or a clearly labeled full queue link from filtered views
- **AND** selection offers Update alongside local bulk controls, clearing restores the idle state and Archive scopes never offer maintenance

#### Scenario: Narrow after selecting
- **WHEN** the rider selects multiple routes, reorders them, switches views and filters out one
- **THEN** only still-matching selected IDs remain checked and the action count matches them
- **AND** clearing the filter cannot silently reselect the excluded route

#### Scenario: Apply or cancel a bulk change
- **WHEN** the rider opens a bulk action
- **THEN** cancellation preserves the selection and route data, and a successful change clears the selection and reports its effect
- **AND** an empty selection exposes no enabled bulk change

### Requirement: Reversible local Archive
The app SHALL confirm the affected count and local scope before archiving or restoring routes. Archive SHALL leave Komoot, history and organization intact. Archived routes SHALL be excluded from Review, Update, daily edits and duplicate removal. Restore SHALL return routes to active membership without initiating maintenance.

#### Scenario: Archive selected routes
- **WHEN** a rider confirms Archive for a favorite in a folder with multiple tags
- **THEN** it disappears from active counts, results and maintenance queues, remains accessible in Archive and keeps its folder, tags and favorite

#### Scenario: Archive affects several views
- **WHEN** a route with suggestions or a pending pair is archived
- **THEN** Archive and its saved searches allow local restoration and inspection but hide maintenance controls, including on the map
- **AND** every active surface recomputes proposal and pair membership, filters, badges and actions from the remaining active identities without disturbing unrelated work

#### Scenario: Restore locally
- **WHEN** the rider chooses Restore in Archive and confirms
- **THEN** the route rejoins All routes and qualifying collections without a remote save, History undo or grant of deletion permission

## ADDED Requirements

### Requirement: Update selected routes
The Library SHALL offer the same Update dialog for one or many explicitly selected active routes. Select all SHALL include only current matches. No selection, Archive, focus or map visibility alone MUST authorize a change.

#### Scenario: Freeze a filtered selection
- **WHEN** a rider selects all matching routes and opens Update
- **THEN** the account and count reflect those exact IDs and later arrivals cannot join the run
- **AND** cancellation preserves the selection without starting requests or changes

#### Scenario: Reject changed scope
- **WHEN** the current account, selection or snapshot changes before confirmation or a selected route changes or disappears during discovery
- **THEN** Update stops before paid work or writes and requires a fresh decision

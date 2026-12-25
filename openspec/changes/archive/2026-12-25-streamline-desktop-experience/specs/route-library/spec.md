## MODIFIED Requirements

### Requirement: Explicit selection and bulk actions
Selection SHALL start empty. List and Grid SHALL support individual checkboxes, select all matching routes, an indeterminate state and clear selection. The action bar SHALL identify the selection count and offer Tag, Move, Archive or Restore, Export GPX and, for active routes, Update for that selection. No filtered-out or merely focused route SHALL receive a selection-based bulk action.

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
- **THEN** cancellation preserves the still-valid selection and route data, and success reports its effect
- **AND** tagging, moving and creating a collection with assignment retain only still-selected matching IDs; Archive and Restore clear affected IDs and GPX retains only still-selected matching failures
- **AND** an empty selection exposes no enabled selection-based bulk change

#### Scenario: Preserve context without reselecting routes
- **WHEN** a rider toggles a favorite, refreshes, cancels Update, inspects suggestions or returns from Review without committing changes in the same collection
- **THEN** only previously selected IDs still matching the latest results remain selected, with updated counts; neither Undo nor clearing a filter brings back excluded IDs
- **AND** changing collection, changing account, restarting or explicitly clearing selection leaves nothing selected, even after a late response

#### Scenario: Finish maintenance without reviving selection
- **WHEN** a selected automatic update, checks-only run or reviewed save completes successfully with no remaining attention for its approved routes
- **THEN** the matching launch selection loses the completed IDs; a single-route save clears only its completed route, not unrelated selections, and analysis alone never clears a draft's Library selection
- **AND** routes deliberately excluded before approval are not treated as completed or failed; no selection is created by a whole-library or scheduled run

#### Scenario: Partial, stopped or failed maintenance
- **WHEN** only part of the approved scope completes
- **THEN** among the approved routes, only still-selected matching IDs with skipped, failed, unresolved or unissued work remain checked, including routes with both verified and outstanding fields
- **AND** a failure before any verified completion preserves the valid selection; selection never authorizes a retry or bypasses recovery
- **AND** a late result cannot clear a newer selection, even if the same IDs were cleared and reselected, or resurrect an ID removed while the operation ran

### Requirement: Selection-bound GPX preview sequence
The rider SHALL be able to inspect and cancel the selected file list, count and distance before opening the destination picker. The same selection MUST remain bound through any destination conflict decision and final export.

#### Scenario: Large filtered selection
- **WHEN** a rider previews 10,000 selected routes and cancels before choosing a folder
- **THEN** the preview includes each selected ID exactly once, presents the correct total and does not open a picker or write files

#### Scenario: Context changes while choosing a folder
- **WHEN** an account, selection or snapshot changes during destination choice
- **THEN** the old export cannot proceed and a fresh preview is required
- **AND** an unchanged selection still requires explicit export authorization, either through a verified native export action for a conflict-free destination or through a final confirmation; known conflicts always require a separate Keep both decision

#### Scenario: Partial success
- **WHEN** some files are published and others are skipped
- **THEN** the result lists one outcome per original route ID with its frozen preview name and actual output or skip reason
- **AND** only still-matching failed IDs from the original selection remain selected, successful IDs are cleared and retry requires a new preview and confirmation

#### Scenario: Every selected track fails verification
- **WHEN** export finishes with every file skipped
- **THEN** the app reports zero files exported, identifies failure reasons and retains still-matching selected IDs for retry instead of treating the operation as successful

## ADDED Requirements

### Requirement: Organize several tags together
The tag picker SHALL show all, some or none assigned for each tag and let the rider apply several additions and removals to one exact selection as a single reversible local change. Untouched mixed assignments MUST NOT change.

#### Scenario: Organize without selecting again
- **WHEN** a rider selects 35 matching routes, adds two tags, removes another and moves them within All routes
- **THEN** one tag submission updates only the chosen assignments, Move needs no reselection and the visible selection totals follow the matching IDs
- **AND** Undo for the tag submission before the next change restores each original assignment, not a uniform replacement

#### Scenario: Selection changed before submission
- **WHEN** the account, selected IDs or affected assignments change while the picker is open
- **THEN** the stale submission changes nothing and the rider can review the current scope; failure never leaves a subset of tag edits applied

### Requirement: Continuous GPX export
GPX export SHALL keep a single review surface around the native folder picker, retain explicit destination confirmation and make the complete file report available without requiring dismissal of a receipt.

#### Scenario: Return from the picker
- **WHEN** the rider inspects the frozen list and chooses a destination
- **THEN** only a native action visibly and accessibly labeled to export into the displayed folder can authorize a conflict-free export directly, with that consequence explained before opening the picker
- **AND** a generic or unverified picker returns to the same review with the destination, filenames, count, distance and an explicit Export GPX action; any known conflict instead requires Keep both before writing
- **AND** cancellation writes nothing, changed scope requires a new preview and files appearing after the final check retain atomic no-overwrite protection and distinct reported fallback names

#### Scenario: Inspect a completed export
- **WHEN** export finishes
- **THEN** exported and skipped counts and a keyboard-accessible Details action appear in Library without interrupting navigation; every route, preview name and actual name or reason remains inspectable until dismissed, replaced by another export or the account session ends
- **AND** skips expose next steps, zero exported never reads as success, and retry requires a fresh preview and confirmation

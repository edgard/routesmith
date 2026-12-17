# tour-maintenance Specification

## Purpose

Let riders choose individual changes or automate the same maintenance safely across the active routes in a Komoot library.

## Requirements

### Requirement: Connected maintenance and isolated Preview
The standard desktop and worker SHALL support the applicable Komoot operations on each platform without build approval flags. Opening the app, connecting and refreshing MUST NOT initiate maintenance. Preview MUST use only a disposable account and a simulated provider.

#### Scenario: A rider uses a standard installation
- **WHEN** the rider authorizes an eligible action on the connected account and the required evidence checks pass
- **THEN** the app can save a title, description or supported stop, restore eligible fields or remove a confirmed older exact duplicate
- **AND** Full Auto and its scheduled worker can apply only the configured categories and separately authorized removals

#### Scenario: A rider practices in Preview
- **WHEN** the rider edits, restores or removes a sample route
- **THEN** only the simulated provider changes and no Komoot request, credential lookup or real schedule is created

### Requirement: Complete and current library
The system SHALL treat Komoot as authoritative. It MUST establish complete ownership, pagination, revisions and track coverage and recheck inventory before starting new writes, even for one selected tour. Completed activities, other users' tours and local GPX edits MUST remain outside the write set.

#### Scenario: Discovery is incomplete
- **WHEN** a page is missing, a tour ID repeats, ownership is ambiguous or a required track is incomplete
- **THEN** the run reports the issue and issues no new remote mutations

#### Scenario: Previously reviewed data has changed
- **WHEN** the account, inventory, relevant archive membership, configuration, tour revision or underlying evidence changes between preview and apply
- **THEN** the app invalidates the affected plan before writing and requires a fresh review for any changed selection or proposal

#### Scenario: An archived title conflicts
- **WHEN** an active route's proposed title conflicts with an archived route
- **THEN** the archived route participates in conflict checks and stays unchanged, and the suggestion must be revised or withheld

### Requirement: Analyze without applying
From Library the rider SHALL be able to request new suggestions for all active owned routes independently of Full Auto, paid configuration at sign-in and existing suggestions. The app MUST disclose scope, provider, data shared and possible cost before analysis. It SHALL show read progress and allow cancellation. Analysis MUST NOT change Komoot, commit accepted decisions, authorize deletion or clear protections.

#### Scenario: First analysis
- **WHEN** a rider opens a freshly connected or cleared library and chooses Analyze routes
- **THEN** the app identifies active scope independent of the current filter and selection, archived exclusions and missing provider requirements before requesting analysis
- **AND** a missing key leads to Connections, while canceling before analysis spends nothing and never starts Full Auto

#### Scenario: Results are ready
- **WHEN** analysis finishes
- **THEN** the summary distinguishes routes checked, suggestions, protected decisions, pending pairs and deferred work, counts each queued ID once, reports AI usage and offers Review or Done
- **AND** a complete check with nothing to inspect says so without an empty Apply action

#### Scenario: Cancel, fail or refresh
- **WHEN** the rider cancels in progress, a provider fails or the source changes
- **THEN** new requests stop on cancellation, the app reports known usage and incomplete coverage, offers retry and never enables an incomplete or stale proposal for Apply
- **AND** existing current results remain distinguishable from expired results

### Requirement: Contextual review queue
Library SHALL offer review of an individual route and an ordered queue of active routes with suggestions, protected decisions or exact copies to inspect. The queue SHALL identify the account, scope, current route and position out of the total. The picker, Next route and direct entry SHALL agree on order, identity and available actions. A selection for local bulk actions MUST NOT authorize a remote edit.

#### Scenario: One queue across the library
- **WHEN** five routes have suggestions, two different routes have protected names to inspect and an older exact copy requires review with its keeper already among the five
- **THEN** the results, Library and picker agree on eight unique entries including both manual and restored title protections
- **AND** resolving only the copy leaves seven entries, removing either member from active scope removes the pair decision and independently eligible work remains available

#### Scenario: Jump and return
- **WHEN** a rider opens the queue, jumps to a protected title and advances
- **THEN** the correct route facts and protection reason appear with a History link only if a relevant record exists, and Next route uses the displayed order without saving anything

#### Scenario: Return to a draft
- **WHEN** the rider first reviews a proposal, unchecks a field and returns using the picker or Next
- **THEN** eligible fields start checked on first presentation, protected fields cannot be preselected and subsequent visits preserve this route's draft while the proposal remains valid
- **AND** the picker highlights the current route, preserves queue order and never treats navigation as approval

#### Scenario: Continue after a verified save
- **WHEN** a single-field save succeeds
- **THEN** repeat submission is unavailable, Library details focus Done and the queue focuses Next or Finish
- **AND** a full comparison result offers the next eligible route, History and Library, updates remaining work and skips completed or invalid entries without reassigning draft choices

#### Scenario: Revisit a partially saved proposal
- **WHEN** a rider applies only a title, then returns from the picker or reopens the route after verification
- **THEN** the saved field is identified as verified with a link to that run and cannot be sent again from the old proposal
- **AND** remaining suggestions are checked against the new revision, dependencies and current inventory before restoring unchanged draft choices, with no automatic submission
- **AND** changed proposals require fresh approval, unresolved evidence blocks submission and a completed entry offers only its result and remaining navigation

#### Scenario: Finish the queue
- **WHEN** the final entry is an exact copy
- **THEN** the rider can compare the pair or keep both for now and finish without deletion
- **AND** a queue with nothing left to inspect shows completion and a way back to Library

### Requirement: Inspect route evidence
Review SHALL provide the current route's map, toggleable overlay, expanded map, stop annotations and linked elevation profile where evidence is available. The route and profile SHALL describe the same traveled distance in the selected units. Missing evidence MUST NOT be synthesized.

#### Scenario: Follow the profile
- **WHEN** the rider points along the profile or uses arrow keys, Home or End
- **THEN** the cursor and marker follow the same location and expose distance and elevation or the stop name visually and to assistive technology without covering map controls
- **AND** leaving the profile or resetting it returns to the inspected point

#### Scenario: Inspect another queue entry
- **WHEN** a rider follows Next or opens a suggestion from details
- **THEN** the current route's trace, elevation, visibility, stops and proposal reasons are available in the chosen units or explicitly unavailable
- **AND** the account, scope and queue position stay identifiable and the rider can return to the same entry from inspection without losing draft choices

#### Scenario: Expand and return
- **WHEN** the rider hides the overlay, restores it, expands the map and returns
- **THEN** the route identity, queue position, selected edits and inspected point remain consistent and no remote action occurs

### Requirement: Interactive review
Review SHALL show current and proposed values with supporting reasons for titles, descriptions and stops. Riders SHALL be able to select tours and fields, inspect stop changes on the route, choose an eligible title alternative, and skip or apply the selection. Preview alone MUST NOT change Komoot, commit accepted decisions, mark fields as managed or erase undo protections.

#### Scenario: Inspect a single suggestion
- **WHEN** route details offer a proposed title, description or stop
- **THEN** Keep current writes nothing and the named Apply action authorizes just that field on that route, subject to the same checks as Review

#### Scenario: Compare titles
- **WHEN** the rider opens Compare titles, inspects the alternatives and reasons and chooses Apply title only
- **THEN** only the chosen valid title is submitted even if other fields were checked in Review, and cancellation returns to the unchanged draft

#### Scenario: Change the edit count
- **WHEN** a rider checks or unchecks proposed edits
- **THEN** Apply shows the exact selected edit count, is disabled at zero and reports verified fields and a History link after a successful save

#### Scenario: Apply a subset
- **WHEN** the rider selects a title and skips a description and stops
- **THEN** only the selected title can be written, the other values and their ownership remain intact and the result identifies the verified field

#### Scenario: Ambiguous dependencies
- **WHEN** a title choice collides with an unselected tour or a proposed description relies on a deselected stop
- **THEN** the app explains the dependency and requires a valid selection or refreshed preview without silently adding changes

#### Scenario: Rename dependencies and cycles
- **WHEN** a selected title is still held by another route
- **THEN** a verified rename can free it only if the other change is independently authorized, succeeds first and uniqueness is rechecked against all retained routes before the dependent save
- **AND** cycles, unavailable predecessors and dependent renames are withheld with reasons and neither Review nor Full Auto introduces temporary titles or transient collisions

#### Scenario: Leaving review
- **WHEN** a rider cancels review or switches to Full Auto
- **THEN** the review itself submits nothing and switching modes alone starts no work
- **AND** before starting Full Auto the app makes clear that review selections and skips apply only to that preview

### Requirement: Full Auto
After setup Full Auto SHALL run in one action for every active owned planned route, including private and friends-only routes, independent of filters, map visibility and review choices. It SHALL apply only eligible enabled categories without per-tour prompts, respect Review protections and check automatic deletion separately. A missing required AI key SHALL block new writes when naming needs it.

#### Scenario: Check scope before starting
- **WHEN** the rider opens Full Auto from a filtered collection
- **THEN** the screen identifies the account, active total, private count, archived count skipped, last sync, enabled categories, daily schedule, pending exact pairs and deletion permission
- **AND** it offers automation settings, pair comparison and a policy explanation and warns about immediate writes and potential AI charges before starting

#### Scenario: Disabled categories
- **WHEN** automatic titles are off and descriptions and stops are on
- **THEN** Full Auto and the scheduled worker preserve all titles, limit work to enabled categories and do not request analysis solely for disabled fields
- **AND** eligible changes can still be explicitly requested through Review

#### Scenario: Mixed automatic categories
- **WHEN** a rider saves any subset of titles, descriptions and stops and opens Full Auto
- **THEN** the launch view, run and scheduled worker use the exact saved subset, including when daily sync or deletion authorization changes independently
- **AND** before launch the rider sees that Library filters, checked routes and skipped suggestions do not restrict the active inventory

#### Scenario: Default unattended behavior
- **WHEN** Full Auto finds safe edits and an exact duplicate with automatic deletion off
- **THEN** it applies and verifies eligible reversible edits, retains both copies in planning and reports the duplicate for review without waiting for input

#### Scenario: Separate consent and visible count
- **WHEN** automatic deletion is enabled before any foreground run
- **THEN** the launch view identifies the account and exact pair count, lists the affected pairs for inspection and names the permanent removal count on the action whenever nonzero
- **AND** the run is limited to the displayed candidate and keeper identities, including an empty set, so a newly discovered or substituted pair waits even when the count is unchanged

#### Scenario: All reversible categories off
- **WHEN** a rider starts or schedules Full Auto with every edit category disabled
- **THEN** inventory and exact-copy checks still run without paid edit analysis and no reversible field is written
- **AND** a separately authorized removal is still possible, is explicitly disclosed and is counted independently

#### Scenario: Re-enable a category
- **WHEN** a descriptions-only check is followed by enabling stops
- **THEN** skipped or disabled stops are still due on their own schedule, with independent freshness and retry state, and the intentional joint pause after a restore remains in effect

#### Scenario: No changes due
- **WHEN** the library and policies are unchanged, checks are current and no duplicate proof, retention or recovery work is due
- **THEN** a repeat run requires no individual tour downloads, AI or map calls, Komoot writes or changes to the maintenance databases

### Requirement: Rider-controlled names
The app SHALL treat a nonempty name first seen on Komoot as rider-owned. It SHALL allow eligible alternatives for explicit review but MUST NOT overwrite such a name unattended. Full Auto SHALL limit automatic naming to empty names and eligible titles previously saved and verified by this desktop app. A later manual Komoot rename or title restoration SHALL protect that name in both modes until track or sport changes.

#### Scenario: Manual edit after a verified title
- **WHEN** Komoot reports a revised title different from the last name verified by Routesmith on the same route
- **THEN** analysis and both run modes retain it and explain the protection without reasserting an earlier name
- **AND** changed geometry or sport triggers fresh assessment without treating an unowned title as app-generated

#### Scenario: Keep current
- **WHEN** a rider chooses Keep current on an eligible alternative
- **THEN** the app skips this proposal only, makes no remote change and does not silently create ownership or a durable automation exemption

### Requirement: Grounded changes
The system SHALL preserve validated, distinctive titles up to 50 characters, grounded descriptions up to 250 characters and verified stops on unique interior track samples. It MUST honor manual descriptions, manual stop edits, restored fields, route warnings and missing evidence. It MUST NOT publish community Highlights.

#### Scenario: Existing rider contributions
- **WHEN** a rider has edited a stop and supplied a description
- **THEN** both modes preserve those contributions and disclose why the affected fields are excluded

#### Scenario: Link a verified existing Highlight
- **WHEN** a route has a suitable same-sport point Highlight from the library or a bounded nearby search
- **THEN** only an independently verified, unambiguous single visit can add the reference at an original sample, preserving existing links and making the addition reversible
- **AND** dense, incomplete, unverified or conflicting results are withheld without creating a community item

#### Scenario: Limited evidence
- **WHEN** map coverage is incomplete, a place cannot be verified or the stop timeline is ambiguous
- **THEN** unsupported additions are withheld, existing notes are preserved and safe independent work can proceed

### Requirement: Provider privacy
AI requests MUST exclude credentials, account identifiers, raw tracks, private waypoint labels and existing free-text descriptions. The app SHALL disclose location exposure from names and map cells, keep reverse geocoding off by default, protect non-public routes from public Nominatim queries and retain provider attribution.

#### Scenario: Inspect without spending
- **WHEN** the rider browses, opens a route or views existing suggestions, settings or history
- **THEN** no paid analysis occurs, and requesting new analysis explicitly discloses the destination, possible cost and use of route facts and place names

#### Scenario: Private ride
- **WHEN** a private tour is assessed with public reverse geocoding configured
- **THEN** no route point goes to that public service and only permitted evidence goes to AI

### Requirement: Save and verify
The system SHALL preserve each retained tour's identity, track, elevation, direction, sport, visibility and unrelated metadata. Only reversible stop insertion on plain routed legs and the corresponding undo may change leg boundaries. It MUST recheck the tour before each save, use the narrowest supported update and verify the result. A planner save MUST also match the timeline and an independent GPX export. No operation SHALL request replanning.

#### Scenario: Add and restore a stop
- **WHEN** a verified stop is added at an unambiguous original interior sample on a plain routed leg
- **THEN** only that leg splits at the sample and undo rejoins the exact original leg if still safe
- **AND** ambiguous samples, unsupported legs and later conflicting edits prevent the operation

#### Scenario: Incomplete planner evidence
- **WHEN** there is a pending provider route update, an unsupported reference, incomplete coordinates or an unmatched timeline visit
- **THEN** the app MUST refuse a planner replacement and never attempt a replan
- **AND** a separately approved text-only request must send only selected text fields, on the same ID, with fresh route checks and independent readback

#### Scenario: Metadata changes during track verification
- **WHEN** the planner or an annotation changes while the independent GPX is being downloaded, even under the same revision
- **THEN** the app MUST compare complete tour details before and after the GPX download and block the save on disagreement
- **AND** a text-only edit must still verify unselected route metadata, even if the planner cannot be decoded. A refreshed navigation URL alone does not establish a route change.

#### Scenario: A planner save would lose timing or route annotations
- **WHEN** a time cannot survive the provider's millisecond conversion exactly, or a surface, way type or direction refers to an invalid sample
- **THEN** the app must refuse the planner replacement before dispatch. A separately selected text edit remains subject to its own checks.

#### Scenario: Unexpected route change
- **WHEN** a planner save returns altered geometry or its result cannot be established
- **THEN** the app records an unresolved action, stops further writes and reports the affected tour without an automatic retry

#### Scenario: Rejected change
- **WHEN** an edit is rejected and independent readback proves the original tour unchanged
- **THEN** the app records a failed change and may continue only with independent edits

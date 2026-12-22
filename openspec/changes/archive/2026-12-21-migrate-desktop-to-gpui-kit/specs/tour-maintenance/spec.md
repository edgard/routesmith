# Spec Delta

## MODIFIED Requirements

### Requirement: Connected maintenance and isolated Preview
The standard desktop and worker SHALL support the applicable Komoot operations on each platform without build approval flags. Opening the app, connecting and refreshing MUST NOT initiate maintenance. Preview MUST use only a disposable account and a simulated provider.

#### Scenario: A rider uses a standard installation
- **WHEN** the rider authorizes an eligible action on the connected account and the required evidence checks pass
- **THEN** the app can save a title, description or supported stop, restore eligible fields or remove a confirmed older exact duplicate
- **AND** Update can apply only selected categories and routes. Only daily sync may use a separate automatic removal grant

#### Scenario: A rider practices in Preview
- **WHEN** the rider edits, restores or removes a sample route
- **THEN** only the simulated provider changes and no Komoot request, credential lookup or real schedule is created

### Requirement: Analyze without applying
From Library the rider SHALL be able to request new suggestions for selected routes and fields using Review before applying. The app MUST disclose scope, provider, data shared and possible cost before analysis. It SHALL show read progress and allow cancellation. Analysis MUST NOT change Komoot, commit accepted decisions, authorize deletion or clear protections.

#### Scenario: First analysis
- **WHEN** a rider selects active routes and opens Update
- **THEN** the app identifies the account, selected count, approval choice and service destinations before requesting analysis
- **AND** canceling before analysis spends nothing and starts no work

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

#### Scenario: Review selected suggestions
- **WHEN** Update opens Review with cached suggestions for other routes or fields
- **THEN** the queue and available fields stay within this request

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
- **AND** cycles, unavailable predecessors and dependent renames are withheld with reasons and neither Review nor automatic Update introduces temporary titles or transient collisions

#### Scenario: Leaving review
- **WHEN** a rider cancels review or switches to automatic Update
- **THEN** the review itself submits nothing and switching modes alone starts no work
- **AND** before starting automatic Update the app makes clear that review selections and skips apply only to that preview

### Requirement: Rider-controlled names
The app SHALL treat a nonempty name first seen on Komoot as rider-owned. It SHALL allow eligible alternatives for explicit review but MUST NOT overwrite such a name unattended. automatic Update SHALL limit automatic naming to empty names and eligible titles previously saved and verified by this desktop app. A later manual Komoot rename or title restoration SHALL protect that name in both modes until track or sport changes.

#### Scenario: Manual edit after a verified title
- **WHEN** Komoot reports a revised title different from the last name verified by Routesmith on the same route
- **THEN** analysis and both run modes retain it and explain the protection without reasserting an earlier name
- **AND** changed geometry or sport triggers fresh assessment without treating an unowned title as app-generated

#### Scenario: Keep current
- **WHEN** a rider chooses Keep current on an eligible alternative
- **THEN** the app skips this proposal only, makes no remote change and does not silently create ownership or a durable automation exemption

## ADDED Requirements

### Requirement: Automatic Update
The rider SHALL be able to apply eligible changes automatically to exactly the selected routes and categories without per-tour prompts. Protected fields MUST remain protected. The service MUST use the complete owned library for uniqueness, integrity and duplicate checks, while limiting analysis requests, paid work and writes to the selected scope. A missing required key SHALL block writes that require it.

#### Scenario: Check scope before starting
- **WHEN** the rider opens Update from a filtered collection
- **THEN** the dialog identifies the account, selection count, enabled categories and approval mode
- **AND** it discloses relevant providers, possible charges, protections and immediate writes before confirmation

#### Scenario: Disabled categories
- **WHEN** automatic titles are off and descriptions and stops are on
- **THEN** automatic Update and the scheduled worker preserve all titles, limit work to enabled categories and do not request analysis solely for disabled fields
- **AND** eligible changes can still be explicitly requested through Review

#### Scenario: Mixed automatic categories
- **WHEN** a rider saves any subset of titles, descriptions and stops and opens Update
- **THEN** the dialog starts with the saved categories and approval preference. Temporary overrides affect this run only
- **AND** the opt-in worker keeps the saved categories and works on all active routes

#### Scenario: Default unattended behavior
- **WHEN** automatic Update finds safe edits and an exact duplicate with automatic deletion off
- **THEN** it applies and verifies eligible reversible edits, retains both copies in planning and reports the duplicate for review without waiting for input

#### Scenario: Separate consent and visible count
- **WHEN** automatic deletion is enabled before any foreground run
- **THEN** neither foreground approval mode may delete a route, even with both members selected
- **AND** permanent removal requires a separate duplicate decision or a separately authorized scheduled run

#### Scenario: All reversible categories off
- **WHEN** a rider runs Update or schedules daily sync with every edit category disabled
- **THEN** inventory and exact-copy checks still run without paid edit analysis and no reversible field is written
- **AND** only a separately authorized scheduled removal is still possible, is explicitly disclosed and is counted independently

#### Scenario: Re-enable a category
- **WHEN** a descriptions-only check is followed by enabling stops
- **THEN** skipped or disabled stops are still due on their own schedule, with independent freshness and retry state, and the intentional joint pause after a restore remains in effect

#### Scenario: No changes due
- **WHEN** the library and policies are unchanged, checks are current and no duplicate proof, retention or recovery work is due
- **THEN** a repeat run requires no individual tour downloads, AI or map calls, Komoot writes or changes to the maintenance databases

## REMOVED Requirements

### Requirement: Full Auto
**Reason**: The unified Update workflow replaces this entry point.
**Migration**: Use Automatic Update with the existing account and saved data.

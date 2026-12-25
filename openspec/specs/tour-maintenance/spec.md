# tour-maintenance Specification

## Purpose

Let riders choose individual changes or automate the same maintenance safely across the active routes in a Komoot library.

## Requirements

### Requirement: Connected maintenance and isolated Preview
The standard desktop and worker SHALL support the applicable Komoot operations on each platform without build approval flags. Opening the app, connecting and refreshing MUST NOT initiate maintenance. Preview MUST use only a disposable account and a simulated provider.

#### Scenario: A rider uses a standard installation
- **WHEN** the rider authorizes an eligible action on the connected account and the required evidence checks pass
- **THEN** the app can save a title, description or supported stop, restore eligible fields or remove a confirmed older exact duplicate
- **AND** Update can apply only selected categories and routes. Only daily sync may use a separate automatic removal grant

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
From Library the rider SHALL be able to request new suggestions for explicitly scoped active routes and fields using Review before applying. The app MUST disclose scope, provider, data shared and possible cost before analysis. It SHALL show read progress and allow cancellation. Analysis MUST NOT change Komoot, commit accepted decisions, authorize deletion or clear protections.

#### Scenario: First analysis
- **WHEN** a rider selects active routes and opens Update
- **THEN** the app identifies the account, selected count, approval choice and service destinations before requesting analysis
- **AND** canceling before analysis spends nothing and starts no work

#### Scenario: Results are ready
- **WHEN** analysis finishes
- **THEN** the summary distinguishes routes checked, suggestions, protected decisions, pending pairs and deferred work, counts each queued ID once, reports AI usage and shows an actionable review directly when available, with a way back to Library
- **AND** a complete check with nothing to inspect says so without an empty Save action or mandatory dismissal

#### Scenario: Cancel, fail or refresh
- **WHEN** analysis is canceled in progress, a provider fails or the source changes
- **THEN** new requests stop on cancellation, the app reports known usage and incomplete coverage, offers retry and never enables an incomplete or stale proposal for Save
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
- **THEN** eligible fields start checked on first presentation except replacements of existing rider-owned titles, protected fields cannot be selected and subsequent visits preserve this route's draft while the proposal remains valid
- **AND** the picker highlights the current route, preserves queue order and never treats navigation as approval

#### Scenario: Continue after a verified save
- **WHEN** a single-field save succeeds
- **THEN** repeat submission is unavailable, Library details focus Done and the queue focuses Next or Finish unless the rider explicitly chose Save & next
- **AND** a full comparison result offers the next eligible route, History and Library, updates remaining work and skips completed or invalid entries without reassigning draft choices

#### Scenario: Revisit a partially saved proposal
- **WHEN** a rider applies only a title, then returns from the picker or reopens the route after verification
- **THEN** the saved field is identified as verified with a link to that run and cannot be sent again from the old proposal
- **AND** remaining suggestions are checked against the new revision, dependencies and current inventory before restoring unchanged draft choices, with no automatic submission
- **AND** changed proposals require fresh approval, unresolved evidence blocks submission and a completed entry offers only its result and remaining navigation

#### Scenario: Finish the queue
- **WHEN** the final entry is an exact copy
- **THEN** the rider can compare the pair or keep both for now and finish without deletion
- **AND** a queue with nothing left to inspect shows completion in place and a way back to Library without an acknowledgement dialog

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
Review SHALL show current and proposed values with supporting reasons for titles, descriptions and stops. Riders SHALL be able to select tours and fields, inspect stop changes on the route, choose an eligible title alternative, and skip or save the selection. Preview alone MUST NOT change Komoot, commit accepted decisions, mark fields as managed or erase undo protections.

#### Scenario: Inspect a single suggestion
- **WHEN** route details offer a proposed title, description or stop
- **THEN** Keep current writes nothing and the named Save action authorizes just that field on that route, subject to the same checks as Review

#### Scenario: Compare titles
- **WHEN** the rider inspects title alternatives and reasons inline and chooses Save title only
- **THEN** only the chosen valid title is submitted even if other fields were checked in Review, and cancellation returns to the unchanged draft

#### Scenario: Change the edit count
- **WHEN** a rider checks or unchecks proposed edits
- **THEN** the Save control displays the exact selected ready edit count alongside the action, is disabled at zero and reports verified fields and a History link after a successful save

#### Scenario: Apply a subset
- **WHEN** a rider selects a title and skips a description and stops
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

### Requirement: Informed Update with contextual setup
Update SHALL default to Review before applying for new accounts, honor saved automatic choices, and expose relevant provider readiness and consequences before submission. Changing setup, scope or approval alone MUST NOT initiate analysis, enable unattended work or approve edits.

#### Scenario: Titles require a missing credential
- **WHEN** titles are requested and the app knows the configured AI destination lacks a usable key
- **THEN** Update offers setup or an explicit one-run exclusion of titles before starting, without prompting for unrelated services or silently changing defaults
- **AND** returning from setup rechecks scope and disclosures and requires confirmation; disabling the last category clearly switches to checks only with no AI requests or edits

#### Scenario: Automatic maintenance remains distinct
- **WHEN** the rider explicitly confirms automatic Update with eligible categories
- **THEN** the app applies only eligible changes in the displayed scope without per-route prompts or manual batch choices; manual skips do not silently become automation rules
- **AND** protected fields remain protected, foreground deletion is impossible and existing daily scope and consent stay independent

### Requirement: Consolidated review decisions
Review-first results SHALL open a single list of in-scope proposals with category, route and individual field controls. Every proposed difference and reason MUST be inspectable before approval. The list SHALL show the distinct routes and field count that would be saved, separately from protected, deferred and duplicate-only items.

#### Scenario: Scan before inspecting
- **WHEN** review-first analysis produces suggestions and exceptions
- **THEN** the initial view shows checked and ready counts, category totals with controls, compact collapsed route rows with change counts, and separate links with counts for attention items and duplicate pairs
- **AND** expanding a row reveals its differences and reasons; maps, profiles and alternative titles are available on demand, not repeated in every row
- **AND** neither an empty result nor an exceptions-only result presents an enabled save action

#### Scenario: Approve with exceptions
- **WHEN** 32 routes each offer an eligible managed title and empty-description improvement, the rider excludes descriptions and then one whole route
- **THEN** the approval shows 31 edits on 31 routes, including offscreen choices; no descriptions or excluded route can be written
- **AND** restoring the description category restores prior choices only on included routes; zero selected edits disables Save

#### Scenario: Resolve mixed choices predictably
- **WHEN** a rider activates a checked category
- **THEN** it turns off without erasing individual choices; re-enabling a disabled category restores those choices only on included routes
- **AND** activating a mixed category explicitly selects all eligible fields of that category on included routes, including individually unchecked ordinary fields, but never creates a personal title opt-in
- **AND** a category with no chosen fields after individual edits and no saved choices to restore selects its eligible defaults on activation; a category with no eligible fields is disabled

#### Scenario: Mixed checkbox with personal originals
- **WHEN** all ordinary eligible titles are checked but an original personal title remains unchecked
- **THEN** the category control reflects only bulk-toggleable titles, indicates any individually chosen originals separately and cannot be stuck in a mixed state because of an opt-in-only field
- **AND** a personal-only route exposes its individual title choice rather than a row toggle that could bypass opt-in; when a category has only opt-in fields, those choices remain reachable independently of its unavailable bulk toggle

#### Scenario: Exclude, restore or clear rows
- **WHEN** a rider unchecks a route or skips it
- **THEN** its fields leave the batch, category operations cannot reinclude it, and deliberately restoring it recovers only its still-valid choices under the current category masks
- **AND** a mixed route activation includes all its eligible ordinary fields under enabled categories, without opting in a personal name; a fully unchecked included route does the same, while Skip remains available to exclude it directly
- **AND** Select all explicitly restores all routes and categories and selects eligible ordinary fields, preserving only existing valid individual personal opt-ins; Clear all clears all choices including personal opt-ins and saved mask choices, never protections
- **AND** scope-wide controls include offscreen rows, row and field controls affect only their named targets, and all report exact effective counts without a remote action

#### Scenario: Inspect without changing approval
- **WHEN** the rider expands a route, inspects its map, selects an alternate title inline, unchecks a stop and returns to the list
- **THEN** both views show the same choices, totals and ordered identities; no navigation or draft change issues writes or paid requests
- **AND** leaving Review without approval saves nothing and no draft carries authority across sessions or accounts

#### Scenario: Approve an independent subset
- **WHEN** one title conflict blocks one of 500 routes and the other 499 have independent eligible edits
- **THEN** Review shows 499 ready routes and the blocked route with a direct link to its reason; the conflict does not disable approval of the 499
- **AND** the named action applies only the displayed ready fields and counts, never blocked edits, unapproved dependencies or duplicate removals; changing eligibility invalidates the old decision

#### Scenario: One approval for the displayed batch
- **WHEN** the account, scope, selected field values and counts are current and the rider activates Save N edits to Komoot with the distinct route count visible alongside and included in the accessible name
- **THEN** one approval covers exactly those route IDs, fields and chosen values regardless of list size, with no mandatory individual visits, second equivalent confirmation or per-route success prompts
- **AND** opening the screen, holding a key, double activation or replaying an old approval cannot issue extra work; protected, expired and deletion rows never enter the selected batch

#### Scenario: Invalid dependency or stale proposal
- **WHEN** a rename collision, dependency on an excluded stop, expired field, changed account, policy, route or evidence invalidates the displayed plan before submission
- **THEN** no stale plan is dispatched, the affected choices and reasons are identified, unaffected valid drafts remain for the same account and a fresh approval is required
- **AND** the service never adds fields, substitutes routes or makes temporary renames to satisfy a dependency

### Requirement: Personal title inclusion
Review SHALL distinguish personal originals from managed names and protected fields before choosing defaults. Only eligible empty or Routesmith-managed titles, eligible empty descriptions and eligible stop additions SHALL start selected. A replacement for a nonempty rider-owned original MUST require an explicit choice on that route's title. Protected fields MUST remain unavailable.

#### Scenario: Accept a large batch without personal renames
- **WHEN** review contains an empty title, a managed title, a personal original, a manually changed title and a restored title, with otherwise eligible suggestions
- **THEN** only the empty and managed titles start checked; selecting a route, category or all eligible edits never opts in a personal original
- **AND** the personal original remains inspectable with the proposed value and an individual opt-in, while manually changed and restored titles remain locked while protected

#### Scenario: Revalidate personal title intent
- **WHEN** a rider selects an exact replacement and the original, alternative, ownership, account or evidence changes
- **THEN** the old choice cannot authorize the new replacement; unknown ownership never enables a default rename and no manual opt-in authorizes automatic renaming

### Requirement: Efficient keyboard review
Review SHALL support direct keyboard navigation without tabbing through every field or triggering a write by navigation. Shortcuts MUST be scoped to the focused review surface and respect text editing, composition, map controls, dialogs and platform conventions.

#### Scenario: Navigate and approve deliberately
- **WHEN** focus is on a review list row
- **THEN** Up and Down move between rows, Space toggles the focused row or field, Enter expands or inspects and Escape returns one level without applying
- **AND** Left and Right navigate routes in detailed review outside interactive subcontrols, preserving draft choices
- **AND** Cmd+Enter on macOS or Ctrl+Enter elsewhere invokes only the visible enabled primary review save for that exact scope, never deletion, restore or an unseen batch; repeat events cannot save the next route

#### Scenario: A shortcut spans two scopes
- **WHEN** a key is held or a key sequence begins while opening or closing a detail view, changing a draft, switching to a new route or replacing the current plan
- **THEN** the old input cannot approve the next scope even if the new save becomes enabled before key release; a fresh deliberate activation in the current scope is required
- **AND** unmodified Enter never implicitly saves from Review, a pending shortcut is discarded rather than queued, and no review shortcut can activate a destructive or permission decision

### Requirement: Large review responsiveness
The offline review SHALL meet local presentation budgets on the native reference Mac using correct results. Remote latency and background plan readiness MUST be measured separately, never counted as completed work or used to enable stale approval.

#### Scenario: Measure local interaction at scale
- **WHEN** exercising release fixtures at 1440 × 940 and 100% text with 1,000 and 10,000 reviewable routes
- **THEN** median per-trial p95 input-to-correct-frame latency is at most 50 ms for a field, 100 ms for a category and 100 ms for detailed route navigation; opening the correct list takes at most 250 ms at 1,000 and 500 ms at 10,000 by the same statistic
- **AND** each workload uses three trials with two warmups and 30 measured inputs each at one recorded display rate, with fewer than 80 live list rows and continuous scroll p95 intervals at most 25 ms
- **AND** missing or incorrect frames fail qualification, and the approval action stays unavailable until the matching plan is ready

#### Scenario: Final draft to usable Save
- **WHEN** the last local change in a burst leaves a valid nonempty selection in an offline release fixture
- **THEN** input to the first presented frame with the exact current plan enabled, including debounce and preparation, meets the same median p95 protocol with initial limits of 500 ms at 1,000 routes and 2,000 ms at 10,000
- **AND** choices respond immediately within their separate display budgets, obsolete plans become unusable at once, and preparation neither flashes on every toggle nor blocks navigation
- **AND** a disabled Save explains pending validation, missing choices or the actionable blocker; preparation failure leaves the draft intact with a way to retry preparation without authorizing any writes

### Requirement: Single-route save and advance
Detailed Review SHALL let the rider authorize only the fully displayed selected changes for the current route and advance after verification with one deliberate action. Skip MUST exclude that route from batch approval without changing Komoot; ordinary navigation MUST preserve the draft instead.

#### Scenario: Save one route in a larger batch
- **WHEN** the rider chooses Save & next for two displayed fields while other routes also have selected changes, or Save changes on the final route
- **THEN** only those two fields on that route are authorized, verification precedes advancement, and the next route, if any, receives focus while still in the same detail context with no success dialog or automatic submission
- **AND** the verified result and History link remain available, completed fields leave the batch and the last route ends in context; leaving detail while saving never forces navigation back or advances a different route

#### Scenario: Save cannot be verified
- **WHEN** an individual save is blocked, fails or has an uncertain outcome
- **THEN** the rider stays at that decision with an explanation and safe next action, without advancing or repeating a request

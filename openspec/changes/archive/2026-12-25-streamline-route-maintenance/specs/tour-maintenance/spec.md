## MODIFIED Requirements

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

## ADDED Requirements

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

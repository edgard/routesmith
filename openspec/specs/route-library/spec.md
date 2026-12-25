# route-library Specification

## Purpose

Help riders find, compare, organize and export their planned Komoot routes while keeping personal collections on this device.

## Requirements

### Requirement: Account library and collections
Library SHALL show only the connected account's owned planned routes, including private and friends-only routes. All routes SHALL contain active routes. Favorites, ordinary folders, tags and built-in smart folders SHALL count active members. Archive SHALL contain locally archived routes. Each collection SHALL show its own membership count independently of temporary searches.

#### Scenario: Open a collection
- **WHEN** a rider opens a folder, a route's tag or Favorites from any section
- **THEN** Library identifies the collection and shows its members with a matching count, total distance and total ascent in the chosen units
- **AND** the previous collection's temporary filters and selection cannot affect actions in this one

#### Scenario: Refresh with the same route ID
- **WHEN** Komoot changes a route's title, track or other metadata without changing its ID
- **THEN** the library refreshes the route facts and affected smart folders while preserving that account's folder, tags, favorite and archive state

#### Scenario: Refresh from Komoot
- **WHEN** a connected rider chooses Refresh from any collection or has just signed in
- **THEN** the app reads the complete owned planned inventory without AI, maintenance, recovery writes or changes to local membership for retained IDs
- **AND** the app reports progress, last successful refresh and new or changed route facts, preserves valid context and invalidates outdated suggestions

#### Scenario: Dismiss a refresh result
- **WHEN** the rider dismisses a verified empty or unavailable refresh result
- **THEN** the underlying Library keeps the corresponding empty or stale presentation until a successful refresh, with retry, accurate counts and unavailable actions disabled
- **AND** same-account reconnection retains local organization and history and does not create a fresh account

#### Scenario: First refresh is empty
- **WHEN** discovery verifies that there are no owned planned routes
- **THEN** the library explains where to save a route in Komoot, offers Refresh and disables actions requiring a route

#### Scenario: Offline, incomplete or empty
- **WHEN** a refresh fails, returns an incomplete inventory or lacks details
- **THEN** the app distinguishes stale or unavailable data from a verified empty library, shows freshness and retry, and keeps local organization intact
- **AND** missing evidence never implies a confirmed removal or a zero distance, partial results do not replace the last complete inventory and remote writes stay unavailable until successful revalidation

### Requirement: Search, filters and order
Riders SHALL be able to combine case- and accent-insensitive search over names, places, folders and tags with sport, distance, ascent, Near home and review status filters in the current collection. Results SHALL support a stable default order, name order, shortest or longest first and most or least ascent first. Counts and totals SHALL follow the matching set.

#### Scenario: Find a route without accents
- **WHEN** the rider uses / outside a text field, enters "Niepolomice" and narrows results to gravel routes under 50 km
- **THEN** matching Niepołomice routes appear in the chosen order and a route exactly 50 km long does not qualify

#### Scenario: Filter by review status
- **WHEN** the rider filters by Suggestions, Protected title, Exact copy or Not analyzed
- **THEN** the results reflect current proposals, protected names, either member of a reviewable pair or absence of a current analysis respectively
- **AND** these conditions can overlap, expired evidence cannot count as a suggestion and filtering never triggers analysis

#### Scenario: No matches in Archive
- **WHEN** nothing matches a search in Archive
- **THEN** the rider can reset the search and filters within Archive or explicitly choose Show all routes to return to the active library
- **AND** dismissing a dialog with Escape takes precedence over resetting filters or clearing selection

### Requirement: Dynamic smart folders
The library SHALL provide Near home and No folder and let riders save the current collection, query and filters as a named smart folder. It MUST NOT show Gravel under 50 km as a built-in shortcut. Existing saved searches based on that scope SHALL keep working. Membership SHALL follow the saved criteria and current route data. Near home SHALL find tracks passing within the configured radius of the home area, including routes starting outside it.

#### Scenario: Preserve retired gravel scopes
- **WHEN** a rider opens a library or restores a backup containing a saved search based on the retired gravel shortcut
- **THEN** the search still applies its criteria to active gravel routes strictly under 50 km without widening to All routes or adding a built-in sidebar entry
- **AND** riders can still create equivalent smart folders using sport and distance filters

#### Scenario: Save a scoped search
- **WHEN** the rider creates a smart folder from a search in a tag, folder or Archive and later changes the live search
- **THEN** the saved folder retains its original scope and criteria and recomputes membership as routes change
- **AND** a folder based on Archive offers Restore and never admits active routes

#### Scenario: Change units or home area
- **WHEN** the rider switches units and then changes the saved home area or radius
- **THEN** physical distance and ascent cutoffs retain their meaning and Near home membership follows the new area
- **AND** missing home or track evidence is explained instead of inferring a match

### Requirement: Local organization
Riders SHALL be able to create folders and tags, toggle a favorite, move routes to one folder or No folder and assign multiple tags. Organization SHALL be local to the account and device. Library changes SHALL update counts, route details, views and saved results together without renaming a route, contacting AI or writing to Komoot.

#### Scenario: Create from the sidebar
- **WHEN** the rider enters a blank name or one that duplicates an existing collection after normalization for a folder, tag or smart folder
- **THEN** creation stays open with a correction message and cancellation creates nothing

#### Scenario: Move and tag
- **WHEN** the rider moves routes to another folder and adds a tag twice
- **THEN** each route belongs to the new folder, keeps all its other tags and favorite state and lists the new tag only once
- **AND** moving a route to No folder returns it to that smart folder

#### Scenario: Remove a tag
- **WHEN** the rider removes a tag from one or several selected routes
- **THEN** the app removes only the named assignment where present and updates details, counts and matching results without affecting other tags

### Requirement: Manage local collections
Organize SHALL allow renaming and deleting user folders, tags and smart folders, and editing smart folder criteria. Built-in collections SHALL be protected. The app MUST show the effect and require confirmation before deleting a collection. No collection operation SHALL delete a route, erase its history or change Komoot.

#### Scenario: Rename or edit
- **WHEN** the rider saves a distinct, nonempty name or changes a smart folder's search and filters
- **THEN** references continue to resolve, the saved base collection stays in effect and membership and counts update immediately
- **AND** cancellation preserves the original definition and name

#### Scenario: Delete a collection
- **WHEN** a rider confirms removal of a folder, tag or smart folder
- **THEN** affected routes become unfiled, lose only that tag or retain all assignments respectively, including membership held for archived routes
- **AND** a deleted current view returns to its active or archived root

#### Scenario: Referenced collection
- **WHEN** a smart folder still references the collection being removed
- **THEN** deletion is blocked with the dependent names and guidance to revise or remove them first, and no search silently widens

### Requirement: Organization backup
Library & data SHALL support a user-directed backup and confirmed replacement of this app's local organization for the same Komoot account. It SHALL include folder and tag definitions, favorites, archive membership and saved smart queries. It MUST exclude secrets, home location, routes, GPX, downloads, history, field ownership, schedules and permission grants.

#### Scenario: Preview and replace
- **WHEN** a rider selects a valid backup for the connected account
- **THEN** the preview names the account, counts the collections and matching routes, identifies skipped missing IDs and warns that local organization will be replaced, including Archive exclusions
- **AND** after explicit confirmation the app atomically replaces only organization, preserves other state, invalidates affected plans and displays the actual counts without a remote write

#### Scenario: Account for changes since backup
- **WHEN** a backup changes Archive membership or omits routes now in this library
- **THEN** the preview shows entries to and exits from Archive, the affected route names and IDs, resulting active and excluded counts and the effect on future scheduled edits and authorized removals even when the totals do not change
- **AND** current routes absent from the file keep their favorite and Archive status and retain only folder and tag assignments whose stable IDs still exist after replacement

#### Scenario: Reject an unsafe replacement
- **WHEN** a file is malformed, unsupported, cyclic, for a different account, or the inventory is incomplete or changes during preview
- **THEN** the app blocks replacement with an actionable explanation
- **AND** cancellation or failure leaves all previous organization intact

### Requirement: Consistent views and route details
List, Grid and Map SHALL share the same collection, search, filters, order and explicit selection by route ID. Rows and cards SHALL identify the route by name, sport, location, trace, profile, distance, ascent, favorite and tag information where available. Opening details SHALL leave selection unchanged and present the route's actual visibility, organization, stops, metadata and review or protection status.

#### Scenario: Follow one route through the views
- **WHEN** the rider switches views, opens route details and returns
- **THEN** each view uses the same route facts, preserves context and distinguishes the selected routes without relying on color
- **AND** the route can lead to its applicable review, duplicate comparison or history, with local restoration guidance for archived routes

#### Scenario: Local changes while inspecting a route
- **WHEN** a rider changes a favorite, folder or tag and reopens the same route
- **THEN** details reflect the new organization and retain the route evidence and all eligible Review, comparison and History actions in the selected units

#### Scenario: Route evidence is unavailable
- **WHEN** a track or elevation series cannot be displayed
- **THEN** the rider can still inspect known details and accessible itinerary information, with missing evidence identified and no invented trace or profile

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

### Requirement: Compare tracks on the map
Map SHALL let riders compare matching routes on geographic data, toggle individual traces, isolate one, show all and find tracks intersecting a dragged area. It SHALL distinguish traces by line treatment and labels, show the displayed count, profiles and distance and ascent differences against an identified reference. Visibility SHALL be independent of bulk selection.

#### Scenario: Open comparison from route details
- **WHEN** the rider follows Compare on map from a route
- **THEN** the map includes that route and the named reference if in scope, shows their differences and restores the original library context on return
- **AND** direct map entry uses the first visible in-scope route as reference unless a specific reference was requested

#### Scenario: Enter from a filtered or sorted route detail
- **WHEN** a rider opens a comparison from a filtered detail or changes the sort order before opening Map
- **THEN** only matching route IDs are available, in query order, and the first visible matching route is the fallback reference when the requested reference is absent
- **AND** Back preserves collection, scroll, sort, filter, selection and units without silently expanding to All routes

#### Scenario: Find routes through an area
- **WHEN** the rider draws a rectangle across a segment whose endpoints lie outside it
- **THEN** that route qualifies, out-of-scope routes stay excluded and the area and matching count are visible
- **AND** manually changing visibility clears the obsolete area hint and Show all or Escape clears an active area within the current scope

#### Scenario: Hide the reference or every track
- **WHEN** the reference is hidden or no matching tracks are visible
- **THEN** the first remaining visible route becomes the named reference or comparisons explain that no reference is available, and actions for a hidden route disappear
- **AND** the rider can restore a track, show all or return to List or Grid with the original matching selection intact and bulk actions available again in List or Grid

#### Scenario: Compare a visible exact copy
- **WHEN** a visible route has a pending pair
- **THEN** the map offers comparison for that specific pair and stops offering it when the pair is resolved
- **AND** Review opens the chosen visible eligible route, independent of the comparison reference or bulk selection

### Requirement: Export selected GPX files
The app SHALL preview one filename per selected route, file count and total distance before an explicit destination choice and export. It MUST preserve the source track's point order, segment boundaries and available elevations, prevent unintended overwrites and report outcomes per file. User exports SHALL remain independent of downloaded data and never supply sync input.

#### Scenario: Confirm an export
- **WHEN** the rider confirms a destination for multiple routes with conflicting or invalid filenames
- **THEN** the app resolves safe distinct filenames in that destination, requires approval for replacement and identifies which files were written without changing Komoot

#### Scenario: Cancel or encounter a missing track
- **WHEN** the rider cancels before export or a selected route lacks a trustworthy track
- **THEN** cancellation writes nothing and a missing track is reported without producing a fabricated or partial GPX for it

#### Scenario: Source mismatch
- **WHEN** a route's download lacks segment boundaries, elevations are partial or detail and GPX revisions or coordinates disagree
- **THEN** segment breaks and known elevations must be verifiable against the same source revision, unknown heights remain missing and the app offers refetch or skips unverifiable files with reasons

#### Scenario: Different elevation profiles
- **WHEN** Komoot supplies the same ordered geographic samples with different planner and GPX heights
- **THEN** the library SHALL preserve each planner height, use the matching GPX sample only where a planner height is absent and leave a height missing when both sources lack one
- **AND** export and mutation verification MUST detect a change or disappearance in either series even under a reused revision, without rounding away discrepancies or relaxing coordinate checks

#### Scenario: An edit document loses a planner elevation
- **WHEN** the planner document and the independently read track disagree about an elevation value, an explicit null or an absent height field
- **THEN** the app SHALL reject the change before dispatch even if a GPX fallback would display the same elevation

### Requirement: Large library usability
Library SHALL remain navigable during refresh and scrolling, filtering, sorting and switching views with thousands of routes. Background work SHALL NOT change a selection by row position or replace newer results with older responses.

#### Scenario: Change filters during refresh
- **WHEN** a rider searches, changes sort, selects all matches and switches views as a 10,000-route account refreshes
- **THEN** the current query wins, totals cover all matches, selection contains only still-matching originally selected IDs and no offscreen row is omitted solely because of rendering limits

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

### Requirement: Export batch filename ownership
Each frozen batch SHALL bind account, snapshot and ordered route IDs to unique preview names. Names equivalent under Unicode canonical normalization and full default case folding MUST share a reservation, even for skipped routes. Each result SHALL identify its route ID, preview name and actual filename or skip reason. Publication MUST NOT overwrite existing files.

#### Scenario: Existing file and skipped namesake
- **WHEN** two routes preview as Ride.gpx and Ride (2).gpx, Ride.gpx already exists and the second route fails verification
- **THEN** the existing file is unchanged, the first route exports under a distinct unreserved name and no Ride (2).gpx is created
- **AND** the report maps the first preview to its actual file and identifies the second preview as skipped with a reason

#### Scenario: Conflict after preview
- **WHEN** a file appears after preview and the next suffix matches another preview name ignoring case
- **THEN** the app preserves the new file, skips the reserved suffix and exports each verified route under its own distinct name or reports its individual failure

#### Scenario: Equivalent filenames and late conflicts
- **WHEN** titles include `Café`, its decomposed spelling, `CAFÉ`, `Straße` and `STRASSE`
- **THEN** preview names are distinct under canonical caseless comparison on every platform and retries respect all five reservations
- **AND** if the destination treats another candidate as occupied, export retries a free unreserved name or reports a skip without overwriting anything

### Requirement: Near home radius accuracy
Near home SHALL use the shortest spherical distance to real track edges, including endpoints, with an inclusive radius. The built-in folder, temporary filters and saved searches MUST agree within their respective scopes.

#### Scenario: Degenerate and ambiguous edges
- **WHEN** an edge has coincident or exactly antipodal endpoints
- **THEN** only the endpoints count; no arbitrary path between antipodes may create a match
- **AND** a non-antipodal edge follows the shorter great-circle arc, including when nearly antipodal

#### Scenario: Inclusive boundary
- **WHEN** the closest point on an edge is exactly the configured radius away on a sphere of radius 6371.0088 km
- **THEN** it qualifies, while an edge one metre farther away does not, regardless of displayed units

#### Scenario: High latitude track
- **WHEN** home is 89.8° N, 0° with a 50 km radius and an active track runs at 89.8° N from 150° E to 151° E
- **THEN** the route qualifies in all three views in metric and imperial display units

#### Scenario: Edge intersection and track gaps
- **WHEN** an edge crosses the radius with both endpoints outside, including across the antimeridian
- **THEN** the route qualifies, but splitting the edge into separate segments with no other nearby track does not qualify

### Requirement: Saved search empty states
The library SHALL distinguish missing home configuration and empty saved results from an empty source collection, including through nested saved searches.

#### Scenario: Inherited home dependency
- **WHEN** a nonempty library has no configured home and an empty saved search depends directly or indirectly on Near home or a saved proximity filter
- **THEN** the library explains the missing home and offers Choose home without changing the saved criteria
- **AND** saving home recomputes membership in the same scope

#### Scenario: Archived routes exist outside the query
- **WHEN** Archive contains routes but an Archive-based smart folder matches none
- **THEN** the library reports no matches for that folder rather than claiming Archive is empty and does not expose maintenance actions

### Requirement: Complete collection removal guidance
Blocked removal SHALL identify every smart folder directly referencing the target and explain how to unblock removal without changing any definitions or assignments.

#### Scenario: Multiple direct references
- **WHEN** two smart folders use a tag as their base and a third uses the first smart folder as its base, and the rider tries to remove the tag
- **THEN** both direct blockers are named together, the third is not presented as a direct blocker and the tag and all assignments remain intact

### Requirement: Cancel discovery at request boundaries
Once Stop is accepted during ordinary Refresh or Update discovery, the app SHALL start no new discovery requests. It MUST discard incomplete discovery without disrupting necessary readback of already-issued mutations.

#### Scenario: Stop during pagination or a track fetch
- **WHEN** a rider stops while an inventory page, detail or GPX request is in flight
- **THEN** the in-flight response can finish but no next page, paired read, retry, second inventory pass, analysis or write starts for that discovery
- **AND** the last complete library remains available and the result is identified as stopped rather than a connectivity failure

#### Scenario: Stop races request handoff
- **WHEN** Stop and a new ordinary read compete for the same account and job
- **THEN** acceptance of Stop and transport handoff have a single order: if Stop wins no request starts, otherwise only the handed-off read may finish
- **AND** queuing or constructing a request does not count as handoff; stopping an old job cannot affect a replacement job
- **AND** an already issued mutation still receives independent verification or a durable unresolved record

### Requirement: Review freshness while idle
An open library SHALL stop counting and offering expired evidence without requiring a storage write or restart. Expiration MUST NOT perform analysis or silently approve replacement work.

#### Scenario: A field expires with the window open
- **WHEN** one field reaches its 30-day boundary while other evidence remains current and the library is idle or resumes from sleep
- **THEN** Review, filters and counts remove that field, preserve unrelated current evidence and invalidate obsolete decisions before use

#### Scenario: Expiry during Review or confirmation
- **WHEN** a selected field expires while its Review draft or confirmation is open
- **THEN** the app removes expired choices, explains the change, invalidates the old approval and requires fresh confirmation before sending any remaining edits
- **AND** unrelated current drafts stay available but cannot inherit prior approval, even when the background expiry check is delayed

### Requirement: Explicit description removal on refresh
A listing that explicitly clears a previously populated description SHALL trigger fresh detail verification before cached text can be reused. Omitted listing data MUST NOT by itself be interpreted as a removal.

#### Scenario: Revision reused with cleared note
- **WHEN** a listing retains its revision and other metadata but changes a nonempty description to an explicit empty string and fresh detail confirms the change
- **THEN** the old note is no longer displayed and dependent suggestions are revalidated before use

#### Scenario: Missing, null or contradictory description
- **WHEN** a listing omits a note, supplies null, or explicitly clears it while detail is unavailable or contradictory
- **THEN** omission alone permits otherwise valid cache reuse; null requires fresh verification and is not proof of removal
- **AND** a verified detail string resolves null, but a contradictory explicit clear or inconclusive verification prevents publication of the incomplete refresh, preserves the last complete library as stale and blocks dependent work until revalidation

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

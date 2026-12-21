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
The library SHALL provide Near home, Gravel under 50 km and No folder and let riders save the current collection, query and filters as a named smart folder. Membership SHALL follow the saved criteria and current route data. Near home SHALL find tracks passing within the configured radius of the home area, including routes starting outside it.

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
The Library SHALL offer the same Update dialog for one or many explicitly selected active routes. Select all SHALL include only current matches. No selection, Archive, focus or map visibility alone MUST authorize a change.

#### Scenario: Freeze a filtered selection
- **WHEN** a rider selects all matching routes and opens Update
- **THEN** the account and count reflect those exact IDs and later arrivals cannot join the run
- **AND** cancellation preserves the selection without starting requests or changes

#### Scenario: Reject changed scope
- **WHEN** the current account, selection or snapshot changes before confirmation or a selected route changes or disappears during discovery
- **THEN** Update stops before paid work or writes and requires a fresh decision

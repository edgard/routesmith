## MODIFIED Requirements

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

## ADDED Requirements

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

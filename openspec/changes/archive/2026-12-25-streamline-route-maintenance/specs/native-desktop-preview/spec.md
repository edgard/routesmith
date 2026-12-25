## MODIFIED Requirements

### Requirement: C. Library and reversible review
The preview SHALL preserve the rider's library context through browsing, comparison, review, verified title editing and restoration in the offline account.

#### Scenario: Switch views and inspect a route
- **WHEN** a rider chooses a smart folder, searches, filters, sorts, selects routes, opens details and switches among List, Grid and Map
- **THEN** all views share ordered matches, folder counts and explicit selection, and returning restores the focused route and scroll position when still present
- **AND** favorites, the comparison reference and visibility on the map can change independently of bulk selection

#### Scenario: Verify the nine-step offline workflow
- **WHEN** the automated workflow completes the following sequence on a fresh fixture
- **THEN** each checkpoint succeeds in order

| Step | Action | Expected result |
| ---: | --- | --- |
| 1 | Open the offline library | 9 active and 2 archived routes |
| 2 | Favorite Lakeside gravel | Its favorite state changes |
| 3 | Refresh | The favorite survives |
| 4 | Analyze the nine active routes and open consolidated Review | 8 unique entries, including River meadows with its personal title unchecked |
| 5 | Inspect route 1000, deselect Description and Stop and explicitly select its proposed title | The individual preview covers only the chosen title of River meadows, not selections on other routes |
| 6 | Activate the displayed single-route save once | Only that title is verified and recorded, with no second confirmation or result dismissal |
| 7 | Open History and preview restore | One field on one route, run and account visible, Cancel initially focused |
| 8 | Confirm restore | The original title is verified |
| 9 | Revisit History and reopen the same disposable library | The restore links to the original run and the favorite survives |

- **AND** IDs, track segments, coordinates, elevations, planner data and unrelated fields survive both operations, allowing revision changes
- **AND** subsequent ordinary analysis leaves the restored title protected until the route changes or an explicit override applies

#### Scenario: Retain a draft through comparison and cancel removal
- **WHEN** a rider edits a partial proposal, navigates the queue, opens the exact pair once, inspects the summary and full differences on the same surface and cancels removal
- **THEN** both copy 994 and keeper 1000 remain, no removal is dispatched, and focus returns to the invoking control
- **AND** the draft survives for the same account, route, revision and proposal and is invalidated when any of those identities change

#### Scenario: Refuse obsolete authority
- **WHEN** a confirmation is cancelled, reused, presented in a reopened session or made stale by a changed account, version or relevant permission
- **THEN** it authorizes zero further writes and the rider must obtain a fresh preview

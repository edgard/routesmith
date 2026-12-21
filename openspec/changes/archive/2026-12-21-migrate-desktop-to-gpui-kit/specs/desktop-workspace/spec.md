# Spec Delta

## ADDED Requirements

### Requirement: Direct native startup
The Apple silicon product SHALL start the connected GPUI Kit desktop directly and ship one independently runnable Rust worker. It MUST NOT require an interface selector, fallback executable, web runtime or developer tools.

#### Scenario: Open a fresh installation
- **WHEN** a rider opens the installed app without a profile
- **THEN** the native Welcome screen offers Komoot sign-in without starting an operation or changing any permission

#### Scenario: Reopen after interruption
- **WHEN** the native process previously exited during an operation
- **THEN** startup reads the current profile and shows outstanding work or a recoverable error without automatic replay, restart or replacement of saved evidence

### Requirement: Desktop profile continuity
The installed app SHALL reuse the desktop account, private profile, credential namespace, writer lock, journal and worker binding in place. Offline Preview MUST remain isolated.

#### Scenario: Reopen a returning profile
- **WHEN** a returning rider changes organization and preferences and reopens the native app
- **THEN** the same account has the latest folders, saved queries, favorites, tags, Archive, preferences, field protections and run history
- **AND** opening alone does not sign in, contact a provider, register a schedule or change permissions
- **AND** uncommitted drafts, selections and confirmation tokens from the previous process convey no authority

#### Scenario: Damaged evidence or unavailable credentials
- **WHEN** the native app finds an unreadable journal for a known account or cannot retrieve a required secret
- **THEN** it preserves the profile, reports the affected operation and blocks dependent writes without silently creating an empty replacement or storing a plaintext credential

#### Scenario: Open during scheduled work
- **WHEN** the worker or another desktop instance holds the writer lock
- **THEN** the native app can inspect consistent state and observe the correct job while conflicting writes report busy
- **AND** explicit Stop targets only that account and job, and withdrawal of automatic deletion permission remains available without waiting for the writer

#### Scenario: Practice while a desktop account exists
- **WHEN** a rider launches Preview, edits sample data and returns to the connected app
- **THEN** the connected profile, credentials, permissions and jobs are unchanged and Preview has issued no external requests

### Requirement: Native release qualification
The replacement SHALL remain internal until all required Apple silicon checks pass, the runtime score is at least 80/100 and release is separately approved. Failed or missing mandatory evidence MUST block release.

#### Scenario: Evaluate a native candidate
- **WHEN** qualification runs on the local Apple silicon Mac
- **THEN** the report identifies the exact native build, results across the six capabilities, profile continuity, interrupted recovery and measured native performance and memory
- **AND** no paired run, build duration or package size contributes to the decision

#### Scenario: Withhold an unqualified release
- **WHEN** any mandatory evidence is missing or fails, or the weighted score is below 80
- **THEN** the native candidate remains unpublished and the report lists the outstanding checks

## MODIFIED Requirements

### Requirement: Accessible operation and results
The app SHALL support keyboard navigation, visible focus, accessible names and status announcements, and readable layouts at enlarged text and reduced window sizes. It SHALL show the active mode, progress, safe stop control, verified outcomes, skipped, pending and failed work, and AI usage with an estimated cost or an explicit unavailable estimate.

#### Scenario: Follow a run
- **WHEN** a foreground or scheduled job is in progress
- **THEN** the rider sees its account, phase, progress against the known total and last confirmed outcome, including verification in progress
- **AND** completed results appear only after verification, distinguish stopped and unresolved work, and offer the corresponding run in History

#### Scenario: Stop during a save
- **WHEN** a rider requests cancellation during an active foreground save
- **THEN** the app offers a safe stop, starts no further writes after cancellation and completes verification or records an unresolved action before reporting the result

#### Scenario: Close the native interface during work
- **WHEN** the rider closes the native window or quits while browsing, searching or performing a foreground save
- **THEN** the window exits without an application prompt, veto or wait for the job
- **AND** exit neither requests Stop nor authorizes, retries or resumes any operation
- **AND** after reopening the native app, History exposes the original run and any outstanding evidence for read-only Check status, with no duplicate dispatch or credit
- **AND** an independently running scheduled job continues under its existing registration

#### Scenario: Limited coverage
- **WHEN** a tour lacks map evidence for both naming and stops
- **THEN** the results count it once among affected tours, identify both deferred items and provide a next action without claiming a complete update

#### Scenario: Keyboard-only operation
- **WHEN** the rider browses, compares edits, dismisses a dialog and opens history using only the keyboard
- **THEN** focus remains visible, returns to the invoking control on dismissal and exposes action names, selected states and results to assistive technology
- **AND** the current workspace and selected Library view are announced, including after a change of view
- **AND** switching between List, Grid and Map keeps focus on the newly selected control, except when returning from comparison to a matching route
- **AND** a change to the matching or selected route count is announced without moving focus

#### Scenario: Hear the final library counts
- **WHEN** a rider selects rides or types a filter in List or Grid
- **THEN** the app announces the matching and selected counts together after removing selections outside the filter
- **AND** the app keeps focus on the active control and announces the result only once across all active presentation layers
- **AND** a pending announcement is cancelled when the rider leaves the library or switches accounts

#### Scenario: Keep decisions reachable at small sizes
- **WHEN** a rider opens Review, History, Update, Settings, map services or a destructive confirmation at 1024 × 720 or 150% text
- **THEN** the account, decision and primary and secondary actions remain accessible, a long dialog scrolls within the available viewport and the focused field stays visible above its action bar
- **AND** a destructive confirmation starts on Cancel, exposes its description and lets the keyboard reach and scroll overflowing details even if they contain no controls
- **AND** Home and End reach the first and last details while the scroll area has focus, without changing how those keys work inside a form control
- **AND** a restore uses the field and route counts in its visible heading and accessible dialog name so the reader announces them before Cancel, keeping the complete run ID, account and field changes available in reading order
- **AND** opening and dismissing navigation or an overlay restores focus and does not change approvals

#### Scenario: Resize or reduce motion
- **WHEN** the rider resizes the window to 1280 × 800 or 1024 × 720, enlarges text to 150% or requests reduced motion
- **THEN** controls and content reflow without losing actions, obscuring labels or distorting traces, and navigation and status are understandable without animation

### Requirement: Library-first navigation
The desktop SHALL use Library as the single entry for Update, with no separate Analyze or Full Auto destination. Its sidebar SHALL provide All routes, Favorites, Archive, smart folders, folders, tags, Duplicates with the pending pair count, History and Settings. Review SHALL be contextual to the library. Navigation alone MUST NOT initiate paid analysis, remote changes or permission changes.

#### Scenario: Jump from another section
- **WHEN** a rider chooses a collection from History or Settings
- **THEN** the app opens that collection with its correct active indicator, matching membership and available actions
- **AND** returning from route details, comparison or Review restores the prior library view, query, order, scroll and remaining valid selection

#### Scenario: Navigate a review queue
- **WHEN** the queue picker replaces collection navigation during Review
- **THEN** the rider can identify the current route, jump within the queue and return to the library without applying a suggestion

### Requirement: Consistent desktop presentation
All screens SHALL use the Routesmith cycling identity, recognizable hairpin mark, common typography, colors, focus indicators, spacing and action hierarchy. Equivalent headers, map panels, footers, dialogs and controls SHALL retain the same alignment, size and behavior at the same window and text scale.

#### Scenario: Compare section covers
- **WHEN** the rider switches between Library List or Grid, History and Settings at 1440 × 940 and default text size
- **THEN** the sidebar is 320 px wide, covers are 168 px high, section headings share the same 44 px type and origin at (360, 60), and action bars use the same bottom 84 px
- **AND** changing schedule, permission or run state keeps the Settings header aligned

#### Scenario: Long names and selected states
- **WHEN** the current collection has a long name or the rider selects a row or card
- **THEN** the header retains its 44 px type at the reference size, truncates only on overflow and exposes the full accessible name
- **AND** a checked box and yellow trace on pine identify selected routes in List and Grid independently of favorite or map visibility

#### Scenario: Compare route maps
- **WHEN** the rider moves between Library Map, Review and Duplicates at the reference size
- **THEN** each map occupies the same 1120 × 412 px viewport with controls inset 24 px and Review's 94 px profile outside the map
- **AND** expansion, resizing and closing preserve proportions, alignment of route and terrain, context and accessible controls

#### Scenario: Act in a dialog
- **WHEN** a confirmation, choice or result dialog is shown
- **THEN** secondary actions are on the left, the primary action is on the right, arrows indicate navigation only and unavailable actions cannot execute
- **AND** dismissal never authorizes a change and focus returns to the invoker or its logical successor

### Requirement: Library and data settings
Settings SHALL include Library & data, Update preferences and Connections. Library & data SHALL offer List, Grid or Map at launch, kilometers and meters or miles and feet, a local home area and radius, downloaded data size, and links to Library and History. Ordinary choices SHALL save immediately without a separate Save or Revert step. Text input SHALL be validated and saved only when the rider accepts the dialog.

#### Scenario: Save display and location preferences
- **WHEN** the rider saves Grid, miles and feet and a valid home area and radius, then reopens Routesmith
- **THEN** Grid opens, Near home uses the saved area locally and displays use the chosen units for filters, radii, totals, details, comparisons, map labels, profiles, Review and export previews
- **AND** the app does not send the saved home location to a maintenance provider or change Komoot data

#### Scenario: Preview before saving
- **WHEN** the rider inspects choices for units, view or radius in Library & data
- **THEN** the app shows the available options, including 5, 10, 20, 30 and 50 km radii in local units, and dismissing the menu leaves the current choice unchanged
- **AND** choosing an option saves it immediately and updates sample route metrics and the opening view description
- **AND** each change preserves unrelated preferences and works with no home set unless it requires a home location

#### Scenario: Set a home area
- **WHEN** the rider searches the local place index for a home area
- **THEN** ambiguous matches require a choice showing region, an unknown name cannot silently resolve, and clearing the optional home leaves Near home ready for setup
- **AND** the app can set and use a home center without a network request

#### Scenario: Clear downloads
- **WHEN** the rider requests clearing downloads
- **THEN** the app shows the size, all-account scope, discarded data, what stays and that data will download again when needed
- **AND** cancellation changes nothing and successful clearing shows zero downloaded data with repeat clearing disabled until new downloads exist

## ADDED Requirements

### Requirement: Update preferences
Update preferences SHALL offer independent automatic title, description and stop controls, daily sync, run notifications, an explanation of how they work and a separate automatic deletion permission. The three reversible categories SHALL start enabled. Saving ordinary preferences MUST NOT start a run or grant deletion permission. The default interactive approval SHALL be review before applying. Riders may save automatic approval as the initial choice. Every Update requires explicit confirmation.

#### Scenario: Edit ordinary preferences
- **WHEN** the rider changes a category, default approval or notification preference, or accepts a valid local time
- **THEN** the app saves that preference immediately for the current account and reflects the saved value across tabs and after restart
- **AND** enabling a schedule, sharing private points or permitting deletion still requires separate explicit confirmation

#### Scenario: Navigate while saving preferences
- **WHEN** a preference save is in progress
- **THEN** the Settings footer indicates work in progress and controls that cannot accept another edit expose their disabled state
- **AND** the app shows a failure and offers to reload if the save fails, without displaying the attempted value as saved

#### Scenario: View the effective schedule
- **WHEN** a rider edits or inspects daily sync
- **THEN** Update preferences supports editing the local time and shows actual registration status, account, latest outcome, next date and time or reason for inactivity and any required rebinding
- **AND** Update uses the latest saved edit categories

#### Scenario: No automatic categories selected
- **WHEN** the rider turns off titles, descriptions and stops
- **THEN** Update preferences and Update explain that checks still run with no automatic edits, and only separately approved exact deletions can still write, including scheduled runs

#### Scenario: Inspect permission
- **WHEN** the rider opens Review permission from Settings
- **THEN** a dedicated decision identifies the account, current scheduling effect, exact-match rule, keeper and permanent loss
- **AND** dismissal keeps the previous permission and Turn off deletion remains accessible during an active run and cannot be undone by saving an ordinary preference

## REMOVED Requirements

### Requirement: Automation settings
**Reason**: The unified Update workflow replaces this entry point.
**Migration**: Use Update preferences with the existing account and saved data.

# desktop-workspace Specification

## Purpose

Give riders a consistent library-first desktop workspace with independent service setup, preferences and clear control over maintenance.

## Requirements

### Requirement: Standalone installation
Routesmith SHALL install and launch as a desktop app on macOS, Windows and Linux without a checkout, terminal setup or separately installed development tools. The app SHALL be a new standalone product with its own local storage, credential namespace, worker and releases. It MUST NOT discover or reuse data, credentials, schedules or grants from any earlier product.

#### Scenario: New installation
- **WHEN** a rider opens the installed app on a clean supported system without Python, Node.js or Rust
- **THEN** it opens setup without starting sync, scheduling work, contacting paid services or applying changes

#### Scenario: Connect for the first time
- **WHEN** a rider opens the app on a machine with other tools or older Routesmith files and jobs
- **THEN** setup starts with an empty desktop profile, offers fresh Komoot sign-in, explains that other tools can independently change Komoot and never scans, imports, disables or alters their files or jobs
- **AND** successful first sign-in loads the account's owned planned routes through a read-only refresh and offers optional separate provider setup, with no paid requests or enabled automation

#### Scenario: Returning rider
- **WHEN** a connected rider reopens the app
- **THEN** the app opens that account's All routes in the saved view, defaulting to List, without starting maintenance

### Requirement: Native window controls
The desktop SHALL retain native window controls, resizing and platform shortcuts. It MUST present the product as Routesmith, reserve space for controls and respect system contrast settings. All reference dimensions SHALL describe the client area.

#### Scenario: Integrated Mac window
- **WHEN** a rider opens Welcome, Library, a drawer or a map on macOS
- **THEN** the native traffic lights overlay the top left without a second title strip and the brand, heading and map actions clear those controls
- **AND** dragging the Welcome background, brand or top strip moves the window without capturing button presses or gestures inside the map

#### Scenario: Windows and Linux decoration
- **WHEN** the app opens on Windows 11 or a GTK desktop
- **THEN** a pine caption with light text uses the native Windows buttons and snap behavior or the GTK header with the desktop's button order
- **AND** high contrast or unavailable color support preserves system styling and the title bar consumes no space inside the reference layout

#### Scenario: Compact and expanded overlays
- **WHEN** the Mac window is narrower than 1200 px or a map expands across the window
- **THEN** the map's left and right control groups and any visible Menu share a 36 px top inset, with the original horizontal padding
- **AND** resize, zoom, drawer dismissal and switching views preserve context and keyboard access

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

### Requirement: Independent service setup
The app SHALL let riders connect Komoot, configure an OpenAI-compatible provider and optionally configure NextGIS independently. It MUST explain data sharing and possible charges before first use. It SHALL store secrets in the OS vault, scope AI keys to the configured endpoint and never display stored secret values.

#### Scenario: Change one provider
- **WHEN** the rider edits the AI model, changes its endpoint or leaves a key blank
- **THEN** the other services remain untouched, a blank key preserves the existing entry and a new endpoint receives no previous endpoint's key

#### Scenario: Credentials unavailable
- **WHEN** secure storage is unavailable or a required credential fails verification
- **THEN** the app identifies the affected service, offers reconnection, disables dependent actions and never falls back to plaintext storage

#### Scenario: Review connections
- **WHEN** the rider opens Connections
- **THEN** each service shows its status and independent controls, Komoot identifies the account and ownership scope, AI shows the endpoint, model, key status, exposure of place names and possible charges, and a link opens request history
- **AND** NextGIS remains optional and disabled until the rider accepts that approximate areas including private routes may be shared on primary map failure

### Requirement: Advanced connections
Connections SHALL provide advanced controls for AI model and analyst override, estimated pricing, map background, map evidence and Wikidata endpoints, reverse geocoding and user agent. It SHALL show read-only data and cache locations. Provider settings MUST validate before activation. Changing an endpoint MUST NOT forward its predecessor's key or location permissions.

#### Scenario: Review charges and destinations
- **WHEN** the rider changes the model, analyst override, custom rates, user agent or endpoints
- **THEN** invalid addresses and invalid rates cannot be saved, optional overrides can be cleared, and a valid destination change requires its own authorization
- **AND** missing pricing or usage displays unavailable, while a changed scheduled destination requires explicit rebinding

#### Scenario: Authorize location sharing
- **WHEN** a rider enables reverse geocoding
- **THEN** the app identifies the endpoint and explains which precise points it receives, blocks non-public points to public Nominatim and requires a separate explicit opt-in for private points to a custom endpoint
- **AND** disabling the service or changing the destination cancels this grant without affecting unrelated connections

### Requirement: Switch account safely
The app SHALL verify a new Komoot connection before committing an account switch, require the current account to be idle and suspend its schedule with verified OS status. A successful switch SHALL revoke prior automatic deletion consent. Neither schedule nor grant SHALL reactivate on a later return. Library records, history and ordinary preferences SHALL remain isolated.

#### Scenario: Switch Komoot account
- **WHEN** the rider confirms switching and the new account is verified
- **THEN** the old account's selections, previews and history disappear from view, local records stay separate and a new account starts with daily sync and automatic deletion off
- **AND** no prior schedule or permission can act for the new account

#### Scenario: Busy, canceled or failed switch
- **WHEN** a job is active, sign-in fails, the rider cancels or the old schedule cannot be safely suspended
- **THEN** the original account remains selected with its library intact, a busy or failed step is explained and actual registration and permission status are shown
- **AND** the app never presents one account's progress, decisions or confirmations to another account

#### Scenario: Switch back to a known account
- **WHEN** the rider returns to an account that previously had daily runs and automatic deletion
- **THEN** its library and ordinary preferences return while both opt-ins stay off and must be enabled separately

### Requirement: Independent disconnection
Connections SHALL let a rider sign out of Komoot without switching to another account, or independently remove a provider key. The app MUST explain the affected account, credential, service, jobs, retained local records and remote effects before confirmation. It MUST NOT erase remote tours or claim success until local cleanup is verified.

#### Scenario: Disconnect Komoot
- **WHEN** the current account is idle and the rider confirms sign-out
- **THEN** the app invalidates the worker binding and deletion grant, verifies suspension of the owned schedule, removes only that account's Komoot session from the vault and clears active views, drafts and previews
- **AND** the app returns to sign-in without revealing the prior library through Back, retains local organization, history, protections and unresolved evidence privately and requires fresh authentication to reopen them with both opt-ins off

#### Scenario: Cancel or fail disconnection
- **WHEN** the rider cancels, work is active or suspension or credential removal cannot be verified
- **THEN** cancellation or a busy refusal changes nothing, a partial failure identifies the incomplete step and offers retry, and invalidated grants and schedules stay inactive
- **AND** the app prevents access through a partially disconnected session until cleanup or successful reauthentication, without losing pending recovery evidence

#### Scenario: Remove one provider credential
- **WHEN** the rider explicitly removes the key for an AI endpoint or NextGIS
- **THEN** the app verifies removal of only that vault entry, clears dependent authorization and stale plans, suspends affected scheduled profiles and shows setup for dependent actions
- **AND** unrelated connections, Komoot browsing, existing local organization and history remain available and a blank key field alone never removes a credential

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
Native releases SHALL require verified installers and manual publication of the reviewed draft, not a local assessment, source-bound evidence or a minimum runtime score. Mac releases SHALL use ad hoc app and worker signatures and a Sigstore-signed SHA-256 manifest. They MUST NOT require an Apple developer account, Developer ID, notarization or stapling.

#### Scenario: Evaluate a native candidate
- **WHEN** a maintainer checks a native build on the local Apple silicon Mac
- **THEN** local checks remain available for the six capabilities, profile continuity, interrupted recovery and upgrades, including restricted credentials without assuming continued Keychain access
- **AND** performance and memory measurement is optional and its results do not authorize or block packaging or release
- **AND** the extracted app and worker pass signature and integrity checks, and release instructions explain how to verify the download, handle a macOS first-open warning for this app and reauthorize credentials if needed

#### Scenario: Withhold an unqualified release
- **WHEN** a required installer check fails, the release files differ from the checked packages or the signed manifest cannot be verified
- **THEN** the release remains unpublished and the failed check is reported

#### Scenario: Prepare a release without migration evidence
- **WHEN** the workspace version changes and the local assessment is absent, stale or below the former 80-point threshold
- **THEN** local packaging and preparation of a verified release draft do not require new measurements, a weighted score or a committed evidence update
- **AND** passing local checks alone never replaces installer verification or manual publication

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

### Requirement: Accurate provider and price disclosures
Update and daily confirmation SHALL identify all distinct configured AI models that may receive requests and describe geocoding according to the actual mode, scope and sharing permissions. Settings and results MUST explicitly identify unavailable estimates when prices or usage are missing.

#### Scenario: Separate analyst and missing prices
- **WHEN** titles may use a separate analyst and editor and the rider leaves one required rate blank
- **THEN** confirmation identifies both models and possible charges, pricing help does not promise automatic default prices and a run using both models shows an unavailable estimate in its result and History

#### Scenario: Public geocoder cannot be used
- **WHEN** public Nominatim is configured for a daily run, automatic Update or manual review of more than five selected routes
- **THEN** disclosure does not say precise coordinates will be sent there and the run sends none to that service

#### Scenario: Free, incomplete and uncertain estimates
- **WHEN** usage is complete and every applicable input and output rate is explicitly zero
- **THEN** the estimate is zero, unlike missing usage, an uncertain request or an absent required rate, which make the overall estimate unavailable
- **AND** known subtotals are labeled partial and never presented as the full charge; unused models do not affect the estimate

### Requirement: Home centre exclusion by geographic position
The app SHALL exclude every precise geocoding candidate within 0.00001° inclusive on both latitude and shortest wrapped longitude of home. At either exact pole longitude MUST be ignored when comparing a point at that pole. The exclusion applies before request construction even with private sharing enabled and is independent of the Near home search radius.

#### Scenario: Equivalent longitude
- **WHEN** a selected route contains a geocoding candidate at longitude −180° at the same latitude as home at +180°, or both points are at the same pole
- **THEN** no request shares that home position and unrelated eligible points retain their existing policy

#### Scenario: Exclusion boundary
- **WHEN** otherwise eligible points differ from home by exactly 0.00001° on both axes or by 0.00002° on one axis away from the poles
- **THEN** the first is excluded and the second remains subject to ordinary sharing rules

### Requirement: Current download accounting
Settings SHALL include street map cache changes in all-account disk usage without requiring a route refresh. A clear confirmation MUST be renewed if the displayed byte total changes before deletion.

#### Scenario: Tiles arrive after opening the library
- **WHEN** viewing a map adds cached tiles without changing routes and the rider opens Library & data
- **THEN** the total includes the new files, the confirmation names street maps and a cache change before submission prevents deletion until the updated total is reviewed

#### Scenario: Cache contention or partial failure
- **WHEN** exclusive clearing cannot start before the lock timeout
- **THEN** no files are removed, the rider receives a retryable busy result and a late worker cannot execute that confirmation
- **AND** if deletion instead starts but fails partway, Settings reports incomplete clearing and recomputes remaining bytes rather than claiming success

### Requirement: Device-specific instructions
Sign-out and daily scheduling SHALL identify the actual platform or use platform-neutral device language.

#### Scenario: Windows and Linux user
- **WHEN** a rider inspects, disables or confirms a schedule or signs out on Windows or Linux
- **THEN** the UI never identifies that device as a Mac

### Requirement: Optional setup without onboarding gates
After a successful sign-in and read-only refresh, Routesmith SHALL show Library directly. Optional services MUST NOT block browsing, organizing or exporting, and setup MUST NOT enable automation, spend money or authorize additional sharing.

#### Scenario: First and subsequent visits
- **WHEN** a rider connects with no AI key or optional provider configured
- **THEN** Library shows the verified routes or the verified empty state without asking the rider to configure or dismiss services
- **AND** Connections remains discoverable; reopening that profile requires no setup acknowledgement

#### Scenario: Discovery did not complete
- **WHEN** sign-in succeeds but the library cannot be verified
- **THEN** the app explains the failure, offers retry and distinguishes stale data from an empty account without offering maintenance on incomplete evidence

### Requirement: Results without forced acknowledgement
Routine verified successes and no-op results SHALL appear in context without moving focus to an acknowledgement dialog. Results MUST remain readable until dismissed or superseded, with relevant details accessible and outstanding recovery visible independently of routine feedback.

#### Scenario: Continue working after success
- **WHEN** a refresh, Update, verified edit, completed restoration or confirmed deletion succeeds without exceptions
- **THEN** the current workspace remains usable without pressing Done and identifies the result once, including actual counts, applicable usage and cost or its unavailability, and a link to the exact History run where one exists
- **AND** Refresh and favorite toggle each take one activation and no extra acknowledgement

#### Scenario: Several actions complete in succession
- **WHEN** a refresh, a tag change and an export complete during the same visit
- **THEN** only the latest routine summary occupies the status area, without a stack of notices or duplicate announcements
- **AND** attention items remain accessible in one contextual summary with reasons and actions, while unresolved work has a separate persistent recovery panel that routine messages cannot replace

#### Scenario: An operation needs attention
- **WHEN** a run is stopped, partially applied, skipped, failed or unresolved
- **THEN** the app distinguishes confirmed work from remaining work and exposes reasons and safe next actions without an automatic retry
- **AND** unresolved writes remain prominent with Check status and continue to block dependent work even after a later success

#### Scenario: Keyboard and account boundaries
- **WHEN** feedback appears at 1024 × 720 with 150% text while the rider navigates
- **THEN** the result is announced once, details and recovery are keyboard reachable, and focus remains at the current task or its logical successor
- **AND** changing accounts clears previous feedback and rejects late results from that account

### Requirement: Routine settings before advanced configuration
Settings SHALL present everyday choices directly and group technical overrides under clearly named advanced controls. Ordinary changes MUST retain existing save and validation rules. Decisions about external access, scheduling, deletion and data loss MUST remain explicit.

#### Scenario: Find everyday preferences
- **WHEN** the rider opens Settings
- **THEN** Library & data groups units, opening view, home, downloads and backup; Update preferences groups categories, approval, daily time and notifications; Connections groups Komoot, AI and maps
- **AND** named Advanced sections keep overrides, pricing, service addresses, location permissions, paths and diagnostics out of the default editing path, without hiding effective costs, sharing or actual registration failures

#### Scenario: Manage a connection
- **WHEN** a rider opens Connections to configure a key
- **THEN** status, effective destination and applicable sharing and charging information are visible, and the rider can enter the key without first dismissing another dialog
- **AND** model overrides, pricing, service addresses and diagnostics remain reachable without being required steps; secret values stay hidden

#### Scenario: Save or replace organization
- **WHEN** the rider opens Library & data
- **THEN** Save backup and Preview restore are separate actions with scope explained in place; Save backup opens the native picker directly
- **AND** replacement still requires the account-specific impact preview and explicit approval, and cancellation changes nothing

### Requirement: Predictable actions and waiting states
The desktop SHALL distinguish Refresh (read Komoot), Update (find or apply improvements), Review (inspect suggestions) and History (inspect or restore earlier changes). Everyday controls MUST use rider-facing labels without requiring knowledge of internal jobs or raw IDs.

#### Scenario: Name the consequence
- **WHEN** a decision is ready
- **THEN** its primary action distinguishes Find improvements (analysis only), Check N routes (no edits), Update N routes (automatic writes), Save N edits to Komoot (reviewed writes), Export N GPX files and Delete older copy
- **AND** keep route count, destination, selected scope and applicable costs visible and accessible with the action, even with short labels on compact screens; use accurate singular forms, distinguish the offline simulation and never imply that inspection itself writes

#### Scenario: Leave without committing
- **WHEN** the rider encounters Back, Cancel, Close or Done
- **THEN** Back navigates to the prior context, Cancel abandons an unsubmitted decision, Close dismisses information and Done finishes an inspection without applying anything
- **AND** account identity and complete IDs remain available in details and wherever needed for informed approval, deletion, restore or recovery

#### Scenario: Empty or unavailable
- **WHEN** there is no data, no match, no remaining work or a missing prerequisite
- **THEN** the current workspace explains which state applies and gives a relevant next action such as Refresh, Reset filters, Back to library or Choose home without a blocking notice
- **AND** loading, stale, unavailable and incomplete evidence never appear as verified emptiness

#### Scenario: Work takes time
- **WHEN** work starts and completes immediately or continues in the background
- **THEN** the initiating control indicates busy state immediately, prevents duplicate submission and exposes safe Stop wherever supported without waiting for a progress overlay
- **AND** work finished within 200 ms leaves no delayed progress surface; longer work exposes current phase and known totals without taking focus, blocking unrelated browsing or obscuring a terminal result

#### Scenario: Browse while a batch proceeds
- **WHEN** the rider leaves the progress view to search, filter, inspect a route or visit another section during a long operation
- **THEN** navigation does not cancel work, widen the approved set, change the job being observed or force the progress view back into focus
- **AND** the current account, phase, progress, View progress and supported Stop remain reachable; conflicting actions explain why they are unavailable and permission withdrawal remains available
- **AND** returning shows the latest state of that same operation or its verified result, never a new run or a replay

### Requirement: Route content before source notes
The desktop SHALL show route content and proposed changes independently of credits. It MUST distinguish supporting reasons and relevant protections from provider attribution, retain source information for the correct route and keep required attribution readable wherever it applies.

#### Scenario: Inspect a stop addition
- **WHEN** a rider expands a stop-only suggestion in batch Review or inspects it individually
- **THEN** the route title and an action naming the stop as an addition precede secondary notes, without an arrow implying replacement or a message about an unrelated unchanged description
- **AND** the current stops remain inspectable and the reason for the suggestion, any applicable blocker and the selected state remain clear

#### Scenario: Inspect an existing route with notes
- **WHEN** a route has existing stops and a description alongside a suggestion, protection, comparison or Archive note
- **THEN** Library details show the description and ordered stops as readable content without requiring hover or suppressing the note's actionable information

#### Scenario: Switch between evidence sources
- **WHEN** suggestions with repeated or different providers are inspected in succession
- **THEN** shared credits appear once per applicable presentation rather than in every field, the rider can identify each suggestion's actual sources, and unrelated or stale credits are not attributed to it
- **AND** required visible notices remain visible without opening details, including attribution on online and offline maps

### Requirement: Concise decisions and contextual details
The desktop SHALL present the subject, decision and consequences before secondary instructions. It MUST avoid redundant breadcrumbs and repeated explanations within a view while preserving informed approval, unambiguous identity, accessible status and existing confirmation steps.

#### Scenario: Identify a target
- **WHEN** the rider reviews routes, compares copies or inspects History
- **THEN** ordinary headings use meaningful names or outcomes rather than routine numeric suffixes, complete identifiers remain available in details, and ambiguous targets are distinguishable before selection or approval
- **AND** required account, route and run identities remain explicit for consequential actions including deletion, restoration and recovery

#### Scenario: Configure or authorize work
- **WHEN** the rider opens Settings, Connections, Update, daily confirmation or a destructive dialog
- **THEN** optional setup instructions need not be read to make the decision, and the decision still shows applicable scope, account, destination, models, possible charges, pricing uncertainty, location exposure, automation and data loss without opening optional help
- **AND** shortening the text neither adds an acknowledgement nor combines separate permissions

#### Scenario: Follow work and recover
- **WHEN** a rider follows progress, inspects results or returns to an unresolved run
- **THEN** the phase, counts, verified and outstanding work, applicable usage and costs, Stop consequences and safe next action are clear without repeating general navigation instructions
- **AND** unresolved work remains prominent and read-only status checks are distinct from retries

#### Scenario: Read secondary information by keyboard
- **WHEN** a rider uses the keyboard at 1024 × 720 with 150% text to inspect sources or other secondary information
- **THEN** details have accessible names, long content can be read by scrolling, and returning preserves focus context, selections and approvals without submitting an action

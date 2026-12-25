## ADDED Requirements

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

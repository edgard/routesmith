# Spec Delta

## MODIFIED Requirements

### Requirement: Bound unattended operation
The worker SHALL use the saved account and configuration, current deletion consent, OS vault and foreground writer exclusion. It MUST ignore ambient credential overrides, never prompt or open the app and fail safely if authorization, profile or lock checks fail. Scheduled operation MUST NOT apply a pending interactive selection.

#### Scenario: Shared Full Auto scope
- **WHEN** the job starts while the app is closed after the rider archived routes, changed automatic edit categories and left a filtered view
- **THEN** the worker uses the currently saved categories and all active routes for the bound account, ignores temporary filters, selection, interactive approval defaults and one-run overrides, and honors archive exclusions, protections and the current separate deletion policy
- **AND** the resulting History entry identifies the scheduled origin and the actual work performed

#### Scenario: Paused or incomplete restore
- **WHEN** a scheduled check finds an interrupted restore
- **THEN** it can reconcile already-sent requests by readback, records that explicit History action is needed and ends without submitting new writes

#### Scenario: Locked vault or account mismatch
- **WHEN** scheduled execution cannot read the intended account's credentials without interaction or connects to a different account
- **THEN** no changes occur, an actionable result is available in the app and no interactive prompt is opened

#### Scenario: Scheduled result
- **WHEN** a scheduled run changes tours, fails or leaves work for review
- **THEN** the app exposes details privately and any OS notification uses only aggregate counts and fixed status text
- **AND** an unchanged successful run sends no notification

#### Scenario: Notifications disabled
- **WHEN** run notifications are off or unavailable
- **THEN** no OS notification is sent and the complete result and any required attention remain visible in History

### Requirement: Schedule ownership
The desktop SHALL manage only its own per-user registration, bound to one verified account and approved service profile. Invocations MUST identify their registration revision. The app MUST invalidate retired revisions even if OS cleanup fails, suspend the prior binding before account switches and require deliberate rebinding after account or material provider changes.

#### Scenario: Profile changes
- **WHEN** the worker finds a stale profile or account binding
- **THEN** it stops before any data sharing or mutation under the new profile and directs the rider to confirm the new binding in Update preferences

#### Scenario: Switch while scheduled
- **WHEN** the rider switches accounts with an active daily registration
- **THEN** the app confirms that the former job is inactive before the switch completes, leaves both opt-ins off on the new account and never adopts another program's job

#### Scenario: Confirm a changed destination
- **WHEN** Update preferences reports a suspended binding after a service change
- **THEN** it shows the account, changed destinations, location sharing, edit categories, deletion policy and time before accepting a new registration
- **AND** cancellation leaves the old binding inactive without changing the deletion policy

#### Scenario: Uninstall or repair
- **WHEN** the worker path needs repair or the app is uninstalled
- **THEN** only this app's own registration can be repaired or removed and an unverified outcome is reported explicitly

## ADDED Requirements

### Requirement: Optional daily updates
The app SHALL offer one daily update schedule per OS user on macOS, Windows and Linux, disabled by default, at an editable local time initially set to 08:00. It MUST show the bound account, time, effective deletion policy and actual registration status. Creating, editing or removing the schedule MUST NOT itself run maintenance.

#### Scenario: Schedule an account
- **WHEN** a connected rider enables daily sync and the OS accepts registration
- **THEN** the app shows the next local run and the worker can run with the app closed during the rider's signed-in session

#### Scenario: Independent preferences
- **WHEN** the rider inspects Update preferences with daily sync and automatic deletion both off, either one on, or both on
- **THEN** the views agree on each effective state, the account, the last outcome and any next scheduled run
- **AND** changing daily sync neither grants nor revokes automatic deletion, and granting or revoking permission never registers or removes a job

#### Scenario: Local date changes
- **WHEN** a signed-in session crosses a clock change, misses a day or receives a repeated scheduled trigger
- **THEN** the worker runs at most once per local date for scheduled triggers and never replays missed days

#### Scenario: Change a schedule
- **WHEN** a rider edits the local time or confirms a new binding
- **THEN** Update preferences displays the requested change separately from the verified OS registration and the app shows the actual next local date and time or why no run is scheduled
- **AND** if the new time has already passed or this local date has already been claimed, the next run is on a later date

#### Scenario: Delayed trigger
- **WHEN** an earlier registration fires after disable, time change, disconnection, account switch, provider change or rebinding, even if OS cleanup failed
- **THEN** the worker checks the invocation's registration identity, enabled state, binding and current due slot under the writer lock and exits without provider access or mutations on any mismatch
- **AND** it never borrows a replacement account or claims the replacement schedule's slot

#### Scenario: Concurrent or interrupted trigger
- **WHEN** two valid launches compete for the same local date or a worker exits after claiming the date
- **THEN** one durable claim per OS user and local calendar date precedes provider work, survives registration changes and restarts, and excludes duplicate scheduled work without preventing an explicit manual run

#### Scenario: Scheduler unavailable
- **WHEN** the OS scheduling service is unavailable or registration fails
- **THEN** the app shows the actual inactive or failed state, provides a remedy and keeps manual operation available

#### Scenario: Remove a schedule
- **WHEN** the rider disables the schedule
- **THEN** the app verifies removal of the owned job and retains logins, preferences, cache, history and undo state

## REMOVED Requirements

### Requirement: Optional daily Full Auto
**Reason**: The unified Update workflow replaces this entry point.
**Migration**: Use Optional daily updates with the existing account and saved data.

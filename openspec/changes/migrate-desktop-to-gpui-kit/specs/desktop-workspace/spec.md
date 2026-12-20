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
- **WHEN** a rider opens Review, History, Full Auto, Settings, map services or a destructive confirmation at 1024 × 720 or 150% text
- **THEN** the account, decision and primary and secondary actions remain accessible, a long dialog scrolls within the available viewport and the focused field stays visible above its action bar
- **AND** a destructive confirmation starts on Cancel, exposes its description and lets the keyboard reach and scroll overflowing details even if they contain no controls
- **AND** Home and End reach the first and last details while the scroll area has focus, without changing how those keys work inside a form control
- **AND** a restore uses the field and route counts in its visible heading and accessible dialog name so the reader announces them before Cancel, keeping the complete run ID, account and field changes available in reading order
- **AND** opening and dismissing navigation or an overlay restores focus and does not change approvals

#### Scenario: Resize or reduce motion
- **WHEN** the rider resizes the window to 1280 × 800 or 1024 × 720, enlarges text to 150% or requests reduced motion
- **THEN** controls and content reflow without losing actions, obscuring labels or distorting traces, and navigation and status are understandable without animation

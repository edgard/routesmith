## ADDED Requirements

### Requirement: Current daily schedule display
Daily status SHALL reflect current local time and verified OS registration when inspected, after wake and when a displayed slot passes, even without any library file change. Unverified state MUST NOT be presented as confirmed.

#### Scenario: Missed trigger while open
- **WHEN** the app stays open across a scheduled minute with no worker claim
- **THEN** the elapsed slot is no longer presented as upcoming and no catch-up maintenance starts

#### Scenario: Registration changed outside the app
- **WHEN** the OS registration becomes inactive while the app remains open and the rider opens Update preferences
- **THEN** the app rechecks registration, shows inactivity or a verification problem and removes the stale next-run prediction without disturbing deletion consent

#### Scenario: Timezone change and repeated wake
- **WHEN** a signed-in device changes timezones or emits several wake events across a due slot
- **THEN** only the latest local-time and registration check updates the display, previously claimed local dates remain excluded and no display check initiates work

#### Scenario: Daylight-saving transitions
- **WHEN** a scheduled minute does not exist during spring forward or occurs twice during fall back
- **THEN** the nonexistent slot is skipped and a repeated slot cannot cause a second claim on the same local date
- **AND** the app never presents a past instant as upcoming or offers a catch-up run

### Requirement: Explicit daily edit scope
Confirmation SHALL name the enabled and disabled categories, bound account, time, effective service exposure and independent permanent deletion policy before registration.

#### Scenario: Rebind with partial categories
- **WHEN** only descriptions are on and the rider opens Enable daily sync after changing the schedule
- **THEN** confirmation identifies descriptions as automatic, titles and stops as off and the actual deletion policy; cancellation leaves registration unchanged

### Requirement: Skipped dispatch requires attention
Daily results SHALL include dispatch-stage skips requiring review in aggregate attention even without analysis gaps or remaining duplicate pairs. Notifications MUST still respect mute and contain no route details.

#### Scenario: All edits blocked by preflight
- **WHEN** all intended edits are skipped at dispatch and no edits, deletions, analysis gaps or duplicate pairs remain to count
- **THEN** History gives the reasons, the daily summary shows nonzero attention and notifications, when enabled and available, report attention rather than suppressing it as a clean no-op

#### Scenario: Overlapping attention reasons
- **WHEN** a route has two skipped fields, an analysis gap and membership in a remaining duplicate pair
- **THEN** the route counts once in the union of gap and actionable skip IDs and the pair counts once in a separate pair total
- **AND** any combined number is labeled attention items, not distinct routes; a run-level failure or stop is a status, not another route

### Requirement: Windows registration verification
The Windows package check SHALL exercise daily task definition validation without registering a real user task and block release on failure.

#### Scenario: Invalid daily definition accepted
- **WHEN** a regression accepts a disabled, repeated or wrongly timed task in the Windows fixtures
- **THEN** Windows qualification fails before the candidate can be published

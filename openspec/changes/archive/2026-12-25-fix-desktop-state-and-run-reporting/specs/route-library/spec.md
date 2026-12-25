## ADDED Requirements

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
- **AND** an unchanged selection still receives a destination conflict warning when applicable and requires explicit confirmation before writing

#### Scenario: Partial success
- **WHEN** some files are published and others are skipped
- **THEN** the result lists one outcome per original route ID with its frozen preview name and actual output or skip reason
- **AND** only still-matching failed IDs from the original selection remain selected, successful IDs are cleared and retry requires a new preview and confirmation

#### Scenario: Every selected track fails verification
- **WHEN** export finishes with every file skipped
- **THEN** the app reports zero files exported, identifies failure reasons and retains still-matching selected IDs for retry instead of treating the operation as successful

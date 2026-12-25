## ADDED Requirements

### Requirement: Reviewed batch accountability
One approved review batch SHALL produce one identifiable execution run with the approved scope and field-level outcomes. It MUST preserve existing journal, verification and selective restoration guarantees. Analysis usage MUST remain attributable once, independently of how many saves follow it.

#### Scenario: Inspect a long batch without supervising it
- **WHEN** a rider checks progress during preflight, saving or independent verification
- **THEN** the app identifies the original job, approved total, current phase and latest confirmed outcomes, distinguishing completed, skipped, failed, unresolved, in-flight and not-yet-started work
- **AND** counts identify their unit, never double-count a mixed route within a route breakdown or credit a sent request as verified, and remain consistent after leaving and returning
- **AND** requesting Stop prevents new mutations once accepted but does not suppress required readback; Stop requested and Stopped are distinct, and unsent work is not reported as saved

#### Scenario: Exclusions are not execution failures
- **WHEN** a rider approves a ready subset while blocked fields, unselected personal names or other exclusions remain in Review
- **THEN** the execution run records only the approved scope and its outcomes; excluded edits are not counted as attempted, failed, verified or restorable
- **AND** reasons for fields blocked before approval remain inspectable in the current review session separately from skips during dispatch

#### Scenario: Mixed results and selective restoration
- **WHEN** a reviewed batch verifies two edits on one route and one on another, skips a dependent edit and encounters a rejected write
- **THEN** its result identifies two updated routes, three verified edits, the skip and failure with reasons, and links to the matching History record without duplicating analysis charges
- **AND** restoration offers only still-reversible verified edits, with unselected fields and other runs excluded

#### Scenario: Stop or interruption during dispatch
- **WHEN** Stop is accepted or the process exits after one request was sent and others remain unsent
- **THEN** Stop prevents new sends, and the original run distinguishes verified, uncertain and unissued work after reopening without replay or automatic continuation
- **AND** an uncertain write blocks dependent work, Check status uses readback only, and any later credit appears once on the same run

#### Scenario: Changes after approval
- **WHEN** a later route becomes invalid while earlier authorized changes are being verified
- **THEN** earlier verified edits remain credited and the invalid route and blocked dependents are reported without substitutions; uncertainty halts further writes
- **AND** another attempt needs a newly reviewed plan and cannot repeat an already credited edit

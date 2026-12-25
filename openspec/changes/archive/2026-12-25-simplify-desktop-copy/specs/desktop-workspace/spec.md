## ADDED Requirements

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

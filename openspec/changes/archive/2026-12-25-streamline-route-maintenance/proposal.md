# Proposal

## Why

Review currently sends one route through a preview, a confirmation and a verified-result dialog. Riders with large libraries need a middle ground between approving each route individually and delegating every eligible edit to automatic maintenance.

## What Changes

- Allow a deliberate whole-library Update without selecting every row or abandoning a filtered workspace. Never infer permission from an empty selection.
- Keep one informed start decision with saved defaults, precise scope and contextual setup or a no-AI alternative.
- Make a compact summary and expandable list the default review destination. Separate ready edits from exceptions and require individual opt-in to replace existing rider-owned titles.
- Preserve valid choices while correcting a stale scope or blocked edit in place. Let riders explicitly approve a newly displayed independent subset, never a silently reduced batch.
- Define mixed-state controls, scope-specific save shortcuts and action labels. Measure both visible response and time until a valid save is available at 1,000 and 10,000 routes.
- Keep long batches observable and stoppable without supervision. Measure synthetic request and verification costs independently of local presentation without relaxing safety checks.
- Give one explicit approval for an exact reviewed batch, or save just the displayed route and advance after verification. Do not mix in permanent removals.
- Show verified progress, exceptions and recovery without routine result prompts. Preserve existing automatic preferences and unattended behavior.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `route-library`: Explicit selection versus all-active Update entry.
- `tour-maintenance`: Review-first batch decisions, detailed review, provider readiness and safe execution.
- `history-and-recovery`: Traceable batch progress, interruption, outcomes and selective restore.
- `native-desktop-preview`: Exercise explicit personal title selection, one-surface comparison and verified restoration in the offline workflow.

## Impact

Touches GPUI selection, Update, Review and results; application scope, analysis, plan preparation, execution and history; isolated tests and guide. Uses the shared feedback conventions from `streamline-desktop-experience`. Does not enable automation, change daily consent or weaken ownership, privacy or verification.

Future work (UX08): resuming draft choices across restarts requires a separate private retention, invalidation and deletion design. This change keeps drafts in memory for the current review session only. Approval is never restored.

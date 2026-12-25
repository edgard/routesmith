# Design

## Context

`library/operations.rs` routes completion into several dialogs. For a verified title the Review footer already links to History underneath the dialog. `controller/actions.rs` uses the presence of a bulk message to clear selection; a successful tag and an archive therefore have the same effect. Export details live only until the next command. See proposal.md for the intended experience.

## Goals / Non-Goals

**Goals:** Make the next action available immediately, keep outcomes inspectable, and keep the same keyboard and safety semantics across workspaces. Reuse the current visual system.

**Non-Goals:** No new navigation destination, setup mode, notification preference, background permission, automatic undo of remote writes, or change to Review authorization. The companion maintenance change owns the latter workflow.

## Decisions

1. **Replace acknowledgement, not evidence.** Give the controller a typed result with account, operation identity, disposition, summary and optional detail/run link. Map clean success and no-op to an in-place status, exceptions to a persistent actionable panel, and uncertainty to the existing recovery path. Do not infer safety from a title string or change in counts. Keep one announcement source, separate from selection totals. Preserve focus during asynchronous completion; when the invoking element disappears, use its logical successor. Avoid timed toasts, which lose information, and avoid moving an unrelated open dialog. Clear account data on disconnect/switch and ignore late publications. The maintenance change consumes this contract for batch results.
2. **Defer optional setup.** Replace the automatic `ready_notice` after connecting with Library plus a nonblocking Connections link. Retain the verified-empty and failed-refresh paths. Use existing Settings sections with direct key setup, advanced details and direct backup actions. Keep explicit validation and separate permission, replacement and destructive decisions. No new wizard or credential probes on launch.
3. **Keep local selection by identity.** Replace the bulk-message flag with an explicit post-operation selection policy. Intersect the live selection with the original scope and fresh matches for moves and tags, remove affected IDs for Archive/Restore, and preserve failed-only GPX retry. Never reconstruct selection from old indices or Undo. Keep Undo reachable while selected. For multi-tag edits capture the account, version, selected IDs and per-tag intent (leave/add/remove), validate once under the writer and publish one organization replacement with a single before-image for Undo. Sequential independent tag commands would risk partial edits and overwrite Undo.
4. **One comparison per pair.** Reuse the full comparison with a concise summary above the differences, preserving quick inspection and full evidence on one surface. Keep the origin, active pair IDs, map and Review draft stable. Keep both for now must explain any scheduled risk and offer withdrawal; retaining a pair is not permanent protection. Require the existing specific deletion approval and independent verification. An empty collection is a view, not a notification.
5. **One export review, two stages.** Keep the frozen manifest and token as the flow returns from the native picker; show the folder and conflicts in that same review context. A plain folder choice never authorizes writing. Default to the explicit final confirmation. Only enable the short path where the native dialog reliably exposes both the destination and an explicit Export GPX action visually and to assistive technology; setting a prompt string alone is not evidence. Explain the immediate export before the picker, revalidate the frozen context on return and check for conflicts before consuming the token. Known collisions always divert to Keep both. Late races still use atomic no-clobber publication. Use the fallback for every unverified platform or picker backend. Keep the last structured report in account-session memory apart from transient command feedback; render details lazily and preserve the failed-only selection contract. Avoid adding private paths to durable History.

6. **Bound visible feedback (UX10, UX16, UX17).** Replace routine status in place, consolidate attention by operation and keep unresolved recovery separate until resolved. Never stack receipts. Keep Details, Undo and current selection accessible independently. Start busy and Stop immediately; defer the expanded progress display 200 ms, keyed by operation and account. Cancel timers on completion, supersession or departure. Distinguish loading, unavailable evidence, verified empty and filtered empty before choosing the next action.
7. **Navigation and wording (UX05, UX11, UX14, UX15).** Retain Library & data, Update preferences and Connections. Disclose technical options through named Advanced sections, not a fourth destination. Keep actual exposure, price uncertainty and broken connections visible. Reuse the same action verbs and accessible names across narrow and wide layouts. Prefer route names and a recognizable account label over repeated raw IDs; retain IDs for disambiguation, audit and consequential decisions. Back navigates, Cancel abandons a draft, Close dismisses information and Done finishes inspection; none submits work.
8. **Selection lifetime (UX07).** Reconcile favorites, refresh, cancelled Update and return from Review against the current matching IDs. Reset on collection or account switch, restart and explicit Clear. Give clearing precedence over older asynchronous responses, including ones whose visible row count is identical. Selection is never a stored approval.

9. **Finish versus inspect (UX23).** Capture the originating account, collection, selection generation and IDs separately from the approved work. On a matching completion subtract only terminal clean IDs from that still-current selection. A mixed route remains if any approved work needs attention. Preserve unrelated, explicitly excluded or independently reselected IDs; never insert IDs from a run. Reconcile against current matches even when the result is stale. Analysis alone preserves selection. Only a verified clean check, automatic update or explicit save consumes the corresponding scope. If a surface has since changed, update the exact run without moving focus or advancing a different review.
10. **Ongoing work (UX20).** Anchor progress to account and job, not to the invoking screen. A compact status links to the same details from every workspace. Allow local reading and navigation during execution, disable conflicting writers with reasons, preserve Stop and grant withdrawal, and keep recovery independent of the progress view. Do not equate window close with Stop or promise foreground completion after exit.
11. **Action names (UX25).** Use Update for entry, Find improvements for analysis, Check for checks-only, Update for automatic changes and Save for reviewed edits. Distinguish Save & next from Save changes at the end. Include counts and destination in the accessible decision. Delete older copy stays behind the specific irreversible loss decision. Conflict-free export labels include file count; Keep both identifies the non-overwriting alternative.

## Interaction checks (UX18, UX26)

Count each pointer activation or keyboard command from a ready workspace, including required dismissals; exclude typing and time spent waiting. Record counts and assert outcomes, not just element visibility. Reopen and successful sign-in require zero setup dismissals, Refresh and favorite take one activation each, and clean results require zero acknowledgements. Report native picker steps separately, including whether the shortcut was proven. Use a deterministic clock for progress thresholds.

The following is the shared acceptance matrix for both changes. Start with the named control visible and keyboard focus there for keyboard trials. Count a shortcut chord once, include every required decision and dismissal, record navigation keystrokes separately and never pre-open a required dialog. Use a valid profile, stable evidence and successful providers unless specified. Record actual extra steps separately for deliberate exceptions such as conflicts, missing credentials or changed scope.

| Task | Start | End and required input |
| --- | --- | --- |
| Reopen | Existing valid profile | Library usable, zero prompts |
| Finish onboarding | Successful first sign-in | Verified Library or empty state, zero setup dismissals |
| Refresh | Idle Library | Refreshed state, one activation |
| Favorite | Visible route | Favorite toggled, one activation |
| Start all-active Update | Configured active Library, no selection, unchanged defaults | Job started, two activations including opening Update |
| Save batch | Ready consolidated review with eligible defaults | Exact plan submitted, one activation |
| Save current route | Valid displayed detail plan | Verified result and advance or finish, one activation |
| Compare copies | Visible pair action | Summary and full comparison accessible, one activation |
| Finish clean operation | Verified success | Workspace usable, zero acknowledgements |
| Tag then move | Existing matching selection | Move receives same still-matching IDs, zero reselections |

## Risks / Trade-offs

- A quieter UI can hide important results → never time out recovery or skipped work; use named details and test a second command, navigation and stale callbacks.
- Persistent selection can surprise a rider → always show the count and Clear, recompute on membership changes and never infer approval.
- Existing native scripts click receipt buttons → replace those steps with assertions on outcomes, focus and absence of overlays, retaining the offline nine-step invariants and all destructive cancellation checks.

## Migration Plan

Land shared feedback and selection policies first, then convert surfaces and requalify the offline workflows. No profile migration. Roll back presentation and local edit wiring together without changing stored assignments, grants or journals. Integrate the companion change only after its shared result and selection tests pass.

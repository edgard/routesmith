# Tasks

## 1. Update scope and readiness

- [x] 1.1 Bind selected and all-active scopes to explicit account, snapshot and ordered IDs. Test filtered subsets, empty selection, Archive roots and subsets, map visibility and changed discovery; prove zero paid calls and writes for stale approvals.
- [x] 1.2 Add the named all-active entry and shared Update surface. Verify two activations with saved defaults, precise scope and disclosures, no silent expansion and restoration of query, view and scroll. Update the guide.
- [x] 1.3 Add contextual AI setup and one-run exclusion. Test missing key, failed credential access, destination change, cancelled setup and checks-only fallback. Verify no saved-default changes, automatic retries or grants; document the paths.

- [x] 1.4 UX06: Reopen the current Update decision in place on scope drift. Test 248 to 251 routes, equal-count replacements, revision changes, missing evidence and account changes. Assert preserved valid options, updated disclosure, one fresh confirmation, no automatic retry and no silent widening. Document this path.

## 2. Shared review decisions

- [x] 2.1 Model effective choices per scope, route, revision and proposal. Test category masking, route exclusions, altered fields, protected titles, duplicate-only items, expiry and account changes, including 31 edits on 31 routes in the specified fixture.
- [x] 2.2 UX01: Build compact collapsed rows, category and ready counts, direct issue and pair links, and expandable differences. Verify maps and profiles load only in inspection and exceptions-only results cannot be saved. Verify all offscreen decisions count, zero disables Apply, no review navigation spends or writes and all counts agree with the queue. Document the default landing and no-work state.
- [x] 2.3 Share drafts with detailed inspection, inline title alternatives, Skip and title-only actions. Test map, picker, comparison and back navigation, field dependencies and no accidental approval on exit.

- [x] 2.4 UX02: Expose authoritative ownership for default choices, with explicit per-title opt-in for personal originals. Test blank, managed, rider-owned, manual, restored and unknown states, changed alternative, mask toggles and bulk selection. Update the nine-step fixture to choose the personal replacement explicitly and document defaults.
- [x] 2.5 UX13: Implement scoped list and detail shortcuts and visible shortcut hints. Verify Up/Down, Space, Enter, Escape, Left/Right and platform-modified Enter by keyboard. Test composition, editors, map, modal, held key, stale plan and transitions to another route; update keyboard guidance.
- [x] 2.6 UX04: Build reproducible offline 1,000/10,000-route fixtures and correct-frame probes. Verify expected IDs, counts, visible choices and focus, missing-frame rejection and distinct plan-ready measurements before using timing results.

- [x] 2.7 UX22: Implement the mixed-state transitions and document restore versus select-all. Verify exact choices after permutations of disabled categories, excluded routes, mixed and empty rows, personal-only names, Clear all, Select all and offscreen changes.
- [x] 2.8 UX24: Test keyboard scope changes between a two-edit detail and an 842-edit batch, including opening and closing, focus loss, disabled-to-ready transitions, repeat and release. Require zero unintended writes and one scoped save on fresh activation.

## 3. Exact approval and recovery

- [x] 3.1 Extend the application Review preparation path to resolve indexed, authoritative field choices into one manual plan. Test duplicate IDs, out-of-scope fields, altered values, protection, rename chains, cycles and stop dependencies; reject any deletion, unapproved personal rename or silent widening.
- [x] 3.2 Bind the rendered preview and single-use token to the latest draft. Test overlapping preparations, immediate expiry at submission, stale versions, double activation, held keys, dismissal, restart and switching to automatic mode without unintended dispatch.
- [x] 3.3 Execute valid reviewed batches under existing writer, journal and independent verification controls. Use synthetic fault injection before handoff, mid-batch and during readback; test Stop, later invalidation, blocked dependents, uncertain outcomes and no replay after process exit.
- [x] 3.4 Verify mixed per-field outcomes and distinct route totals on one History run, analysis usage counted once, legacy profile reopen, read-only reconciliation and selective restore without crediting unrelated edits. Update recovery documentation.

- [x] 3.5 UX03: Partition independent edits from local blockers before approval and link each issue to its cause. Verify 499 of 500 ready, transitive dependents, independent fields on one route, cycles, zero ready, stale tokens and global blockers. Check History excludes pre-approval omissions from attempted edits. Document the distinction between exclusions and dispatch skips.

- [x] 3.6 UX19: Coalesce preparations and expose actionable disabled, pending and failure states. Test rapid toggles, cancellation, stale completion and retry without writes. Measure final input to usable Save on both fixtures using the display protocol, including debounce, against 500/2,000 ms limits.
- [x] 3.7 UX20: Instrument synthetic batches of 1, 100 and 1,000 routes per design. Compare request counts, journals, verification, elapsed and Stop latency with equivalent individual saves. Test delayed preflight, mid-save cancellation and failed readback; document results and preserve all safety checks.

## 4. Connect the flows

- [x] 4.1 After the shared results and selection work in `streamline-desktop-experience`, connect the explicit Save action to the exact batch and show progress and results in place. Verify one approval for 1, 100 and 1,000 eligible routes, no individual visits or receipts, working Stop and exact History navigation.
- [x] 4.2 Wire Save & next for the displayed route only. Test one activation, advancement only after verification, remaining unchecked choices, focus and final completion, no implicit next save and failure staying in context. Update the offline nine-step workflow and guide.
- [x] 4.3 Exercise saved automatic defaults and simulated daily runs alongside manual drafts. Verify independent categories, manual protections, no foreground deletion and no implicit registration or permission changes.

- [x] 4.4 UX20/UX23: Exercise navigation during a delayed batch, same-job progress and non-overlapping route totals through partial verification. Verify attention-only retention within the approved selection, no resurrection or later scope changes, and no focus theft after leaving detail. Document results and Stop.
- [x] 4.5 UX21/UX25: Align the offline preview tests, native event driver and guide with the revised nine-step contract. Verify explicit personal-title opt-in, a single labeled save covering only route 1000, one-surface comparison and cancel, and verified restoration after reopen. Check both clean and exception labels.

## 5. Integrated qualification

- [x] 5.1 UX04: On both release fixtures record three trials of 30 measured inputs after two warmups per workload. Verify median p95 field ≤50 ms, category and detail navigation ≤100 ms, opening ≤250/500 ms respectively, scrolling ≤25 ms and fewer than 80 live list rows. Record worst samples and plan-ready times separately; never count a missing frame as a pass.
- [x] 5.2 UX18/UX26: Run the maintenance rows of the shared desktop acceptance matrix from the named starting states. Verify two activations to start a configured whole-library update, one to approve a ready batch or save and advance, one fresh decision on membership drift and zero success dismissals. Test pointer and keyboard paths and record any extra required decisions.
- [x] 5.3 Run `make check`, `make test`, workspace Clippy and strict OpenSpec validation. Exercise keyboard-only and large-text flows and record 10,000-route list preparation, editing and scrolling measurements against native display and responsiveness requirements. Separate unverified platform checks from passes and use CI for Windows and Linux.

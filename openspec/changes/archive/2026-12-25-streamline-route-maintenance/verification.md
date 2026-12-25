# Offline Review verification

## Presentation

macOS, Apple silicon, release preview, 1440 × 940, 100% text, 144 Hz, 2× display. Three trials per size, two warmups and 30 measured inputs per workload. Times in ms, nearest-rank p95. Worst is the largest measured sample across trials. Peak live rows: 26 in each trial. The measurement is for the preview binary below, not installed-build or cross-platform release approval.

| Routes | Workload | Trial p95s | Median | Worst | Limit |
|---:|---|---|---:|---:|---:|
| 1,000 | Open | 38.27 / 38.06 / 38.01 | 38.06 | 38.87 | 250 |
| 1,000 | Category | 25.35 / 22.33 / 21.98 | 22.33 | 26.73 | 100 |
| 1,000 | Field | 14.36 / 20.37 / 14.48 | 14.48 | 20.99 | 50 |
| 1,000 | Detail navigation | 27.76 / 28.39 / 28.84 | 28.39 | 31.80 | 100 |
| 1,000 | Field to usable Save | 174.21 / 179.56 / 174.30 | 174.30 | 180.94 | 500 |
| 1,000 | Scroll interval | 7.86 / 7.67 / 8.00 | 7.86 | 8.62 | 25 |
| 10,000 | Open | 38.54 / 42.12 / 38.25 | 38.54 | 42.94 | 500 |
| 10,000 | Category | 26.96 / 27.09 / 27.32 | 27.09 | 27.59 | 100 |
| 10,000 | Field | 48.51 / 36.88 / 37.31 | 37.31 | 52.65 | 50 |
| 10,000 | Detail navigation | 28.57 / 27.70 / 28.16 | 28.16 | 32.70 | 100 |
| 10,000 | Field to usable Save | 1048.29 / 700.59 / 696.72 | 700.59 | 1125.34 | 2000 |
| 10,000 | Scroll interval | 7.56 / 7.46 / 7.27 | 7.46 | 7.67 | 25 |

Reproduce with the release `window-check` preview and the existing macOS `target/capture` recorder, then `python3 crates/desktop/bench/review.py target/review-new-trials` with an unused directory. Keep the preview foreground. Local traces: `target/review-qualification-1`; binary SHA-256 `d8437d54df3fd88367f49d662511e2e604096cbcd4efb0b3fcb700bb3df64006`. The separate exploratory `review-probe-1` runs are not part of this sample. The recorder must see every marker, including the separate ready generation. The driver validates IDs, rendered values, counts, enabled state, focus, scroll position and absence of a write run. `test_review.py` rejects missing markers, duplicate inputs, mismatched display and row overflow. The local service-only probe is not presented-frame latency.

## Execution

`cargo test --frozen --release -p routesmith-application --features synthetic --lib review_execution_costs -- --ignored --nocapture` used independent disposable 1,000-route inventories and a description per approved route. Total workload 700.66 s. Includes preparation, confirmation, journal persistence, independent observation and the resulting snapshot. These are local synthetic service timings, **not** predictions for Komoot. Counts are instrumented at the sandbox boundaries, not inferred network transactions. Readback inventories are included in inventories. These measurements preceded the extra per-phase breakdown publication; repeat on the final release candidate for current elapsed times.

| Approved | Mode | Inventories | Detail reads | Submissions | Readbacks | Journal writes | Seconds |
|---:|---|---:|---:|---:|---:|---:|---:|
| 1 | Batch | 3 | 3 | 1 | 1 | 5 | 0.252 |
| 1 | Individual | 3 | 3 | 1 | 1 | 5 | 0.330 |
| 100 | Batch | 201 | 300 | 100 | 100 | 302 | 7.039 |
| 100 | Individual | 300 | 300 | 100 | 100 | 500 | 26.892 |
| 1,000 | Batch | 2,001 | 3,000 | 1,000 | 1,000 | 3,002 | 175.814 |
| 1,000 | Individual | 3,000 | 3,000 | 1,000 | 1,000 | 5,000 | 481.911 |

Stop after the first verification, without delay / with 20 ms per provider inventory: synchronous job acceptance took 375/208 ns, 292/459 ns and 208/250 ns at 1, 100 and 1,000 routes respectively. These are in-process callback timings, not pointer latency. Time from Stop to terminal service return was 144.90/76.28 ms, 94.24/113.23 ms and 132.01/145.53 ms. Each issued exactly one submission and one independent readback. A one-route run was already verified. Additional tests interrupt before inventory, during readback, inject failed readback with read-only reconciliation after reopen, and reject a rename to verify dependent exclusion and selective restore.

## Final critical review

Two regressions were reproduced with failing desktop assertions before the fixes. A duplicate keeper with only a personal title selected displayed “Exact copy · No edits” despite the one-edit plan. A description-only Update offered cached title alternatives from an earlier analysis. `exceptions_and_personal_only_fields_have_no_bulk_authority` now checks both the collapsed row and Save count, and `one_route_review_never_inherits_cached_fields_or_other_routes` checks that the title picker is absent. `expiry_drops_only_expired_draft_fields` also verifies that expiring a title exits title-only mode while preserving the remaining choices. No change to execution authority or the stored data format was required.

## Interaction

- The [shared activation matrix](../2026-12-25-streamline-desktop-experience/verification.md) separates pointer, keyboard, navigation and picker costs. `one_batch_activation_at_every_execution_size` ran in 222.06 s (`cargo test --frozen --release -p routesmith-native --lib one_batch_activation -- --ignored`). At 1, 100 and 1,000 routes, a single button activation saved one description per route, produced only one additional run, charged zero AI requests and linked to the exact run without an inspection or acknowledgement.
- `superseded_and_failed_preparations_never_submit` toggles a category three times during debounce, attempts a pending shortcut and a stale generation, injects a failed result, retries and dismisses. Only the analysis run exists. `exact_authority_and_verified_batch_are_single_use` also rejects a concurrent publication into an occupied slot, reopening and replay.
- `verified_revision_retains_exclusions_not_personal_authority` checks remaining evidence after a real synthetic description save. `final_save_does_not_open_an_unrelated_first_route` covers advancement when an updated proposal leaves the list and ending on the last route with 98 others remaining. `text_input_map_and_queue_do_not_authorize_review` checks the text-input preference flag, editor focus, expanded map and queue dialog. This is synthetic key dispatch, not a platform IME certification.
- `late_verified_save_preserves_the_run_being_read` deliberately holds presentation of batch and detail execution while navigating to History. The previous run and focus stay put. Four and eight routes respectively remain selected; the receipt opens the exact new run. `review_stop_during_readback_confirms_only_the_sent_route` separately exercises the actual provider checkpoint and disjoint counts. `maintenance_subtracts_only_verified_routes_from_the_original_selection` checks selection generation, partial and unissued outcomes.
- `automatic_defaults_and_daily_never_consume_a_manual_personal_rename` runs saved automatic settings and a simulated daily worker with an outstanding personal rename. Only descriptions change, the old token is rejected, and neither policy nor registration changes. The full category/permission matrix and foreground deletion tests are separate.

- `held_shortcut_cannot_cross_the_842_edit_boundary` uses 421 synthetic routes. It checks down, repeat and release across list and detail transitions, blur and disabled-to-ready changes, then one fresh two-edit save.
- `batch_landing_shares_choices_and_saves_only_the_visible_decision` checks large-text batch presentation, zero after Clear all, personal opt-in across inspection, one save covering two routes and seven still selected.
- `nine_step_offline_workflow` and native `--workflow` check the explicit personal title on route 1000, one save, exact History and selective restore. The next check covers eight routes because the verified save removed only route 1000 from selection.
- `--layouts` covers metric and imperial, 100% and 150% text. No Windows or Linux execution was performed locally.

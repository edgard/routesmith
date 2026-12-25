# Offline desktop acceptance

macOS, disposable accounts, no real providers, scheduler registrations or cloud writes. GPUI tests exercise pointer and keyboard commands, rendered control names, focus and resulting data. These are not spoken screen-reader trials. The native Preview exercises the rendered window separately. Windows and Linux execution belongs to CI.

## Interaction matrix

Count from the ready control, excluding typing, navigation and wait time. A chord is one activation. Setup and success rows count mandatory dismissals. A selected route is not permission to change it.

| Starting state → outcome | Pointer | Keyboard | Evidence |
|---|---:|---:|---|
| Reopened valid profile → usable Library | 0 | 0 | `offline_account_and_reopen_use_only_the_disposable_store`, `nine_step_offline_workflow` |
| Successful first sign-in → Library | 0 | 0 | `first_login_opens_library_and_services_are_opt_in` |
| Idle Library → refreshed snapshot | 1 | 1 | `nine_step_offline_workflow`, `keyboard_interaction_budget_from_ready_controls` |
| Visible route → toggled favorite | 1 | 1 | Same tests; route 997, persisted assignment |
| Configured Library, no selection → all-active analysis | 2 | 2 | Update all active routes → Find improvements; nine checked, no selection created |
| Ready batch → approved writes | 1 | 1 | `one_batch_activation_at_every_execution_size`, keyboard matrix (10 edits, five routes) |
| Ready detail → verified changes and advance | 1 | 1 | `nine_step_offline_workflow`, `focused_batch_and_detail_keys_never_transfer_approval` |
| Pair action → summary and full comparison | 1 | 1 | `compact_duplicate_entry_returns_to_list_and_its_button`, keyboard matrix |
| Success → usable workspace | 0 | 0 | `inline_receipt_preserves_focus_and_keyboard_details`, `successive_results_replace_the_receipt_not_recovery_or_attention` |
| Tag then move 35 matching routes | 0 reselections | 0 reselections | `organize_thirty_five_without_reselection`, `keyboard_tag_then_move_without_reselection` |

Navigation is not free. In the 1440 × 940 sequential keyboard trial, reaching Refresh, favorite 997, Duplicates, Update all and its submit control took 21, 17, 30, 40 and 1 Tab presses respectively. Batch focus was automatic. The 35-route trial took 54 Tabs to Tag, 2 to the tag, 3 to Apply, 1 to Move and 2 Down presses to Kraków. These are sequential traversal counts, not minimum paths or activation counts. Review itself supports direct row navigation and scoped Save without a tab walk.

## Extra decisions and safety

- Membership drift returns to the updated scope with one fresh decision, no automatic retry. Missing AI credentials require choosing setup or a one-run exclusion. Automatic writes and deletion still require the appropriate separate authority.
- GPX: open Export, review and choose a folder, complete one native picker interaction, then explicitly confirm the file count or Keep both for a collision. No success dismissal. `gpx_picker_authority_conflicts_and_late_files` simulates both picker authorities and late races; `saved_search_export_keeps_tracks_and_exposes_the_report` checks contents, conflict names, keyboard and report. No shipping picker shortcut was qualified; OS picker clicks and spoken labels were not measured.
- Backup save and restore each open one picker directly; restore still requires Replace organization. Cancellation and foreign-account rejection do not change assignments. Duplicate inspection never grants deletion. Keep both for now does not revoke a daily grant.
- `progress_cannot_outlive_a_short_job` covers 199/200/201 ms. `progress_follows_the_job_not_the_workspace` exercises a held job through History, Settings, filtering and job replacement; independent controller tests cover contention, Stop and grant withdrawal. Attention remains reachable beyond another success, separately from unresolved recovery.
- The empty-account, empty Archive/search, missing-home, stale refresh, interrupted History, preferences, backup and comparison tests check the relevant retry, reset, navigation or cancellation paths. Reduced motion and large text are tested independently of provider latency.

## Final local checks

`make check`, `make test` (498 Rust test executions passed, 14 ignored by default, 26 Python tests passed), `cargo clippy --locked --workspace --all-targets --no-deps` and `git diff --check` passed. Strict OpenSpec validation passed for both UX changes and all seven main specs. The separately selected execution and presentation benchmarks are not included in the default counts.

Built `cargo build --frozen --release -p routesmith-native --no-default-features --features window-check --bin routesmith-native-preview`. The macOS preview passed the no-argument window and focus smoke, `--workflow`, `--layouts` and `--map-walk`. Layout checks include metric and imperial, compact and wide windows and 100% and 150% text. Regression fixes during verification included the disposable-worker session initializer, stale approvals, late History navigation, singular counts and identifying offline results. No installed-build qualification, live service, real timer, Windows or Linux pass is claimed.

See the [Review measurements](../2026-12-25-streamline-route-maintenance/verification.md) for per-size execution, presentation budgets and synthetic-only limitations.

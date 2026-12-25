# Tasks

## 1. GPX batch identity

- [x] 1.1 Add export fixtures with an occupied destination, same-title tracks, case variants, composed/decomposed accents, full case folds and a skipped namesake. Verify the current collision and inspect each file's actual coordinates.
- [x] 1.2 Land L01 before R04–R05: freeze the ordered ID/name manifest at preview, reserve canonical caseless keys including fallbacks and return structured per-ID outcomes. Verify late conflicts, unchanged original bytes, failed verification and cancellation with the export and desktop tests. Document Keep both in docs/guide.md.

## 2. Geographic membership

- [x] 2.1 Replace planar proximity with finite spherical arc distance. Test the polar example, exact boundary, outside endpoints, repeated points, antipodes, antimeridian and disconnected segments.
- [x] 2.2 Verify built-in, live and saved results in both unit systems after changing home; compare release index rebuilds with home enabled on the same mixed fixture and host (one warm-up, median of ten runs, no more than 15% above the pre-change baseline). Record timings and verify near-antipodes separately from exact antipodes.

Release `mixed_home_rebuild`, same macOS arm64 host, home (50°, 20°), 5 km, one warm-up and ten trials: baseline median 86.74 ms; spherical median 84.37 ms (limit 99.75 ms).

## 3. Saved folders

- [x] 3.1 Propagate home dependencies through saved scopes. Test reverse-ordered chains with a missing home and confirm setup retains scope and recomputes matches.
- [x] 3.2 Distinguish an empty Archive root from an empty saved subset. Verify headings, reset actions and absence of maintenance controls in List and Grid.
- [x] 3.3 Gather all direct deletion blockers. Test two direct references and a nested one, unchanged assignments on refusal and readable guidance at narrow widths.

- [x] 3.4 Verify `old_gravel_scopes_still_filter_without_a_builtin_shelf` and a restored legacy search. Confirm archived and exactly 50 km routes stay excluded and no built-in shortcut appears.

## 4. Integration

- [ ] 4.1 Run `make check` and `make test`; verify a saved search can select matching routes and export the correct GPX tracks despite filename conflicts. Exercise Unicode collisions on macOS, Windows and Linux; verify keyboard access to full mappings and blocker lists at 1024×720 and 150% text.

macOS arm64: `make check`, `make test` (434 Rust test executions passed, 11 ignored; 25 Python tests passed), and workspace Clippy passed. The GPUI harness exercised the saved-search export, coordinate comparison, keyboard report and blocker list at 1024×720 and 150% text. Pending: native Windows and Linux runs of `export::tests::reservations_include_skips_case_and_unicode_equivalents` in the package matrix.

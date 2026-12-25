# Design

## Context

Source audit, not a live desktop or Komoot reproduction. The release application library suite passed (83 passed, 3 ignored). Findings below are traced from source; the polar distances were independently calculated. See proposal.md for scope.

| Priority | Evidence and consequence |
| --- | --- |
| P1 | `crates/application/src/export.rs` preview allocates names together but save retries suffixes independently. With Ride.gpx occupied, the first Ride can take Ride (2).gpx; a second unverified Ride then reports that very name skipped. Existing files are protected, but a rider can pick the wrong track. Current tests separate duplicate previews from destination conflicts. |
| P2 | `crates/desktop/src/model/thumbnails.rs:21` scales longitude by home latitude. In the polar spec example the projected nearest endpoint is 58.22 km away versus 42.96 km on the sphere. Both endpoints project outside and the segment is rejected. `crates/application/src/models.rs` accepts these coordinates. |
| P2 | `crates/desktop/src/library/rows.rs:541` checks only live proximity and the literal near root. An inherited filter with no home returns zero matches without setup guidance. |
| P3 | `rows.rs:572` treats every archived shelf with zero rows as an empty Archive, even when only a saved criterion excluded the routes. |
| P3 | `crates/domain/src/library.rs` uses the first matching dependency in Edit::Delete. Multiple direct references force repeated attempts to learn all blockers. |

Decision: keep Gravel under 50 km retired. Retain the hidden `gravel` base in query validation and resolution for existing searches and backups, as in `crates/desktop/src/model.rs`. No query migration or sidebar change is needed.

## Goals / Non-Goals

Keep batch results traceable, derive UI guidance from the same scope as membership, and retain existing query formats. Do not change remote verification, map rendering, scheduling or the rules for which collections can be deleted.

## Decisions

1. L01 owns the shared GPX contract. Allocate once at preview, not again at write. Retain the immutable account, snapshot version and ordered (route ID, preview filename) entries with the single-use token. Return one structured result per entry: ID, preview name and either published filename or skip reason. R04–R05 consume this contract after L01 lands. Use NFD → Unicode default full case fold → NFD on each complete sanitized candidate including suffix and extension, without changing display spelling. Reserve all preview keys and published fallback keys. Only the owning entry can use its original candidate. Retain atomic no-clobber and bounded retries; a directory scan alone cannot handle races.
2. Use shortest great-circle arc distance on the existing 6371.0088 km sphere rather than a latitude cutoff for the planar approximation. Check endpoints and the nearest point on the finite arc, not the infinite great circle. For coincident or exactly antipodal endpoints use endpoint evidence only. Determine these cases from normalized coordinates, not a coarse angular cutoff; use stable vector angles for near-antipodes. Keep real segment boundaries and share one membership calculation per route.
3. Propagate a requires-home flag alongside Archive ancestry during saved query resolution in `model/query.rs`. Combine it with the live filter in `library/rows.rs`; keep loading, error and empty inventory states ahead of setup. Use actual Archive root counts for global emptiness. Avoid retraversing the query graph per render.
4. Collect direct blockers in collection order before mutating organization. Present all names and removal guidance, not a transitive list that could suggest unnecessarily deleting unrelated folders. Ensure long lists remain readable.

## Risks / Trade-offs

- More spherical arithmetic per edge → precompute home terms and compare index timings on the existing large fixture.
- Filesystem equivalence varies → use the same portable comparison on every host and rely on no-clobber for additional filesystem conflicts; never promise a fixed suffix.
- Longer messages → verify the desktop can display complete results and dependency names at narrow widths.

## Migration Plan

No persistence migration. Rebuild derived memberships on snapshot load. Rollback restores the prior binary without modifying prior exports or saved definitions.

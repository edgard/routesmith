# Final native code audit for 1.1.0-rc.1

Routesmith lets a rider organize planned Komoot rides, review proposed edits and recover interrupted work. The reference workload is one rider with up to 10,000 routes, a foreground window and a daily worker sharing the same profile. The audit followed those paths from the GPUI controls through Rust services, storage and packaging. It also checked the boundary between testing a build and releasing it.

## Issues resolved before qualification

1. **Keep Update inside its selection.** The current UI already sent a selection. The [service](../crates/application/src/service/jobs.rs) still exposed an older whole-library command and the [planner](../crates/application/src/mutations.rs) relied on its caller to filter IDs. Restricted the old command to tests and fixtures, kept the scheduled entry point internal in production and bound the plan to the selected IDs and operation type. Review cannot remove a route. Duplicate review accepts one removal and no edits. [Regression tests](../crates/application/src/recovery/authority.rs) cover mismatched operations, stale selections, changed targets and unselected routes.
2. **Publish complete files.** Backups and scheduler registrations previously wrote directly to the final name. An interruption could leave a partial backup or an unrecognizable scheduler file. The [shared writer](../crates/adapters/src/store/private.rs) now writes privately in the same directory, syncs the file and publishes without overwriting. The test injects a failure after writing partial content and checks retry and collision behavior. A hard kill can leave a private temporary file.
3. **Check the archive that users receive.** A local package could skip the CI feature check. The [packager](../crates/desktop/package.py) now checks the connected dependency graph for both executables and verifies the extracted, ad hoc signed app before replacing the output. [Regression coverage](../crates/desktop/bench/test_report.py) includes a synthetic dependency rejection.
4. **Separate candidate preparation from publication.** The [workflow](../.github/workflows/release.yml) promotes the verified Apple silicon ZIP without rebuilding it or sending it to Apple. Publication checks provenance, version, tag, reviewed ZIP digest and exact contents before signing the manifest. Offline fixtures exercised valid and invalid dispatches, wrong run metadata, changed content, a symlink and an extra file. A hosted candidate is publicly accessible.

## Additional fixes

5. **Account for outbound attempts.** Disabled implicit HTTP retries in the [analysis client](../crates/application/src/analysis/remote.rs). The application retains its explicit request accounting, pacing and backoff.
6. **Keep isolated tests predictable.** The [scheduler test](../crates/application/src/schedule/tests.rs) now closes input and waits for the child even when a service call returns an error. The [offline provider](../crates/application/src/mutations/provider.rs) stores its large request indirectly. Both production and all-target Clippy checks run cleanly with warnings denied.
7. **Keep map loading and privacy consistent.** The Library, track inspector, Update review and duplicate comparisons use the [same interactive map](../crates/desktop/src/library/map.rs) at both sizes. Switching away cancels outstanding tile work. Small route drawings stay local. When every visible tile fails to decode, [the renderer](../crates/desktop/src/tiles.rs) now reports that only tracks are available. A [regression test](../crates/desktop/src/tiles/tests.rs) checks that this state triggers no additional reads.
8. **Use one hover style.** Inline buttons now use the built-in GPUI Kit hover treatment. The duplicate hover registration previously triggered a debug assertion when opening maps and other screens.

## Verification boundary

The [assessment](../crates/desktop/READINESS.md) records the source, test inventory, local archives and runtime evidence. The [release procedure](release.md) covers ad hoc signing, download verification and upgrade checks. Local verification cannot establish automatic Keychain access across builds or hosted scheduler behavior. The packaged app rendered live OpenStreetMap tiles for sample rides in an isolated profile. The unattended checks stopped at Keychain before sending an AI request. The original evaluation treated Intel Macs, Linux and Windows as best-effort hosted targets. See the [current release checks](verification.md#release-checks) for supported targets.

## Live provider check

The native 1.1.0-rc.1 candidate confirmed access to the saved Komoot, AI and NextGIS credentials. Its first title-only reviews stopped before contacting OpenAI and applied no edits.

Replaying the same coarse query isolated the failure. Public Overpass returned HTTP 502. NextGIS responded with HTTP 200 in 0.4 seconds and returned 65 named nodes with Wikidata IDs. Routesmith requested 65 but discarded the entire response above 64, so it never checked those IDs.

The [fix](../crates/application/src/analysis/remote.rs) ranks candidates locally by distance to the track, checks up to 40 against Wikidata and keeps up to 12 distinct verified names for title analysis. A capped sample cannot supply a stop. A timeout reported inside an HTTP 200 response now triggers the opted-in fallback. A successful empty response stays empty and shares nothing with NextGIS.

With one-time Keychain access, a separate local client sent a single paid request to OpenAI using the app’s title prompt, Chat Completions format and fictional ride facts. The default `gpt-6.3-astra` model returned HTTP 200 and JSON with a title containing the supplied place, an alternate and a numeric score. Usage was 100 input tokens and 31 output tokens.

The local rebuild passed all 396 Rust test executions and 25 reporting tests in `make test`. Nine Rust tests are excluded by default. The [provider tests](../crates/application/src/analysis/remote/tests.rs) cover the same 65-node response from Overpass directly and from NextGIS after HTTP 502. Both paths preserve the nearest verified name and withhold the stop. A full valid primary response makes no NextGIS request. The tests also cover a timeout inside JSON and an empty primary response. A live public sample timed out and a single-node control returned HTTP 502, so the direct success case was verified offline.

After fresh Keychain authorization, the rebuilt native app completed a title-only review of one test route. The route evidence credited NextGIS and Wikidata. History recorded three AI requests, 523 input tokens, 244 output tokens and no edits. The candidate passed the place and title checks but failed the [final rating check](../crates/application/src/analysis/remote.rs). That build did not retain the score or reason. The app correctly withheld the suggestion. This verifies fallback discovery and AI review through the native interface. It does not establish that a title was accepted or saved.

## Title review follow-up

The earlier final check rated the main and alternate titles together. Its result cannot identify which title caused the rejection. The revised check asks for separate scores in the same request. The main title still has to pass its own checks. An alternate without a passing final score is withheld. For rejections, History stores app-written explanations, including the failing stage and a valid low score where available. Provider text is never copied into the explanation.

The rebuilt native app completed a title-only review of the same single test route. NextGIS and Wikidata supplied evidence. The app presented two options in Compare titles. Both emphasized the same nearby landmark, which may be less useful to riders than the wider route. History recorded three AI requests, 664 input tokens, 170 output tokens, one route with a proposal and zero edits. Neither option was applied.

The rejection path was exercised offline. At 150% text size the native test followed a low score from the result dialog to History and Run details. The full suite passed 397 Rust test executions and 25 reporting tests, with nine Rust tests ignored by default. This check does not renew release qualification.

## Landmark selection on a long tour

The native title review now samples up to six map cells by distance ridden, excluding gaps between track segments. It favors distinct areas along the ride and still checks map labels against Wikidata. Offline tests cover uneven sampling, a minor sight that remains eligible as a stop, and exact matching of two verified names joined with an ampersand. The full suite passed 400 Rust test executions and 25 reporting tests, with nine Rust tests ignored by default.

On the first title-only review of a tour over 200 km, NextGIS and Wikidata supplied evidence. The final review scored the draft 25/100 for unsupported wording. History recorded three AI requests and zero edits. Rejected wording is not retained, so the exact cause is unknown. The revised prompt asks for an unordered pair of nearby names to avoid implying endpoints. The minimum score remains 80.

The second review of the same tour credited NextGIS and Wikidata. Both proposed pairs passed the existing checks and appeared in Compare titles. The two options shared one place and differed on the second. History recorded three AI requests, 470 input tokens, 126 output tokens, one proposal and no edits. A single tour verifies the workflow but cannot establish a general preference for the new titles.

## Landscape weighting

Title reviews now look for named rivers, ranges and national parks in the same approximate map cells as point landmarks. Lines and boundaries can supply verified names but cannot supply stops. Two or more verified landscapes take priority over settlements. With one landscape, the review can still pair it with a nearby town. An explicit title review refreshes an older ranking once without expiring description or stop evidence. The ranking change alone does not trigger paid requests during browsing or scheduled updates.

Offline checks passed 402 Rust test executions and 25 reporting tests, with nine Rust tests ignored by default. Application Clippy passed with warnings denied.

A fresh title-only review of the same tour over 200 km produced two landscape pairs in the native Compare titles dialog. The primary paired a river with a mountain range. The alternate paired the same river with a lake. The saved evidence matched both displayed suggestions and credited NextGIS and Wikidata. History recorded one route checked, three AI requests, 572 input tokens, 102 output tokens and no edits. Neither suggestion was applied.

## Comparing title suggestions across ride lengths

The title review now ranks local parks and woods higher on rides under 30 km. Mountain ranges are excluded below 30 km, serve as a fallback on intermediate rides, and compete directly with other features from 100 km. These thresholds are heuristics. The coverage estimate counts distinct sampled map cells containing the same named feature. It does not measure kilometres ridden beside a river. Multiple map objects for a single feature in one cell count only once.

Names used in other library titles and primary suggestions receive a penalty. This comparison runs locally. The app selects names sharing a Wikidata label language and accepts an exact name or two names joined by an ampersand. A reverse-geocoded name without language evidence can stand alone. The new ranking takes effect on the next explicit title review.

The offline suite passed 404 Rust test executions and 25 reporting tests, with nine Rust tests ignored by default. Application Clippy passed with warnings denied.

Four separate title-only reviews in the rebuilt native app each returned two choices. The saved title version and check time matched the new analysis for every route. Three reviews used NextGIS and the fourth used the primary map provider. All four credited Wikidata. History recorded 12 AI requests, 2,045 input tokens, 480 output tokens, no skipped fields and no edits.

The mixed-language pair disappeared. Three primary titles changed and one stayed the same. Two primary titles still shared a feature. The shortest ride still received a broad park name and the longest lost a distinctive range from its first choice. These runs demonstrate the ranking tradeoffs on four rides. They do not establish an overall improvement in title quality.

## Geographic prominence

The ranking gives national parks extra weight from 30 km and mountain ranges extra weight from 100 km. For natural features it also counts Wikipedia editions linked by [Wikidata](https://www.wikidata.org/w/api.php?action=help&modules=wbgetentities) in the same six languages used for label checks. The bonus is capped at two points under 30 km, four under 100 km and six thereafter. This estimates recognizability and can favor features documented in those languages. It uses the existing public ID request. An article cannot substitute for a verified name or prove a visit.

Offline checks passed 405 Rust test executions and 25 reporting tests, with nine Rust tests ignored by default. Application Clippy passed with warnings denied.

Four new title-only reviews on the same rides returned two choices each in the native comparison dialog. Evidence version 3 and the check timestamps matched all four History entries. All four credited NextGIS and Wikidata. History recorded 12 AI requests, 2,020 input tokens, 453 output tokens, no skipped fields and no edits.

Both choices stayed the same on the two shorter rides. The third primary reversed the same pair of rivers and the alternate paired a different river with the same forest. The longest primary restored the river and mountain range pairing. The previous run for that ride used the primary map provider, so differences in available features and model output could also have affected the result.

## Short local rides

In version 4, the title search for rides under 30 km included neighbourhoods, bridges, castles, viewpoints and named water features in the same approximate map cells. Compact features get priority when their map bounds come within 250 m of a recorded point. The diagonal limit is a quarter of the ride distance, clamped to 750 m through 3 km. Enclosing parks and other large areas serve as fallbacks. A bounding box can overstate proximity and can never supply a stop.

An exact whole-name match in the existing title gives a verified local name extra weight. This comparison stays on the device. Rides of 30 km or more keep the previous ranking. The next explicit title review refreshes older evidence.

Offline checks passed 407 Rust test executions and 25 reporting tests, with nine Rust tests ignored by default. Application Clippy passed with warnings denied.

All four native title reviews returned two choices. Version 4 evidence matched the four new History timestamps and the displayed suggestions. All four used NextGIS and Wikidata. History recorded 12 AI requests, 1,974 input tokens, 435 output tokens, no deferred fields and no edits.

The short ride changed from a regional park and river to the river and a local park, preserving both landmarks in the existing title. The alternate combined the river with a neighbourhood. Both choices stayed identical on each of the three longer rides. Only one live ride exercised the new ranking.

## Short urban title review

The previous five reviews preserved a place from the original title on only one ride. Replaying provider evidence exposed three gaps. Local map names could differ from longer Wikidata labels, an exact label in another language could disappear during language selection, and a dense cell could fill its 12 places with ways before returning a lake relation.

Version 5 checks exact aliases and corroborating Wikipedia article links for local areas. The 40-candidate verification limit remains. Short rides allow up to 24 features per cell and fill spare samples at the furthest point and start within the existing six-cell limit. Ranking considers distance to points or bounding boxes, length of nearby track segments, the furthest point on loops and starts shared with at least two other rides. The current title stays local. A concise pair with a verified place survives review, as does a title whose verified landmark the draft drops. A retained title is marked checked and the reason is recorded. Bounding boxes approximate proximity and cannot verify stops.

### Repeatable comparison outside the desktop

The ignored `analysis::remote::tests::trial::urban_trial` test reads the active desktop library. It uses a temporary store for pacing and never applies changes or writes to desktop History. Use a private absolute `ROUTESMITH_TRIAL` directory outside version control. The map and Wikidata responses identify areas of rides. Each run takes one to fifteen unique original titles at any distance on standard input as JSON pairs, for example `[["Example ride", []]]`.

Build the test executable with `cargo test --frozen --release -p routesmith-application --lib --no-run`. Run the resulting executable with `--ignored --exact analysis::remote::tests::trial::urban_trial --nocapture`. The `TRIAL_MODE` variable selects the operation.

- `maps` requests approximate map cells from public Overpass and public identifiers from Wikidata, saving missing responses by query digest. After a public lookup fails, `fallback` can fetch missing responses with the configured NextGIS item if the rider has enabled it. `verify` completes missing Wikidata files from existing maps. Use a fresh private directory when changing the candidate set or requested Wikidata properties.
- `rank` uses only those local files and the library. `blind` clears the original title on a copy before selecting candidates, so the ranking has to rediscover each landmark. Both modes require cached Wikidata evidence for every shortlisted ID and make no AI requests. Rebuild this executable for ranking changes.
- `paid` uses the listed, verified names from the ranking as the second element in each pair. It runs the three title stages against OpenAI with the saved model settings. Keep a separate unchanged copy of this executable for repeated paid comparisons. Replace it when the prompt, verification rules or generation code change. Keychain access belongs to that build. The paid test reports drafts and local retention decisions. Desktop conflict checks still run separately before edits.

### Five-ride replay

The public Overpass requests needed longer timeouts and retries outside the app. NextGIS was used during diagnosis. The final replay used five public Overpass responses and Wikidata, and produced identical shortlists across two local builds. The pinned generator made 15 paid requests with 2,462 input and 497 output tokens. Three primary titles retained a landmark from the original and passed the local comparison. Two original pairs were kept, one because the draft reversed the order and one because a second feature was missing. The three primary choices and two eligible alternatives did not conflict with existing library titles or cached suggestions. History and the five original titles remained unchanged.

The native suite passed 411 Rust test executions and 25 reporting tests. Ten Rust tests were ignored by default, including the opt-in trial. Application Clippy passed with warnings denied.

### Version 6 geometry checks

Both the map query and the local filter missed greens tagged `landuse=village_green`. Short rides now use edges and polygon interiors, including holes, to measure proximity. Bounds classify size only. Each cell can return 24 detailed features and 12 larger features. Missing local geometry gives no proximity credit. The search still checks at most 40 candidates with Wikidata. For multiple outlines or paths with the same public ID and name, it checks all available article links.

Continuous track legs are sampled at about 25 m or closer, with at most 128 subdivisions per leg. Only features within 250 m qualify as local. Length within 100 m and proximity within 100 m of the furthest point on a loop affect ranking. Interpolation never establishes a stop. A separate line and polygon check found one feature 323 m away whose bounding box came within 93 m. The omitted green had about 3.37 km of track within 100 m on the longest ride.

All five rides used fresh Overpass and Wikidata responses. The public map requests needed retries and longer timeouts outside the desktop. With original titles hidden, the first two names recovered both landmarks on the shortest and longest rides. With titles visible, two existing pairs were retained locally before AI access. The unchanged, authorized generator used the three remaining verified pairs. The three primary drafts matched the previous run. One alternate changed. The three primary and two alternate drafts cleared the library conflict check. No edits or History entries were made.

The native suite passed 414 Rust test executions and 25 reporting tests. Ten Rust tests were ignored by default. Application Clippy passed with warnings denied. The opt-in ranking and blind replays passed separately.

## Version 7 mixed-distance review

The 30 km cutoff used to remove priority and retention for verified names in the original title. Those checks now apply at all distances. Local features on longer rides also use Wikidata aliases. A shortened local qualifier can match a longer alias when the label ends the map name and the same-language article agrees. An enclosing class 5 protected landscape is regional context and gets no bonus for spanning multiple cells. National parks keep their base weight. On longer loops a close pass within 100 m of a recognizable place in the outer quarter of the ride’s radial extent can distinguish the ride. That ranking signal never authorizes a stop. The shortlist reserves space for the leading name and separator under the 50-character limit.

The trial used 15 new rides spanning 17 to 139 km. Five were held out for the first check and informed later refinements. Every public request failed or timed out on the first attempt. Slower public retries and the configured NextGIS fallback supplied the maps. The trial ranked each ride independently against the same library, replayed with the source title hidden and checked conflicts across the combined results. Four originals were retained before AI use. In the first paid pass five rides received the identical landscape and river title. The final pass had 11 distinct primary drafts with no exact library conflicts. A stronger repetition penalty displaced better-supported features in offline testing and was discarded. All five earlier urban shortlists stayed unchanged.

Across iterations the pinned generator used 57 paid requests with 9,561 input and 2,232 output tokens. Unchanged inputs reused paid results. The final 11 shortlists matched the inputs of the retained drafts. The same river featured in eight primary drafts. Six approximate map cells can miss defining landmarks, especially on longer rides. Distinct titles alone do not establish better descriptions. No edits were applied and History was unchanged.

The full run passed 418 Rust test executions and 25 reporting tests. Ten Rust tests were ignored by default. Application Clippy passed with warnings denied and the workspace formatting check passed.

## Version 8 long-ride landmark review

On rides of 30 km or more, title analysis adds up to six rounded areas to the existing Overpass request. Track distance determines the sections. The search respects segment breaks and skips oversized sections. It checks settlements, selected historic sites and waterway members against the track locally. The extra evidence cannot supply stop coordinates. The existing limit of 40 candidates for Wikidata remains. An unlinked waterway relation can preserve a matching original locally when the track passes close to a main member. It cannot provide a new name to the model.

The comparison repeated the same 15 rides outside the desktop. Twelve used new map responses from public Overpass retries and the configured NextGIS fallback. The three shorter rides reused map evidence. The two longest rides previously had about 9% and 8% of recorded points inside the sampled cells. The new search areas covered all recorded points on all twelve longer rides for the extra feature types. One historic-site group reached its 36-result cap with 48 matches. Coverage of the track does not imply exhaustive results.

With the current title hidden, the top three included at least one original name on seven of twelve longer rides, up from three. Whole-name matches across those rides rose from three to nine. Two previously matched names dropped out of the blind top three. In ordinary review both remained available. Five earlier urban controls kept identical shortlists. An overly broad destination bonus displaced a defining historic site. Restricting the bonus to close passes by towns and villages on the far side of a loop recovered it.

Nine originals were retained locally, up from four. Six distinct primary drafts remained, with no exact library conflicts. The most repeated river appeared in two of six drafts, down from eight of eleven. Each changed input was regenerated. The final replay matched the retained paid inputs. The trial used 27 paid requests with 4,446 input and 996 output tokens. No changes were applied and History was unchanged.

The full run passed 421 Rust test executions and 25 reporting tests. Ten Rust tests were ignored by default. Application Clippy passed with warnings denied and the workspace formatting check passed.

## Final Apple silicon recheck

The provider audit found that a protected title could still trigger precise geocoding. The review now skips that transmission when map evidence already protects the title. A matching unlinked waterway can settle a title-only review locally. If a simultaneous stop lookup needs Wikidata and fails, the original title stays protected. The final rating step also excludes alternate drafts that simply reverse the same two names. Regression tests exercise all three cases.

The connected analysis tests replayed the same 15 cached rides. All shortlists and retention decisions matched the prior comparison with no new paid calls. A fresh History capture exposed a singular count displayed as plural. The final build corrects the pair and token labels. All 108 layout records matched the prior measurements and the workflow produced 50 additional captures.

The [qualification record](../crates/desktop/READINESS.md) covers disposable accounts and the previous native 1.0.0 ZIP. The published 1.0.0 DMG is a different product build. No sign-in, account changes, real scheduling or remote writes were part of this recheck. The local ZIP uses ad hoc signing. Actual account access can require fresh Keychain permission after installation.

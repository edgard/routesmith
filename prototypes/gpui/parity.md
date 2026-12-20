# Apple silicon desktop parity

The scenario names below come from the six production specifications and the migration delta. The migration deltas replace superseded requirements. Two inherited scenario names retain the earlier terminology for traceability. The reference column points to native tests and shared service checks. The final column identifies the strongest evidence from the Apple silicon run. Use the [test names](measurements/migration/checks.json), [layouts](measurements/migration/layouts.txt), [events](measurements/migration/events.txt), [installed checks](measurements/migration/installation.txt) and [decision](READINESS.md) together.

- **Installed** exercises the directly launched executable in locally signed copies with disposable profiles. **Window** exercises a real Preview window. **Native** exercises GPUI or its controller using the same Rust views with simulated services.
- **Shared** exercises the Rust service or adapter used by the connected desktop and worker. It covers the indicated business rule only. A service result alone cannot certify interaction with a native control or a live provider.
- **Decision** checks the scoring and mandatory evidence rules. **Deferred** is outside the Apple silicon target. No reference link alone counts as evidence.

## daily-sync

| Phase | Requirement | Scenario | Reference tests | Apple silicon evidence |
| --- | --- | --- | --- | --- |
| M3 | Optional daily updates | Schedule an account | [tests.rs](../../crates/application/src/schedule/tests.rs) | Shared · schedule registration, local dates and claims |
| M3 | Optional daily updates | Independent preferences | [tests.rs](../../crates/application/src/schedule/tests.rs) | Shared · schedule registration, local dates and claims |
| M3 | Optional daily updates | Local date changes | [tests.rs](../../crates/application/src/schedule/tests.rs) | Shared · schedule registration, local dates and claims |
| M3 | Optional daily updates | Change a schedule | [tests.rs](../../crates/application/src/schedule/tests.rs) | Shared · schedule registration, local dates and claims |
| M3 | Optional daily updates | Delayed trigger | [tests.rs](../../crates/application/src/schedule/tests.rs) | Shared · schedule registration, local dates and claims |
| M3 | Optional daily updates | Concurrent or interrupted trigger | [tests.rs](../../crates/application/src/schedule/tests.rs) | Shared · schedule registration, local dates and claims |
| M3 | Optional daily updates | Scheduler unavailable | [tests.rs](../../crates/application/src/schedule/tests.rs) | Shared · schedule registration, local dates and claims |
| M3 | Optional daily updates | Remove a schedule | [tests.rs](../../crates/application/src/schedule/tests.rs) | Shared · schedule registration, local dates and claims |
| M3 | Bound unattended operation | Shared Full Auto scope | [tests.rs](../../crates/application/src/schedule/tests.rs) | Shared · scheduled job scope, bindings and results |
| M3 | Bound unattended operation | Paused or incomplete restore | [tests.rs](../../crates/application/src/schedule/tests.rs) | Shared · scheduled job scope, bindings and results |
| M3 | Bound unattended operation | Locked vault or account mismatch | [tests.rs](../../crates/application/src/schedule/tests.rs) | Shared · locked vault simulation and wrong binding |
| M3 | Bound unattended operation | Scheduled result | [tests.rs](../../crates/application/src/schedule/tests.rs) | Shared · scheduled job scope, bindings and results |
| M3 | Bound unattended operation | Notifications disabled | [tests.rs](../../crates/application/src/schedule/tests.rs) | Shared · scheduled job scope, bindings and results |
| M3 | Schedule ownership | Profile changes | [tests.rs](../../crates/application/src/schedule/tests.rs) | Shared · schedule ownership and installer cleanup |
| M3 | Schedule ownership | Switch while scheduled | [tests.rs](../../crates/application/src/schedule/tests.rs) | Shared · schedule ownership and installer cleanup |
| M3 | Schedule ownership | Confirm a changed destination | [tests.rs](../../crates/application/src/schedule/tests.rs) | Shared · schedule ownership and installer cleanup |
| M3 | Schedule ownership | Uninstall or repair | [tests.rs](../../crates/application/src/schedule/tests.rs) | Shared · schedule ownership and installer cleanup |

## tour-maintenance

| Phase | Requirement | Scenario | Reference tests | Apple silicon evidence |
| --- | --- | --- | --- | --- |
| M2 | Connected maintenance and isolated Preview | A rider uses a standard installation | [maintenance](src/library/operations/tests.rs) | Installed · direct native startup |
| M2 | Connected maintenance and isolated Preview | A rider practices in Preview | [maintenance](src/library/operations/tests.rs) | Installed · Preview sandbox |
| M2 | Complete and current library | Discovery is incomplete | [maintenance](src/library/operations/tests.rs) | Shared · discovery, reconciliation and name reservations |
| M2 | Complete and current library | Previously reviewed data has changed | [maintenance](src/library/operations/tests.rs) | Shared · discovery, reconciliation and name reservations |
| M2 | Complete and current library | An archived title conflicts | [maintenance](src/library/operations/tests.rs) | Shared · discovery, reconciliation and name reservations |
| M2 | Analyze without applying | First analysis | [maintenance](src/library/operations/tests.rs) | Shared · first analysis, usage and cost accounting |
| M2 | Analyze without applying | Results are ready | [maintenance](src/library/operations/tests.rs) | Native · Analyze and nine-step workflow |
| M2 | Analyze without applying | Cancel, fail or refresh | [maintenance](src/library/operations/tests.rs) | Native · Analyze and nine-step workflow |
| M2 | Contextual review queue | One queue across the library | [review](src/library/review/tests.rs) | Native · Review order, drafts and queue focus |
| M2 | Contextual review queue | Review selected suggestions | [scoped Review](src/library/operations/tests.rs) | Native · one ID and one field with other cached suggestions |
| M2 | Contextual review queue | Jump and return | [review](src/library/review/tests.rs) | Native · Review order, drafts and queue focus |
| M2 | Contextual review queue | Return to a draft | [review](src/library/review/tests.rs) | Native · Review order, drafts and queue focus |
| M2 | Contextual review queue | Continue after a verified save | [review](src/library/review/tests.rs) | Native · Review order, drafts and queue focus |
| M2 | Contextual review queue | Revisit a partially saved proposal | [review](src/library/review/tests.rs) | Native · Review order, drafts and queue focus |
| M2 | Contextual review queue | Finish the queue | [review](src/library/review/tests.rs) | Native · Review order, drafts and queue focus |
| M2 | Inspect route evidence | Follow the profile | [maintenance](src/library/operations/tests.rs) | Window · route map and profile walk |
| M2 | Inspect route evidence | Inspect another queue entry | [maintenance](src/library/operations/tests.rs) | Window · route map and profile walk |
| M2 | Inspect route evidence | Expand and return | [maintenance](src/library/operations/tests.rs) | Window · route map and profile walk |
| M2 | Interactive review | Inspect a single suggestion | [maintenance](src/library/operations/tests.rs) | Native · partial Review and verified save |
| M2 | Interactive review | Compare titles | [maintenance](src/library/operations/tests.rs) | Native · partial Review and verified save |
| M2 | Interactive review | Change the edit count | [maintenance](src/library/operations/tests.rs) | Native · partial Review and verified save |
| M2 | Interactive review | Apply a subset | [maintenance](src/library/operations/tests.rs) | Native · partial Review and verified save |
| M2 | Interactive review | Ambiguous dependencies | [maintenance](src/library/operations/tests.rs) | Shared · dependency and rename policy |
| M2 | Interactive review | Rename dependencies and cycles | [maintenance](src/library/operations/tests.rs) | Shared · dependency and rename policy |
| M2 | Interactive review | Leaving review | [maintenance](src/library/operations/tests.rs) | Native · Review cancellation and focus |
| M3 | Automatic Update | Check scope before starting | [maintenance](src/library/operations/tests.rs) | Native · selected Update and category choices |
| M3 | Automatic Update | Disabled categories | [maintenance](src/library/operations/tests.rs) | Native · selected Update and category choices |
| M3 | Automatic Update | Mixed automatic categories | [maintenance](src/library/operations/tests.rs) | Shared · automatic category subsets |
| M3 | Automatic Update | Default unattended behavior | [maintenance](src/library/operations/tests.rs) | Native · selected Update and category choices |
| M3 | Automatic Update | Separate consent and visible count | [maintenance](src/library/operations/tests.rs) | Native · selected Update and category choices |
| M3 | Automatic Update | All reversible categories off | [maintenance](src/library/operations/tests.rs) | Native · selected Update and category choices |
| M3 | Automatic Update | Re-enable a category | [maintenance](src/library/operations/tests.rs) | Native · selected Update and category choices |
| M3 | Automatic Update | No changes due | [maintenance](src/library/operations/tests.rs) | Native · selected Update and category choices |
| M2 | Rider-controlled names | Manual edit after a verified title | [maintenance](src/library/operations/tests.rs) | Shared · analysis, privacy and field ownership |
| M2 | Rider-controlled names | Keep current | [maintenance](src/library/operations/tests.rs) | Shared · analysis, privacy and field ownership |
| M2 | Grounded changes | Existing rider contributions | [maintenance](src/library/operations/tests.rs) | Shared · analysis, privacy and field ownership |
| M2 | Grounded changes | Link a verified existing Highlight | [maintenance](src/library/operations/tests.rs) | Shared · analysis, privacy and field ownership |
| M2 | Grounded changes | Limited evidence | [maintenance](src/library/operations/tests.rs) | Shared · analysis, privacy and field ownership |
| M2 | Provider privacy | Inspect without spending | [maintenance](src/library/operations/tests.rs) | Shared · analysis, privacy and field ownership |
| M2 | Provider privacy | Private ride | [maintenance](src/library/operations/tests.rs) | Shared · analysis, privacy and field ownership |
| M2 | Save and verify | Add and restore a stop | [maintenance](src/library/operations/tests.rs) | Shared · planner evidence, save and verification |
| M2 | Save and verify | Incomplete planner evidence | [maintenance](src/library/operations/tests.rs) | Shared · planner evidence, save and verification |
| M2 | Save and verify | Metadata changes during track verification | [maintenance](src/library/operations/tests.rs) | Shared · planner evidence, save and verification |
| M2 | Save and verify | A planner save would lose timing or route annotations | [maintenance](src/library/operations/tests.rs) | Shared · planner evidence, save and verification |
| M2 | Save and verify | Unexpected route change | [maintenance](src/library/operations/tests.rs) | Shared · planner evidence, save and verification |
| M2 | Save and verify | Rejected change | [maintenance](src/library/operations/tests.rs) | Shared · planner evidence, save and verification |

## history-and-recovery

| Phase | Requirement | Scenario | Reference tests | Apple silicon evidence |
| --- | --- | --- | --- | --- |
| M0 | Fresh desktop state | First discovery | [recovery.rs](../../crates/application/src/recovery.rs) | Installed · empty and returning profiles |
| M2 | Durable local library | Reopen after switching accounts | [recovery.rs](../../crates/application/src/recovery.rs) | Native · disconnect, switch and reopen |
| M2 | Durable local library | A route disappears | [recovery.rs](../../crates/application/src/recovery.rs) | Shared · scoped store, retention and writer lock |
| M2 | Private storage and exclusive operations | Another writer owns the library | [recovery.rs](../../crates/application/src/recovery.rs) | Shared · scoped store, retention and writer lock |
| M2 | Private storage and exclusive operations | Clear downloaded data | [recovery.rs](../../crates/application/src/recovery.rs) | Shared · scoped store, retention and writer lock |
| M2 | Private storage and exclusive operations | History retention | [recovery.rs](../../crates/application/src/recovery.rs) | Shared · scoped store, retention and writer lock |
| M2 | Journal and reconcile | Restart after an uncertain save | [recovery.rs](../../crates/application/src/recovery.rs) | Installed · three process interruption boundaries |
| M2 | Journal and reconcile | Check an existing request without initiating a write | [recovery.rs](../../crates/application/src/recovery.rs) | Shared · journal and mutation recovery |
| M2 | Journal and reconcile | Local recording fails after starting an automatic run | [recovery.rs](../../crates/application/src/recovery.rs) | Installed · journal write failures |
| M2 | Journal and reconcile | Evidence remains ambiguous | [recovery.rs](../../crates/application/src/recovery.rs) | Shared · journal and mutation recovery |
| M2 | Journal and reconcile | Delayed response or late commit | [recovery.rs](../../crates/application/src/recovery.rs) | Shared · journal and mutation recovery |
| M2 | Journal and reconcile | Another editor makes the same change after a rejection | [recovery.rs](../../crates/application/src/recovery.rs) | Shared · journal and mutation recovery |
| M2 | Journal and reconcile | A route changes outside the fields shown in History | [recovery.rs](../../crates/application/src/recovery.rs) | Shared · journal and mutation recovery |
| M2 | Journal and reconcile | Interrupted restore discovered by Full Auto | [recovery.rs](../../crates/application/src/recovery.rs) | Shared · selective restore, resume and explicit end |
| M2 | Journal and reconcile | End remaining work | [recovery.rs](../../crates/application/src/recovery.rs) | Shared · selective restore, resume and explicit end |
| M2 | Journal and reconcile | Resume exactly the approved subset | [recovery.rs](../../crates/application/src/recovery.rs) | Shared · selective restore, resume and explicit end |
| M2 | Journal and reconcile | Preserve skips across interrupted restores | [recovery.rs](../../crates/application/src/recovery.rs) | Shared · persisted skips and protected title |
| M2 | Journal and reconcile | Archive while a restore is paused | [recovery.rs](../../crates/application/src/recovery.rs) | Shared · selective restore, resume and explicit end |
| M2 | Journal and reconcile | Review discovers an interrupted restore | [recovery.rs](../../crates/application/src/recovery.rs) | Shared · selective restore, resume and explicit end |
| M2 | Run history and details | Record an analysis or unchanged run | [recovery.rs](../../crates/application/src/recovery.rs) | Native · History, check status and Stop |
| M2 | Run history and details | Follow a completed run | [recovery.rs](../../crates/application/src/recovery.rs) | Native · History, check status and Stop |
| M2 | Run history and details | Mixed run and single-field decisions | [recovery.rs](../../crates/application/src/recovery.rs) | Native · History, check status and Stop |
| M2 | Run history and details | Stop after a save | [recovery.rs](../../crates/application/src/recovery.rs) | Native · History, check status and Stop |
| M2 | Run history and details | Revisit an old result | [recovery.rs](../../crates/application/src/recovery.rs) | Native · History, check status and Stop |
| M2 | Selective undo | Preview restoration | [recovery.rs](../../crates/application/src/recovery.rs) | Window · approved field preview and restore |
| M2 | Selective undo | Commit the approved scope | [recovery.rs](../../crates/application/src/recovery.rs) | Shared · selective restore and field ownership |
| M2 | Selective undo | Report verified restoration | [recovery.rs](../../crates/application/src/recovery.rs) | Installed · interrupted restore, original source and title |
| M2 | Selective undo | Partial restore | [recovery.rs](../../crates/application/src/recovery.rs) | Shared · selective restore and field ownership |
| M2 | Selective undo | A retained field depends on a restored field | [recovery.rs](../../crates/application/src/recovery.rs) | Shared · selective restore and field ownership |
| M2 | Selective undo | Complete a partial restore later | [recovery.rs](../../crates/application/src/recovery.rs) | Shared · selective restore and field ownership |
| M2 | Selective undo | Restore a second field on the same route | [recovery.rs](../../crates/application/src/recovery.rs) | Shared · selective restore and field ownership |
| M2 | Selective undo | Title protection and conflicts | [recovery.rs](../../crates/application/src/recovery.rs) | Shared · selective restore and field ownership |
| M2 | Selective undo | Restore interdependent names | [recovery.rs](../../crates/application/src/recovery.rs) | Shared · selective restore and field ownership |
| M2 | Selective undo | Protection outlives the source run | [recovery.rs](../../crates/application/src/recovery.rs) | Shared · selective restore and field ownership |
| M2 | Selective undo | Deleted tour | [recovery.rs](../../crates/application/src/recovery.rs) | Shared · selective restore and field ownership |

## desktop-workspace

| Phase | Requirement | Scenario | Reference tests | Apple silicon evidence |
| --- | --- | --- | --- | --- |
| M4 | Standalone installation | New installation | [installation](bench/candidate.py) | Installed · Welcome and durable profile |
| M4 | Standalone installation | Connect for the first time | [installation](bench/candidate.py) | Native · Welcome and simulated login |
| M4 | Standalone installation | Returning rider | [installation](bench/candidate.py) | Installed · Welcome and durable profile |
| M4 | Native window controls | Integrated Mac window | [accessibility](src/tests.rs) | Window · move, minimize, restore and ordinary exit |
| M4 | Native window controls | Windows and Linux decoration | [accessibility](src/tests.rs) | Deferred · secondary operating systems |
| M4 | Native window controls | Compact and expanded overlays | [accessibility](src/tests.rs) | Window · map and overlay return |
| M1 | Library-first navigation | Jump from another section | [settings](src/library/settings/tests.rs) | Native · keyboard and Review navigation |
| M1 | Library-first navigation | Navigate a review queue | [settings](src/library/settings/tests.rs) | Native · keyboard and Review navigation |
| M4 | Consistent desktop presentation | Compare section covers | [accessibility](src/tests.rs) | Window · layout matrix and confirmation flow |
| M4 | Consistent desktop presentation | Long names and selected states | [accessibility](src/tests.rs) | Window · layout matrix and confirmation flow |
| M4 | Consistent desktop presentation | Compare route maps | [accessibility](src/tests.rs) | Window · layout matrix and confirmation flow |
| M4 | Consistent desktop presentation | Act in a dialog | [accessibility](src/tests.rs) | Window · layout matrix and confirmation flow |
| M1 | Library and data settings | Save display and location preferences | [settings](src/library/settings/tests.rs) | Native · Library settings, validation and cache |
| M1 | Library and data settings | Preview before saving | [settings](src/library/settings/tests.rs) | Native · Library settings, validation and cache |
| M1 | Library and data settings | Set a home area | [settings](src/library/settings/tests.rs) | Native · Library settings, validation and cache |
| M1 | Library and data settings | Clear downloads | [settings](src/library/settings/tests.rs) | Native · Library settings, validation and cache |
| M3 | Update preferences | Edit ordinary preferences | [settings](src/library/settings/tests.rs) | Native · automation preferences and grants |
| M3 | Update preferences | Navigate while saving preferences | [settings](src/library/settings/tests.rs) | Native · automation preferences and grants |
| M3 | Update preferences | View the effective schedule | [settings](src/library/settings/tests.rs) | Native · automation preferences and grants |
| M3 | Update preferences | No automatic categories selected | [settings](src/library/settings/tests.rs) | Native · automation preferences and grants |
| M3 | Update preferences | Inspect permission | [settings](src/library/settings/tests.rs) | Native · automation preferences and grants |
| M1 | Independent service setup | Change one provider | [vault](bench/vault.py) | Installed · saved a test key and left it blank on reopen. Shared tests cover endpoint isolation. |
| M1 | Independent service setup | Credentials unavailable | [vault](bench/vault.py) | Installed · unavailable Keychain produced a service error in a separate disposable profile |
| M1 | Independent service setup | Review connections | [window checks](bench/close.swift) | Installed · inspected connection controls, cancelled setup and opened request History |
| M1 | Advanced connections | Review charges and destinations | [window checks](bench/close.swift) | Installed · pricing and address dialogs opened and cancelled. Native and shared tests cover field validation and rebinding. |
| M1 | Advanced connections | Authorize location sharing | [service tests](../../crates/application/src/schedule/tests.rs) | Shared · location consent, private point restrictions and changed destinations with simulated providers |
| M1 | Switch account safely | Switch Komoot account | [settings](src/library/settings/tests.rs) | Native · switch, stale approval and reconnect |
| M1 | Switch account safely | Busy, canceled or failed switch | [settings](src/library/settings/tests.rs) | Native · switch, stale approval and reconnect |
| M1 | Switch account safely | Switch back to a known account | [settings](src/library/settings/tests.rs) | Native · switch, stale approval and reconnect |
| M1 | Independent disconnection | Disconnect Komoot | [settings](src/library/settings/tests.rs) | Native · switch, stale approval and reconnect |
| M1 | Independent disconnection | Cancel or fail disconnection | [settings](src/library/settings/tests.rs) | Shared · inaccessible session after cleanup failure |
| M1 | Independent disconnection | Remove one provider credential | [vault](bench/vault.py) | Installed · verified removal and absence after restart. Adapter tests check unrelated entries. |
| M4 | Direct native startup | Open a fresh installation | [installation](bench/candidate.py) | Installed · direct startup and journal reopen |
| M4 | Direct native startup | Reopen after interruption | [installation](bench/candidate.py) | Installed · direct startup and journal reopen |
| M4 | Desktop profile continuity | Reopen a returning profile | [profile tests](../../crates/application/tests/upgrade.rs) | Installed · favorite and isolated Keychain round trips. Shared reopen tests cover worker, approvals and journal. |
| M4 | Desktop profile continuity | Damaged evidence or unavailable credentials | [installation](bench/candidate.py) | Shared · damaged storage and locked vault failures |
| M4 | Desktop profile continuity | Open during scheduled work | [installation](bench/candidate.py) | Shared · concurrent worker and desktop |
| M4 | Desktop profile continuity | Practice while a desktop account exists | [installation](bench/candidate.py) | Installed · isolated Preview with existing profile |
| M5 | Native release qualification | Evaluate a native candidate | [test_report.py](../../prototypes/gpui/bench/test_report.py) | Decision · mandatory checks and weighted score |
| M5 | Native release qualification | Withhold an unqualified release | [test_report.py](../../prototypes/gpui/bench/test_report.py) | Decision · release blocked on missing checks |
| M4 | Accessible operation and results | Follow a run | [accessibility](src/tests.rs) | Native · operation progress and scoped Stop |
| M4 | Accessible operation and results | Stop during a save | [accessibility](src/tests.rs) | Native · operation progress and scoped Stop |
| M4 | Accessible operation and results | Close the native interface during work | [accessibility](src/tests.rs) | Native · immediate exit and process interruption suite |
| M4 | Accessible operation and results | Limited coverage | [accessibility](src/tests.rs) | Shared · coverage and deferred analysis |
| M4 | Accessible operation and results | Keyboard-only operation | [accessibility](src/tests.rs) | Native · focus, keyboard and Escape |
| M4 | Accessible operation and results | Hear the final library counts | [accessibility](src/tests.rs) | Window · combined count changes in accessibility tree |
| M4 | Accessible operation and results | Keep decisions reachable at small sizes | [accessibility](src/tests.rs) | Native · Cancel, Home, End and field visibility |
| M4 | Accessible operation and results | Resize or reduce motion | [accessibility](src/tests.rs) | Window · resize and reduced motion |

## duplicate-review

| Phase | Requirement | Scenario | Reference tests | Apple silicon evidence |
| --- | --- | --- | --- | --- |
| M2 | Exact matches only | Similar rides | [review](src/library/review/tests.rs) | Shared · exact track comparison and active membership |
| M2 | Exact matches only | More than two copies | [review](src/library/review/tests.rs) | Shared · exact track comparison and active membership |
| M2 | Exact matches only | An archived member belongs to the group | [review](src/library/review/tests.rs) | Shared · exact track comparison and active membership |
| M2 | Pending pair navigation | Open a quick comparison | [review](src/library/review/tests.rs) | Window · quick and full comparison |
| M2 | Pending pair navigation | Verify the last removal | [review](src/library/review/tests.rs) | Shared · pair selection, approval, losses and expiry |
| M2 | Explicit duplicate review | Keep both | [review](src/library/review/tests.rs) | Shared · pair selection, approval, losses and expiry |
| M2 | Explicit duplicate review | Defer a pair with a scheduled run | [review](src/library/review/tests.rs) | Shared · pair selection, approval, losses and expiry |
| M2 | Explicit duplicate review | Local data belongs to the older copy | [review](src/library/review/tests.rs) | Shared · pair selection, approval, losses and expiry |
| M2 | Explicit duplicate review | Review deletion with automatic permission active | [review](src/library/review/tests.rs) | Shared · pair selection, approval, losses and expiry |
| M2 | Explicit duplicate review | Confirm one removal | [review](src/library/review/tests.rs) | Native · exact pair and scoped removal |
| M2 | Explicit duplicate review | Local losses change during confirmation | [review](src/library/review/tests.rs) | Shared · pair selection, approval, losses and expiry |
| M2 | Explicit duplicate review | A previously pending pair leaves scope | [review](src/library/review/tests.rs) | Shared · pair selection, approval, losses and expiry |
| M3 | Separate scheduled deletion consent | Enabling automation | [review](src/library/review/tests.rs) | Native · grant, revocation and active work |
| M3 | Separate scheduled deletion consent | Keep reviewing | [review](src/library/review/tests.rs) | Native · grant, revocation and active work |
| M3 | Separate scheduled deletion consent | Consent enabled | [review](src/library/review/tests.rs) | Native · grant, revocation and active work |
| M3 | Separate scheduled deletion consent | Revoke from a running job | [review](src/library/review/tests.rs) | Native · grant, revocation and active work |
| M3 | Separate scheduled deletion consent | Permission revoked | [review](src/library/review/tests.rs) | Native · grant, revocation and active work |
| M2 | Fail closed before and after deletion | Verify absence independently | [review](src/library/review/tests.rs) | Shared · preflight, withdrawal, deletion and recovery |
| M2 | Fail closed before and after deletion | Review a run with automatic deletion | [review](src/library/review/tests.rs) | Shared · preflight, withdrawal, deletion and recovery |
| M2 | Fail closed before and after deletion | Withdraw after dispatch | [review](src/library/review/tests.rs) | Shared · preflight, withdrawal, deletion and recovery |
| M2 | Fail closed before and after deletion | Stale match or missing protection | [review](src/library/review/tests.rs) | Shared · preflight, withdrawal, deletion and recovery |
| M2 | Fail closed before and after deletion | Restart during deletion | [review](src/library/review/tests.rs) | Shared · preflight, withdrawal, deletion and recovery |
| M2 | Fail closed before and after deletion | Unknown outcome | [review](src/library/review/tests.rs) | Shared · preflight, withdrawal, deletion and recovery |

## route-library

| Phase | Requirement | Scenario | Reference tests | Apple silicon evidence |
| --- | --- | --- | --- | --- |
| M1 | Update selected routes | Freeze a filtered selection | [Update](src/library/operations/tests.rs) | Native · filtered Select All, saved defaults, cancellation and overrides |
| M1 | Update selected routes | Reject changed scope | [service authority](../../crates/application/src/recovery/authority.rs) | Shared · empty, unknown, archived, stale, changed and newly discovered IDs |
| M1 | Account library and collections | Open a collection | [library](src/library/tests.rs) | Native · account, collections and refresh state |
| M1 | Account library and collections | Refresh with the same route ID | [library](src/library/tests.rs) | Installed · reopen favorite with fixed IDs |
| M1 | Account library and collections | Refresh from Komoot | [library](src/library/tests.rs) | Native · account, collections and refresh state |
| M1 | Account library and collections | Dismiss a refresh result | [library](src/library/tests.rs) | Native · account, collections and refresh state |
| M1 | Account library and collections | First refresh is empty | [library](src/library/tests.rs) | Native · account, collections and refresh state |
| M1 | Account library and collections | Offline, incomplete or empty | [library](src/library/tests.rs) | Native · account, collections and refresh state |
| M1 | Search, filters and order | Find a route without accents | [library](src/library/tests.rs) | Native · search, physical filters and saved membership |
| M1 | Search, filters and order | Filter by review status | [library](src/library/tests.rs) | Native · search, physical filters and saved membership |
| M1 | Search, filters and order | No matches in Archive | [library](src/library/tests.rs) | Native · search, physical filters and saved membership |
| M1 | Dynamic smart folders | Save a scoped search | [library](src/library/tests.rs) | Native · search, physical filters and saved membership |
| M1 | Dynamic smart folders | Change units or home area | [library](src/library/tests.rs) | Native · search, physical filters and saved membership |
| M1 | Local organization | Create from the sidebar | [library](src/library/tests.rs) | Native · collection name errors and cancellation |
| M1 | Local organization | Move and tag | [library](src/library/tests.rs) | Native · organization and protected collections |
| M1 | Local organization | Remove a tag | [library](src/library/tests.rs) | Native · organization and protected collections |
| M1 | Manage local collections | Rename or edit | [library](src/library/tests.rs) | Native · organization and protected collections |
| M1 | Manage local collections | Delete a collection | [library](src/library/tests.rs) | Native · organization and protected collections |
| M1 | Manage local collections | Referenced collection | [library](src/library/tests.rs) | Native · organization and protected collections |
| M1 | Organization backup | Preview and replace | [exchange](src/controller/tests/operations.rs) | Native · scoped backup and replacement |
| M1 | Organization backup | Account for changes since backup | [exchange](src/controller/tests/operations.rs) | Native · scoped backup and replacement |
| M1 | Organization backup | Reject an unsafe replacement | [exchange](src/controller/tests/operations.rs) | Native · scoped backup and replacement |
| M1 | Consistent views and route details | Follow one route through the views | [library](src/library/tests.rs) | Native · Library, Grid and Map return by ID |
| M1 | Consistent views and route details | Local changes while inspecting a route | [library](src/library/tests.rs) | Native · Library, Grid and Map return by ID |
| M1 | Consistent views and route details | Route evidence is unavailable | [library](src/library/tests.rs) | Native · Library, Grid and Map return by ID |
| M1 | Explicit selection and bulk actions | Idle and selected footers | [library](src/library/tests.rs) | Native · explicit selection, narrowing and Archive |
| M1 | Explicit selection and bulk actions | Narrow after selecting | [library](src/library/tests.rs) | Native · explicit selection, narrowing and Archive |
| M1 | Explicit selection and bulk actions | Apply or cancel a bulk change | [library](src/library/tests.rs) | Native · explicit selection, narrowing and Archive |
| M1 | Reversible local Archive | Archive selected routes | [library](src/library/tests.rs) | Native · explicit selection, narrowing and Archive |
| M1 | Reversible local Archive | Archive affects several views | [library](src/library/tests.rs) | Native · explicit selection, narrowing and Archive |
| M1 | Reversible local Archive | Restore locally | [library](src/library/tests.rs) | Native · explicit selection, narrowing and Archive |
| M1 | Compare tracks on the map | Open comparison from route details | [maps](src/library/map/tests.rs) | Native · map area, overlays and reference selection |
| M1 | Compare tracks on the map | Enter from a filtered or sorted route detail | [maps](src/library/map/tests.rs) | Native · map area, overlays and reference selection |
| M1 | Compare tracks on the map | Find routes through an area | [maps](src/library/map/tests.rs) | Native · map area, overlays and reference selection |
| M1 | Compare tracks on the map | Hide the reference or every track | [maps](src/library/map/tests.rs) | Native · map area, overlays and reference selection |
| M1 | Compare tracks on the map | Compare a visible exact copy | [maps](src/library/map/tests.rs) | Native · map area, overlays and reference selection |
| M1 | Export selected GPX files | Confirm an export | [exchange](src/controller/tests/operations.rs) | Native · scoped GPX plan and confirmation |
| M1 | Export selected GPX files | Cancel or encounter a missing track | [exchange](src/controller/tests/operations.rs) | Shared · GPX validation, approval and track evidence |
| M1 | Export selected GPX files | Source mismatch | [exchange](src/controller/tests/operations.rs) | Shared · GPX validation, approval and track evidence |
| M1 | Export selected GPX files | Different elevation profiles | [exchange](src/controller/tests/operations.rs) | Shared · GPX validation, approval and track evidence |
| M1 | Export selected GPX files | An edit document loses a planner elevation | [exchange](src/controller/tests/operations.rs) | Shared · GPX validation, approval and track evidence |
| M1 | Large library usability | Change filters during refresh | [library](src/library/tests.rs) | Native · held refresh and 10,000-route comparison |

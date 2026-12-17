# Desktop verification

The [hosted checks](https://github.com/edgard/routesmith/actions/workflows/check.yml) and [release workflow](https://github.com/edgard/routesmith/actions/workflows/release.yml) record results for each commit. Local measurements below apply to the stated configurations. Follow the [release guide](release.md) to check a downloaded installer.

## Coverage for v1.0.0

- **Refresh.** A read-only run with an empty cache verified every returned track and matched both complete inventories. The original transient failure did not recur. [Adapter tests](../crates/adapters/src/komoot/tests.rs) reproduce mismatches, including recovery on a second read, persistent disagreement and a concurrent revision change.
- **Platforms.** The target matrix includes both Mac architectures, Ubuntu and Windows Server 2025. An interactive Windows 11 pass and a full manual screen reader walkthrough remain outstanding. Automated layout and accessibility results cover only the paths exercised.
- **Komoot.** A private test verified custom waypoint insertion and exact restoration. Live insertion of a linked point Highlight remains unverified. See the [provider evidence](komoot-verification.md).
- **Dependencies.** On 17 December 2026, npm audit and cargo audit reported no known vulnerabilities in the locked dependencies. RustSec flagged seven unmaintained package versions across `chrono`, `zbus_names`, `zvariant` and `zvariant_derive`. Reassess the time and Linux desktop dependencies on updates.

## Local results

The desktop tests use generated tracks, disposable storage and controlled responses. First-launch checks use empty profiles. A separate [local, read-only Komoot preflight](komoot-verification.md) confirmed ownership, itinerary, track, a title-only request built in memory and unchanged inventory and tour details after a second read. The tested route had a pending update and its timeline could not be matched one-to-one with the planner path. Stop saves correctly remained unavailable.

The subsequent authorized adapter trial at [39cabba](https://github.com/edgard/routesmith/commit/39cabba59c88db771cbb44f54bf715fae62fca7a) verified a live title change and restoration. The [candidate trial](komoot-verification.md#candidate-evidence-from-17-december-2026) verified description and combined text changes, a custom waypoint, restores, checks-only Full Auto and deletion of one disposable duplicate. Linked Highlight writes still need positive live coverage. The standard desktop and worker include all operations. Each action depends on the rider's decision and fresh route evidence.

The GPX export and planner returned the same coordinates in the same order with different height profiles. The adapter binds both profiles, including missing values, to the verified route. It preserves planner elevations when available, fills absent values only from GPX and checks both independent series on reread. The full edit document must also agree with the separate track response on each planner height, including whether the field is null or absent. No coordinate or elevation tolerance is applied.

| Target | Checked locally | Still to check |
| --- | --- | --- |
| macOS 27.3 on Apple silicon | Mounted and verified the DMG. Installed into a fresh temporary profile, observed a visible window, removed the copy and retained a private marker. The desktop and worker contain arm64 and x86_64 slices. The native WebView passed all 12 layouts and the nine-step workflow. The macOS accessibility API opened the offline library, entered Full Auto and Review and verified the Title checkbox updated the Apply count. | VoiceOver walkthrough. |
| macOS on Intel | Checked both x86_64 slices inside the same DMG. | Clean launch, worker and native interaction on an Intel Mac. |
| Ubuntu 24.04 x86-64 | Ran the AMD64 binaries under emulation with WebKitGTK, Xvfb and a private session bus. Installed the Debian package with apt, observed the new user’s window, ran worker cleanup and removed the package. User files survived. The native WebView passed all 12 layouts and the nine-step workflow. Verified a real timer, locked-vault failure and selected Orca announcements in separate isolated sessions. | Full screen reader walkthrough on the remaining screens and a normal signed-in desktop session. |
| Windows 11 x64 | Cross-compiled the desktop, worker and test executables using the GNU target. Extracted the current-user NSIS installer. Checked its x64 WebView2 loader and worker byte for byte and verified the desktop executable differs only in the three-byte NSIS marker. PowerShell on macOS passed 35 mock task definitions. | Native installation, WebView2, Task Scheduler, accessibility and removal. Hosted checks run on Windows Server 2025. |

Current unsigned installers can save real changes. Keep installer smoke tests signed out. The local Preview uses a disposable provider. The unsigned Mac kit uses a preview built with `--no-sign`. The distributed apps lack platform distribution signatures and notarization.

The Mac worker confirmed that the empty profile had no registered daily job. The installed Linux worker correctly returned a failure when the user session bus was absent. The identical packaged worker confirmed the absence of both service and timer on a private systemd user session. These checks created neither a schedule nor a profile.

### Desktop profile reopen

The [reopen regression test](../crates/application/tests/upgrade.rs) passed with a disposable desktop profile. The first session saved a folder assignment, a reviewed title edit, preferences, a simulated daily registration and separate automatic deletion permission. Two subsequent sessions retained the library, History, preferences, grant and the same registration revision. Neither session started work or accepted the discarded session’s pending removal token. A fresh restore preview for the verified title still succeeded.

Run `cargo test --frozen -p routesmith-application --features synthetic --test upgrade` to repeat the check. It uses one build throughout and leaves the operating system scheduler untouched. An upgrade from a previous desktop binary remains untested.

### Privacy and approval checks

The [settings scenarios](../ui/e2e/settings.spec.ts) cover NextGIS links in all four ordinary endpoint fields. The expected behavior is a disabled save action, no link in the consent label and a prompt to use the secure NextGIS field. Other cases simulate changing the account or destination during a combined model and key save, and changing location sharing while an automation draft is open. The [maintenance scenarios](../ui/e2e/maintenance.spec.ts) require a new review if another window grants deletion while Full Auto is awaiting confirmation.

### Native window checks

On macOS check that the native traffic lights sit on the green Welcome background and above the Library logo. Drag the background, the top strip and the brand. Check the drawer close button, window zoom, full screen and map gestures. The native layout test measures the overlay separately from the map and header at both text scales. On Windows 11 check caption contrast, snap layouts, system menu and a switch to high contrast while focused. On Linux verify the GTK header follows the desktop button order, theme and high contrast settings. Keep native controls and keyboard shortcuts available throughout.

### Ubuntu timer and locked vault

The [installed worker test](../crates/application/tests/installed_worker.rs) exercised the x86-64 executable from the Debian package under QEMU in a disposable Ubuntu 24.04.4 VM. The VM's ARM64 systemd user manager started a real timer in an Xvfb graphical session. The fixture used a fresh account and a locked GNOME Keyring item containing an invalid test token. D-Bus reported the item locked before and after the trigger.

The app closed before the scheduled minute. With the vault locked the worker exited with status 1, systemd reported failure and History retained exactly one failed Daily run with zero changes or deletions. A second trigger could not repeat the run. The worker removed the registration, the service and timer files were absent, and the retired revision stayed unusable.

This is an opt-in integration test. Use only a disposable Linux VM with a fresh OS user, no existing Routesmith state, a graphical session, a private Secret Service and no provider access. Stage the default-feature `installed_worker` test executable beside the packaged `routesmith-worker`. Create a dummy Secret Service entry for service `Routesmith Desktop`, username `komoot/9223372036854000001`, target `default` and application `rust-keyring`. Lock that collection and confirm the item is listed as locked. With the same private state and cache paths inherited by the user manager and test process, run the test executable with `--ignored --nocapture` and `ROUTESMITH_DISPOSABLE_TIMER_TEST=locked-fixture`. Verify systemd's journal, the keyring lock and unit removal independently. Discard the VM afterward.

### Ubuntu spoken feedback

The [speech check](../scripts/ci/linux-speech.sh) used Orca, Speech Dispatcher and eSpeak NG with a private PulseAudio null sink. The [hosted Ubuntu run](https://github.com/edgard/routesmith/actions/runs/49986708786/job/154080392035) confirmed 34 ordered announcements. These included switching between Grid, Map and List, changing map visibility, navigating Settings and Full Auto, clearing the Title checkbox in Review, cancelling an edit and a deletion, and returning focus from History details. The recording contained non-silent audio. The assertions cover spoken text and focus order on this path. A listener still needs to check intelligibility and the rest of the workflow.

Run `bash scripts/ci/linux-speech.sh target/debug/routesmith-desktop` on a disposable Ubuntu user after installing the [workflow dependencies](../.github/workflows/check.yml) and building with `cargo build --frozen -p routesmith-desktop --features synthetic,custom-protocol`. Only use the offline executable. The script prints the location of its private logs and audio. No microphone or speakers are loaded.

## Hosted layout verification

The [desktop workflow](../.github/workflows/check.yml) runs the same nine-step offline workflow and 12 layout cases in WebKit on macOS, WebView2 on Windows Server 2025 x64 and WebKitGTK on Ubuntu 24.04 x86-64. In each desktop job, expand **Smoke test bundled frontend in the native WebView** to check the individual sizes, units and text scales. A pass requires the compact drawer, aligned covers and maps, keyboard focus, scrolling, focus return and cancellation of deletion with the draft intact.

The hosted Mac and Windows jobs also exercise installation, stale ownership, rescheduling and removal of isolated scheduler registrations. The tests use future times and inert executables. They never invoke a live worker or change the rider's schedule. A hosted Windows Server run exercises WebView2 and Task Scheduler. Windows 11 installation, Task Scheduler and NVDA still need a Windows 11 session. UI Automation checks the accessibility tree and control behavior. Only a screen reader walkthrough can confirm how the complete workflow sounds.

### Screen reader evidence

The offline preview accepts `ROUTESMITH_READER_TEXT=150` to enlarge text and exercise the app's reduced-motion rules in the WebView alone. The driver requires a computed-style check before crediting this mode. Set `ROUTESMITH_READER_SIZE` to `1440x940`, `1280x800` or `1024x720` at launch to request a specific initial client area. The Mac driver's `--tree` mode also verifies the requested overlay size. Neither option is present in the connected desktop. The kits include commands for each platform.

- The [Mac driver](../scripts/ci/mac-accessibility.swift) exercises focus and activation through WebKit accessibility, cancels a removal, applies two changes in the synthetic account and restores them in History. Its `--tree` mode leaves VoiceOver alone. The hosted pass requires existing keyboard and accessibility permissions on a fresh runner. It tests a window summary with [Copy Last Phrase](https://support.apple.com/guide/voiceover/repeat-copy-or-save-the-last-spoken-phrase-vo2725/10/mac/27) or VoiceOver's built-in scripting commands, then compares each control announcement with the expected label. It records only predefined labels. Check for `VoiceOver confirmed` lines on each architecture. A preflight warning leaves spoken verification outstanding even if the tree passes. Once the output channel is verified, any missing phrase fails the check.
- The [Windows driver](../scripts/ci/windows-speech.ps1) uses a temporary portable NVDA copy on the verification branch. It checks fresh speech sequences generated from the offline WebView2 controls before synthesis. No microphone or audio output is required. Only expected control names appear in the report.
- The [Ubuntu driver](../scripts/ci/linux-accessibility.py) uses AT-SPI and keyboard input on a private display. The speech pass runs with enlarged text. In that private session it turns off Orca's single-letter navigation shortcuts to type in Search. It requires completed count announcements after selecting a route, filtering, clearing the search and deselecting. The checkbox or search field must retain focus. It also waits for the selected Map and List states before moving to another control. Audio comes from a virtual output with no microphone or speaker access.

These are specific interaction checks. Record any untested size, unit combination or spoken path separately during the manual walkthrough below.

## Portable verification

The local `target/verification` folder contains the test ZIPs, rendered layouts and a separate `SHA256SUMS` file for the installers and archives. Keep the checksum from the build machine separate from any ZIP you transfer. Verify it before extraction. No development tools, personal accounts or provider credentials are needed on the test machine.

| Test environment | Entry point | Automated coverage |
| --- | --- | --- |
| Intel or Apple silicon Mac, macOS 14.0 or newer | `Verify.command` | Temporary install, stable window, worker check, removal, retained files, native WebKit workflow and layouts |
| Fresh disposable Windows 11 x64 user with WebView2, unelevated Windows PowerShell | `.\Verify.ps1 -DisposableWindows11` | Current-user setup, WebView2 launch, uninstall, retained files, temporary Task Scheduler registration, UI Automation and native layout checks |

Use an interactive display that can show 1440 × 940 logical pixels. Run the Windows checks before opening the preview. The installer check refuses an existing profile and leaves test files to verify retention. Both runners print a report location and require explicit confirmation of nine workflow steps and 12 completed layouts. Keep these reports private. Follow the enclosed screen reader walkthrough separately. An automated pass does not certify screen reader output, live service behavior or a connected build.

For maintainers, [the kit assembler](../scripts/ci/verification-kit.mjs) takes prebuilt binaries staged under `target/verification/Routesmith-macOS-universal-checks` or `target/verification/Routesmith-Windows-11-x64-checks`. Stage the installer and independent release builds of the offline preview (`synthetic,custom-protocol`) and layout driver (`smoke`) at the paths listed in the script. Mac helpers must include both architectures. Windows GNU executables each need their x64 WebView2 loader. Run `node scripts/ci/verification-kit.mjs mac --unsigned-preview` for a fresh unsigned preview or `node scripts/ci/verification-kit.mjs windows` on the Mac build host. Omit the Mac flag to require a signed preview and verify its signatures. The script adds the launchers, instructions and hashes, then archives only the listed files.

## Reproduce the checks

Use the [development setup](../README.md#build-and-test) and the locked dependency files. Run the additional native WebView checks from the repository root.

```sh
npm run test:native
node --test scripts/ci/*.test.mjs
```

The native runner checks the exit code and requires a report from each distinct layout and the final workflow step. The Linux runner uses Xvfb with a 1600 × 1080 display. Each size runs with metric and imperial units at 100% and 150% text. The Doop reference uses these dimensions in CSS pixels at standard text size.

| Content area | Navigation | Cover | Shared map |
| --- | --- | ---: | ---: |
| 1440 × 940 | 320 px rail | 168 px | 412 px |
| 1280 × 800 | 264 px rail | 144 px | 328 px |
| 1024 × 720 | 304 px drawer | 144 px | 295.2 px |

The browser suite checks the accessibility tree, keyboard input, reduced motion and automated axe rules. The native tests measure the rendered controls, focus and scroll positions, and exercise key handlers in the real WebView. Before accepting a platform, repeat with its native keyboard and screen reader. Automated assertions alone cannot verify spoken feedback.

1. Open the offline library. Verify navigation and the header. Search and select a route. Listen for both counts without losing focus. Switch between List, Grid and Map by keyboard. Check that focus stays on the newly selected button, especially when returning from Map to List. Compare tracks and inspect the elevation profile by keyboard. Confirm focus returns to the same route after comparison.
2. Visit Full Auto, History and Settings. Check matching covers, status text, units and the separate authorizations for daily work and deletion. Reach the final control of a long dialog at 150% text and use Escape to return.
3. Analyze the active library, open Review, change a draft and traverse the queue. Open the quick comparison, verify both copies and return without losing the draft. Open the full comparison and review deletion. Verify initial focus on Cancel and listen for the decision. When the warning overflows, use Shift+Tab to reach Dialog details. Scroll to the last loss and check that Cancel stays visible. Dismiss without deletion and verify focus returns to Review deletion. Apply a reversible edit in the offline account. Verify and restore it from History.
4. On an isolated signed-in OS account, exercise the installed scheduler with controlled services. Check disabling, rescheduling, a stale trigger, a locked vault, dismissal and removal. Check that the OS reports a failed run as a failure and History contains the private detail. Verify no second attempt occurs on the same local date.

## Connected installers

Run `node scripts/ci/package.mjs` on each target after installing prerequisites. The Mac build needs both Apple Rust targets. The native Windows build uses MSVC. Outputs go to `target/<target>/release/bundle`. The [checks workflow](../.github/workflows/check.yml) tests the two Mac architectures, Windows and Ubuntu, with synthetic and default Rust features. Each job requires the offline PATCH, PUT and DELETE test to execute and pass.

The [package workflow](../.github/workflows/package.yml) runs alongside the checks on pushes to `codex-desktop-verification`. Installers pass to fresh hosted machines for clean installation and removal tests and expire after one day. On Windows the test looks for the **Connect Komoot** button in the installed app, closes it without signing in and checks that uninstall preserves local data. Manual package runs require the checks to pass first and keep installers for seven days. Check both workflows for the same commit before using an artifact.

After the installer checks on a verification branch push, the `candidate-signature` job uses Cosign to sign and verify `SHA256SUMS`. It uploads `SHA256SUMS.sigstore.json` separately. The signature authenticates the manifest for that workflow and commit. The installers lack platform code-signing certificates and macOS notarization. Publishing requires a manual [release workflow](../.github/workflows/release.yml) run from `master` with publication enabled and an existing matching tag. See [release verification](release.md) for the distinct candidate and release identities.

Test the account-free workflow with Preview. To verify the standard app, use an isolated profile and follow the [Komoot verification guide](komoot-verification.md). Check the account and permissions in Automation before enabling Daily sync.

The regression suites cover fresh worker processes, all category and grant combinations, revoked consent during handoff, unapproved pairs, stale registrations, interrupted restores and verification before History is finalized. If the result is uncertain, the worker preserves the earlier evidence and fails before a new automatic refresh. For a failed release, retire the job and use the [recovery procedure](recovery.md). Removing an installed binary leaves the account journal in place.

## Library performance

The browser benchmark runs offline against a fixture of 10,000 planned routes. Each has a distinct ID and a 13-point overview trace. The benchmark scrolls to the last record and back in all three views, checks that fewer than 80 rows are mounted, and verifies the result of every filter before counting a sample. It alternates between 1,000 matches and the full set in List and Grid. Map applies and clears a geographic selection. Each time includes an animation frame after the input. Heap values are used JS heap after collection, excluding the native process and GPU.

On an Apple M4 with 16 GiB RAM, macOS 27.3 and Chrome 159.0.8154.108 at 1440 × 940, each view had 30 measured samples after warm-up.

| View | 95th percentile | JS heap |
| --- | ---: | ---: |
| List | 17.5 ms | 28.5 MiB |
| Grid | 17.4 ms | 29.0 MiB |
| Map | 50.9 ms | 48.6 MiB |

The initial library used 27.0 MiB. Refresh through the test host, including structured clone, index rebuild and repaint, took 111 ms and left 27.4 MiB in use. These figures exclude network latency and provider downloads. Longer tracks and different hardware will change the result.

Run `npm run build` then `ROUTESMITH_BENCH=1 npm run test:ui -- performance.spec.ts` in a POSIX shell. On PowerShell set `$env:ROUTESMITH_BENCH = '1'` before the test command. The dedicated benchmark enforces a 200 ms threshold per view.

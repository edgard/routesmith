# Routesmith native desktop

The connected GPUI Kit app starts directly and uses the existing Rust [Desktop service](../../crates/application/src/service.rs), private profile and worker. Offline Preview uses a fresh disposable SQLite store on each launch. [Native readiness](READINESS.md) and the [capability inventory](parity.md) track the current product. Earlier phases are historical.

See the [P5 comparison and decision](P5.md), [P4 review, automation and recovery checks](P4.md), [P3 map, profile and offline tile checks](P3.md), [P2 walkthrough and paired measurements](P2.md), [P1 engine and List checks](P1.md) and [P0 platform findings](P0.md).

## Separate Apple silicon builds

Build the two targets in separate Cargo invocations from the repository root.
The default target remains the disposable preview. The internal connected target
uses the installed desktop profile, credentials and worker. Never use a real
profile for tests. The startup check copies the binaries into a sandbox, denies
network and keychain access and seeds a temporary account from Preview.

~~~sh
export MACOSX_DEPLOYMENT_TARGET=14.0
cargo build --locked --release --manifest-path prototypes/gpui/Cargo.toml -p routesmith-native
cargo build --locked --release --manifest-path prototypes/gpui/Cargo.toml -p routesmith-native-preview
python3 -B prototypes/gpui/bench/startup.py
~~~

Combining the preview and connected features removes the connected entry point.
The connected startup reads local state and waits for explicit sign-in or refresh.

### Stage the internal candidate

Run these commands from the root after the separate builds above. The ad hoc signed arm64 archive stays under the native target directory. The checks exercise temporary copies and simulated providers. Do not install the candidate over a rider installation.

~~~sh
export MACOSX_DEPLOYMENT_TARGET=14.0
cargo build --frozen --release -p routesmith-worker
python3 -B prototypes/gpui/bench/candidate.py
python3 -B prototypes/gpui/bench/vault.py
ROUTESMITH_TEST_NATIVE_REOPEN=1 cargo test -p routesmith-application --release --frozen --features synthetic --test upgrade -- --nocapture
ROUTESMITH_TEST_NATIVE_REOPEN=1 cargo test -p routesmith-application --release --frozen --lib --features synthetic recovery:: -- --nocapture --test-threads=1
~~~

The vault test requires a fresh temporary user home with an empty Keychain domain. It checks the exact default and search list before allowing the installed native app to save and remove one dummy key. Preview and the other package checks have no access to Keychain services. The last two commands reopen disposable profiles in the packaged app. The independent provider fixture handles read-only reconciliation. Neither release executable accepts injected profile paths or test providers. See [recovery](../../docs/recovery.md).

## Run from the repository root

Use Rust 1.100.1, Cargo and your desktop's native development tools. See the [Kit installation guide](https://gpui-kit.com/docs/installation/) for platform prerequisites. The tested Mac used Command Line Tools with runtime Metal shaders. Cargo needs registry access for a first build. Launching the compiled preview requires no network access. The workspace shares the checked-in cycling illustration and mark via compile-time includes.

```sh
cargo run --locked --manifest-path prototypes/gpui/Cargo.toml
cargo test --locked --manifest-path prototypes/gpui/Cargo.toml
```

The second command runs headless widget and layout tests. Use `-- --licenses` on the run command to read the embedded [asset notices](assets/README.md). Generated files remain under `prototypes/gpui/target/` with the default Cargo configuration.

### Change text size

In the preview, choose **View → Text Size 150%** or **Text Size 100%**. The shortcuts are **Cmd+=** and **Cmd+0** on macOS, **Ctrl+=** and **Ctrl+0** on Windows and Linux. The setting applies to this session. A new preview starts at 100%.

On macOS the regular preview reads Reduce Motion and Increase Contrast on launch and when the window becomes active again. If you change either setting while testing, switch back to the preview. Increase Contrast strengthens control outlines and secondary text and changes the keyboard focus ring.

### Try the shell

1. The standard library has nine active routes, three favorites and two archived routes. Click the heart on **Lakeside gravel**, choose **Refresh** and open **Favorites**. It should contain four routes, including Lakeside gravel.
2. Open **All routes** and press `/` to focus search. Try `Ojcow` to find Limestone valley. Pasting `Niepołomice` finds Forest lanes. Search covers names, places, folders and tags. Choosing a collection clears search.
3. **Gravel under 50 km** shows two routes. **Near home** starts empty because the fixture has no home location. Browse collections in the sidebar or choose **Browse** below 1200 logical pixels. Escape closes the drawer and returns focus.
4. Scroll or use Page Up, Page Down, Home and End outside the search field. Use the [large fixtures](fixtures.md) to try 10,000 routes.
5. Choose **Route summary…**. Press Space to activate Cancel. Press Space again to reopen the dialog. Escape returns focus to the same button. Only **Copy summary** writes to the clipboard.
6. Close the window with the system control, then relaunch and quit with Cmd-Q on macOS or Ctrl-Q on Windows and Linux. Try Alt+F4 on Windows. The preview should exit immediately, even with the summary open. Reopening starts with all nine routes.

### Try the P2 workflows

- Open **Filters** to combine sport, distance, ascent, review status and Near home. The folder-plus button saves the current search as a smart folder. Select **Sort** for the six ordering options.
- Check **Lakeside gravel**, switch to **Grid**, and click the route to see details. Press Escape to return. The heart works independently of the checkbox. Try **Select all matching routes** and narrow the search. Only the original IDs still matching stay selected.
- Open **Settings** to choose a starting view, units and a radius around the offline Kraków home point. Try **Revert** and **Save changes**. **Update preferences** keeps a separate draft for categories and approval mode. Saving a draft never schedules a job or grants deletion permission.
- Use the **Library** button to return with your query and selection intact. Choosing an individual collection starts a new search there.

### Try the P3 map

- Choose **Map** to compare the matching tracks. Checkboxes here control visibility. Click a line swatch to isolate a track, click it again to restore the others, or choose the target icon to set the reference. Return to List or Grid to see your original selection.
- Drag a rectangle or choose **Drag or select an area**. Use the arrow keys to move a keyboard selection, Shift with arrows to resize, and Enter to apply it. Escape cancels a draft or clears the applied area. Choose the hand to pan and the fit icon to reset the camera.
- Click a route name or **Review route** to inspect the profile. **Compare copies** opens the matching pair. Click the profile and step through original samples with the arrow keys. Use the expand button and Escape to return.
- Choose the layers icon for a local raster MBTiles file. The preview also works with tracks alone. The [calibration walkthrough](P3.md) generates a test file without external data.

### Try the P4 workflow

1. In List or Grid, select all matching routes, choose **Update** and confirm **Review 9 routes**. On River meadows uncheck **Description** and **Stop**. Use **Compare copies** to inspect both copies, preview the deletion and cancel it. Back in Review, the title should still be the only checked edit.
2. Choose **Apply selected…** and confirm the title change. Open **History**, choose **Preview restore…** and verify the account, original run and single field. Cancel has initial focus. Confirm **Restore** to return to the original title. The restore links to the edit.
3. Select any number of active routes, choose **Update**, then **Apply automatically** to save eligible selected fields directly. The dialog starts with saved defaults. Daily sync has its own **Review permission…** and **Withdraw permission** controls for deletion. Interactive updates never remove copies. Everything here runs against disposable fixtures.
4. **Stop** requests an end to work in progress. Inspect History for the result. If a run needs verification, **Check status** reads back the outcome. Ordinary window close and Quit remain immediate. See [P4](P4.md) for the automated interruption checks.

### Check the real window

```sh
cargo run --locked --manifest-path prototypes/gpui/Cargo.toml --features window-check
```

The opt-in check uses a graphical session, enables reduced motion for this process, prints layout bounds, verifies the named input and dialog focus, and exits. On macOS it saves the Library and confirmation scenes in `target/window-check/` inside this workspace. GPUI draws those images from the app's own scene, excluding OS decorations. Append `-- --walk` on macOS with the standard fixture to capture the P2 views and check focus after opening route details. Use `-- --layouts` to capture all eight P5 scenes at three sizes, both unit preferences and the same 100% and 150% settings as the regular window. Use the regular window for [native keyboard input, composition and OS controls](P5.md#macos-keyboard-and-window-checks).

For an optimized local macOS app bundle, run `sh prototypes/gpui/macos-bundle.sh --release`. Omit `--release` for a debug build. Open the resulting **Routesmith Native Preview.app** under this workspace's `target/`. The script creates an ad hoc signed local test bundle. It neither installs the app nor changes the existing Routesmith profiles.

The [fixture checks](fixtures.md) validate the inventories after refresh and reopening.

### Verify standalone packaging on Apple silicon

Run these from the repository root in a logged-in macOS session with existing capture and event permissions.

```sh
sh prototypes/gpui/macos-bundle.sh --release
python3 -B prototypes/gpui/bench/macos_package.py
python3 -B prototypes/gpui/bench/macos_actions.py
python3 -B prototypes/gpui/bench/macos_actions.py --events
```

The check creates `target/Routesmith Native Preview.zip` under this workspace. It extracts the app into a temporary directory, verifies its signature and dependencies, and opens it twice with fresh profiles. Only the test harness needs Swift and the developer tools. The child processes run with outbound IP, the real home, the source checkout and developer directories denied. The harness stops each test process and removes the extracted copy and profiles. The local app and ZIP remain for inspection. See [the results and limits](P5.md#standalone-apple-silicon-bundle).

### Secondary CI checks

The [native preview workflow](../../.github/workflows/native-preview.yml) runs on relevant pull requests and manual dispatch. The Intel Mac, Windows and Ubuntu jobs attempt a locked release build, headless tests and a window smoke check. The Intel job also stages the app bundle. Ubuntu uses Xvfb. The job summary lists each step's outcome, including skips. These jobs are independent of release checks and do not determine local acceptance.

### Apple silicon qualification

The connected CI job verifies the production feature graph and system links. Run [native qualification](bench/README.md) on the local Apple silicon Mac. The benchmark driver builds only the Rust fixtures and GPUI application.

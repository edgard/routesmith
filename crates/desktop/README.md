# Native desktop

[Build commands](../../docs/development.md) · [User guide](../../docs/guide.md) · [Native readiness](READINESS.md) · [Scenario coverage](parity.md)

Run these commands from the workspace root.

- `task preview` starts [Preview](src/preview.rs) with disposable data and simulated services.
  See [fixtures](fixtures.md) and [native checks](bench/README.md).
- `task run` opens the [connected app](src/main.rs) with your installed profile.
  It shows Welcome on first use and offers [recovery](recovery.md) for unreadable records.
  On macOS, launching again brings the existing window forward.

The app and its [worker](../worker) share a writer lock. Package them together
with the connected feature. Build Preview and window checks separately with
`--no-default-features` so synthetic providers stay out of the packaged worker.
Unit tests use disposable services even in the default workspace.

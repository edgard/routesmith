# Native desktop

[Build commands](../../docs/development.md) · [User guide](../../docs/guide.md) · [Native readiness](READINESS.md) · [Scenario coverage](parity.md)

The workspace runs [the connected entry point](src/main.rs) by default. It opens the installed desktop profile, shows Welcome if no rider is connected, and presents recovery options when records cannot be read. The separate [worker](../worker) runs beside the installed executable. The app and worker share a writer lock. The connected Mac app also raises its existing window on subsequent launches.

[Preview](src/preview.rs) is a development binary with a disposable store and simulated services. Run it from the root with `task preview`. See [fixtures](fixtures.md), [native checks](bench/README.md) and [recovery tests](recovery.md).

The shipping app requires the connected feature. Preview and window checks use `--no-default-features`. Cargo unit tests use the disposable service even when started from the default workspace. Use separate invocations for each service configuration so synthetic provider features never reach the packaged worker.

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

fn main() {
    // A scheduled process must never initialize GPUI or claim the window.
    #[cfg(target_os = "macos")]
    {
        let mut args = std::env::args_os().skip(1);
        if args.next().is_some_and(|arg| arg == "--scheduled") {
            if let Some(revision) = args.next()
                && args.next().is_none()
                && let Some(revision) = revision.to_str()
                && routesmith_application::schedule::scheduled_check(revision).is_ok()
            {
                return;
            }
            std::process::exit(1);
        }
    }
    routesmith_native::run_connected();
}

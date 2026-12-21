#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[derive(Debug, PartialEq, Eq)]
enum Action {
    Unregister,
    Scheduled(String),
}

fn parse(mut args: impl Iterator<Item = std::ffi::OsString>) -> Option<Action> {
    let value = args.next()?.into_string().ok()?;
    if args.next().is_some() {
        return None;
    }
    if value == "--unregister" {
        return Some(Action::Unregister);
    }
    uuid::Uuid::parse_str(&value)
        .is_ok_and(|id| id.to_string() == value)
        .then_some(Action::Scheduled(value))
}

#[cfg(target_os = "macos")]
fn scheduled(revision: &str) -> Result<(), String> {
    use std::os::unix::process::CommandExt;

    // Keychain grants belong to the executable that saved the credentials.
    // Replace this process before opening the store. launchd keeps the same PID.
    let native = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .with_file_name("routesmith-native");
    if !native.symlink_metadata().is_ok_and(|meta| meta.is_file()) {
        return Err("Missing native executable".into());
    }
    Err(std::process::Command::new(native)
        .args(["--scheduled", revision])
        .exec()
        .to_string())
}

#[cfg(not(target_os = "macos"))]
use routesmith_application::schedule::scheduled_check as scheduled;

fn main() -> std::process::ExitCode {
    let result = match parse(std::env::args_os().skip(1)) {
        Some(Action::Unregister) => routesmith_application::schedule::unregister(),
        Some(Action::Scheduled(revision)) => scheduled(&revision),
        None => return std::process::ExitCode::FAILURE,
    };
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(_) => std::process::ExitCode::FAILURE,
    }
}

#[test]
fn accepts_only_a_single_canonical_registration_id_or_local_cleanup() {
    let id = uuid::Uuid::new_v4().to_string();
    let parse = |args: Vec<&str>| parse(args.into_iter().map(Into::into));
    assert_eq!(parse(vec![&id]), Some(Action::Scheduled(id.clone())));
    assert_eq!(parse(vec!["--unregister"]), Some(Action::Unregister));
    for args in [
        vec![],
        vec!["--help"],
        vec!["--token", "secret"],
        vec!["--unregister", &id],
        vec![&id, "--account", "12"],
        vec!["111111111111111111111111111111111111"],
    ] {
        assert!(parse(args).is_none());
    }
}

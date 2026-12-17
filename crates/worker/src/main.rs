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

fn main() -> std::process::ExitCode {
    let result = match parse(std::env::args_os().skip(1)) {
        Some(Action::Unregister) => routesmith_application::schedule::unregister(),
        Some(Action::Scheduled(revision)) => {
            routesmith_application::schedule::scheduled_check(&revision)
        }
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

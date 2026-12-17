use super::{REPAIR, Result, Schedule};

const SERVICE: &str = "routesmith-desktop.service";
const TIMER: &str = "routesmith-desktop.timer";

fn units(job: &Schedule) -> Result<[String; 2]> {
    let path = job
        .worker
        .as_ref()
        .ok_or(REPAIR)?
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('%', "%%")
        .replace('$', "$$");
    let (hour, minute, revision) = (job.minute / 60, job.minute % 60, &job.revision);
    Ok([
        format!(
            r#"[Unit]
Description=Routesmith Desktop daily sync {revision}
Requisite=graphical-session.target
After=graphical-session.target
PartOf=graphical-session.target

[Service]
Type=oneshot
UMask=0077
ExecStart="{path}" {revision}
"#
        ),
        format!(
            r#"[Unit]
Description=Routesmith Desktop daily timer {revision}
PartOf=graphical-session.target

[Timer]
Unit={SERVICE}
OnCalendar=*-*-* {hour:02}:{minute:02}:00
AccuracySec=1s
Persistent=false

[Install]
WantedBy=graphical-session.target
"#
        ),
    ])
}

#[cfg(target_os = "linux")]
mod platform {
    use super::super::*;
    use super::{SERVICE, TIMER, units};
    const TOOL: &str = "/usr/bin/systemctl";

    fn call(args: &[&str]) -> Result<Output> {
        let mut flags = vec!["--user", "--no-pager", "--no-ask-password"];
        flags.extend(args);
        output(TOOL, &flags, None)
    }

    fn files(job: Option<&Schedule>) -> Result<[(std::path::PathBuf, Option<String>); 2]> {
        let root = routesmith_adapters::store::Store::registration_dir()?;
        let [service, timer] = job
            .map(units)
            .transpose()?
            .map_or([None, None], |r| r.map(Some));
        Ok([(root.join(SERVICE), service), (root.join(TIMER), timer)])
    }

    fn state(job: Option<&Schedule>) -> Result<Registration> {
        let mut missing = 0;
        let mut ready = true;
        for (path, expected) in files(job)? {
            let present = owned(&path, expected.as_deref())?;
            let unit = path.file_name().and_then(|v| v.to_str()).ok_or(REPAIR)?;
            let raw = call(&[
                "show",
                unit,
                "--property=LoadState,ActiveState,UnitFileState,FragmentPath,DropInPaths,NeedDaemonReload,Description",
            ])?;
            let text = String::from_utf8(raw.stdout).map_err(|_| UNAVAILABLE)?;
            let property = |name: &str| text.lines().find_map(|s| s.strip_prefix(name));
            if property("LoadState=") == Some("not-found") {
                if !present {
                    missing += 1
                }
                ready = false;
                continue;
            }
            if !raw.status.success() || property("LoadState=").is_none() {
                return Err(UNAVAILABLE.into());
            }
            let binding = job.ok_or(REPAIR)?;
            if property("FragmentPath=") != path.to_str()
                || !property("Description=").is_some_and(|s| s.ends_with(&binding.revision))
                || property("DropInPaths=").is_some_and(|s| !s.is_empty())
            {
                return Err(REPAIR.into());
            }
            ready &= present
                && property("LoadState=") == Some("loaded")
                && property("NeedDaemonReload=") == Some("no");
            if unit == TIMER {
                ready &= property("ActiveState=") == Some("active")
                    && property("UnitFileState=") == Some("enabled");
            }
        }
        Ok(if missing == 2 {
            Registration::Missing
        } else if ready {
            Registration::Active
        } else {
            Registration::Inactive
        })
    }

    impl Host for Native {
        fn worker(&self) -> Result<Option<String>> {
            success(call(&["is-active", "--quiet", "graphical-session.target"])?)?;
            executable().map(Some)
        }
        fn inspect(&self, job: Option<&Schedule>) -> Result<Registration> {
            state(job)
        }
        fn install(&self, job: &Schedule) -> Result<()> {
            for (path, unit) in files(Some(job))? {
                install_file(&path, &unit.ok_or(REPAIR)?)?;
            }
            success(call(&["daemon-reload"])?)?;
            success(call(&["enable", "--now", TIMER])?)?;
            Ok(())
        }
        fn remove(&self, job: &Schedule) -> Result<()> {
            if state(Some(job))? == Registration::Missing {
                return Ok(());
            }
            let files = files(Some(job))?;
            if owned(&files[1].0, files[1].1.as_deref())? {
                success(call(&["disable", "--now", TIMER])?)?;
            }
            for (path, expected) in files.into_iter().rev() {
                if owned(&path, expected.as_deref())? {
                    std::fs::remove_file(path).map_err(|_| REPAIR)?;
                }
            }
            success(call(&["daemon-reload"])?)?;
            Ok(())
        }
        fn notify(&self, message: &str) -> Result<()> {
            success(output(
                "/usr/bin/notify-send",
                &["--app-name=Routesmith", "Routesmith", message],
                None,
            )?)?;
            Ok(())
        }
    }
}

#[test]
fn graphical_user_timer_has_no_catchup_or_ambient_expansion() {
    let job = Schedule {
        account: "99988".into(),
        revision: "revision-id".into(),
        minute: 482,
        enabled: false,
        prepared: true,
        worker: Some("/home/test/$USER 100%/routesmith-worker".into()),
    };
    let [service, timer] = units(&job).unwrap();
    assert!(service.contains("Requisite=graphical-session.target"));
    assert!(
        service.contains("ExecStart=\"/home/test/$$USER 100%%/routesmith-worker\" revision-id")
    );
    assert!(!service.contains("99988") && !timer.contains("99988"));
    assert!(timer.contains("OnCalendar=*-*-* 08:02:00") && timer.contains("Persistent=false"));
    assert!(timer.contains("WantedBy=graphical-session.target") && TIMER.ends_with(".timer"));
}

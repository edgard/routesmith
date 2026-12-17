use super::{REPAIR, Result, Schedule};

const LABEL: &str = "org.routesmith.desktop.daily";

fn plist(job: &Schedule) -> Result<String> {
    let path = job
        .worker
        .as_ref()
        .ok_or(REPAIR)?
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let (hour, minute, revision) = (job.minute / 60, job.minute % 60, &job.revision);
    Ok(format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>{LABEL}</string>
  <key>ProgramArguments</key>
  <array><string>{path}</string><string>{revision}</string></array>
  <key>LimitLoadToSessionType</key><string>Aqua</string>
  <key>RunAtLoad</key><false/>
  <key>StartCalendarInterval</key>
  <dict>
    <key>Hour</key><integer>{hour}</integer>
    <key>Minute</key><integer>{minute}</integer>
  </dict>
</dict>
</plist>
"#
    ))
}

#[cfg(target_os = "macos")]
mod platform {
    use super::super::*;
    use super::{LABEL, plist};
    const TOOL: &str = "/bin/launchctl";
    struct Agent {
        domain: String,
        target: String,
        location: String,
    }
    impl Agent {
        fn new() -> Result<Self> {
            let uid = success(output("/usr/bin/id", &["-u"], None)?)?
                .trim()
                .parse::<u32>()
                .map_err(|_| UNAVAILABLE)?;
            let domain = format!("gui/{uid}");
            let location = routesmith_adapters::store::Store::registration_dir()?
                .join(format!("{LABEL}.plist"));
            Ok(Self {
                target: format!("{domain}/{LABEL}"),
                domain,
                location: location.to_str().ok_or(UNAVAILABLE)?.to_owned(),
            })
        }

        fn check(&self, job: Option<&Schedule>) -> Result<(Registration, bool)> {
            let present = owned(
                Path::new(&self.location),
                job.map(plist).transpose()?.as_deref(),
            )?;
            let disabled = success(output(TOOL, &["print-disabled", &self.domain], None)?)?;
            let disabled = disabled.lines().any(|line| {
                line.contains(&format!("\"{LABEL}\""))
                    && (line.contains("=> disabled") || line.contains("=> true"))
            });
            let state = output(TOOL, &["print", &self.target], None)?;
            if !state.status.success() {
                if state.status.code() != Some(113)
                    && !String::from_utf8_lossy(&state.stderr).contains("Could not find service")
                {
                    return Err(UNAVAILABLE.into());
                }
                return Ok((
                    if present {
                        Registration::Inactive
                    } else {
                        Registration::Missing
                    },
                    false,
                ));
            }
            let state = success(state)?;
            let job = job.ok_or(REPAIR)?;
            let worker = job.worker.as_ref().ok_or(REPAIR)?;
            if !state
                .lines()
                .any(|line| line.trim() == format!("path = {}", self.location))
                || !state
                    .lines()
                    .any(|line| line.trim() == format!("program = {worker}"))
                || !state.lines().any(|line| line.trim() == job.revision)
            {
                return Err(REPAIR.into());
            }
            Ok((
                if present && !disabled {
                    Registration::Active
                } else {
                    Registration::Inactive
                },
                true,
            ))
        }
    }

    impl Host for Native {
        fn worker(&self) -> Result<Option<String>> {
            executable().map(Some)
        }
        fn inspect(&self, job: Option<&Schedule>) -> Result<Registration> {
            Agent::new()?.check(job).map(|(status, _)| status)
        }
        fn install(&self, job: &Schedule) -> Result<()> {
            let agent = Agent::new()?;
            install_file(Path::new(&agent.location), &plist(job)?)?;
            success(output(TOOL, &["enable", &agent.target], None)?)?;
            success(output(
                TOOL,
                &["bootstrap", &agent.domain, &agent.location],
                None,
            )?)?;
            Ok(())
        }
        fn remove(&self, job: &Schedule) -> Result<()> {
            let agent = Agent::new()?;
            if agent.check(Some(job))?.1 {
                success(output(TOOL, &["bootout", &agent.target], None)?)?;
                if agent.check(Some(job))?.1 {
                    return Err(REPAIR.into());
                }
            }
            let path = Path::new(&agent.location);
            if owned(path, Some(&plist(job)?))? {
                std::fs::remove_file(path).map_err(|_| REPAIR)?
            }
            Ok(())
        }
        fn notify(&self, message: &str) -> Result<()> {
            let script = "on run argv\n display notification (item 1 of argv) with title \"Routesmith\"\nend run";
            success(output(
                "/usr/bin/osascript",
                &["-e", script, message],
                None,
            )?)?;
            Ok(())
        }
    }
}

#[test]
fn agent_uses_local_calendar_privately() {
    let job = Schedule {
        account: "99988".into(),
        revision: "revision-id".into(),
        minute: 1217,
        enabled: false,
        prepared: true,
        worker: Some("/Applications/Me & You.app/Contents/MacOS/routesmith-worker".into()),
    };
    let text = plist(&job).unwrap();
    assert!(text.contains("Me &amp; You"));
    assert!(text.contains("<key>Hour</key><integer>20</integer>"));
    assert!(text.contains("<key>Minute</key><integer>17</integer>"));
    assert!(text.contains("revision-id") && !text.contains("99988"));
    assert!(text.contains("Aqua") && text.contains("<key>RunAtLoad</key><false/>"));
    #[cfg(target_os = "macos")]
    {
        let result =
            super::output("/usr/bin/plutil", &["-lint", "-"], Some(text.as_bytes())).unwrap();
        assert!(result.status.success());
    }
}

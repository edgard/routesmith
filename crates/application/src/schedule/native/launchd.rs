use super::{REPAIR, Result, Schedule};

const LABEL: &str = "org.routesmith.desktop.daily";

fn plist(job: &Schedule, label: &str) -> Result<String> {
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
  <key>Label</key><string>{label}</string>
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
        label: String,
        target: String,
        location: String,
    }
    impl Agent {
        fn new() -> Result<Self> {
            Self::at(
                LABEL,
                &routesmith_adapters::store::Store::registration_dir()?,
            )
        }

        fn at(label: &str, directory: &Path) -> Result<Self> {
            let uid = success(output("/usr/bin/id", &["-u"], None)?)?
                .trim()
                .parse::<u32>()
                .map_err(|_| UNAVAILABLE)?;
            let domain = format!("gui/{uid}");
            let location = directory.join(format!("{label}.plist"));
            Ok(Self {
                label: label.to_owned(),
                target: format!("{domain}/{label}"),
                domain,
                location: location.to_str().ok_or(UNAVAILABLE)?.to_owned(),
            })
        }

        fn disabled(&self) -> Result<bool> {
            let disabled = success(output(TOOL, &["print-disabled", &self.domain], None)?)?;
            Ok(disabled.lines().any(|line| {
                line.contains(&format!("\"{}\"", self.label))
                    && (line.contains("=> disabled") || line.contains("=> true"))
            }))
        }

        fn check(&self, job: Option<&Schedule>) -> Result<(Registration, bool)> {
            let present = owned(
                Path::new(&self.location),
                job.map(|job| plist(job, &self.label))
                    .transpose()?
                    .as_deref(),
            )?;
            let disabled = self.disabled()?;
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

        fn install(&self, job: &Schedule) -> Result<()> {
            install_file(Path::new(&self.location), &plist(job, &self.label)?)?;
            // Only reverse a disabled override. Creating a new service does
            // not need a persistent entry in the user's override database.
            if self.disabled()? {
                success(output(TOOL, &["enable", &self.target], None)?)?;
            }
            success(output(
                TOOL,
                &["bootstrap", &self.domain, &self.location],
                None,
            )?)?;
            Ok(())
        }

        fn remove(&self, job: &Schedule) -> Result<()> {
            if self.check(Some(job))?.1 {
                success(output(TOOL, &["bootout", &self.target], None)?)?;
                if self.check(Some(job))?.1 {
                    return Err(REPAIR.into());
                }
            }
            let path = Path::new(&self.location);
            if owned(path, Some(&plist(job, &self.label)?))? {
                std::fs::remove_file(path).map_err(|_| REPAIR)?
            }
            Ok(())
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
            Agent::new()?.install(job)
        }
        fn remove(&self, job: &Schedule) -> Result<()> {
            Agent::new()?.remove(job)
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

    #[test]
    #[ignore = "requires a disposable GitHub-hosted macOS GUI session"]
    fn hosted_launch_agent() {
        use chrono::Timelike;
        use std::{env, path::PathBuf};
        use uuid::Uuid;

        assert_eq!(env::var("GITHUB_ACTIONS").as_deref(), Ok("true"));
        assert_eq!(env::var("RUNNER_OS").as_deref(), Ok("macOS"));
        assert_eq!(
            env::var("ROUTESMITH_SMOKE_HOST").as_deref(),
            Ok("github-hosted")
        );
        let root = PathBuf::from(env::var_os("RUNNER_TEMP").unwrap());
        assert!(root.is_absolute() && root.is_dir());
        let temp = tempfile::tempdir_in(root).unwrap();
        let label = format!("org.routesmith.ci.{}", Uuid::new_v4().simple());
        let agent = Agent::at(&label, &temp.path().canonicalize().unwrap()).unwrap();
        assert_ne!(agent.domain, "gui/0");
        assert_eq!(agent.check(None), Ok((Registration::Missing, false)));
        assert!(!agent.disabled().unwrap());

        // On assertion failure, unload only the private plist in the fresh
        // directory, even if a change to launchctl output broke inspection.
        struct Cleanup<'a>(&'a Agent);
        impl Drop for Cleanup<'_> {
            fn drop(&mut self) {
                if Path::new(&self.0.location).is_file() {
                    let _ = output(TOOL, &["bootout", &self.0.domain, &self.0.location], None);
                }
            }
        }
        let _cleanup = Cleanup(&agent);
        // Never start a worker. Both appointments are hours away and the
        // executable would be a no-op even if the runner's clock changed.
        let minute = (chrono::Local::now().num_seconds_from_midnight() / 60) as u16;
        let first = Schedule {
            account: "99988".into(),
            revision: Uuid::new_v4().simple().to_string(),
            minute: (minute + 360) % 1440,
            enabled: false,
            prepared: true,
            worker: Some("/usr/bin/true".into()),
        };
        let second = Schedule {
            revision: Uuid::new_v4().simple().to_string(),
            minute: (minute + 720) % 1440,
            ..first.clone()
        };

        agent.install(&first).unwrap();
        assert_eq!(agent.check(Some(&first)), Ok((Registration::Active, true)));
        assert!(agent.install(&second).is_err());
        assert!(agent.remove(&second).is_err());
        assert_eq!(agent.check(Some(&first)), Ok((Registration::Active, true)));

        // Unload the service without changing any persistent user overrides.
        success(output(TOOL, &["bootout", &agent.target], None).unwrap()).unwrap();
        assert_eq!(
            agent.check(Some(&first)),
            Ok((Registration::Inactive, false))
        );
        agent.remove(&first).unwrap();
        assert_eq!(agent.check(None), Ok((Registration::Missing, false)));

        agent.install(&second).unwrap();
        assert!(agent.remove(&first).is_err());
        assert_eq!(agent.check(Some(&second)), Ok((Registration::Active, true)));
        agent.remove(&second).unwrap();
        assert_eq!(agent.check(None), Ok((Registration::Missing, false)));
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
    let text = plist(&job, LABEL).unwrap();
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

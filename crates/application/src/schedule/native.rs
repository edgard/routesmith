//! Native per-user registrations. Never pass account data, keys, destinations
//! or paths selected by the webview to the scheduler.
use super::{Host, REPAIR, Registration, Result, Schedule, UNAVAILABLE};
use std::{
    path::Path,
    process::{Command, Output, Stdio},
};

#[cfg(any(test, target_os = "macos"))]
mod launchd;
#[cfg(any(test, target_os = "linux"))]
mod systemd;
#[cfg(windows)]
mod windows;

pub(super) struct Native;

fn executable() -> Result<String> {
    let exe = std::env::current_exe().map_err(|_| UNAVAILABLE)?;
    let path = exe.with_file_name(format!("routesmith-worker{}", std::env::consts::EXE_SUFFIX));
    let meta = path.symlink_metadata().map_err(|_| UNAVAILABLE)?;
    if !meta.is_file() || !path.is_absolute() {
        return Err(UNAVAILABLE.into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o111 == 0 {
            return Err(UNAVAILABLE.into());
        }
    }
    let path = path.to_str().ok_or(UNAVAILABLE)?;
    #[cfg(windows)]
    let path = path.strip_prefix(r"\\?\").unwrap_or(path);
    if path.chars().any(char::is_control) {
        return Err(UNAVAILABLE.into());
    }
    Ok(path.to_owned())
}

fn output(program: impl AsRef<Path>, args: &[&str], input: Option<&[u8]>) -> Result<Output> {
    use std::io::Write;
    let mut command = Command::new(program.as_ref());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = command
        .args(args)
        .env("LC_ALL", "C")
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| UNAVAILABLE)?;
    if let Some(bytes) = input
        && child
            .stdin
            .take()
            .ok_or(UNAVAILABLE)?
            .write_all(bytes)
            .is_err()
    {
        let _ = child.kill();
        let _ = child.wait();
        return Err(UNAVAILABLE.into());
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(12);
    while child.try_wait().map_err(|_| UNAVAILABLE)?.is_none() {
        if std::time::Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(UNAVAILABLE.into());
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    child.wait_with_output().map_err(|_| UNAVAILABLE.into())
}

fn success(output: Output) -> Result<String> {
    if !output.status.success() {
        return Err(UNAVAILABLE.into());
    }
    String::from_utf8(output.stdout).map_err(|_| UNAVAILABLE.into())
}

#[cfg(unix)]
fn install_file(path: &Path, text: &str) -> Result<()> {
    use std::io::Write;
    std::fs::create_dir_all(path.parent().ok_or(UNAVAILABLE)?).map_err(|_| UNAVAILABLE)?;
    let mut file = routesmith_adapters::store::create_private_output(path).map_err(|_| REPAIR)?;
    if file
        .write_all(text.as_bytes())
        .and_then(|_| file.sync_all())
        .is_err()
    {
        drop(file);
        let _ = std::fs::remove_file(path);
        return Err(UNAVAILABLE.into());
    }
    Ok(())
}

/// Exact bytes are our ownership proof, including the path we originally
/// registered. A same-name foreign file, symlink or modified job is left alone.
#[cfg(unix)]
fn owned(path: &Path, expected: Option<&str>) -> Result<bool> {
    use std::os::unix::fs::MetadataExt;
    let meta = match path.symlink_metadata() {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(_) => return Err(UNAVAILABLE.into()),
    };
    let expected = expected.ok_or(REPAIR)?;
    if !meta.is_file()
        || meta.nlink() != 1
        || meta.len() != expected.len() as u64
        || std::fs::read(path).map_err(|_| REPAIR)? != expected.as_bytes()
    {
        return Err(REPAIR.into());
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    #[test]
    fn refuses_foreign_files_and_redirected_units() {
        use super::*;
        let root = tempfile::tempdir().unwrap();
        let unit = root.path().join("unit");
        let alias = root.path().join("alias");
        assert!(!owned(&unit, None).unwrap());
        install_file(&unit, "our revision").unwrap();
        assert!(owned(&unit, Some("our revision")).unwrap());
        assert!(owned(&unit, Some("wrong revision")).is_err());
        assert!(owned(&unit, None).is_err());
        assert!(install_file(&unit, "new revision").is_err());
        std::os::unix::fs::symlink(&unit, &alias).unwrap();
        assert!(owned(&alias, Some("our revision")).is_err());
    }
}

//! Native per-user registrations. Never pass account data, keys, destinations
//! or paths selected by the UI to the scheduler.
use super::{Host, REPAIR, Registration, Result, Schedule, UNAVAILABLE};
use std::{
    io::{Read, Write},
    path::Path,
    process::{Command, Output, Stdio},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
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

// Never parse truncated scheduler state or buffer runaway output until the timeout.
const OUTPUT_LIMIT: u64 = 4 * 1024 * 1024;

fn drain(pipe: impl Read + Send + 'static) -> Result<JoinHandle<std::io::Result<Vec<u8>>>> {
    thread::Builder::new()
        .spawn(move || {
            let mut bytes = Vec::new();
            pipe.take(OUTPUT_LIMIT + 1).read_to_end(&mut bytes)?;
            if bytes.len() as u64 > OUTPUT_LIMIT {
                return Err(std::io::ErrorKind::InvalidData.into());
            }
            Ok(bytes)
        })
        .map_err(|_| UNAVAILABLE.into())
}

fn finish<T>(task: JoinHandle<std::io::Result<T>>) -> Result<T> {
    task.join()
        .map_err(|_| UNAVAILABLE)?
        .map_err(|_| UNAVAILABLE.into())
}

fn output(program: impl AsRef<Path>, args: &[&str], input: Option<&[u8]>) -> Result<Output> {
    output_with_timeout(program, args, input, Duration::from_secs(12))
}

fn output_with_timeout(
    program: impl AsRef<Path>,
    args: &[&str],
    input: Option<&[u8]>,
    timeout: Duration,
) -> Result<Output> {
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
    let deadline = Instant::now() + timeout;
    // Never block the timeout loop on a full pipe, or on EOF from a descendant.
    let result = (|| {
        let stdout = drain(child.stdout.take().ok_or(UNAVAILABLE)?)?;
        let stderr = drain(child.stderr.take().ok_or(UNAVAILABLE)?)?;
        let stdin = if let Some(bytes) = input {
            let mut pipe = child.stdin.take().ok_or(UNAVAILABLE)?;
            let bytes = bytes.to_owned();
            Some(
                thread::Builder::new()
                    .spawn(move || pipe.write_all(&bytes))
                    .map_err(|_| UNAVAILABLE)?,
            )
        } else {
            None
        };
        loop {
            if let Some(status) = child.try_wait().map_err(|_| UNAVAILABLE)?
                && stdout.is_finished()
                && stderr.is_finished()
                && stdin.as_ref().is_none_or(JoinHandle::is_finished)
            {
                if let Some(writer) = stdin {
                    finish(writer)?;
                }
                return Ok(Output {
                    status,
                    stdout: finish(stdout)?,
                    stderr: finish(stderr)?,
                });
            }
            if Instant::now() >= deadline {
                return Err(UNAVAILABLE.into());
            }
            thread::sleep(Duration::from_millis(10));
        }
    })();
    if result.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    result
}

fn success(output: Output) -> Result<String> {
    if !output.status.success() {
        return Err(UNAVAILABLE.into());
    }
    String::from_utf8(output.stdout).map_err(|_| UNAVAILABLE.into())
}

#[cfg(unix)]
fn install_file(path: &Path, text: &str) -> Result<()> {
    std::fs::create_dir_all(path.parent().ok_or(UNAVAILABLE)?).map_err(|_| UNAVAILABLE)?;
    routesmith_adapters::store::write_private_output(path, text.as_bytes())
        .map_err(|_| REPAIR.into())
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
    fn drains_large_scheduler_output_before_exit_and_times_out_blocked_input() {
        use super::*;
        let script = "dd if=/dev/zero bs=1024 count=1024 2>/dev/null; dd if=/dev/zero bs=1024 count=1024 >&2 2>/dev/null; cat";
        let input = vec![1; 1024 * 1024];
        let out = output("/bin/sh", &["-c", script], Some(&input)).unwrap();
        assert!(out.status.success());
        assert_eq!(out.stderr, vec![0; input.len()]);
        assert_eq!(out.stdout.len(), 2 * input.len());
        assert_eq!(&out.stdout[input.len()..], input.as_slice());
        assert!(finish(drain(std::io::repeat(0)).unwrap()).is_err());
        let start = Instant::now();
        assert!(
            output_with_timeout(
                "/bin/sh",
                &["-c", "exec sleep 5"],
                Some(&input),
                Duration::from_millis(100)
            )
            .is_err()
        );
        assert!(start.elapsed() < Duration::from_secs(4));
    }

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

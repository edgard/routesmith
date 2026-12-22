//! Native per-user registrations. Never pass account data, keys, destinations
//! or paths selected by the UI to the scheduler.
use super::{Host, REPAIR, Registration, Result, Schedule, UNAVAILABLE};
#[cfg(unix)]
use std::os::fd::AsFd as PipeHandle;
#[cfg(windows)]
use std::os::windows::io::AsRawHandle as PipeHandle;
use std::{
    io::{self, Read, Write},
    path::Path,
    process::{Command, Output, Stdio},
    thread,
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
const OUTPUT_LIMIT: usize = 4 * 1024 * 1024;

#[cfg(unix)]
fn nonblocking(pipe: &impl PipeHandle) -> io::Result<()> {
    Ok(rustix::io::ioctl_fionbio(pipe, true)?)
}

#[cfg(windows)]
fn nonblocking(pipe: &std::process::ChildStdin) -> io::Result<()> {
    use std::ptr::null;
    use windows_sys::Win32::System::Pipes::{PIPE_NOWAIT, SetNamedPipeHandleState};
    // SAFETY: The writable pipe and mode live through the call; no optional settings.
    if unsafe { SetNamedPipeHandleState(pipe.as_raw_handle(), &PIPE_NOWAIT, null(), null()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(windows)]
fn read_pipe(pipe: &mut (impl Read + PipeHandle), buf: &mut [u8]) -> io::Result<usize> {
    use std::ptr::null_mut;
    use windows_sys::Win32::System::Pipes::PeekNamedPipe;
    // Read-only child pipes lack permission to set PIPE_NOWAIT. We are the only
    // reader, so bytes reported by PeekNamedPipe cannot be consumed elsewhere.
    let mut available = 0;
    // SAFETY: The handle is borrowed, and only the byte count is requested.
    if unsafe {
        PeekNamedPipe(
            pipe.as_raw_handle(),
            null_mut(),
            0,
            null_mut(),
            &mut available,
            null_mut(),
        )
    } == 0
    {
        let error = io::Error::last_os_error();
        return if error.kind() == io::ErrorKind::BrokenPipe {
            Ok(0)
        } else {
            Err(error)
        };
    }
    if available == 0 {
        return Err(io::ErrorKind::WouldBlock.into());
    }
    let count = buf.len().min(available as usize);
    pipe.read(&mut buf[..count])
}

fn retry(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
    )
}

fn drain(pipe: &mut Option<impl Read + PipeHandle>, bytes: &mut Vec<u8>) -> io::Result<bool> {
    let Some(reader) = pipe else { return Ok(false) };
    let mut buf = [0; 16 * 1024];
    #[cfg(unix)]
    let read = reader.read(&mut buf);
    #[cfg(windows)]
    let read = read_pipe(reader, &mut buf);
    match read {
        Ok(0) => *pipe = None,
        Ok(n) if bytes.len() + n <= OUTPUT_LIMIT => bytes.extend_from_slice(&buf[..n]),
        Ok(_) => return Err(io::ErrorKind::InvalidData.into()),
        Err(e) if retry(&e) => return Ok(false),
        Err(e) => return Err(e),
    }
    Ok(true)
}

fn output(program: impl AsRef<Path>, args: &[&str], input: Option<&[u8]>) -> Result<Output> {
    output_with_timeout(
        Command::new(program.as_ref()).args(args),
        input,
        Duration::from_secs(12),
    )
}

fn output_with_timeout(
    command: &mut Command,
    input: Option<&[u8]>,
    timeout: Duration,
) -> Result<Output> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = command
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
    // Keep ownership of every pipe here: a descendant can retain its ends even
    // after the command exits, so waiting for EOF in blocking workers can leak them.
    let result = (|| -> io::Result<Output> {
        #[cfg(unix)]
        {
            nonblocking(child.stdout.as_ref().ok_or(io::ErrorKind::InvalidInput)?)?;
            nonblocking(child.stderr.as_ref().ok_or(io::ErrorKind::InvalidInput)?)?;
        }
        let mut remaining = input.unwrap_or_default();
        if remaining.is_empty() {
            child.stdin = None;
        } else {
            nonblocking(child.stdin.as_ref().ok_or(io::ErrorKind::InvalidInput)?)?;
        }
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        while Instant::now() < deadline {
            let mut progress = drain(&mut child.stdout, &mut stdout)?;
            progress |= drain(&mut child.stderr, &mut stderr)?;
            if let Some(writer) = &mut child.stdin {
                let count = remaining.len().min(16 * 1024);
                match writer.write(&remaining[..count]) {
                    // A full Windows byte pipe in PIPE_NOWAIT mode can write zero bytes.
                    Ok(n) => {
                        remaining = &remaining[n..];
                        progress |= n != 0;
                    }
                    Err(e) if retry(&e) => {}
                    Err(e) => return Err(e),
                }
                if remaining.is_empty() {
                    child.stdin = None;
                }
            }
            if child.stdout.is_none()
                && child.stderr.is_none()
                && child.stdin.is_none()
                && let Some(status) = child.try_wait()?
            {
                return Ok(Output {
                    status,
                    stdout,
                    stderr,
                });
            }
            if !progress {
                thread::sleep(Duration::from_millis(2));
            }
        }
        Err(io::ErrorKind::TimedOut.into())
    })();
    if result.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    result.map_err(|_| UNAVAILABLE.into())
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
    #[test]
    fn drains_large_scheduler_output_while_writing_input() {
        use super::*;
        const CHILD: &str = "ROUTESMITH_TEST_PIPE_TRANSFER";
        const SIZE: usize = 1024 * 1024;
        let stdout = vec![0; SIZE];
        let stderr = vec![2; SIZE];
        if std::env::var_os(CHILD).is_some() {
            // Fill both output pipes before reading any input.
            io::stdout().write_all(&stdout).unwrap();
            io::stderr().write_all(&stderr).unwrap();
            let received = io::copy(&mut io::stdin(), &mut io::stdout()).unwrap();
            assert_eq!(received, SIZE as u64);
            io::stdout().flush().unwrap();
            std::process::exit(0);
        }
        let input = (0..=u8::MAX).cycle().take(SIZE).collect::<Vec<_>>();
        let out = output_with_timeout(
            Command::new(std::env::current_exe().unwrap())
                .args(["--exact", thread::current().name().unwrap(), "--nocapture"])
                .env(CHILD, "1"),
            Some(&input),
            Duration::from_secs(30),
        )
        .unwrap();
        assert!(out.status.success());
        assert!(out.stderr == stderr);
        // The test harness prints a banner before the child writes its payload.
        assert!(out.stdout.ends_with(&[stdout, input].concat()));
    }

    #[cfg(unix)]
    #[test]
    fn enforces_output_limit_and_times_out_blocked_input() {
        use super::*;
        let input = vec![1; 1024 * 1024];
        let limit = vec![1; OUTPUT_LIMIT + 1];
        let out = output("/bin/cat", &[], Some(&limit[..OUTPUT_LIMIT])).unwrap();
        assert_eq!(out.stdout.len(), OUTPUT_LIMIT);
        assert!(output("/bin/cat", &[], Some(&limit)).is_err());
        let start = Instant::now();
        assert!(
            output_with_timeout(
                Command::new("/bin/sh").args(["-c", "exec sleep 5"]),
                Some(&input),
                Duration::from_millis(100)
            )
            .is_err()
        );
        assert!(start.elapsed() < Duration::from_secs(4));
    }

    #[test]
    fn timeout_closes_all_pipes_inherited_by_a_descendant() {
        use super::*;
        const ROOT: &str = "ROUTESMITH_TEST_PIPE_ROOT";
        const DESCENDANT: &str = "ROUTESMITH_TEST_PIPE_DESCENDANT";
        const SIZE: usize = 1024 * 1024;
        let mut command = Command::new(std::env::current_exe().unwrap());
        command.args(["--exact", thread::current().name().unwrap(), "--nocapture"]);
        let wait_for = |path: &Path| {
            let deadline = Instant::now() + Duration::from_secs(5);
            while !path.exists() {
                assert!(Instant::now() < deadline, "missing {}", path.display());
                thread::sleep(Duration::from_millis(10));
            }
        };
        if let Some(root) = std::env::var_os(ROOT) {
            if std::env::var_os(DESCENDANT).is_none() {
                #[expect(
                    clippy::zombie_processes,
                    reason = "the parent must exit before its descendant"
                )]
                let _descendant = command.env(DESCENDANT, "1").spawn().unwrap();
                return;
            }
            let root = Path::new(&root);
            wait_for(&root.join("release"));
            let received = io::copy(&mut io::stdin(), &mut io::sink()).unwrap();
            assert!((1..SIZE as u64).contains(&received));
            assert!(io::stdout().write_all(b"probe\n").is_err());
            assert!(io::stderr().write_all(b"probe\n").is_err());
            std::fs::write(root.join("closed"), []).unwrap();
            std::process::exit(0); // Don't let the test harness write to closed stdout.
        }
        let root = tempfile::tempdir().unwrap();
        let start = Instant::now();
        let timeout = Duration::from_millis(500);
        let result = output_with_timeout(
            command.env(ROOT, root.path()),
            Some(&vec![1; SIZE]),
            timeout,
        );
        assert!(result.is_err());
        assert!((timeout..Duration::from_secs(4)).contains(&start.elapsed()));
        std::fs::write(root.path().join("release"), []).unwrap();
        wait_for(&root.path().join("closed"));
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

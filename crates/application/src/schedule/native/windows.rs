use super::*;
use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf};

fn powershell() -> Result<PathBuf> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetSystemDirectoryW(buffer: *mut u16, size: u32) -> u32;
    }
    let mut buffer = [0u16; 32768];
    // SAFETY: The buffer is writable for exactly the declared number of WCHARs.
    let len = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
    if len == 0 || len >= buffer.len() {
        return Err(UNAVAILABLE.into());
    }
    Ok(PathBuf::from(OsString::from_wide(&buffer[..len]))
        .join(r"WindowsPowerShell\v1.0\powershell.exe"))
}

fn task(operation: &str, job: Option<&Schedule>, message: Option<&str>) -> Result<Registration> {
    let input = serde_json::to_vec(&serde_json::json!({
        "operation":operation,"revision":job.map(|j|&j.revision),
        "worker":job.and_then(|j|j.worker.as_ref()),
        "minute":job.map(|j|j.minute),"message":message
    }))
    .map_err(|_| REPAIR)?;
    let out = success(output(
        powershell()?,
        &[
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            include_str!("task.ps1"),
        ],
        Some(&input),
    )?)?;
    match out.trim() {
        "Absent" => Ok(Registration::Missing),
        "Active" => Ok(Registration::Active),
        "Inactive" => Ok(Registration::Inactive),
        _ => Err(REPAIR.into()),
    }
}

impl Host for Native {
    fn worker(&self) -> Result<Option<String>> {
        executable().map(Some)
    }
    fn inspect(&self, job: Option<&Schedule>) -> Result<Registration> {
        task("inspect", job, None)
    }
    fn install(&self, job: &Schedule) -> Result<()> {
        task("install", Some(job), None).map(|_| ())
    }
    fn remove(&self, job: &Schedule) -> Result<()> {
        task("remove", Some(job), None).map(|_| ())
    }
    fn notify(&self, message: &str) -> Result<()> {
        task("notify", None, Some(message)).map(|_| ())
    }
}

//! Only desktop-owned names enter this module. Never follow a redirected database.
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};

use super::{RECOVERY, Result, SqlResult};

const PRIVATE: &str = "Routesmith needs a private, accessible data directory for this user.";
pub(super) const BUSY: &str =
    "Another operation is using this library. Try again when it finishes.";

fn metadata(path: &Path) -> Result<Option<Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                // Includes junctions in addition to ordinary symbolic links.
                if meta.file_attributes() & 0x400 != 0 {
                    return Err(PRIVATE.into());
                }
            }
            if meta.is_symlink() || !(meta.is_dir() || meta.is_file()) {
                return Err(PRIVATE.into());
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                if meta.mode() & 0o077 != 0 || (meta.is_file() && meta.nlink() != 1) {
                    return Err(PRIVATE.into());
                }
            }
            Ok(Some(meta))
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(_) => Err(PRIVATE.into()),
    }
}

pub(super) fn directory_exists(path: &Path) -> Result<bool> {
    match metadata(path)? {
        None => Ok(false),
        Some(meta) if meta.is_dir() => Ok(true),
        _ => Err(PRIVATE.into()),
    }
}

pub(super) fn size(path: &Path) -> Result<Option<u64>> {
    match metadata(path)? {
        None => Ok(None),
        Some(meta) if meta.is_file() => Ok(Some(meta.len())),
        _ => Err(PRIVATE.into()),
    }
}

// Use a protected, inheritable OWNER RIGHTS DACL. In particular database journals
// and other files created by SQLite must inherit the same private permissions.
#[cfg(windows)]
fn owner_only(path: &Path) -> Result<()> {
    use std::{os::windows::ffi::OsStrExt, ptr};
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::{
            Authorization::{
                ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
            },
            DACL_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION, SetFileSecurityW,
        },
    };

    let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let acl: Vec<u16> = "D:P(A;OICI;FA;;;OW)".encode_utf16().chain([0]).collect();
    let mut descriptor = ptr::null_mut();
    // SAFETY: Both strings are nul-terminated for the duration of these calls.
    // The converted descriptor is freed once after SetFileSecurityW returns.
    unsafe {
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            acl.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            ptr::null_mut(),
        ) == 0
        {
            return Err(PRIVATE.into());
        }
        let ok = SetFileSecurityW(
            path.as_ptr(),
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            descriptor,
        );
        LocalFree(descriptor);
        if ok == 0 {
            return Err(PRIVATE.into());
        }
    }
    Ok(())
}

pub(super) fn ensure_dir(path: &Path) -> Result<()> {
    if !directory_exists(path)? {
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.recursive(true).create(path).map_err(|_| PRIVATE)?;
        if !directory_exists(path)? {
            return Err(PRIVATE.into());
        }
    }
    #[cfg(windows)]
    owner_only(path)?;
    Ok(())
}

fn file(path: &Path, new: bool) -> Result<File> {
    let mut opts = OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.read(true)
        .write(true)
        .create_new(new)
        .open(path)
        .map_err(|_| PRIVATE.into())
}

pub(super) struct WriterLock(pub(super) File);

impl Drop for WriterLock {
    fn drop(&mut self) {
        // A concurrent spawn can briefly inherit a duplicate descriptor.
        // Release the lock after Writer's progress cleanup, even if another
        // descriptor remains open. This also covers errors during startup.
        let _ = fs2::FileExt::unlock(&self.0);
    }
}

pub(super) fn lock(path: &Path) -> Result<WriterLock> {
    // A competing creator can win the race to create the permanent lock file.
    let f = match size(path)? {
        Some(_) => file(path, false)?,
        None => file(path, true).or_else(|e| match size(path)? {
            Some(_) => file(path, false),
            None => Err(e),
        })?,
    };
    loop {
        match fs2::FileExt::try_lock_exclusive(&f) {
            Ok(()) => return Ok(WriterLock(f)),
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) if error.raw_os_error() == fs2::lock_contended_error().raw_os_error() => {
                return Err(BUSY.into());
            }
            Err(_) => return Err(PRIVATE.into()),
        }
    }
}

pub(super) fn parts(path: &Path) -> impl Iterator<Item = PathBuf> + '_ {
    ["", "-journal", "-wal", "-shm"]
        .into_iter()
        .map(move |suffix| {
            let mut name = path.as_os_str().to_os_string();
            name.push(suffix);
            PathBuf::from(name)
        })
}

pub(super) fn remove_cache(path: &Path) -> Result<()> {
    for file in parts(path) {
        if size(&file)?.is_some() {
            fs::remove_file(file)
                .map_err(|_| "Could not remove a download. Close other readers and retry.")?;
        }
    }
    Ok(())
}

pub(super) fn create(path: &Path) -> Result<Connection> {
    for part in parts(path) {
        if size(&part)?.is_some() {
            return Err(RECOVERY.into());
        }
    }
    // SQLite creates rollback journals with the permissions of this file.
    file(path, true)?.sync_all().map_err(|_| PRIVATE)?;
    let conn = connect(path, true)?;
    conn.execute_batch("PRAGMA journal_mode = DELETE; PRAGMA user_version = 1;")
        .checked()?;
    Ok(conn)
}

pub(super) fn open(path: &Path, writable: bool) -> Result<Connection> {
    checked_open(path, writable, None)
}

pub(super) fn reader(store: &super::Store, path: &Path) -> Result<Connection> {
    checked_open(path, false, Some(store))
}

fn checked_open(path: &Path, writable: bool, store: Option<&super::Store>) -> Result<Connection> {
    if !directory_exists(path.parent().ok_or(PRIVATE)?)? || size(path)?.is_none() {
        return Err(RECOVERY.into());
    }
    for part in parts(path).skip(1) {
        size(&part)?;
    }
    let conn = connect(path, writable)?;
    let version = conn.query_row("PRAGMA user_version", [], |row| row.get::<_, u32>(0));
    if let Some(store) = store
        && let Err(error) = &version
        && error
            .sqlite_error()
            .is_some_and(|e| e.extended_code == rusqlite::ffi::SQLITE_READONLY_ROLLBACK)
    {
        drop(conn);
        // A live publisher pins this Store's writer lease until the guard drops.
        let owner = store.progress.try_lock().map_err(|_| BUSY)?;
        let _lock = if owner.is_none() {
            Some(lock(&store.data.join(super::LOCK))?)
        } else {
            None
        };
        // Let SQLite undo the interrupted transaction; never recreate a database.
        drop(open(path, true)?);
        return open(path, false);
    }
    if version.checked()? != 1 {
        return Err(RECOVERY.into());
    }
    Ok(conn)
}

fn connect(path: &Path, writable: bool) -> Result<Connection> {
    // Resolve platform aliases above the checked private root (e.g. /var on
    // macOS). SQLite NOFOLLOW still protects the database itself.
    #[cfg(unix)]
    let path = path
        .parent()
        .ok_or(PRIVATE)?
        .canonicalize()
        .map_err(|_| PRIVATE)?
        .join(path.file_name().ok_or(PRIVATE)?);
    let access = if writable {
        OpenFlags::SQLITE_OPEN_READ_WRITE
    } else {
        OpenFlags::SQLITE_OPEN_READ_ONLY
    };
    let conn = Connection::open_with_flags(
        path,
        access | OpenFlags::SQLITE_OPEN_NO_MUTEX | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )
    .checked()?;
    conn.busy_timeout(Duration::from_secs(2)).checked()?;
    conn.execute_batch(
        "PRAGMA trusted_schema = OFF; PRAGMA temp_store = MEMORY; PRAGMA foreign_keys = ON;",
    )
    .checked()?;
    if writable {
        conn.execute_batch("PRAGMA synchronous = FULL; PRAGMA fullfsync = ON;")
            .checked()?;
    }
    Ok(conn)
}

pub(super) fn check(conn: &Connection) -> Result<()> {
    let status: String = conn
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .checked()?;
    if status != "ok" {
        return Err(RECOVERY.into());
    }
    Ok(())
}

/// Publish only a complete file, without replacing an existing destination.
pub fn write_private_output(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    publish(path, |file| file.write_all(bytes))
}

fn publish(path: &Path, write: impl FnOnce(&mut File) -> std::io::Result<()>) -> Result<()> {
    const DESTINATION: &str = "Choose a new file in a writable location.";
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().ok_or(DESTINATION)?)
        .map_err(|_| DESTINATION)?;
    #[cfg(windows)]
    owner_only(tmp.path())?;
    write(tmp.as_file_mut())
        .and_then(|_| tmp.as_file().sync_all())
        .map_err(|_| "The file could not be completed. Choose another location and retry.")?;
    tmp.persist_noclobber(path).map_err(|_| DESTINATION)?;
    Ok(())
}

#[test]
fn partial_output_is_never_published_and_can_be_retried() {
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("backup.json");
    assert!(
        publish(&path, |file| {
            file.write_all(b"partial")?;
            assert!(!path.exists());
            Err(std::io::Error::other("disk full"))
        })
        .is_err()
    );
    assert_eq!(dir.path().read_dir().unwrap().count(), 0);
    write_private_output(&path, b"complete").unwrap();
    assert!(write_private_output(&path, b"replacement").is_err());
    assert_eq!(fs::read(path).unwrap(), b"complete");
}

//! The connected Mac app owns one window per home. Preview and the worker are independent.
use gpui_kit::App;
use kqueue::{EventFilter, FilterFlag, Watcher};
use std::{
    fs::{self, TryLockError},
    io::{self, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
};

pub fn claim() -> io::Result<Option<async_channel::Receiver<()>>> {
    let home = std::env::home_dir().ok_or(io::ErrorKind::NotFound)?;
    let dir = home.join("Library/Application Support");
    fs::create_dir_all(&dir)?;
    let mut file = fs::File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(dir.join("org.routesmith.desktop.lock"))?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.nlink() != 1 || meta.mode() & 0o077 != 0 {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    // Register before competing for the lock so a simultaneous launch can't miss a wakeup.
    let mut watcher = Watcher::new()?;
    watcher.add_file(&file, EventFilter::EVFILT_VNODE, FilterFlag::NOTE_WRITE)?;
    watcher.watch()?;
    match file.try_lock() {
        Err(TryLockError::WouldBlock) => {
            file.write_all(&[1])?;
            return Ok(None);
        }
        Err(TryLockError::Error(error)) => return Err(error),
        Ok(()) => {}
    }
    let (wake, reopen) = async_channel::bounded(1);
    std::thread::Builder::new()
        .name("reopen".into())
        .spawn(move || {
            let _lock = file;
            for _ in &watcher {
                if wake.try_send(()).is_err_and(|e| e.is_closed()) {
                    break;
                }
            }
        })?;
    Ok(Some(reopen))
}

pub fn raise(cx: &mut App) {
    cx.activate(true);
    if let Some(window) = cx.windows().first() {
        let _ = window.update(cx, |_, window, _| window.activate_window());
    }
}

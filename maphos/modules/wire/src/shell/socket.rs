//! Opening sockets, also where the path is too long for one.
use std::fs::{self, File};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::FileTypeExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};

/// The system allows 107 bytes for the path of a socket. Folders of worktrees are longer than that.
const LONGEST: usize = 100;

/// Calls `open` with a path that is short enough: a long one goes through the opened folder.
fn short<T>(path: &Path, open: impl FnOnce(&Path) -> io::Result<T>) -> io::Result<T> {
    if path.as_os_str().as_bytes().len() <= LONGEST {
        return open(path);
    }
    let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(io::ErrorKind::InvalidInput.into());
    };
    let folder = File::open(folder)?;
    open(&PathBuf::from(std::format!("/proc/self/fd/{}", folder.as_raw_fd())).join(name))
}

pub fn connect(path: &Path) -> io::Result<UnixStream> {
    short(path, |path| UnixStream::connect(path))
}

/// Listens. A socket left behind by a program that was killed is replaced, one that is in use is an error.
pub fn listen(path: &Path) -> io::Result<UnixListener> {
    match short(path, |path| UnixListener::bind(path)) {
        Err(e) if e.kind() == io::ErrorKind::AddrInUse => {}
        other => return other,
    }
    let left_behind = fs::symlink_metadata(path)?.file_type().is_socket()
        && connect(path).is_err_and(|e| e.kind() == io::ErrorKind::ConnectionRefused);
    if !left_behind {
        return Err(io::ErrorKind::AddrInUse.into());
    }
    fs::remove_file(path)?;
    short(path, |path| UnixListener::bind(path))
}

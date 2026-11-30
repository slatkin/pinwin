//! The explicit upstream connect (add-embed-library DE6, row 4.4): the embed
//! host names the display it connects to, and this module opens that socket
//! itself. The connected fd goes to wl-proxy's `StateBuilder::with_server_fd`,
//! so neither `WAYLAND_DISPLAY` nor `WAYLAND_SOCKET` is read on this path.
//! Only `XDG_RUNTIME_DIR` is read, and only for a relative display name.

use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;

/// The longest path a `sockaddr_un` holds: its `sun_path` is 108 bytes and
/// the path needs a terminating NUL.
const SUN_PATH_MAX: usize = 107;

/// The socket path `display` names (DE6). An absolute name stands as it is;
/// a relative name joins `runtime_dir`, which the caller reads only for such
/// a name. A path longer than `sun_path` allows is refused by name.
pub(crate) fn socket_path(display: &str, runtime_dir: Option<&str>) -> io::Result<String> {
    if display.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the display name is empty",
        ));
    }
    let path = if display.starts_with('/') {
        display.to_owned()
    } else {
        let dir = runtime_dir.ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "XDG_RUNTIME_DIR is not set for a relative display name",
            )
        })?;
        format!("{dir}/{display}")
    };
    if path.len() > SUN_PATH_MAX {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("the socket path {path} is too long"),
        ));
    }
    Ok(path)
}

/// Connects to the compositor at `display` (DE6) and returns the connected
/// socket, ready for `with_server_fd`.
pub(crate) fn connect(display: &str) -> io::Result<OwnedFd> {
    let runtime_dir = if display.starts_with('/') {
        None
    } else {
        Some(std::env::var("XDG_RUNTIME_DIR").map_err(io::Error::other)?)
    };
    let path = socket_path(display, runtime_dir.as_deref())?;
    Ok(UnixStream::connect(path)?.into())
}

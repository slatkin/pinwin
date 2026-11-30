//! The daemon's panel start (replace-terminal-with-app-host D2, D12): the
//! handle [`spawn`] returns to the daemon, the panel thread that builds the
//! panel and serves it under the panic guard, and the report of its end.
//! Row 4.4's split moved this out of [`super`] so the proxy module stays
//! under the file-size cap; the loop itself stays in [`super`].

use std::fmt;
use std::io;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::thread;

use super::Panel;
use crate::control::ErrorReply;
use crate::daemon::lifetime::Lifetime;
use crate::guard::{Poisoned, guard};
use crate::name::PanelName;
use crate::panel::{AppId, EventFd, PanelHandle, Queued};
use crate::settings::PanelSettings;

/// Why a panel did not start (D2): its name is taken, or its socket or
/// thread could not start.
#[cfg(feature = "daemon")]
#[derive(Debug)]
pub enum StartError {
    /// A panel of that name exists already, which a `run` reports and
    /// leaves alone (spec "Duplicate name").
    Refused(ErrorReply),
    /// The panel's `State`, acceptor or thread failed.
    Io(io::Error),
}

#[cfg(feature = "daemon")]
impl fmt::Display for StartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(error) => f.write_str(error.message()),
            Self::Io(error) => fmt::Display::fmt(error, f),
        }
    }
}

#[cfg(feature = "daemon")]
impl std::error::Error for StartError {}

/// One panel's socket (D2).
#[cfg(feature = "daemon")]
#[derive(Debug)]
pub struct Started {
    display: String,
}

#[cfg(feature = "daemon")]
impl Started {
    /// The display the app connects with (D2): the base name of the panel's
    /// socket, for `WAYLAND_DISPLAY`.
    #[must_use]
    pub fn display(&self) -> &str {
        &self.display
    }
}

/// Start one panel's thread (D1, D2): its `State`, acceptor, command eventfd
/// and the app's pidfd, all served under the panic guard. Returns once the
/// panel's socket exists and the daemon registered its handle, so the caller
/// can hand `WAYLAND_DISPLAY` to the app.
#[cfg(feature = "daemon")]
pub fn spawn(
    name: PanelName,
    settings: PanelSettings,
    app: String,
    pid: u32,
    lifetime: &Arc<Lifetime>,
) -> Result<Started, StartError> {
    let (commands, incoming) = mpsc::channel::<Queued>();
    let wake = Arc::new(EventFd::new().map_err(StartError::Io)?);
    let app_id = AppId::default();
    // The tray names the oldest panel's app, so it re-reads its icon when this
    // app names itself. The callback holds the daemon weakly: the registry
    // holds the handle, which holds the id, so a strong reference would keep
    // the daemon alive through its own panel.
    let changed_lifetime = Arc::downgrade(lifetime);
    app_id.on_change(move || {
        if let Some(lifetime) = changed_lifetime.upgrade() {
            lifetime.update_tray();
        }
    });
    let (ready, waited) = mpsc::sync_channel(1);
    let (registered, start) = mpsc::sync_channel(1);
    let thread_wake = Arc::clone(&wake);
    let thread_lifetime = Arc::clone(lifetime);
    let thread_name = name.clone();
    let thread_app_id = app_id.clone();
    thread::Builder::new()
        .name(format!("pinwin panel {name}"))
        .spawn(move || {
            panel_thread(PanelThread {
                name: thread_name,
                settings,
                app,
                pid,
                lifetime: thread_lifetime,
                commands: incoming,
                wake: thread_wake,
                ready,
                start,
                app_id: thread_app_id,
            });
        })
        .map_err(StartError::Io)?;
    let display = waited
        .recv()
        .map_err(|error| StartError::Io(io::Error::other(error)))?
        .map_err(StartError::Io)?;
    // The handle is registered before the panel serves anything, so a
    // refused name ends the thread without its end report: that report
    // removes the registry entry of the name, which belongs to the panel
    // that keeps running (spec "Duplicate name").
    let handle = PanelHandle::new(pid, commands, wake, app_id);
    match lifetime.add_panel(name, handle) {
        Ok(()) => {
            let _ = registered.send(true);
            Ok(Started { display })
        }
        Err(error) => {
            let _ = registered.send(false);
            Err(StartError::Refused(error))
        }
    }
}

/// Everything one panel's thread takes: the panel's name and settings, the
/// app's pid, the daemon it reports its end to, and the two ends of the
/// channels that connect it to the daemon (D1, D2, D12).
#[cfg(feature = "daemon")]
struct PanelThread {
    name: PanelName,
    settings: PanelSettings,
    /// The command's file name, which a report names (row 7.4, D3).
    app: String,
    pid: u32,
    lifetime: Arc<Lifetime>,
    commands: Receiver<Queued>,
    wake: Arc<EventFd>,
    ready: SyncSender<io::Result<String>>,
    /// Whether the daemon registered the panel's handle, so the thread knows
    /// its end report belongs to a panel of the registry (spec "Duplicate
    /// name").
    start: Receiver<bool>,
    /// The hosted app's `app_id`, shared with the panel's handle (row 11.1).
    app_id: AppId,
}

/// The panel thread: build the panel, hand its display back to [`spawn`] and
/// serve it until it ends.
#[cfg(feature = "daemon")]
fn panel_thread(thread: PanelThread) {
    let PanelThread {
        name,
        settings,
        app,
        pid,
        lifetime,
        commands,
        wake,
        ready,
        start,
        app_id,
    } = thread;
    let (panel, display) = match Panel::open(
        &settings,
        name.clone(),
        app,
        lifetime.bus().clone(),
        Some(pid),
        wake,
        commands,
        app_id,
    ) {
        Ok(panel) => panel,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    if ready.send(Ok(display)).is_err() {
        // The daemon stopped waiting for the panel, so it also dropped the
        // handle: there is nobody to serve and the socket closes with this
        // thread.
        return;
    }
    if !matches!(start.recv(), Ok(true)) {
        // The daemon refused the name, so no registry entry belongs to this
        // panel and its end report would remove the panel that has the name
        // (spec "Duplicate name"). Dropping the panel closes its socket.
        return;
    }
    guarded(&lifetime, &name, move || panel.run());
}

/// Run one panel's loop under the panic guard (D5) and then report the
/// panel's end (spec "Panic in one panel": that panel ends, other panels and
/// the daemon keep working). The body owns the panel, so a panic drops its
/// state on the way out, which closes the app's connections. The body's
/// `Some` is the D3 report of an app that exited without a window (row 7.4,
/// spec "Hand-off app is reported"); a panic is never that report.
#[cfg(feature = "daemon")]
pub(super) fn guarded(
    lifetime: &Lifetime,
    name: &PanelName,
    body: impl FnOnce() -> Option<String>,
) {
    let poisoned = Poisoned::new();
    let no_window = if let Ok(no_window) = guard(&poisoned, body) {
        no_window
    } else {
        eprintln!("pinwin: the panel '{name}' ended after a panic");
        None
    };
    lifetime.panel_ended(name, no_window.as_deref());
}

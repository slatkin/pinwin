//! The embed host's panel start (add-embed-library DE6, DE7, DE8, row 6.1):
//! the connected upstream the host hands in, the panel thread that builds the
//! panel on a socketpair and serves it under the panic guard, and the handle
//! the host's calls travel on. Everything `Rc`-based stays on the panel
//! thread; only the channel ends, the eventfd and the shared cells cross.
//!
//! The panel has no process to watch (DE7): it ends when the host drops its
//! handle, which closes the command channel, or when the upstream dies.

use std::io;
use std::os::fd::OwnedFd;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::thread;
use std::time::Duration;

use super::Panel;
use super::crop_cell::{self, Crop, Listener};
use super::size_cell::{self, SharedOutputSize};
use super::upstream;
use crate::bus::Bus;
use crate::control::Command;
use crate::guard::{Poisoned, guard};
use crate::name::PanelName;
use crate::panel::{AppId, CommandError, EventFd, PanelHandle, PanelReply, Queued};
use crate::settings::PanelSettings;

/// The host's end of one embedded panel: the channel and eventfd the panel
/// thread serves, and the output-size and crop cells it publishes (DE9,
/// add-embed-crop-state DC2).
#[derive(Debug)]
pub(crate) struct Handle {
    panel: PanelHandle,
    output_size: SharedOutputSize,
    crop: Arc<Crop>,
}

impl Handle {
    /// Send `command` to the panel and wait at most `wait` for its answer.
    pub(crate) fn call(
        &self,
        command: Command,
        wait: Duration,
    ) -> Result<PanelReply, CommandError> {
        self.panel.call(command, wait)
    }

    /// The output size the panel resolves against, or `None` while unknown.
    pub(crate) fn output_size(&self) -> Option<(u32, u32)> {
        size_cell::read(&self.output_size)
    }

    /// Whether the composition the panel applies crops its surface now
    /// (add-embed-crop-state DC1, DC2).
    pub(crate) fn cropped(&self) -> bool {
        crop_cell::cropped(&self.crop)
    }

    /// Stores the one listener the panel thread calls on each crop change
    /// (DC3): a later call replaces it.
    pub(crate) fn on_crop_change(&self, listener: Listener) {
        crop_cell::set_listener(&self.crop, listener);
    }
}

/// Connects to the compositor at `display` (DE6), the host's own socket; the
/// returned fd goes to [`spawn`].
pub(crate) fn connect(display: &str) -> io::Result<OwnedFd> {
    upstream::connect(display)
}

/// Everything the embedded panel's thread takes: the host's upstream fd, the
/// panel's settings and name, the ends of the channel and the eventfd, and
/// the shared cells. `ready` carries the host's end of the socketpair back
/// to [`spawn`], or the reason the panel did not start.
struct Thread {
    upstream: OwnedFd,
    settings: PanelSettings,
    name: PanelName,
    commands: Receiver<Queued>,
    wake: Arc<EventFd>,
    app_id: AppId,
    output_size: SharedOutputSize,
    ready: SyncSender<io::Result<(OwnedFd, Arc<Crop>)>>,
}

/// Start the embedded panel on its own thread (DE8): the panel is built on
/// a socketpair whose client end the host's Wayland connection uses, and
/// the call returns once that end exists. The panel starts disarmed (DE2,
/// DE11), so no toplevel docks until the host arms the capture.
pub(crate) fn spawn(
    upstream: OwnedFd,
    settings: PanelSettings,
    name: PanelName,
) -> io::Result<(Handle, OwnedFd)> {
    let (commands, incoming) = mpsc::channel::<Queued>();
    let wake = Arc::new(EventFd::new()?);
    let output_size = size_cell::unknown();
    let (ready, waited) = mpsc::sync_channel(1);
    let thread = Thread {
        upstream,
        settings,
        name,
        commands: incoming,
        wake: Arc::clone(&wake),
        app_id: AppId::default(),
        output_size: Arc::clone(&output_size),
        ready,
    };
    thread::Builder::new()
        .name("pinwin embed panel".to_owned())
        .spawn(move || run_thread(thread))?;
    let (client, crop) = waited.recv().map_err(io::Error::other)??;
    let panel = PanelHandle::without_process(commands, wake);
    Ok((
        Handle {
            panel,
            output_size,
            crop,
        },
        client,
    ))
}

/// The embedded panel's thread (D5, D12): build the panel on the socketpair,
/// hand the client end back and serve the panel until it ends. Both the
/// build and the loop run under the panic guard, so a panic ends this panel
/// and drops its state, which closes the host's connection; the host then
/// sees [`CommandError::Ended`] from its next call.
fn run_thread(thread: Thread) {
    let Thread {
        upstream,
        settings,
        name,
        commands,
        wake,
        app_id,
        output_size,
        ready,
    } = thread;
    let poisoned = Poisoned::new();
    let app = name.as_str().to_owned();
    let opened = guard(&poisoned, move || {
        Panel::open_socketpair(
            &settings,
            name,
            app,
            Bus::new(),
            wake,
            commands,
            app_id,
            upstream,
            output_size,
        )
    });
    match opened {
        Ok(Ok((panel, client))) => {
            // The crop cell travels back with the client end: the host reads
            // it and sets the listener a change calls (add-embed-crop-state
            // DC2, DC3).
            if ready.send(Ok((client, panel.crop()))).is_ok() {
                // The loop returns when the host drops its handle or the
                // upstream dies. Its report has no meaning without a process,
                // so the result is not read.
                let _ended = guard(&poisoned, move || panel.run());
            }
        }
        Ok(Err(error)) => {
            let _ = ready.send(Err(error));
        }
        Err(_) => {
            let _ = ready.send(Err(io::Error::other(
                "the embedded panel panicked while it started",
            )));
        }
    }
}

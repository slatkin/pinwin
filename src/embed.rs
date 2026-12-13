//! The in-process embedding API (add-embed-library DE10, mbv design D2).
//!
//! A host application starts a panel on its own Wayland connection with
//! [`Host::start`], arms the capture of its next window with
//! [`Host::open_panel`], and then changes the docked panel's edge, size,
//! gutters and reserve mode. The panel is a layer surface on the host's
//! connection, so the host's window becomes the panel with no daemon, no
//! socket and no second process. The embed feature has no serde, TOML, ksni
//! or daemon code.
//!
//! The panel docks only a toplevel the host creates after the capture is
//! armed (DE2). Pinning and unpinning are therefore recreate-the-window
//! operations: after [`Host::open_panel`] the host destroys its window and
//! creates a new one, and the new window docks. A window that exists when
//! the capture is armed, or that was created while it was disarmed, is fully
//! upstream and never docks.
//!
//! [`Host::release_panel`] only disarms the capture (DE1). A docked window
//! stays a panel until the host destroys it, so the host unpins the same way
//! it pins: destroy the window and create a new one. Converting a docked
//! window back to a floating toplevel in place is not part of this API.
//!
//! [`Host::hide`], [`Host::show`] and [`Host::toggle`] hide and show the
//! docked panel without touching its window. A hide ends a running size
//! change at its target, unmaps the panel and releases the strip it reserved;
//! a show maps it again, gives the strip back and takes the keyboard. A new
//! panel starts shown.
//!
//! The panel is drawn in the overlay layer with on-demand keyboard focus, on
//! the output the compositor picks. Each call validates its values, sends one
//! command to the panel thread and waits a bounded time for the answer. No
//! call exits the process, and no panic crosses the API: each method runs
//! under the crate's panic guard and reports a panic as [`PanelError::Internal`].
//!
//! [`Host::output_size`], [`Host::cropped`] and [`Host::on_crop_change`] read
//! shared state the panel thread publishes instead: the output size, and
//! whether a size change's tween crops the panel surface now
//! (add-embed-crop-state DC1, DC2, DC3). They block on nothing and send
//! nothing to the panel.

use std::fmt;
use std::io;
use std::os::unix::net::UnixStream;
use std::time::Duration;

pub use crate::geometry::{Edge, Gutters};
pub use crate::settings::{FocusRing, Rgb};

use crate::control::{Command, ErrorKind, ErrorReply};
use crate::geometry::{GutterChange, ReserveMode, Size};
use crate::guard::{Poisoned, guard};
use crate::name::PanelName;
use crate::panel::{CommandError, PanelReply};
use crate::proxy::embed as panel_host;
use crate::settings::{DEFAULT_TWEEN_MS, Keyboard, Layer, PanelSettings};

/// How long one call waits for the panel thread's answer. A panel that does
/// not answer in this time makes the call fail with [`PanelError::TimedOut`].
const CALL_WAIT: Duration = Duration::from_secs(2);

/// The fixed internal name of the embedded panel. The host does not choose it
/// (DE10).
const PANEL_NAME: &str = "embed";

/// What a docked panel does with the strip it covers (DE10).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reserve {
    /// Push: hold the strip at the panel's size, so the host's tiles start
    /// beside the panel.
    Push,
    /// Cover: leave the strip where the last pushing call put it.
    Cover,
    /// None: draw over tiled windows and hold no strip, releasing any strip
    /// an earlier push held.
    None,
}

/// The settings a panel opens with (DE10). The layer is the overlay, the
/// keyboard mode is on-demand, the output is the compositor's choice, and the
/// panel starts shown. The size is in logical pixels and must be at least one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PanelOptions {
    /// The output edge the panel docks to.
    pub edge: Edge,
    /// The panel's thickness across its edge, in logical pixels.
    pub size_px: u32,
    /// What the panel does with the strip it covers.
    pub reserve: Reserve,
    /// The focus ring drawn while the panel holds the keyboard.
    pub focus_ring: FocusRing,
    /// The panel's four gutters, all of which are set (DE10).
    pub gutters: Gutters,
    /// The duration of a size change in milliseconds, or `None` for the
    /// built-in duration. The panel clamps a longer duration to one second.
    pub tween_ms: Option<u32>,
}

/// Why a call on a [`Host`] did not change the panel (DE10).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PanelError {
    /// A value outside its range, such as a size of zero pixels.
    InvalidValue(String),
    /// The output cannot hold the geometry asked for, or its size is not
    /// known yet. A panel has no output size until its window has docked.
    InvalidLayout(String),
    /// The panel thread has ended, for example after its upstream connection
    /// died or after a panic. Later calls fail the same way.
    Ended,
    /// The panel did not answer within the bounded wait.
    TimedOut,
    /// The host caught an internal failure. The panel may still be running.
    Internal,
}

impl fmt::Display for PanelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidValue(message) | Self::InvalidLayout(message) => f.write_str(message),
            Self::Ended => f.write_str("the panel has ended"),
            Self::TimedOut => f.write_str("the panel did not answer in time"),
            Self::Internal => f.write_str("the panel host failed internally"),
        }
    }
}

impl std::error::Error for PanelError {}

/// Why [`Host::start`] did not start a panel (DE10). The call never exits the
/// process: the host decides what to do with the error.
#[derive(Debug)]
#[non_exhaustive]
pub enum StartError {
    /// The display could not be reached: its name is invalid, its socket is
    /// missing, or a relative name needs `XDG_RUNTIME_DIR`, which is unset.
    Connect(io::Error),
    /// The panel's thread, eventfd or Wayland state could not start.
    Start(io::Error),
    /// The host caught an internal failure while it started.
    Internal,
}

impl fmt::Display for StartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Connect(error) => write!(f, "the display could not be reached: {error}"),
            Self::Start(error) => write!(f, "the panel could not start: {error}"),
            Self::Internal => f.write_str("the panel host failed internally"),
        }
    }
}

impl std::error::Error for StartError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Connect(error) | Self::Start(error) => Some(error),
            Self::Internal => None,
        }
    }
}

/// A panel the host controls (DE10). Dropping the host ends the panel thread
/// within one tick (DE7): the command channel closes, the thread drops its
/// Wayland state, and the host's connection closes with it.
#[derive(Debug)]
pub struct Host {
    panel: panel_host::Handle,
    poisoned: Poisoned,
}

impl Host {
    /// Connect to the compositor at `display` and start the panel.
    ///
    /// `display` is a socket name, joined to `XDG_RUNTIME_DIR`, or an absolute
    /// socket path. Neither `WAYLAND_DISPLAY` nor `WAYLAND_SOCKET` is read.
    /// The returned [`UnixStream`] is the host's own Wayland connection, the
    /// one its toplevels use: connect the host's Wayland client to it, for
    /// example with a client library's constructor from a socket (DE8). The
    /// panel starts disarmed, so no window docks until [`Host::open_panel`]
    /// arms the capture.
    ///
    /// # Errors
    ///
    /// Returns [`StartError::Connect`] when the display cannot be reached and
    /// [`StartError::Start`] when the panel cannot start. Neither case exits
    /// the process.
    pub fn start(display: &str) -> Result<(Self, UnixStream), StartError> {
        match guard(&Poisoned::new(), || start_panel(display)) {
            Ok(started) => started,
            Err(_) => Err(StartError::Internal),
        }
    }

    /// Arm the capture: the next toplevel the host creates docks as the panel,
    /// with `options`.
    ///
    /// The call arms the next toplevel the host creates. A toplevel that exists
    /// when this call arrives, or that was created while the capture was
    /// disarmed, is upstream and never docks (DE2). After this call, destroy
    /// the window and create a new one.
    ///
    /// The layout calls (`set_size`, `set_edge`, `set_gutters`, `set_reserve`)
    /// made before that window docks change the settings it docks with, and a
    /// window that is already docked keeps the settings it has.
    ///
    /// # Errors
    ///
    /// Returns [`PanelError::InvalidValue`] for a zero size and an error for a
    /// panel that has ended or does not answer.
    pub fn open_panel(&self, options: PanelOptions) -> Result<(), PanelError> {
        self.guarded(|| {
            let settings = panel_settings(options)?;
            self.send(Command::ArmCapture(settings))
        })
    }

    /// Disarm the capture: no later toplevel docks. The docked window, if any,
    /// stays a panel until the host destroys it (DE1). This does not convert
    /// the window back to a floating toplevel; the host unpins by destroying
    /// and recreating the window.
    ///
    /// # Errors
    ///
    /// Returns an error when the panel has ended or does not answer.
    pub fn release_panel(&self) -> Result<(), PanelError> {
        self.guarded(|| self.send(Command::DisarmCapture))
    }

    /// Hide the panel: a running size change ends at its target, the panel
    /// unmaps and the strip it reserved is released. A hidden panel is
    /// unchanged by this call (DE10).
    ///
    /// # Errors
    ///
    /// Returns an error when the panel has ended or does not answer.
    pub fn hide(&self) -> Result<(), PanelError> {
        self.guarded(|| self.send(Command::Hide))
    }

    /// Show the panel: it maps again, the strip it reserved returns and an
    /// `on-demand` panel takes the keyboard. A shown panel is unchanged by
    /// this call (DE10).
    ///
    /// # Errors
    ///
    /// Returns an error when the panel has ended or does not answer.
    pub fn show(&self) -> Result<(), PanelError> {
        self.guarded(|| self.send(Command::Show))
    }

    /// Hide a shown panel or show a hidden one (DE10).
    ///
    /// # Errors
    ///
    /// Returns an error when the panel has ended or does not answer.
    pub fn toggle(&self) -> Result<(), PanelError> {
        self.guarded(|| self.send(Command::Toggle))
    }

    /// Set the panel's size to `px` logical pixels, with `reserve` as its
    /// reserve mode and `ms` as the change's duration (`None` for the built-in
    /// duration). The panel tweens to the new size.
    ///
    /// # Errors
    ///
    /// Returns [`PanelError::InvalidValue`] for a zero size and
    /// [`PanelError::InvalidLayout`] when the output cannot hold the size.
    pub fn set_size(&self, px: u32, reserve: Reserve, ms: Option<u32>) -> Result<(), PanelError> {
        self.guarded(|| {
            let size = pixels(px)?;
            self.send(Command::SetSize {
                size,
                reserve: Some(reserve_mode(reserve)),
                ms,
            })
        })
    }

    /// Dock the panel at `edge`.
    ///
    /// # Errors
    ///
    /// Returns [`PanelError::InvalidLayout`] when the output cannot hold the
    /// panel at the new edge.
    pub fn set_edge(&self, edge: Edge) -> Result<(), PanelError> {
        self.guarded(|| self.send(Command::SetEdge { edge }))
    }

    /// Set all four gutters. Each gutter is replaced, so no gutter keeps an
    /// earlier value.
    ///
    /// # Errors
    ///
    /// Returns [`PanelError::InvalidLayout`] when the output cannot hold the
    /// panel with these gutters.
    pub fn set_gutters(&self, gutters: Gutters) -> Result<(), PanelError> {
        self.guarded(|| {
            self.send(Command::SetGutters {
                change: all_gutters(gutters),
            })
        })
    }

    /// Set the panel's reserve mode without changing its size.
    ///
    /// # Errors
    ///
    /// Returns an error when the panel has ended or does not answer.
    pub fn set_reserve(&self, reserve: Reserve) -> Result<(), PanelError> {
        self.guarded(|| {
            self.send(Command::SetReserve {
                reserve: reserve_mode(reserve),
            })
        })
    }

    /// The output's size in logical pixels as `(width, height)`, or `None`
    /// while the panel has not learned it.
    ///
    /// The value is shared state that the panel thread publishes once per
    /// pass, so a read can lag a change by one pass. It never blocks.
    #[must_use]
    pub fn output_size(&self) -> Option<(u32, u32)> {
        guard(&self.poisoned, || self.panel.output_size())
            .ok()
            .flatten()
    }

    /// Whether the panel surface is cropped now (add-embed-crop-state DC1):
    /// `true` while the composition the proxy applies to it covers less than
    /// the whole of the app's surface, `false` otherwise.
    ///
    /// A size change's tween crops the panel for as long as it runs, and a
    /// child surface of the app's window — a video on a subsurface of its own,
    /// say — can show outside the panel's visible part while it does. A grow
    /// that still waits for the app's commit is not cropped yet.
    ///
    /// The value is shared state that the panel thread publishes when the
    /// composition changes between cropped and not cropped, so a read can lag
    /// a frame by one pass. It never blocks and sends nothing to the panel.
    #[must_use]
    pub fn cropped(&self) -> bool {
        guard(&self.poisoned, || self.panel.cropped()).unwrap_or(false)
    }

    /// Set the listener called each time [`Host::cropped`] changes
    /// (add-embed-crop-state DC3): once with `true` when the panel starts to
    /// be cropped, once with `false` when it stops, in order and only when the
    /// value changes. A later call replaces the listener.
    ///
    /// The listener runs on the panel thread, so it must return quickly and
    /// must not call back into the [`Host`]: a `Host` call would wait for the
    /// thread that is running the listener. Send your own loop a wake and
    /// return:
    ///
    /// ```text
    /// host.on_crop_change(move |cropped| wake.send(cropped));
    /// ```
    ///
    /// The crop ends at the proxy's own commit, and nothing else redraws an
    /// embedder while pinwin crops the panel, so this listener is the only
    /// signal that the crop is over.
    pub fn on_crop_change(&self, listener: impl Fn(bool) + Send + 'static) {
        // A latched guard means the host's glue is gone: no panel thread is
        // left to call the listener, so the result is not read.
        let _stored = guard(&self.poisoned, || {
            self.panel.on_crop_change(Box::new(listener));
        });
    }

    /// Run `body` under the panic guard. A latched guard, or a panic in the
    /// body, reports [`PanelError::Internal`].
    fn guarded<T>(&self, body: impl FnOnce() -> Result<T, PanelError>) -> Result<T, PanelError> {
        match guard(&self.poisoned, body) {
            Ok(result) => result,
            Err(_) => Err(PanelError::Internal),
        }
    }

    /// Send one command and map the panel's answer to the call's result.
    fn send(&self, command: Command) -> Result<(), PanelError> {
        match self.panel.call(command, CALL_WAIT)? {
            PanelReply::Done => Ok(()),
            PanelReply::Refused(error) => Err(refusal(&error)),
            #[cfg(feature = "daemon")]
            PanelReply::Status(_) => Err(PanelError::Internal),
        }
    }
}

/// The body of [`Host::start`], run under the guard.
fn start_panel(display: &str) -> Result<(Host, UnixStream), StartError> {
    let name = PanelName::parse(PANEL_NAME)
        .map_err(|error| StartError::Start(io::Error::other(error.to_string())))?;
    let upstream = panel_host::connect(display).map_err(StartError::Connect)?;
    let (panel, client) =
        panel_host::spawn(upstream, initial_settings(), name).map_err(StartError::Start)?;
    let host = Host {
        panel,
        poisoned: Poisoned::new(),
    };
    Ok((host, UnixStream::from(client)))
}

/// The settings a panel built from `options` runs with (DE10): the fixed
/// overlay layer, on-demand keyboard and no output choice, shown.
fn panel_settings(options: PanelOptions) -> Result<PanelSettings, PanelError> {
    Ok(PanelSettings {
        edge: options.edge,
        size: pixels(options.size_px)?,
        reserve: reserve_mode(options.reserve),
        layer: Layer::Overlay,
        keyboard: Keyboard::OnDemand,
        output: None,
        hidden: false,
        focus_ring: options.focus_ring,
        tween_ms: options.tween_ms.unwrap_or(DEFAULT_TWEEN_MS),
        gutters: options.gutters,
    })
}

/// The settings the panel holds before its first arm. Nothing reads them: the
/// capture starts disarmed, and the first [`Host::open_panel`] replaces every
/// one of them before a window docks (DE2).
fn initial_settings() -> PanelSettings {
    PanelSettings {
        edge: Edge::Left,
        size: Size::Pixels(std::num::NonZeroU32::MIN),
        reserve: ReserveMode::None,
        layer: Layer::Overlay,
        keyboard: Keyboard::OnDemand,
        output: None,
        hidden: false,
        focus_ring: FocusRing::Off,
        tween_ms: DEFAULT_TWEEN_MS,
        gutters: Gutters::new(0, 0, 0, 0),
    }
}

/// A size of `px` logical pixels, refused when it is zero (DE10).
fn pixels(px: u32) -> Result<Size, PanelError> {
    Size::pixels(px).ok_or_else(|| {
        PanelError::InvalidValue("the panel size must be at least one pixel".to_owned())
    })
}

/// The internal reserve mode a public [`Reserve`] maps to (DE10).
const fn reserve_mode(reserve: Reserve) -> ReserveMode {
    match reserve {
        Reserve::Push => ReserveMode::Push,
        Reserve::Cover => ReserveMode::Cover,
        Reserve::None => ReserveMode::None,
    }
}

/// A gutter change that sets all four gutters, so the call never keeps a value
/// the caller did not name (DE10).
const fn all_gutters(gutters: Gutters) -> GutterChange {
    GutterChange {
        top: Some(gutters.top()),
        bottom: Some(gutters.bottom()),
        left: Some(gutters.left()),
        right: Some(gutters.right()),
    }
}

/// The public error for a refused command, by the kind the panel gave.
fn refusal(error: &ErrorReply) -> PanelError {
    match error.kind() {
        #[cfg(feature = "daemon")]
        ErrorKind::InvalidValue => PanelError::InvalidValue(error.message().to_owned()),
        ErrorKind::InvalidLayout => PanelError::InvalidLayout(error.message().to_owned()),
        #[cfg(feature = "daemon")]
        _ => PanelError::Internal,
    }
}

/// The public error for a call that got no answer from the panel.
impl From<CommandError> for PanelError {
    fn from(error: CommandError) -> Self {
        match error {
            CommandError::Ended => Self::Ended,
            CommandError::Timeout(_) => Self::TimedOut,
            CommandError::Wake(_) => Self::Internal,
        }
    }
}

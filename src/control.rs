//! The typed vocabulary the daemon and its panels share (add-embed-library
//! DE3): the error kinds of a failed reply, the error object a client prints
//! and the status a panel reports about itself. Serde-free: the wire spelling
//! of these types lives in `ipc`, so the embed build carries no serde.

use crate::geometry::{Amount, Edge, GutterChange, ReserveMode, Size};
use crate::settings::{Keyboard, Layer, PanelSettings};

/// One command a panel carries out (add-embed-library DE3): the panel
/// command of the wire stripped of its panel name, so the panel thread and an
/// embedder share one vocabulary. Each payload matches its `ipc::Request`
/// variant. The embed-only capture commands (`ArmCapture`, `DisarmCapture`,
/// DE11) are compiled for `embed` only: the daemon never sends them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Show or hide the panel.
    Toggle,
    /// Show the panel.
    Show,
    /// Hide the panel.
    Hide,
    /// Show the panel and give it the keyboard.
    Focus,
    /// Dock the panel at another edge.
    SetEdge { edge: Edge },
    /// Set the panel's size and, when given, its reserve mode and duration.
    SetSize {
        size: Size,
        reserve: Option<ReserveMode>,
        ms: Option<u32>,
    },
    /// Change the panel's size by `by` and, when given, its reserve mode and
    /// duration.
    Resize {
        by: Amount,
        reserve: Option<ReserveMode>,
        ms: Option<u32>,
    },
    /// Change one or more of the panel's four gutters.
    SetGutters { change: GutterChange },
    /// Open the panel on another output.
    SetOutput { output: String },
    /// Draw the panel in another layer.
    SetLayer { layer: Layer },
    /// Push or cover the strip the panel occupies.
    SetReserve { reserve: ReserveMode },
    /// Set the panel's keyboard interactivity.
    SetKeyboard { keyboard: Keyboard },
    /// Report the panel's status.
    Status,
    /// Arm the capture (DE11): the next toplevel that takes the slot docks
    /// with these settings. A docked window keeps its own settings.
    #[cfg(feature = "embed")]
    ArmCapture(PanelSettings),
    /// Disarm the capture (DE1, DE11): every later toplevel passes through,
    /// and a docked window is left as it is.
    #[cfg(feature = "embed")]
    DisarmCapture,
}

/// The error kind of a failed reply (D13, spec "Request and reply format"):
/// the closed set the daemon uses and the `kind` a client prints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    /// The line is not a request: not JSON, an unknown `cmd`, a missing or
    /// invalid panel, a field of the wrong type, or an over-long line.
    InvalidRequest,
    /// A known command carries a setting value outside the grammar.
    InvalidValue,
    /// The output cannot hold the geometry the command asks for.
    InvalidLayout,
    /// No panel has the requested name.
    NoPanel,
    /// A panel of that name already exists.
    DuplicateName,
    /// The config file is invalid (spec "Invalid config file").
    InvalidConfig,
    /// The daemon could not carry the command out.
    Internal,
}

/// The `error` object of a failed reply: its kind and the message a client
/// prints (D13).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ErrorReply {
    kind: ErrorKind,
    message: String,
}

impl ErrorReply {
    #[must_use]
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    /// The kind the client prints.
    #[must_use]
    pub const fn kind(&self) -> ErrorKind {
        self.kind
    }

    /// The message the client prints.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }
}

/// What a panel reports about itself for a status reply (spec "Status"):
/// its settings and its view state. The daemon's registry adds the name and
/// the app's process ID, so a panel thread never needs either.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PanelStatus {
    settings: PanelSettings,
    shown: bool,
    has_window: bool,
    width: u32,
}

impl PanelStatus {
    /// `settings` as they are now, whether the panel is shown, whether it
    /// holds a window and its resolved width in pixels.
    #[must_use]
    pub const fn new(settings: PanelSettings, shown: bool, has_window: bool, width: u32) -> Self {
        Self {
            settings,
            shown,
            has_window,
            width,
        }
    }

    /// The settings the panel reports.
    #[must_use]
    pub const fn settings(&self) -> &PanelSettings {
        &self.settings
    }

    /// Whether the panel is shown.
    #[must_use]
    pub const fn shown(&self) -> bool {
        self.shown
    }

    /// Whether the panel holds a window.
    #[must_use]
    pub const fn has_window(&self) -> bool {
        self.has_window
    }

    /// The resolved width in pixels.
    #[must_use]
    pub const fn width(&self) -> u32 {
        self.width
    }
}

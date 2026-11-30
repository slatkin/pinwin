//! The typed vocabulary the daemon and its panels share (add-embed-library
//! DE3): the error kinds of a failed reply, the error object a client prints
//! and the status a panel reports about itself. Serde-free: the wire spelling
//! of these types lives in `ipc`, so the embed build carries no serde.

use crate::settings::PanelSettings;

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

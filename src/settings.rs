//! The resolved settings of one panel and the value types they are made of:
//! the layer, the keyboard mode, the focus ring and its colour, and the
//! [`PanelSettings`] a merge produces (spec "Panel settings and precedence",
//! "Built-in defaults"). Pure and serde-free: the file grammar (`FromStr`),
//! the TOML tables and the precedence merge live in `config.rs`.

use std::num::NonZeroU32;

use crate::geometry::{Edge, Gutters, ReserveMode, Size};

/// The built-in tween duration in milliseconds (spec "Built-in defaults"),
/// which the config file and an embedded panel without an explicit duration
/// both use.
pub(crate) const DEFAULT_TWEEN_MS: u32 = 200;

/// The layer-shell layer a panel draws in (spec "Run options").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    #[cfg(feature = "daemon")]
    Background,
    #[cfg(feature = "daemon")]
    Bottom,
    #[cfg(feature = "daemon")]
    Top,
    Overlay,
}

impl Layer {
    /// The layer's text in the setting grammar and on the wire.
    #[cfg(feature = "daemon")]
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Background => "background",
            Self::Bottom => "bottom",
            Self::Top => "top",
            Self::Overlay => "overlay",
        }
    }
}

/// The keyboard interactivity of the panel's layer surface (spec "Run
/// options").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keyboard {
    #[cfg(feature = "daemon")]
    None,
    OnDemand,
    #[cfg(feature = "daemon")]
    Exclusive,
}

impl Keyboard {
    /// The mode's text in the setting grammar and on the wire.
    #[cfg(feature = "daemon")]
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::OnDemand => "on-demand",
            Self::Exclusive => "exclusive",
        }
    }
}

/// An RGB colour from a `#RRGGBB` focus-ring setting, one byte per channel.
/// Fields are private, so a value is always three bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb {
    red: u8,
    green: u8,
    blue: u8,
}

impl Rgb {
    #[must_use]
    pub const fn new(red: u8, green: u8, blue: u8) -> Self {
        Self { red, green, blue }
    }

    /// The three channels, red first, as the proxy writes them into the
    /// ring's `wl_shm` buffer.
    #[must_use]
    pub const fn channels(self) -> [u8; 3] {
        [self.red, self.green, self.blue]
    }
}

/// The panel's focus ring (spec "Built-in defaults"): off, or a colour and a
/// width in pixels. The width lives in a [`NonZeroU32`], so a ring of width
/// zero is unrepresentable; `off` is its own variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusRing {
    Off,
    On { color: Rgb, width: NonZeroU32 },
}

/// A panel's resolved settings: the file and the options merged, every
/// setting present. The fields are crate-visible so a live apply sets one
/// of them with struct update syntax and leaves the rest alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PanelSettings {
    pub(crate) edge: Edge,
    pub(crate) size: Size,
    pub(crate) reserve: ReserveMode,
    pub(crate) layer: Layer,
    pub(crate) keyboard: Keyboard,
    pub(crate) output: Option<String>,
    pub(crate) hidden: bool,
    pub(crate) focus_ring: FocusRing,
    pub(crate) tween_ms: u32,
    pub(crate) gutters: Gutters,
}

impl PanelSettings {
    #[must_use]
    pub const fn edge(&self) -> Edge {
        self.edge
    }

    #[must_use]
    pub const fn size(&self) -> Size {
        self.size
    }

    #[must_use]
    pub const fn reserve(&self) -> ReserveMode {
        self.reserve
    }

    #[must_use]
    pub const fn layer(&self) -> Layer {
        self.layer
    }

    #[must_use]
    pub const fn keyboard(&self) -> Keyboard {
        self.keyboard
    }

    /// The output the panel opens on; `None` lets the compositor choose.
    #[must_use]
    pub fn output(&self) -> Option<&str> {
        self.output.as_deref()
    }

    #[must_use]
    pub const fn hidden(&self) -> bool {
        self.hidden
    }

    #[must_use]
    pub const fn focus_ring(&self) -> FocusRing {
        self.focus_ring
    }

    #[must_use]
    pub const fn tween_ms(&self) -> u32 {
        self.tween_ms
    }

    #[must_use]
    pub const fn gutters(&self) -> Gutters {
        self.gutters
    }
}

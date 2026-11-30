//! The relative size change `pinwin resize` applies (spec "Size values",
//! "Relative resize"). Daemon-only: an embedded panel has no resize command.

use super::Size;

/// A relative size change for `pinwin resize`: the magnitude uses the size
/// grammar and the sign sets the direction, so `-40px` shrinks by 40 pixels
/// and `+10%` grows by ten percent (spec "Size values").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Amount {
    sign: Sign,
    size: Size,
}

/// The direction of a [`Amount`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sign {
    Grow,
    Shrink,
}

impl Amount {
    /// A growing change of `size`: the wire's positive form and the `+` of
    /// the command line (spec "Size values").
    #[must_use]
    pub const fn grow(size: Size) -> Self {
        Self {
            sign: Sign::Grow,
            size,
        }
    }

    /// A shrinking change of `size`: the wire's negative form and the `-` of
    /// the command line (spec "Size values").
    #[must_use]
    pub const fn shrink(size: Size) -> Self {
        Self {
            sign: Sign::Shrink,
            size,
        }
    }

    /// The magnitude, in the same forms as a size.
    #[must_use]
    pub const fn size(self) -> Size {
        self.size
    }

    /// Whether the change removes length; without it the change adds.
    #[must_use]
    pub const fn shrinks(self) -> bool {
        matches!(self.sign, Sign::Shrink)
    }
}

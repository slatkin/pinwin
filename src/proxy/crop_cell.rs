//! The shared crop-state cell (add-embed-crop-state DC1–DC4): whether the
//! composition the proxy applies to the panel surface has a visible fraction
//! other than whole, published by the panel thread and read by an embedder
//! with no round trip to the loop.
//!
//! The cell sits beside the output-size cell ([`super::size_cell`]) and is
//! gated the same way: the shared core stores into it and an embed build also
//! reads it, while the listener a change calls is the embed host's (DC4). A
//! test build compiles the listener too, so its contract is tested without
//! the `embed` feature.
//!
//! The panel thread is the only writer, and it stores only a value the cell
//! does not already hold (DC2), so the listener hears each change once and in
//! the order the panel thread stored them (DC3).

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::compose::Fraction;

#[cfg(any(feature = "embed", test))]
use crate::locked;
#[cfg(any(feature = "embed", test))]
use std::sync::Mutex;

/// The listener an embedder sets (DC3): the panel thread calls it with the
/// new value, so it runs on the panel thread.
#[cfg(any(feature = "embed", test))]
pub(crate) type Listener = Box<dyn Fn(bool) + Send + 'static>;

/// The cell one panel thread writes and an embedder reads (DC2), with the
/// listener that follows a change (DC3).
pub(crate) struct Crop {
    cropped: AtomicBool,
    #[cfg(any(feature = "embed", test))]
    listener: Mutex<Option<Listener>>,
}

impl fmt::Debug for Crop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Crop")
            .field("cropped", &self.cropped.load(Ordering::Acquire))
            .finish_non_exhaustive()
    }
}

/// A cell that reads uncropped until the panel publishes a crop.
pub(crate) fn uncropped() -> Arc<Crop> {
    Arc::new(Crop {
        cropped: AtomicBool::new(false),
        #[cfg(any(feature = "embed", test))]
        listener: Mutex::new(None),
    })
}

/// Publishes the crop of the composition applied at `fraction` (DC1, DC2):
/// the panel surface is cropped unless the visible fraction is the whole
/// surface, which the `640 / 640` a steady state reports is as much as
/// [`Fraction::whole`] is. A value the cell already holds stores nothing, and
/// a change calls the listener once with the new value (DC3).
pub(crate) fn publish(crop: &Crop, fraction: Fraction) {
    let cropped = !fraction.is_whole();
    if crop.cropped.load(Ordering::Acquire) == cropped {
        return;
    }
    crop.cropped.store(cropped, Ordering::Release);
    #[cfg(any(feature = "embed", test))]
    notify(crop, cropped);
}

/// The value the panel thread published last (DC1, DC2). A read never blocks
/// and adds no wake plumbing.
#[cfg(any(feature = "embed", test))]
pub(crate) fn cropped(crop: &Crop) -> bool {
    crop.cropped.load(Ordering::Acquire)
}

/// Stores `listener` as the one listener the panel thread calls (DC3): a
/// later call replaces it.
#[cfg(any(feature = "embed", test))]
pub(crate) fn set_listener(crop: &Crop, listener: Listener) {
    *locked(&crop.listener) = Some(listener);
}

/// Calls the listener with the value just stored (DC3). The lock is held for
/// the call, so the listener runs to completion on the panel thread before
/// the next change: that is why it must return fast and why it must not call
/// back into the host, whose crop calls would wait on this same lock.
#[cfg(any(feature = "embed", test))]
fn notify(crop: &Crop, cropped: bool) {
    if let Some(listener) = locked(&crop.listener).as_ref() {
        listener(cropped);
    }
}

#[cfg(test)]
mod tests;

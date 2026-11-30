//! The shared output-size cell (add-embed-library DE9, row 4.5): the size
//! the panel resolves a percent size against, published by the panel thread
//! and read by an embedder without a round trip to the loop.
//!
//! The cell is one `AtomicU64` packed as `width << 32 | height`, and zero
//! means unknown. The panel thread stores it once per loop pass, so the value
//! is eventually consistent with the routing's answer, which is the contract
//! DE9 gives an embedder: a read never blocks and needs no new wake
//! plumbing.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::geometry::OutputSize;

/// The cell a panel thread writes and an embedder reads (DE9).
pub(crate) type SharedOutputSize = Arc<AtomicU64>;

/// A cell that reads unknown until the panel publishes a size.
pub(crate) fn unknown() -> SharedOutputSize {
    Arc::new(AtomicU64::new(0))
}

/// Publishes `size` into `cell` (DE9): the panel thread's one write, which
/// stores zero while the output size is not known.
pub(crate) fn publish(cell: &SharedOutputSize, size: Option<OutputSize>) {
    cell.store(pack(size), Ordering::Release);
}

/// The packed form of `size`: `width << 32 | height`, or zero for `None`.
/// [`OutputSize`] has no zero axis, so a known size is never zero.
fn pack(size: Option<OutputSize>) -> u64 {
    size.map_or(0, |size| {
        (u64::from(size.width()) << 32) | u64::from(size.height())
    })
}

/// The size `cell` holds, or `None` while it is unknown (DE9). A reader on
/// another thread sees the last published value.
#[cfg(feature = "embed")]
pub(crate) fn read(cell: &SharedOutputSize) -> Option<(u32, u32)> {
    let value = cell.load(Ordering::Acquire);
    if value == 0 {
        return None;
    }
    let width = u32::try_from(value >> 32).ok()?;
    let height = u32::try_from(value & u64::from(u32::MAX)).ok()?;
    Some((width, height))
}

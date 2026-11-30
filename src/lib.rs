//! The pinwin library: the panel machinery the `pinwin` binary is a thin
//! facade over (add-embed-library DE5). The binary's subcommand dispatch
//! lives in [`binary`]; the daemon, the panel proxy and every shared
//! primitive are compiled here once, so the binary carries no module tree
//! of its own.

// The daemon cluster (add-embed-library D5, row 3.1): the binary's command
// line, the socket daemon, its IPC wire format, the config file and the tray.
// Only `daemon` compiles them, so the embed build carries no serde, TOML or
// ksni. Everything else is the embed-capable core.
#[cfg(feature = "daemon")]
#[doc(hidden)]
pub mod binary;
#[cfg(feature = "daemon")]
mod cli;
#[cfg(feature = "daemon")]
mod config;
#[cfg(feature = "daemon")]
mod daemon;
#[cfg(feature = "daemon")]
mod ipc;
#[cfg(feature = "daemon")]
mod run;
#[cfg(feature = "daemon")]
mod tray;

// The embed-capable core (add-embed-library DE5). It compiles for `daemon`,
// which uses all of it, and for `embed`, which will use it through the embed
// host. With neither feature nothing consumes it, so it is not compiled:
// otherwise every item would be dead code under `-D warnings`.
#[cfg(any(feature = "daemon", feature = "embed"))]
mod bus;
#[cfg(any(feature = "daemon", feature = "embed"))]
mod control;
#[cfg(any(feature = "daemon", feature = "embed"))]
mod fd;
#[cfg(any(feature = "daemon", feature = "embed"))]
mod geometry;
#[cfg(any(feature = "daemon", feature = "embed"))]
mod guard;
#[cfg(any(feature = "daemon", feature = "embed"))]
mod name;
#[cfg(any(feature = "daemon", feature = "embed"))]
mod panel;
#[cfg(any(feature = "daemon", feature = "embed"))]
mod proxy;
#[cfg(any(feature = "daemon", feature = "embed"))]
mod settings;

// The in-process embedding API (add-embed-library DE10): the host's panel,
// its options and its errors. Public under `embed` only.
#[cfg(feature = "embed")]
pub mod embed;

#[cfg(any(feature = "daemon", feature = "embed"))]
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Lock a mutex the daemon's threads share, ignoring poisoning: a panic in
/// another thread must not stop the daemon or another panel (spec "The
/// daemon survives bad input", `port-to-rust` D5), and the registry and the
/// command channel keep their own invariant across a panic because no thread
/// panics while holding either.
#[cfg(any(feature = "daemon", feature = "embed"))]
pub(crate) fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

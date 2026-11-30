//! The pinwin library: the panel machinery the `pinwin` binary is a thin
//! facade over (add-embed-library DE5). The binary's subcommand dispatch
//! lives in [`binary`]; the daemon, the panel proxy and every shared
//! primitive are compiled here once, so the binary carries no module tree
//! of its own.

#[doc(hidden)]
pub mod binary;
mod bus;
mod cli;
mod config;
mod control;
mod daemon;
mod fd;
mod geometry;
mod guard;
mod ipc;
mod name;
mod panel;
mod proxy;
mod run;
mod settings;
mod tray;

use std::sync::{Mutex, MutexGuard, PoisonError};

/// Lock a mutex the daemon's threads share, ignoring poisoning: a panic in
/// another thread must not stop the daemon or another panel (spec "The
/// daemon survives bad input", `port-to-rust` D5), and the registry and the
/// command channel keep their own invariant across a panic because no thread
/// panics while holding either.
pub(crate) fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

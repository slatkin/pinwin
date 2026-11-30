//! The split of a parsed [`Request`] into the panel it names and the typed
//! [`Command`] that panel carries out (add-embed-library DE3). The wire
//! format stays in `ipc.rs` and its builders; this is the routing step that
//! strips the panel name off a panel-addressed request.
//!
//! The shape is `Result<(PanelName, Command), Box<Request>>`: `Ok` for every
//! panel-addressed variant, and `Err` that hands the request back unchanged
//! for a daemon-owned verb (`create`, `subscribe`, `quit`, `reload`) and for
//! a `status` with no name, which reports every panel. The request is boxed
//! on `Err` so the result stays small (clippy `result_large_err`), and
//! returning it means the caller routes it without a clone and nothing is
//! lost.

use super::Request;
use crate::control::Command;
use crate::name::PanelName;

impl Request {
    /// Split a request into the panel it names and the command the panel
    /// carries out. A daemon verb or a `status` of all panels comes back as
    /// `Err` with the request unchanged.
    pub fn into_panel_command(self) -> Result<(PanelName, Command), Box<Self>> {
        match self {
            Self::Toggle { panel } => Ok((panel, Command::Toggle)),
            Self::Show { panel } => Ok((panel, Command::Show)),
            Self::Hide { panel } => Ok((panel, Command::Hide)),
            Self::Focus { panel } => Ok((panel, Command::Focus)),
            Self::SetEdge { panel, edge } => Ok((panel, Command::SetEdge { edge })),
            Self::SetSize {
                panel,
                size,
                reserve,
                ms,
            } => Ok((panel, Command::SetSize { size, reserve, ms })),
            Self::Resize {
                panel,
                by,
                reserve,
                ms,
            } => Ok((panel, Command::Resize { by, reserve, ms })),
            Self::SetGutters { panel, change } => Ok((panel, Command::SetGutters { change })),
            Self::SetOutput { panel, output } => Ok((panel, Command::SetOutput { output })),
            Self::SetLayer { panel, layer } => Ok((panel, Command::SetLayer { layer })),
            Self::SetReserve { panel, reserve } => Ok((panel, Command::SetReserve { reserve })),
            Self::SetKeyboard { panel, keyboard } => Ok((panel, Command::SetKeyboard { keyboard })),
            Self::Status { panel: Some(panel) } => Ok((panel, Command::Status)),
            other @ (Self::Status { panel: None }
            | Self::Create { .. }
            | Self::Subscribe
            | Self::Quit
            | Self::Reload) => Err(Box::new(other)),
        }
    }
}

#[cfg(test)]
mod tests;

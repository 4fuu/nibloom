//! Rust side of the terminal spike. It offers one component,
//! [`TerminalPane`], with two backends: a pseudo-terminal feeding NSH's own
//! emulator (`mode="pty"`) and Winc's `winc-pty` helper behind an NSH
//! `TerminalEmulator` adapter (`mode="winc"`).

pub mod pty_backend;
mod component;
pub mod winc_backend;

pub use component::{TerminalPane, TerminalPaneEvent, TerminalPaneProps};

use nsh_core::prelude::*;

/// What the nshm exports to `App.tsx`, imported from `terminal-native`.
#[native_module("terminal-native")]
fn native(registry: &mut Registry) {
    registry.register::<TerminalPane>().assets(assets!());
}

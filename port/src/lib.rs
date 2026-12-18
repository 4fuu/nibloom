//! The app's Rust UI: its root component, which `nsh run`, `nsh package`
//! and `cargo run` mount.
//!
//! The root hands the screen to the winit shim's NSH host, which creates
//! the windows Winc asks for, drives Winc's event handler on the engine
//! thread and presents the frames Winc draws.

use nsh_core::prelude::*;

/// The application's root component.
#[component]
pub fn App() -> impl IntoElement {
    winit::nsh::root()
}

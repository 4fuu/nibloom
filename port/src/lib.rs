//! The app's Rust UI: its root component, which `nsh run`, `nsh package`
//! and `cargo run` mount.
//!
//! The root hands the screen to the winit shim's NSH host, which creates
//! the windows Winc asks for, drives Winc's event handler on the engine
//! thread and presents the frames Winc draws.

use nsh_core::prelude::*;

/// The application's root component.
///
/// It also marks the engine thread as Winc's UI thread (see the port's
/// README, "Threads").
#[component]
pub fn App() -> impl IntoElement {
    winc_backend::remote::forbid_blocking();
    winit::nsh::root()
}

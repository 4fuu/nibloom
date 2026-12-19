//! NSH mounts this root after `main` registers Winc's event loop.

use nsh_core::prelude::*;

/// The application's root component.
///
/// It also marks the engine thread as Winc's UI thread (see the
/// README, "Threads").
#[component]
pub fn App() -> impl IntoElement {
    winc_backend::remote::forbid_blocking();
    winit::nsh::root()
}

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

/// The embedded fonts and configured font files recorded by the first
/// `FontSystem::new`, for `Root::font`.
pub fn startup_font_data() -> Vec<std::sync::Arc<[u8]>> {
    cpui_render::startup_font_data()
}

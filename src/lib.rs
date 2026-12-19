//! NSH mounts this root after `main` registers Winc's event loop.

use nsh_core::prelude::*;
use nsh_core::runtime::{UpdatePromptOptions, prompt_for_update};

/// The application's root component.
///
/// It also marks the engine thread as Winc's UI thread (see the
/// platform notes, "Threads").
#[component]
pub fn App() -> impl IntoElement {
    winc_backend::remote::forbid_blocking();
    if winc_config::Config::load().0.update_auto_check != Some(false) {
        spawn(prompt_for_update(
            UpdatePromptOptions::default().quiet(true),
        ));
    }
    winit::nsh::root()
}

/// The embedded fonts and configured font files recorded by the first
/// `FontSystem::new`, for `Root::font`.
pub fn startup_font_data() -> Vec<std::sync::Arc<[u8]>> {
    cpui_render::startup_font_data()
}

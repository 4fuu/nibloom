//! NSH mounts this root after `main` registers Winc's event loop.

pub mod update;

use nsh_core::prelude::*;
use nsh_core::runtime::{UpdatePromptOptions, prompt_for_update};

/// The application's root component.
///
/// It also marks the engine thread as Winc's UI thread (see the
/// platform notes, "Threads").
#[component]
pub fn App() -> impl IntoElement {
    winc_backend::remote::forbid_blocking();
    let (config, _) = winc_config::Config::load();
    let channel = winc_config::update::channel();
    if channel.notify_only() {
        update::install_presenter(channel);
    } else if let Some(data_dir) = nsh_core::element::data_dir() {
        winc_config::update::sync_prompt_preferences(
            &config,
            channel,
            &data_dir.join("updates").join("prompt.json"),
        );
    }
    if config.update_auto_check != Some(false) {
        if channel.notify_only() {
            spawn(update::prompt_for_update_notify_only());
        } else {
            spawn(prompt_for_update(
                UpdatePromptOptions::default().quiet(true),
            ));
        }
    }
    winit::nsh::root()
}

/// The embedded fonts and configured font files recorded by the first
/// `FontSystem::new`, for `Root::font`.
pub fn startup_font_data() -> Vec<std::sync::Arc<[u8]>> {
    cpui_render::startup_font_data()
}

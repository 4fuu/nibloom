//! NSH mounts this root after `main` registers Winc's event loop.

pub mod update;

use nsh_core::prelude::*;
use nsh_core::runtime::{UpdatePromptOptions, prompt_for_update};
use winc_config::update::Channel;

/// The application's root component.
///
/// It also marks the engine thread as Winc's UI thread (see the
/// platform notes, "Threads").
#[component]
pub fn App() -> impl IntoElement {
    winc_backend::remote::forbid_blocking();
    #[cfg(target_os = "macos")]
    spawn(async {
        loop {
            winc_app::open_files(next_open_files().await);
        }
    });
    let (config, _) = winc_config::Config::load();
    let channel = winc_config::update::channel();
    match channel {
        Channel::Direct => {
            let prompt_path = nsh_core::element::data_dir()
                .map(|dir| dir.join("updates").join("prompt.json"));
            let quiet = prompt_path.as_deref().map_or(true, |path| {
                winc_config::update::sync_prompt_preferences(&config, path)
            });
            if config.update_auto_check != Some(false) {
                spawn(prompt_for_update(
                    UpdatePromptOptions::default().quiet(quiet),
                ));
            }
        }
        Channel::Scoop => {
            if config.update_auto_check != Some(false) {
                spawn(update::check_scoop_update());
            }
        }
        Channel::Development => {}
    }
    winit::nsh::root()
}

/// The embedded fonts and configured font files recorded by the first
/// `FontSystem::new`, for `Root::font`.
pub fn startup_font_data() -> Vec<std::sync::Arc<[u8]>> {
    cpui_render::startup_font_data()
}

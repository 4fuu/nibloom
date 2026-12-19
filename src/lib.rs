//! NSH mounts this root after `main` registers Winc's event loop.

use std::collections::HashSet;
use std::path::PathBuf;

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

/// Font files to register with NSH before the first frame: the bundled fonts
/// and every font file path configured in Winc (or `WINC_FONT`).
pub fn startup_fonts() -> Vec<(PathBuf, Vec<u8>)> {
    let mut fonts = Vec::new();
    let mut seen = HashSet::new();
    for (path, bytes) in cpui_render::bundled_font_data() {
        if seen.insert(path.clone()) {
            fonts.push((path, bytes));
        }
    }

    let (config, _problems) = winc_config::Config::load();
    let configured = [
        &config.ui_font,
        &config.editor_font,
        &config.terminal_font,
        &config.markdown_font,
    ];
    let mut paths: Vec<PathBuf> = Vec::new();
    for value in configured {
        for request in winc_config::resolve_font_list(value.as_deref()) {
            if let winc_config::FontRequest::Path(path) = request {
                paths.push(path);
            }
        }
    }
    if let Some(path) = std::env::var_os("WINC_FONT") {
        paths.push(PathBuf::from(path));
    }
    for path in paths {
        if !path.is_file() || !seen.insert(path.clone()) {
            continue;
        }
        match std::fs::read(&path) {
            Ok(bytes) => fonts.push((path, bytes)),
            Err(error) => eprintln!("winc: cannot read font {}: {error}", path.display()),
        }
    }
    fonts
}

/// Loads the startup fonts into the CPU database before Winc measures text.
pub fn preload_startup_fonts(fonts: &[(PathBuf, Vec<u8>)]) {
    let paths: Vec<PathBuf> = fonts.iter().map(|(path, _)| path.clone()).collect();
    cpui_render::preload_fonts(&paths);
}

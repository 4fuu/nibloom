//! Runs Nibloom on the machine's native backend.
//!
//! Nibloom owns the process: `winc_app::run` parses the command line, sets up
//! its state and calls `EventLoop::run_app`. The winit shim turns that call
//! into `platform::run_app`: NSH's main loop on this thread, and Nibloom's
//! handler driven by the NSH engine thread.

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(target_os = "linux")]
use nsh_platform_linux as platform;
#[cfg(target_os = "macos")]
use nsh_platform_macos as platform;
#[cfg(target_os = "windows")]
use nsh_platform_windows as platform;

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
fn main() -> impl std::process::Termination {
    env_logger::init();
    winit::nsh::start(
        Box::new(move || {
            let mut root = platform::Root::of::<nibloom::App>()
                .app_id("dev.nibloom.app")
                .app_info_json(include_str!("../nsh.json"));
            let asset_base = std::env::current_exe().ok().and_then(|exe| {
                let dir = exe.parent()?;
                #[cfg(windows)]
                if dir.join("scoop-install.json").is_file()
                    || (dir.join("install.json").is_file() && dir.join("manifest.json").is_file())
                {
                    return None;
                }
                #[cfg(target_os = "macos")]
                let dir = dir.parent()?.join("Resources");
                let assets = dir.join("nsh/assets");
                assets
                    .is_dir()
                    .then_some(platform::AssetBase::Directory(assets))
            });
            platform::set_ui_sets(vec![nsh_base::registry_of([
                nsh_base::parts::core as nsh_base::parts::Part,
                nsh_base::parts::text_view,
            ])]);
            for data in nibloom::startup_font_data() {
                root = root.font(data);
            }
            let _ = platform::run_app(
                platform::AppSource::Rust(root),
                platform::AppOptions {
                    asset_base,
                    title: "Nibloom".to_owned(),
                    #[cfg(any(target_os = "linux", target_os = "windows"))]
                    app_id: "dev.nibloom.app".to_owned(),
                    size: (1280, 800),
                    ..Default::default()
                },
            );
        }),
        winc_app::run,
    )
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
compile_error!("Nibloom runs on macOS, Windows and Linux.");

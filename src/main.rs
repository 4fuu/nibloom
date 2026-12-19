//! Runs Winc on the machine's native backend.
//!
//! Winc owns the process: `winc_app::run` parses the command line, sets up
//! its state and calls `EventLoop::run_app`. The winit shim turns that call
//! into `platform::run_app`: NSH's main loop on this thread, and Winc's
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
            let mut root = platform::Root::of::<winc_nsh::App>();
            for data in winc_nsh::startup_font_data() {
                root = root.font(data);
            }
            let _ = platform::run_app(
                platform::AppSource::Rust(root),
                platform::AppOptions {
                    title: "Winc".to_owned(),
                    #[cfg(any(target_os = "linux", target_os = "windows"))]
                    app_id: "dev.wincnsh.app".to_owned(),
                    size: (1280, 800),
                    ..Default::default()
                },
            );
        }),
        winc_app::run,
    )
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
compile_error!("Winc runs on macOS, Windows and Linux.");

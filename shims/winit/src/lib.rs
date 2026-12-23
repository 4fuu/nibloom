//! winit 0.30's API, running on NSH.
//!
//! Winc's event loop, windows, input and platform extensions come from
//! winit; this shim maps them onto NSH's desktop model. `EventLoop::run_app`
//! starts NSH's main loop on the calling thread and hands Winc's
//! `ApplicationHandler` to the NSH engine thread, which drives it: windows
//! become NSH windows, events become NSH input, and the frames Winc draws
//! become NSH canvas drawings.

#[cfg(any(target_os = "macos", test))]
mod dialog;
pub mod application;
pub mod cursor;
pub mod error;
pub mod event;
pub mod event_loop;
pub mod icon;
mod ime;
mod input;
pub mod keyboard;
pub mod monitor;
pub mod nsh;
pub mod platform;
pub mod window;

pub use dpi;
pub use raw_window_handle;

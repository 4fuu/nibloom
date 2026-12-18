//! Platform extension traits.
//!
//! The platform modules are available on every target so portable code and
//! Winc's macOS/Windows helpers compile on Linux too. Methods that only make
//! sense on another platform are documented stubs returning `None`, `false`,
//! `Err` or doing nothing; the X11 and Wayland traits report the NSH backend
//! as X11-like (no Wayland handle) where Winc only uses them to choose
//! platform paths.
//!
//! `raw_window_handle` returns `HandleError::Unavailable`: NSH does not expose
//! X11/Wayland/AppKit/HWND handles. Winc's `x11`, `wayland` and `macos`
//! modules only use those handles after checking `Ok`, so they fall back to
//! their portable paths without panicking.

pub mod macos;
pub mod modifier_supplement;
pub mod startup_notify;
pub mod wayland;
pub mod windows;
pub mod x11;

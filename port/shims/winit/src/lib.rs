//! winit 0.30's API, running on NSH.
//!
//! Winc's event loop, windows, input and platform extensions come from
//! winit; this shim maps them onto NSH's desktop model. `EventLoop::run_app`
//! starts NSH's main loop on the calling thread and hands Winc's
//! `ApplicationHandler` to the NSH engine thread, which drives it: windows
//! become NSH windows, events become NSH input, and the frames Winc draws
//! become NSH canvas drawings.

pub mod nsh;

//! The NSH side of the winit shim: the root element, the starter handoff and
//! the event pump.

use std::cell::RefCell;

use nsh_core::element::desktop::window as app_window;
use nsh_core::prelude::*;

thread_local! {
    /// Begins NSH's main loop; set by [`start`] on the main thread and taken
    /// by `EventLoop::run_app`.
    static STARTER: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) };
}

/// Runs `run` (Winc's entry) after arranging for `EventLoop::run_app` to
/// start NSH's main loop with `starter`.
pub fn start(starter: Box<dyn FnOnce()>, run: impl FnOnce()) {
    STARTER.with(|slot| *slot.borrow_mut() = Some(starter));
    run();
}

/// Takes the starter `EventLoop::run_app` begins the main loop with.
pub(crate) fn take_starter() -> Option<Box<dyn FnOnce()>> {
    STARTER.with(|slot| slot.borrow_mut().take())
}

/// The app root's element: the first window, whose canvas presents Winc's
/// frames.
pub fn root() -> impl IntoElement {
    app_window().id("main").content(|| view().flex_1())
}

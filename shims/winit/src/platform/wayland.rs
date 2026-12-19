//! Wayland extension traits. NSH does not expose a Wayland display, so every
//! query reports the backend as not-Wayland; NSH's own windows are still used
//! behind the X11-like traits.

use std::ffi::c_void;
use std::ptr::NonNull;

pub use crate::window::Theme;

use crate::event_loop::{ActiveEventLoop, EventLoop, EventLoopBuilder};
use crate::monitor::MonitorHandle;
use crate::window::{Window, WindowAttributes};

pub trait ActiveEventLoopExtWayland {
    fn is_wayland(&self) -> bool;
}

impl ActiveEventLoopExtWayland for ActiveEventLoop {
    #[inline]
    fn is_wayland(&self) -> bool {
        false
    }
}

pub trait EventLoopExtWayland {
    fn is_wayland(&self) -> bool;
}

impl<T: 'static> EventLoopExtWayland for EventLoop<T> {
    #[inline]
    fn is_wayland(&self) -> bool {
        false
    }
}

pub trait EventLoopBuilderExtWayland {
    fn with_wayland(&mut self) -> &mut Self;
    fn with_any_thread(&mut self, any_thread: bool) -> &mut Self;
}

impl<T: 'static> EventLoopBuilderExtWayland for EventLoopBuilder<T> {
    #[inline]
    fn with_wayland(&mut self) -> &mut Self {
        self
    }

    #[inline]
    fn with_any_thread(&mut self, _any_thread: bool) -> &mut Self {
        self
    }
}

pub trait WindowExtWayland {
    fn xdg_toplevel(&self) -> Option<NonNull<c_void>>;
}

impl WindowExtWayland for Window {
    #[inline]
    fn xdg_toplevel(&self) -> Option<NonNull<c_void>> {
        None
    }
}

pub trait WindowAttributesExtWayland {
    fn with_name(self, general: impl Into<String>, instance: impl Into<String>) -> Self;
}

impl WindowAttributesExtWayland for WindowAttributes {
    #[inline]
    fn with_name(mut self, general: impl Into<String>, instance: impl Into<String>) -> Self {
        self.platform_specific.name = Some((general.into(), instance.into()));
        self
    }
}

pub trait MonitorHandleExtWayland {
    fn native_id(&self) -> u32;
}

impl MonitorHandleExtWayland for MonitorHandle {
    #[inline]
    fn native_id(&self) -> u32 {
        self.id().0 as u32
    }
}

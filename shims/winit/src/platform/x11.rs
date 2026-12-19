//! X11 extension traits. NSH does not expose an X11 connection, but reports
//! itself as X11-like so Winc's Linux paths take the X11 branch (which works
//! without a raw handle) instead of the Wayland branch.

use std::ffi::c_void;

use dpi::Size;

use crate::event_loop::{ActiveEventLoop, EventLoop, EventLoopBuilder};
use crate::monitor::MonitorHandle;
use crate::window::{Window, WindowAttributes};

#[derive(Debug, Default, Copy, Clone, PartialEq, Eq, Hash)]
pub enum WindowType {
    Desktop,
    Dock,
    Toolbar,
    Menu,
    Utility,
    Splash,
    Dialog,
    DropdownMenu,
    PopupMenu,
    Tooltip,
    Notification,
    Combo,
    Dnd,
    #[default]
    Normal,
}

pub type XlibErrorHook =
    Box<dyn Fn(*mut c_void, *mut c_void) -> bool + Send + Sync>;
pub type XVisualID = u32;
pub type XWindow = u32;

#[inline]
pub fn register_xlib_error_hook(_hook: XlibErrorHook) {
    log::debug!("winit-nsh: register_xlib_error_hook is a no-op");
}

pub trait ActiveEventLoopExtX11 {
    fn is_x11(&self) -> bool;
}

impl ActiveEventLoopExtX11 for ActiveEventLoop {
    #[inline]
    fn is_x11(&self) -> bool {
        true
    }
}

pub trait EventLoopExtX11 {
    fn is_x11(&self) -> bool;
}

impl<T: 'static> EventLoopExtX11 for EventLoop<T> {
    #[inline]
    fn is_x11(&self) -> bool {
        true
    }
}

pub trait EventLoopBuilderExtX11 {
    fn with_x11(&mut self) -> &mut Self;
    fn with_any_thread(&mut self, any_thread: bool) -> &mut Self;
}

impl<T: 'static> EventLoopBuilderExtX11 for EventLoopBuilder<T> {
    #[inline]
    fn with_x11(&mut self) -> &mut Self {
        self
    }

    #[inline]
    fn with_any_thread(&mut self, _any_thread: bool) -> &mut Self {
        self
    }
}

pub trait WindowExtX11 {}

impl WindowExtX11 for Window {}

pub trait WindowAttributesExtX11 {
    fn with_x11_visual(self, visual_id: XVisualID) -> Self;
    fn with_x11_screen(self, screen_id: i32) -> Self;
    fn with_name(self, general: impl Into<String>, instance: impl Into<String>) -> Self;
    fn with_override_redirect(self, override_redirect: bool) -> Self;
    fn with_x11_window_type(self, x11_window_type: Vec<WindowType>) -> Self;
    fn with_base_size<S: Into<Size>>(self, base_size: S) -> Self;
    fn with_embed_parent_window(self, parent_window_id: XWindow) -> Self;
}

impl WindowAttributesExtX11 for WindowAttributes {
    fn with_x11_visual(mut self, visual_id: XVisualID) -> Self {
        self.platform_specific.x11_visual = Some(visual_id);
        self
    }

    fn with_x11_screen(mut self, screen_id: i32) -> Self {
        self.platform_specific.x11_screen = Some(screen_id);
        self
    }

    fn with_name(mut self, general: impl Into<String>, instance: impl Into<String>) -> Self {
        self.platform_specific.name = Some((general.into(), instance.into()));
        self
    }

    fn with_override_redirect(mut self, override_redirect: bool) -> Self {
        self.platform_specific.x11_override_redirect = override_redirect;
        self
    }

    fn with_x11_window_type(mut self, x11_window_type: Vec<WindowType>) -> Self {
        self.platform_specific.x11_window_types = x11_window_type;
        self
    }

    fn with_base_size<S: Into<Size>>(mut self, base_size: S) -> Self {
        self.platform_specific.x11_base_size = Some(base_size.into());
        self
    }

    fn with_embed_parent_window(mut self, parent_window_id: XWindow) -> Self {
        self.platform_specific.x11_embed_window = Some(parent_window_id);
        self
    }
}

pub trait MonitorHandleExtX11 {
    fn native_id(&self) -> u32;
}

impl MonitorHandleExtX11 for MonitorHandle {
    #[inline]
    fn native_id(&self) -> u32 {
        self.id().0 as u32
    }
}

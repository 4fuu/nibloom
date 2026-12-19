//! Windows extension traits, compiled on every target as no-op stubs.

use std::borrow::Borrow;
use std::ffi::c_void;
use std::io;
use std::ops::Deref;
use std::path::Path;

use raw_window_handle::{HandleError, HasWindowHandle};

use crate::dpi::PhysicalSize;
use crate::event::DeviceId;
use crate::event_loop::EventLoopBuilder;
use crate::monitor::MonitorHandle;
use crate::window::{BadIcon, Icon, Window, WindowAttributes};

pub type HWND = isize;
pub type HMENU = isize;
pub type HMONITOR = isize;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BackdropType {
    #[default]
    Auto = 0,
    None = 1,
    MainWindow = 2,
    TransientWindow = 3,
    TabbedWindow = 4,
}

#[repr(transparent)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub struct Color(u32);

impl Color {
    pub const SYSTEM_DEFAULT: Color = Color(0xffff_ffff);

    pub const fn from_rgb(r: u8, g: u8, b: u8) -> Self {
        Self((r as u32) | ((g as u32) << 8) | ((b as u32) << 16))
    }
}

impl Default for Color {
    fn default() -> Self {
        Self::SYSTEM_DEFAULT
    }
}

#[repr(i32)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CornerPreference {
    #[default]
    Default = 0,
    DoNotRound = 1,
    Round = 2,
    RoundSmall = 3,
}

#[derive(Debug)]
pub struct AnyThread<W>(W);

impl<W: Borrow<Window>> AnyThread<W> {
    pub fn get_ref(&self) -> &Window {
        self.0.borrow()
    }

    pub fn inner(&self) -> &W {
        &self.0
    }

    pub fn into_inner(self) -> W {
        self.0
    }
}

impl<W: Borrow<Window>> AsRef<Window> for AnyThread<W> {
    fn as_ref(&self) -> &Window {
        self.get_ref()
    }
}

impl<W: Borrow<Window>> Borrow<Window> for AnyThread<W> {
    fn borrow(&self) -> &Window {
        self.get_ref()
    }
}

impl<W: Borrow<Window>> Deref for AnyThread<W> {
    type Target = Window;

    fn deref(&self) -> &Self::Target {
        self.get_ref()
    }
}

impl<W: Borrow<Window>> HasWindowHandle for AnyThread<W> {
    fn window_handle(&self) -> Result<raw_window_handle::WindowHandle<'_>, HandleError> {
        Err(HandleError::Unavailable)
    }
}

pub trait EventLoopBuilderExtWindows {
    fn with_any_thread(&mut self, any_thread: bool) -> &mut Self;
    fn with_dpi_aware(&mut self, dpi_aware: bool) -> &mut Self;
    fn with_msg_hook<F>(&mut self, callback: F) -> &mut Self
    where
        F: FnMut(*const c_void) -> bool + 'static;
}

impl<T: 'static> EventLoopBuilderExtWindows for EventLoopBuilder<T> {
    fn with_any_thread(&mut self, _any_thread: bool) -> &mut Self {
        self
    }

    fn with_dpi_aware(&mut self, _dpi_aware: bool) -> &mut Self {
        self
    }

    fn with_msg_hook<F>(&mut self, _callback: F) -> &mut Self
    where
        F: FnMut(*const c_void) -> bool + 'static,
    {
        self
    }
}

pub trait WindowExtWindows {
    fn set_enable(&self, enabled: bool);
    fn set_taskbar_icon(&self, taskbar_icon: Option<Icon>);
    fn set_skip_taskbar(&self, skip: bool);
    fn set_undecorated_shadow(&self, shadow: bool);
    fn set_system_backdrop(&self, backdrop_type: BackdropType);
    fn set_border_color(&self, color: Option<Color>);
    fn set_title_background_color(&self, color: Option<Color>);
    fn set_title_text_color(&self, color: Color);
    fn set_corner_preference(&self, preference: CornerPreference);
    unsafe fn window_handle_any_thread(
        &self,
    ) -> Result<raw_window_handle::WindowHandle<'_>, HandleError>;
}

impl WindowExtWindows for Window {
    fn set_enable(&self, _enabled: bool) {}
    fn set_taskbar_icon(&self, _taskbar_icon: Option<Icon>) {}
    fn set_skip_taskbar(&self, _skip: bool) {}
    fn set_undecorated_shadow(&self, _shadow: bool) {}
    fn set_system_backdrop(&self, _backdrop_type: BackdropType) {}
    fn set_border_color(&self, _color: Option<Color>) {}
    fn set_title_background_color(&self, _color: Option<Color>) {}
    fn set_title_text_color(&self, _color: Color) {}
    fn set_corner_preference(&self, _preference: CornerPreference) {}
    unsafe fn window_handle_any_thread(
        &self,
    ) -> Result<raw_window_handle::WindowHandle<'_>, HandleError> {
        Err(HandleError::Unavailable)
    }
}

pub trait WindowBorrowExtWindows: Borrow<Window> + Sized {
    unsafe fn any_thread(self) -> AnyThread<Self> {
        AnyThread(self)
    }
}

impl<W: Borrow<Window> + Sized> WindowBorrowExtWindows for W {}

pub trait WindowAttributesExtWindows {
    fn with_owner_window(self, parent: HWND) -> Self;
    fn with_menu(self, menu: HMENU) -> Self;
    fn with_taskbar_icon(self, taskbar_icon: Option<Icon>) -> Self;
    fn with_no_redirection_bitmap(self, flag: bool) -> Self;
    fn with_drag_and_drop(self, flag: bool) -> Self;
    fn with_skip_taskbar(self, skip: bool) -> Self;
    fn with_class_name<S: Into<String>>(self, class_name: S) -> Self;
    fn with_undecorated_shadow(self, shadow: bool) -> Self;
    fn with_system_backdrop(self, backdrop_type: BackdropType) -> Self;
    fn with_clip_children(self, flag: bool) -> Self;
    fn with_border_color(self, color: Option<Color>) -> Self;
    fn with_title_background_color(self, color: Option<Color>) -> Self;
    fn with_title_text_color(self, color: Color) -> Self;
    fn with_corner_preference(self, corners: CornerPreference) -> Self;
}

impl WindowAttributesExtWindows for WindowAttributes {
    fn with_owner_window(mut self, parent: HWND) -> Self {
        self.platform_specific.owner = Some(parent);
        self
    }
    fn with_menu(mut self, menu: HMENU) -> Self {
        self.platform_specific.menu = Some(menu);
        self
    }
    fn with_taskbar_icon(mut self, taskbar_icon: Option<Icon>) -> Self {
        self.platform_specific.taskbar_icon = taskbar_icon;
        self
    }
    fn with_no_redirection_bitmap(mut self, flag: bool) -> Self {
        self.platform_specific.no_redirection_bitmap = flag;
        self
    }
    fn with_drag_and_drop(mut self, flag: bool) -> Self {
        self.platform_specific.drag_and_drop = Some(flag);
        self
    }
    fn with_skip_taskbar(mut self, skip: bool) -> Self {
        self.platform_specific.skip_taskbar = skip;
        self
    }
    fn with_class_name<S: Into<String>>(mut self, class_name: S) -> Self {
        self.platform_specific.class_name = Some(class_name.into());
        self
    }
    fn with_undecorated_shadow(mut self, shadow: bool) -> Self {
        self.platform_specific.decoration_shadow = shadow;
        self
    }
    fn with_system_backdrop(mut self, backdrop_type: BackdropType) -> Self {
        self.platform_specific.backdrop_type = Some(backdrop_type);
        self
    }
    fn with_clip_children(mut self, flag: bool) -> Self {
        self.platform_specific.clip_children = Some(flag);
        self
    }
    fn with_border_color(mut self, color: Option<Color>) -> Self {
        self.platform_specific.border_color = Some(color);
        self
    }
    fn with_title_background_color(mut self, color: Option<Color>) -> Self {
        self.platform_specific.title_background_color = Some(color);
        self
    }
    fn with_title_text_color(mut self, color: Color) -> Self {
        self.platform_specific.title_text_color = Some(color);
        self
    }
    fn with_corner_preference(mut self, corners: CornerPreference) -> Self {
        self.platform_specific.corner_preference = Some(corners);
        self
    }
}

pub trait MonitorHandleExtWindows {
    fn native_id(&self) -> String;
    fn hmonitor(&self) -> HMONITOR;
}

impl MonitorHandleExtWindows for MonitorHandle {
    fn native_id(&self) -> String {
        self.name().unwrap_or_default()
    }

    fn hmonitor(&self) -> HMONITOR {
        0
    }
}

pub trait DeviceIdExtWindows {
    fn persistent_identifier(&self) -> Option<String>;
}

impl DeviceIdExtWindows for DeviceId {
    fn persistent_identifier(&self) -> Option<String> {
        None
    }
}

pub trait IconExtWindows: Sized {
    fn from_path<P: AsRef<Path>>(
        path: P,
        size: Option<PhysicalSize<u32>>,
    ) -> Result<Self, BadIcon>;

    fn from_resource(ordinal: u16, size: Option<PhysicalSize<u32>>) -> Result<Self, BadIcon>;

    fn from_resource_name(name: &str, size: Option<PhysicalSize<u32>>) -> Result<Self, BadIcon>;
}

fn unsupported_icon() -> BadIcon {
    BadIcon::OsError(io::Error::new(
        io::ErrorKind::Unsupported,
        "Windows icon resources are not available on NSH",
    ))
}

impl IconExtWindows for Icon {
    fn from_path<P: AsRef<Path>>(
        _path: P,
        _size: Option<PhysicalSize<u32>>,
    ) -> Result<Self, BadIcon> {
        Err(unsupported_icon())
    }

    fn from_resource(
        _ordinal: u16,
        _size: Option<PhysicalSize<u32>>,
    ) -> Result<Self, BadIcon> {
        Err(unsupported_icon())
    }

    fn from_resource_name(
        _name: &str,
        _size: Option<PhysicalSize<u32>>,
    ) -> Result<Self, BadIcon> {
        Err(unsupported_icon())
    }
}

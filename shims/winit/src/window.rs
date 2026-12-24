//! Window handles, attributes, and the rest of winit's `window` module.

use std::fmt;
use std::sync::Arc;

use bitflags::bitflags;
pub use cursor_icon::CursorIcon;
use dpi::{PhysicalPosition, PhysicalSize, Position, Size};

pub use crate::cursor::{BadImage, Cursor, CustomCursor, CustomCursorSource, MAX_CURSOR_SIZE};
use crate::error::{ExternalError, NotSupportedError};
pub use crate::icon::{BadIcon, Icon};
use crate::monitor::MonitorHandle;
use crate::nsh::{WindowControl, WindowShared};

/// Identifier of a window.
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WindowId(pub u64);

impl WindowId {
    pub const fn dummy() -> Self {
        Self(0)
    }
}

impl fmt::Debug for WindowId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl From<WindowId> for u64 {
    fn from(id: WindowId) -> Self {
        id.0
    }
}

impl From<u64> for WindowId {
    fn from(id: u64) -> Self {
        Self(id)
    }
}

/// Attributes used when creating a window.
#[derive(Debug, Clone)]
pub struct WindowAttributes {
    pub inner_size: Option<Size>,
    pub min_inner_size: Option<Size>,
    pub max_inner_size: Option<Size>,
    pub position: Option<Position>,
    pub resizable: bool,
    pub enabled_buttons: WindowButtons,
    pub title: String,
    pub maximized: bool,
    pub visible: bool,
    pub transparent: bool,
    pub blur: bool,
    pub decorations: bool,
    pub window_icon: Option<Icon>,
    pub preferred_theme: Option<Theme>,
    pub resize_increments: Option<Size>,
    pub content_protected: bool,
    pub window_level: WindowLevel,
    pub active: bool,
    pub cursor: Cursor,
    pub parent_window: Option<raw_window_handle::RawWindowHandle>,
    pub fullscreen: Option<Fullscreen>,
    pub(crate) platform_specific: PlatformAttributes,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct PlatformAttributes {
    pub(crate) name: Option<(String, String)>,
    pub(crate) activation_token: Option<ActivationToken>,
    pub(crate) drag_and_drop: Option<bool>,
    pub(crate) x11_visual: Option<u32>,
    pub(crate) x11_screen: Option<i32>,
    pub(crate) x11_override_redirect: bool,
    pub(crate) x11_window_types: Vec<crate::platform::x11::WindowType>,
    pub(crate) x11_base_size: Option<Size>,
    pub(crate) x11_embed_window: Option<u32>,
    pub(crate) movable_by_window_background: bool,
    pub(crate) titlebar_transparent: bool,
    pub(crate) title_hidden: bool,
    pub(crate) titlebar_hidden: bool,
    pub(crate) titlebar_buttons_hidden: bool,
    pub(crate) fullsize_content_view: bool,
    pub(crate) disallow_hidpi: bool,
    pub(crate) has_shadow: bool,
    pub(crate) accepts_first_mouse: bool,
    pub(crate) tabbing_identifier: Option<String>,
    pub(crate) option_as_alt: Option<crate::platform::macos::OptionAsAlt>,
    pub(crate) borderless_game: bool,
    pub(crate) owner: Option<crate::platform::windows::HWND>,
    pub(crate) menu: Option<crate::platform::windows::HMENU>,
    pub(crate) taskbar_icon: Option<Icon>,
    pub(crate) no_redirection_bitmap: bool,
    pub(crate) skip_taskbar: bool,
    pub(crate) class_name: Option<String>,
    pub(crate) decoration_shadow: bool,
    pub(crate) backdrop_type: Option<crate::platform::windows::BackdropType>,
    pub(crate) clip_children: Option<bool>,
    pub(crate) border_color: Option<Option<crate::platform::windows::Color>>,
    pub(crate) title_background_color: Option<Option<crate::platform::windows::Color>>,
    pub(crate) title_text_color: Option<crate::platform::windows::Color>,
    pub(crate) corner_preference: Option<crate::platform::windows::CornerPreference>,
}

impl Default for WindowAttributes {
    fn default() -> Self {
        Self {
            inner_size: None,
            min_inner_size: None,
            max_inner_size: None,
            position: None,
            resizable: true,
            enabled_buttons: WindowButtons::all(),
            title: "winit window".to_owned(),
            maximized: false,
            fullscreen: None,
            visible: true,
            transparent: false,
            blur: false,
            decorations: true,
            window_level: WindowLevel::Normal,
            window_icon: None,
            preferred_theme: None,
            resize_increments: None,
            content_protected: false,
            cursor: Cursor::default(),
            parent_window: None,
            active: true,
            platform_specific: PlatformAttributes::default(),
        }
    }
}

impl WindowAttributes {
    #[deprecated = "use `Window::default_attributes` instead"]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn parent_window(&self) -> Option<&raw_window_handle::RawWindowHandle> {
        self.parent_window.as_ref()
    }

    pub fn with_inner_size<S: Into<Size>>(mut self, size: S) -> Self {
        self.inner_size = Some(size.into());
        self
    }

    pub fn with_min_inner_size<S: Into<Size>>(mut self, min_size: S) -> Self {
        self.min_inner_size = Some(min_size.into());
        self
    }

    pub fn with_max_inner_size<S: Into<Size>>(mut self, max_size: S) -> Self {
        self.max_inner_size = Some(max_size.into());
        self
    }

    pub fn with_position<P: Into<Position>>(mut self, position: P) -> Self {
        self.position = Some(position.into());
        self
    }

    pub fn with_resizable(mut self, resizable: bool) -> Self {
        self.resizable = resizable;
        self
    }

    pub fn with_enabled_buttons(mut self, buttons: WindowButtons) -> Self {
        self.enabled_buttons = buttons;
        self
    }

    pub fn with_title<T: Into<String>>(mut self, title: T) -> Self {
        self.title = title.into();
        self
    }

    pub fn with_fullscreen(mut self, fullscreen: Option<Fullscreen>) -> Self {
        self.fullscreen = fullscreen;
        self
    }

    pub fn with_maximized(mut self, maximized: bool) -> Self {
        self.maximized = maximized;
        self
    }

    pub fn with_visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    pub fn with_transparent(mut self, transparent: bool) -> Self {
        self.transparent = transparent;
        self
    }

    pub fn with_blur(mut self, blur: bool) -> Self {
        self.blur = blur;
        self
    }

    pub fn transparent(&self) -> bool {
        self.transparent
    }

    pub fn with_decorations(mut self, decorations: bool) -> Self {
        self.decorations = decorations;
        self
    }

    pub fn with_window_level(mut self, level: WindowLevel) -> Self {
        self.window_level = level;
        self
    }

    pub fn with_window_icon(mut self, window_icon: Option<Icon>) -> Self {
        self.window_icon = window_icon;
        self
    }

    pub fn with_theme(mut self, theme: Option<Theme>) -> Self {
        self.preferred_theme = theme;
        self
    }

    pub fn with_resize_increments<S: Into<Size>>(mut self, resize_increments: S) -> Self {
        self.resize_increments = Some(resize_increments.into());
        self
    }

    pub fn with_content_protected(mut self, protected: bool) -> Self {
        self.content_protected = protected;
        self
    }

    pub fn with_active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    pub fn with_cursor(mut self, cursor: impl Into<Cursor>) -> Self {
        self.cursor = cursor.into();
        self
    }

    pub unsafe fn with_parent_window(
        mut self,
        parent_window: Option<raw_window_handle::RawWindowHandle>,
    ) -> Self {
        self.parent_window = parent_window;
        self
    }
}

bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct WindowButtons: u32 {
        const CLOSE = 1 << 0;
        const MINIMIZE = 1 << 1;
        const MAXIMIZE = 1 << 2;
    }
}

impl Default for WindowButtons {
    fn default() -> Self {
        Self::all()
    }
}

/// Represents a window.
pub struct Window {
    pub(crate) shared: Arc<WindowShared>,
}

impl fmt::Debug for Window {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Window").field("id", &self.shared.id).finish()
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        self.shared.close_from_handle();
    }
}

impl Window {
    pub fn default_attributes() -> WindowAttributes {
        WindowAttributes::default()
    }

    pub fn id(&self) -> WindowId {
        self.shared.id
    }

    pub fn scale_factor(&self) -> f64 {
        self.shared.cache().scale_factor
    }

    pub fn request_redraw(&self) {
        self.shared.request_redraw();
    }

    pub fn pre_present_notify(&self) {
        log::debug!("winit-nsh: pre_present_notify is a no-op");
    }

    pub fn reset_dead_keys(&self) {
        log::debug!("winit-nsh: reset_dead_keys is a no-op");
    }

    pub fn inner_position(&self) -> Result<PhysicalPosition<i32>, NotSupportedError> {
        Ok(self.shared.cache().outer_position)
    }

    pub fn outer_position(&self) -> Result<PhysicalPosition<i32>, NotSupportedError> {
        Ok(self.shared.cache().outer_position)
    }

    pub fn set_outer_position<P: Into<Position>>(&self, position: P) {
        let position = position.into();
        let scale = self.scale_factor();
        let physical = position.to_physical::<i32>(scale);
        let logical = position.to_logical::<f64>(scale);
        self.shared.cache().outer_position = physical;
        self.shared.send(WindowControl::SetPosition {
            x: logical.x as f32,
            y: logical.y as f32,
        });
    }

    pub fn inner_size(&self) -> PhysicalSize<u32> {
        self.shared.cache().inner_size
    }

    #[must_use]
    pub fn request_inner_size<S: Into<Size>>(&self, size: S) -> Option<PhysicalSize<u32>> {
        let size = size.into();
        let scale = self.scale_factor();
        let logical = size.to_logical::<f64>(scale);
        self.shared.send(WindowControl::SetInnerSize {
            width: logical.width.max(1.0) as f32,
            height: logical.height.max(1.0) as f32,
        });
        None
    }

    pub fn outer_size(&self) -> PhysicalSize<u32> {
        self.shared.cache().outer_size
    }

    pub fn set_min_inner_size<S: Into<Size>>(&self, min_size: Option<S>) {
        let scale = self.scale_factor();
        let size = min_size.map(|size| {
            let size = size.into();
            let logical = size.to_logical::<f64>(scale);
            nsh_core::geometry::Size::new(
                nsh_core::geometry::px(logical.width.max(1.0) as f32),
                nsh_core::geometry::px(logical.height.max(1.0) as f32),
            )
        });
        self.shared.send(WindowControl::SetMinSize(size));
    }

    pub fn set_max_inner_size<S: Into<Size>>(&self, max_size: Option<S>) {
        let scale = self.scale_factor();
        let size = max_size.map(|size| {
            let size = size.into();
            let logical = size.to_logical::<f64>(scale);
            nsh_core::geometry::Size::new(
                nsh_core::geometry::px(logical.width.max(1.0) as f32),
                nsh_core::geometry::px(logical.height.max(1.0) as f32),
            )
        });
        self.shared.send(WindowControl::SetMaxSize(size));
    }

    pub fn resize_increments(&self) -> Option<PhysicalSize<u32>> {
        self.shared.cache().resize_increments
    }

    pub fn set_resize_increments<S: Into<Size>>(&self, increments: Option<S>) {
        let scale = self.scale_factor();
        let value = increments.map(|size| size.into().to_physical::<u32>(scale));
        self.shared.cache().resize_increments = value;
        log::debug!("winit-nsh: set_resize_increments is a no-op");
    }

    pub fn set_title(&self, title: &str) {
        self.shared.cache().title = title.to_owned();
        self.shared.send(WindowControl::SetTitle(title.to_owned()));
    }

    pub fn set_transparent(&self, transparent: bool) {
        self.shared.cache().transparent = transparent;
        self.shared.send(WindowControl::SetTransparent(transparent));
    }

    pub fn set_blur(&self, blur: bool) {
        log::debug!("winit-nsh: set_blur({blur}) is a no-op");
    }

    /// NSH's window surface has no background-color setting; kept as a
    /// documented no-op because some ports carry this helper.
    pub fn set_background_color(&self, _color: Option<[u8; 4]>) {
        log::debug!("winit-nsh: set_background_color is a no-op");
    }

    pub fn set_visible(&self, visible: bool) {
        self.shared.cache().visible = visible;
        self.shared.send(WindowControl::SetVisible(visible));
    }

    pub fn is_visible(&self) -> Option<bool> {
        Some(self.shared.cache().visible)
    }

    pub fn set_resizable(&self, resizable: bool) {
        self.shared.cache().resizable = resizable;
        self.shared.send(WindowControl::SetResizable(resizable));
    }

    pub fn is_resizable(&self) -> bool {
        self.shared.cache().resizable
    }

    pub fn set_enabled_buttons(&self, buttons: WindowButtons) {
        self.shared.cache().enabled_buttons = buttons;
        self.shared.send(WindowControl::SetEnabledButtons(buttons));
    }

    pub fn enabled_buttons(&self) -> WindowButtons {
        self.shared.cache().enabled_buttons
    }

    pub fn set_minimized(&self, minimized: bool) {
        self.shared.cache().minimized = minimized;
        self.shared.send(WindowControl::SetMinimized(minimized));
    }

    pub fn is_minimized(&self) -> Option<bool> {
        Some(self.shared.cache().minimized)
    }

    pub fn set_maximized(&self, maximized: bool) {
        self.shared.cache().maximized = maximized;
        self.shared.send(WindowControl::SetMaximized(maximized));
    }

    pub fn is_maximized(&self) -> bool {
        self.shared.cache().maximized
    }

    pub fn set_fullscreen(&self, fullscreen: Option<Fullscreen>) {
        let is_fullscreen = fullscreen.is_some();
        self.shared.cache().fullscreen = fullscreen;
        self.shared.send(WindowControl::SetFullscreen(is_fullscreen));
    }

    pub fn fullscreen(&self) -> Option<Fullscreen> {
        self.shared.cache().fullscreen.clone()
    }

    pub fn set_decorations(&self, decorations: bool) {
        self.shared.cache().decorations = decorations;
        self.shared.send(WindowControl::SetDecorations(decorations));
    }

    pub fn is_decorated(&self) -> bool {
        self.shared.cache().decorations
    }

    pub fn set_window_level(&self, level: WindowLevel) {
        self.shared.cache().window_level = level;
        self.shared
            .send(WindowControl::SetWindowLevel(nsh_level(level)));
    }

    pub fn set_window_icon(&self, window_icon: Option<Icon>) {
        self.shared.cache().window_icon = window_icon;
        log::debug!("winit-nsh: set_window_icon is a no-op");
    }

    pub fn set_ime_cursor_area<P: Into<Position>, S: Into<Size>>(&self, position: P, size: S) {
        let scale = self.scale_factor();
        let position = position.into().to_logical::<f64>(scale);
        let size = size.into().to_logical::<f64>(scale);
        self.shared.send(WindowControl::SetImeCursorArea {
            x: position.x as f32,
            y: position.y as f32,
            width: size.width.max(1.0) as f32,
            height: size.height.max(1.0) as f32,
        });
    }

    pub fn set_ime_allowed(&self, allowed: bool) {
        let changed = {
            let mut cache = self.shared.cache();
            if cache.ime_allowed == allowed {
                false
            } else {
                cache.ime_allowed = allowed;
                true
            }
        };
        if changed {
            self.shared.set_ime_announced(allowed);
            self.shared.reset_ime_composition();
            self.shared.send(WindowControl::SetImeAllowed(allowed));
            let event = if allowed {
                crate::event::Ime::Enabled
            } else {
                crate::event::Ime::Disabled
            };
            self.shared
                .emit_window_event(crate::event::WindowEvent::Ime(event));
        }
    }

    pub fn set_ime_purpose(&self, purpose: ImePurpose) {
        log::debug!("winit-nsh: set_ime_purpose({purpose:?}) is a no-op");
    }

    pub fn focus_window(&self) {
        self.shared.send(WindowControl::Focus);
    }

    pub fn has_focus(&self) -> bool {
        self.shared.cache().focused
    }

    pub fn request_user_attention(&self, request_type: Option<UserAttentionType>) {
        if let Some(request_type) = request_type {
            self.shared.send(WindowControl::RequestAttention {
                critical: matches!(request_type, UserAttentionType::Critical),
            });
        }
    }

    pub fn set_theme(&self, theme: Option<Theme>) {
        self.shared.cache().theme = theme;
        log::debug!("winit-nsh: set_theme({theme:?}) is stored, NSH has no per-window theme");
    }

    pub fn theme(&self) -> Option<Theme> {
        self.shared.cache().theme
    }

    pub fn set_content_protected(&self, protected: bool) {
        self.shared.cache().content_protected = protected;
        log::debug!("winit-nsh: set_content_protected({protected}) is a no-op");
    }

    pub fn title(&self) -> String {
        self.shared.cache().title.clone()
    }

    pub fn set_cursor(&self, cursor: impl Into<Cursor>) {
        let cursor = cursor.into();
        self.shared.cache().cursor = cursor;
        self.shared.send(WindowControl::SetCursor);
    }

    #[deprecated = "Renamed to `set_cursor`"]
    pub fn set_cursor_icon(&self, icon: CursorIcon) {
        self.set_cursor(icon);
    }

    pub fn set_cursor_position<P: Into<Position>>(&self, position: P) -> Result<(), ExternalError> {
        let _ = position.into();
        log::debug!("winit-nsh: set_cursor_position is not supported");
        Err(ExternalError::NotSupported(NotSupportedError::new()))
    }

    pub fn set_cursor_grab(&self, mode: CursorGrabMode) -> Result<(), ExternalError> {
        match mode {
            CursorGrabMode::None => Ok(()),
            CursorGrabMode::Confined | CursorGrabMode::Locked => {
                log::debug!("winit-nsh: cursor grabbing is not supported");
                Err(ExternalError::NotSupported(NotSupportedError::new()))
            }
        }
    }

    pub fn set_cursor_visible(&self, visible: bool) {
        self.shared.cache().cursor_visible = visible;
        self.shared.send(WindowControl::SetCursorVisible);
    }

    pub fn drag_window(&self) -> Result<(), ExternalError> {
        self.shared.start_window_drag(None)
    }

    pub fn drag_resize_window(&self, direction: ResizeDirection) -> Result<(), ExternalError> {
        self.shared.start_window_drag(Some(direction))
    }

    /// Alias for [`Self::drag_resize_window`] kept for portability.
    pub fn start_window_resize(&self, direction: ResizeDirection) -> Result<(), ExternalError> {
        self.drag_resize_window(direction)
    }

    pub fn show_window_menu(&self, position: impl Into<Position>) {
        let position = position.into();
        log::debug!("winit-nsh: show_window_menu({position:?}) is a no-op");
    }

    pub fn set_cursor_hittest(&self, hittest: bool) -> Result<(), ExternalError> {
        log::debug!("winit-nsh: set_cursor_hittest({hittest}) is a no-op");
        Ok(())
    }

    pub fn current_monitor(&self) -> Option<MonitorHandle> {
        let display = self.shared.cache().display;
        let monitors = crate::monitor::all_monitors();
        display
            .and_then(|id| monitors.iter().find(|monitor| monitor.id() == id).cloned())
            .or_else(|| monitors.iter().find(|monitor| monitor.inner.primary).cloned())
            .or_else(|| monitors.into_iter().next())
    }

    pub fn available_monitors(&self) -> impl Iterator<Item = MonitorHandle> {
        crate::monitor::all_monitors().into_iter()
    }

    pub fn primary_monitor(&self) -> Option<MonitorHandle> {
        crate::monitor::primary_monitor()
    }

    /// Presents a finished NSH canvas drawing in this window's canvas.
    ///
    /// This is the frame hand-off used by the cpui-render shim: it records
    /// Winc's frame into an NSH [`Drawing`](nsh_core::canvas::Drawing) (in
    /// NSH points), and this method sends it to the window's content task,
    /// which updates the canvas painter on the engine thread.
    pub fn present_drawing(&self, drawing: nsh_core::canvas::Drawing) {
        let queued = crate::nsh::present_stats::enabled().then(std::time::Instant::now);
        let _ = self
            .shared
            .send(WindowControl::Present { drawing, queued });
    }

    /// Finishes `painter` and presents its drawing (see [`Self::present_drawing`]).
    pub fn present_painter(&self, painter: nsh_core::element::Painter) {
        self.present_drawing(painter.finish());
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn show_file_dialog(
        &self,
        options: crate::platform::macos::FileDialogOptions<'_>,
        done: impl FnOnce(Option<std::path::PathBuf>) + Send + 'static,
    ) -> bool {
        self.shared.show_file_dialog(options, done)
    }
}

impl raw_window_handle::HasWindowHandle for Window {
    fn window_handle(&self) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        Err(raw_window_handle::HandleError::Unavailable)
    }
}

impl raw_window_handle::HasDisplayHandle for Window {
    fn display_handle(&self) -> Result<raw_window_handle::DisplayHandle<'_>, raw_window_handle::HandleError> {
        Err(raw_window_handle::HandleError::Unavailable)
    }
}

/// Cursor grabbing behavior.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum CursorGrabMode {
    None,
    Confined,
    Locked,
}

/// Direction of a window resize drag.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum ResizeDirection {
    East,
    North,
    NorthEast,
    NorthWest,
    South,
    SouthEast,
    SouthWest,
    West,
}

impl From<ResizeDirection> for CursorIcon {
    fn from(direction: ResizeDirection) -> Self {
        match direction {
            ResizeDirection::East => CursorIcon::EResize,
            ResizeDirection::North => CursorIcon::NResize,
            ResizeDirection::NorthEast => CursorIcon::NeResize,
            ResizeDirection::NorthWest => CursorIcon::NwResize,
            ResizeDirection::South => CursorIcon::SResize,
            ResizeDirection::SouthEast => CursorIcon::SeResize,
            ResizeDirection::SouthWest => CursorIcon::SwResize,
            ResizeDirection::West => CursorIcon::WResize,
        }
    }
}

/// Fullscreen modes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fullscreen {
    Exclusive(crate::monitor::VideoModeHandle),
    Borderless(Option<MonitorHandle>),
}

/// The theme variant to use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Theme {
    Light,
    Dark,
}

/// Request for user attention.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum UserAttentionType {
    Critical,
    #[default]
    Informational,
}

/// The window's z-order level.
#[derive(Debug, Default, PartialEq, Eq, Clone, Copy)]
pub enum WindowLevel {
    AlwaysOnBottom,
    #[default]
    Normal,
    AlwaysOnTop,
}

/// Generic IME purposes.
#[derive(Default, Debug, PartialEq, Eq, Clone, Copy)]
#[non_exhaustive]
pub enum ImePurpose {
    #[default]
    Normal,
    Password,
    Terminal,
}

/// An opaque startup activation token.
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct ActivationToken {
    pub(crate) token: String,
}

impl ActivationToken {
    pub fn from_raw(token: String) -> Self {
        Self { token }
    }

    pub fn into_raw(self) -> String {
        self.token
    }
}

pub(crate) fn cursor_to_nsh(cursor: &Cursor) -> nsh_core::element::Cursor {
    use nsh_core::element::Cursor as NshCursor;
    let icon = match cursor {
        Cursor::Icon(icon) => *icon,
        Cursor::Custom(_) => CursorIcon::Default,
    };
    match icon {
        CursorIcon::Default => NshCursor::Default,
        CursorIcon::ContextMenu => NshCursor::Default,
        CursorIcon::Help => NshCursor::Help,
        CursorIcon::Pointer => NshCursor::Pointer,
        CursorIcon::Progress => NshCursor::Progress,
        CursorIcon::Wait => NshCursor::Wait,
        CursorIcon::Cell => NshCursor::Crosshair,
        CursorIcon::Crosshair => NshCursor::Crosshair,
        CursorIcon::Text => NshCursor::Text,
        CursorIcon::VerticalText => NshCursor::Text,
        CursorIcon::Alias => NshCursor::Default,
        CursorIcon::Copy => NshCursor::Default,
        CursorIcon::Move => NshCursor::Move,
        CursorIcon::NoDrop => NshCursor::NotAllowed,
        CursorIcon::NotAllowed => NshCursor::NotAllowed,
        CursorIcon::Grab => NshCursor::Grab,
        CursorIcon::Grabbing => NshCursor::Grabbing,
        CursorIcon::EResize => NshCursor::EResize,
        CursorIcon::NResize => NshCursor::NResize,
        CursorIcon::NeResize => NshCursor::NeResize,
        CursorIcon::NwResize => NshCursor::NwResize,
        CursorIcon::SResize => NshCursor::SResize,
        CursorIcon::SeResize => NshCursor::SeResize,
        CursorIcon::SwResize => NshCursor::SwResize,
        CursorIcon::WResize => NshCursor::WResize,
        CursorIcon::EwResize => NshCursor::EwResize,
        CursorIcon::NsResize => NshCursor::NsResize,
        CursorIcon::NeswResize => NshCursor::NeswResize,
        CursorIcon::NwseResize => NshCursor::NwseResize,
        CursorIcon::ColResize => NshCursor::ColResize,
        CursorIcon::RowResize => NshCursor::RowResize,
        CursorIcon::AllScroll => NshCursor::Move,
        CursorIcon::ZoomIn => NshCursor::ZoomIn,
        CursorIcon::ZoomOut => NshCursor::ZoomOut,
        CursorIcon::DndAsk => NshCursor::Default,
        CursorIcon::AllResize => NshCursor::Move,
        _ => NshCursor::Default,
    }
}

pub(crate) fn nsh_level(level: WindowLevel) -> nsh_core::desktop::WindowLevel {
    match level {
        WindowLevel::AlwaysOnBottom => nsh_core::desktop::WindowLevel::DesktopIcon,
        WindowLevel::Normal => nsh_core::desktop::WindowLevel::Normal,
        WindowLevel::AlwaysOnTop => nsh_core::desktop::WindowLevel::AboveDock,
    }
}

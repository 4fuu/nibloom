//! macOS extension traits, compiled on every target as no-op stubs.

use std::ffi::c_void;
use std::path::{Path, PathBuf};

use crate::event_loop::{ActiveEventLoop, EventLoopBuilder};
use crate::monitor::MonitorHandle;
use crate::window::{Window, WindowAttributes};

/// What a system file panel lets the user pick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileDialogMode {
    OpenFile,
    OpenFolder,
    SaveFile,
}

/// Options for [`show_file_dialog`]; mirrors Winc's macOS panel inputs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileDialogOptions<'a> {
    pub mode: FileDialogMode,
    pub directory: Option<&'a Path>,
    pub file_name: Option<&'a str>,
    pub extensions: &'a [&'a str],
    pub button_label: Option<&'a str>,
}

/// Shows the system file panel through NSH's `file_dialog()` and calls `done`
/// with the chosen path, or `None` when cancelled or no panel can show.
///
/// Returns immediately with whether the panel request was queued; at most one
/// panel is outstanding per window. On other platforms it returns `false`.
pub fn show_file_dialog(
    window: &Window,
    options: FileDialogOptions<'_>,
    done: impl FnOnce(Option<PathBuf>) + Send + 'static,
) -> bool {
    #[cfg(target_os = "macos")]
    {
        window.show_file_dialog(options, done)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (window, options, done);
        false
    }
}

pub trait WindowExtMacOS {
    fn simple_fullscreen(&self) -> bool;
    fn set_simple_fullscreen(&self, fullscreen: bool) -> bool;
    fn has_shadow(&self) -> bool;
    fn set_has_shadow(&self, has_shadow: bool);
    fn set_tabbing_identifier(&self, identifier: &str);
    fn tabbing_identifier(&self) -> String;
    fn select_next_tab(&self);
    fn select_previous_tab(&self);
    fn select_tab_at_index(&self, index: usize);
    fn num_tabs(&self) -> usize;
    fn is_document_edited(&self) -> bool;
    fn set_document_edited(&self, edited: bool);
    fn set_option_as_alt(&self, option_as_alt: OptionAsAlt);
    fn option_as_alt(&self) -> OptionAsAlt;
    fn set_borderless_game(&self, borderless_game: bool);
    fn is_borderless_game(&self) -> bool;
}

impl WindowExtMacOS for Window {
    fn simple_fullscreen(&self) -> bool {
        false
    }
    fn set_simple_fullscreen(&self, _fullscreen: bool) -> bool {
        false
    }
    fn has_shadow(&self) -> bool {
        false
    }
    fn set_has_shadow(&self, _has_shadow: bool) {}
    fn set_tabbing_identifier(&self, _identifier: &str) {}
    fn tabbing_identifier(&self) -> String {
        String::new()
    }
    fn select_next_tab(&self) {}
    fn select_previous_tab(&self) {}
    fn select_tab_at_index(&self, _index: usize) {}
    fn num_tabs(&self) -> usize {
        0
    }
    fn is_document_edited(&self) -> bool {
        false
    }
    fn set_document_edited(&self, _edited: bool) {}
    fn set_option_as_alt(&self, _option_as_alt: OptionAsAlt) {}
    fn option_as_alt(&self) -> OptionAsAlt {
        OptionAsAlt::default()
    }
    fn set_borderless_game(&self, _borderless_game: bool) {}
    fn is_borderless_game(&self) -> bool {
        false
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ActivationPolicy {
    #[default]
    Regular,
    Accessory,
    Prohibited,
}

pub trait WindowAttributesExtMacOS {
    fn with_movable_by_window_background(self, movable_by_window_background: bool) -> Self;
    fn with_titlebar_transparent(self, titlebar_transparent: bool) -> Self;
    fn with_title_hidden(self, title_hidden: bool) -> Self;
    fn with_titlebar_hidden(self, titlebar_hidden: bool) -> Self;
    fn with_titlebar_buttons_hidden(self, titlebar_buttons_hidden: bool) -> Self;
    fn with_fullsize_content_view(self, fullsize_content_view: bool) -> Self;
    fn with_disallow_hidpi(self, disallow_hidpi: bool) -> Self;
    fn with_has_shadow(self, has_shadow: bool) -> Self;
    fn with_accepts_first_mouse(self, accepts_first_mouse: bool) -> Self;
    fn with_tabbing_identifier(self, identifier: &str) -> Self;
    fn with_option_as_alt(self, option_as_alt: OptionAsAlt) -> Self;
    fn with_borderless_game(self, borderless_game: bool) -> Self;
}

impl WindowAttributesExtMacOS for WindowAttributes {
    fn with_movable_by_window_background(mut self, value: bool) -> Self {
        self.platform_specific.movable_by_window_background = value;
        self
    }
    fn with_titlebar_transparent(mut self, value: bool) -> Self {
        self.platform_specific.titlebar_transparent = value;
        self
    }
    fn with_title_hidden(mut self, value: bool) -> Self {
        self.platform_specific.title_hidden = value;
        self
    }
    fn with_titlebar_hidden(mut self, value: bool) -> Self {
        self.platform_specific.titlebar_hidden = value;
        self
    }
    fn with_titlebar_buttons_hidden(mut self, value: bool) -> Self {
        self.platform_specific.titlebar_buttons_hidden = value;
        self
    }
    fn with_fullsize_content_view(mut self, value: bool) -> Self {
        self.platform_specific.fullsize_content_view = value;
        self
    }
    fn with_disallow_hidpi(mut self, value: bool) -> Self {
        self.platform_specific.disallow_hidpi = value;
        self
    }
    fn with_has_shadow(mut self, value: bool) -> Self {
        self.platform_specific.has_shadow = value;
        self
    }
    fn with_accepts_first_mouse(mut self, value: bool) -> Self {
        self.platform_specific.accepts_first_mouse = value;
        self
    }
    fn with_tabbing_identifier(mut self, identifier: &str) -> Self {
        self.platform_specific.tabbing_identifier = Some(identifier.to_owned());
        self
    }
    fn with_option_as_alt(mut self, option_as_alt: OptionAsAlt) -> Self {
        self.platform_specific.option_as_alt = Some(option_as_alt);
        self
    }
    fn with_borderless_game(mut self, value: bool) -> Self {
        self.platform_specific.borderless_game = value;
        self
    }
}

pub trait EventLoopBuilderExtMacOS {
    fn with_activation_policy(&mut self, activation_policy: ActivationPolicy) -> &mut Self;
    fn with_default_menu(&mut self, enable: bool) -> &mut Self;
    fn with_activate_ignoring_other_apps(&mut self, ignore: bool) -> &mut Self;
}

impl<T: 'static> EventLoopBuilderExtMacOS for EventLoopBuilder<T> {
    fn with_activation_policy(&mut self, _activation_policy: ActivationPolicy) -> &mut Self {
        self
    }
    fn with_default_menu(&mut self, _enable: bool) -> &mut Self {
        self
    }
    fn with_activate_ignoring_other_apps(&mut self, _ignore: bool) -> &mut Self {
        self
    }
}

pub trait MonitorHandleExtMacOS {
    fn native_id(&self) -> u32;
    fn ns_screen(&self) -> Option<*mut c_void>;
}

impl MonitorHandleExtMacOS for MonitorHandle {
    fn native_id(&self) -> u32 {
        self.id().0 as u32
    }
    fn ns_screen(&self) -> Option<*mut c_void> {
        None
    }
}

pub trait ActiveEventLoopExtMacOS {
    fn hide_application(&self);
    fn hide_other_applications(&self);
    fn set_allows_automatic_window_tabbing(&self, enabled: bool);
    fn allows_automatic_window_tabbing(&self) -> bool;
}

impl ActiveEventLoopExtMacOS for ActiveEventLoop {
    fn hide_application(&self) {}
    fn hide_other_applications(&self) {}
    fn set_allows_automatic_window_tabbing(&self, _enabled: bool) {}
    fn allows_automatic_window_tabbing(&self) -> bool {
        false
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptionAsAlt {
    OnlyLeft,
    OnlyRight,
    Both,
    #[default]
    None,
}

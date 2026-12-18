//! The bridge between cpui-render's window renderers and the NSH app.
//!
//! A winit window the shim owns is identified by `WindowId.0`. The on-screen
//! renderer publishes the finished NSH `Drawing` for that id into the NSH
//! global `HashMap<u64, Arc<Drawing>>`; the app's window view binds a canvas
//! to it. The key and value types are plain NSH types so the winit shim can
//! name them without depending on this crate.

use std::collections::HashMap;
use std::sync::Arc;

use nsh_core::canvas::Drawing;
use nsh_core::element::{global, try_global};

/// The NSH global holding each window's last frame, keyed by `WindowId.0`.
pub type WindowFrames = HashMap<u64, Arc<Drawing>>;

#[derive(Default)]
struct HostProbe;

/// The size in NSH points and the display scale, when on an NSH engine thread.
pub(crate) struct WindowInfo {
    pub width: f32,
    pub height: f32,
    pub scale: f32,
}

pub(crate) fn window_info() -> Option<WindowInfo> {
    if try_global::<HostProbe>().is_none() {
        return None;
    }
    let size = nsh_core::element::window();
    let scale = nsh_core::element::pixel_ratio();
    Some(WindowInfo {
        width: size.width.0,
        height: size.height.0,
        scale: if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        },
    })
}

/// Publishes a frame for the window `id` (`WindowId.0`).
pub(crate) fn publish_window(id: u64, drawing: Drawing) {
    if try_global::<HostProbe>().is_none() {
        return;
    }
    let signal = global::<WindowFrames>();
    let mut frames = signal.get();
    frames.insert(id, Arc::new(drawing));
    signal.set(frames);
}

//! Monitor information mapped from NSH dispatches.

use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};

use nsh_core::desktop::Display;

use crate::dpi::{PhysicalPosition, PhysicalSize};

/// Deprecated alias kept for winit 0.30 compatibility.
#[deprecated = "Renamed to `VideoModeHandle`"]
pub type VideoMode = VideoModeHandle;

/// Describes a fullscreen video mode of a monitor.
#[derive(Clone)]
pub struct VideoModeHandle {
    pub(crate) monitor: MonitorHandle,
    pub(crate) size: PhysicalSize<u32>,
    pub(crate) bit_depth: u16,
    pub(crate) refresh_rate_millihertz: u32,
}

impl fmt::Debug for VideoModeHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VideoModeHandle")
            .field("size", &self.size)
            .field("bit_depth", &self.bit_depth)
            .field("refresh_rate_millihertz", &self.refresh_rate_millihertz)
            .finish()
    }
}

impl PartialEq for VideoModeHandle {
    fn eq(&self, other: &Self) -> bool {
        self.monitor == other.monitor
            && self.size == other.size
            && self.bit_depth == other.bit_depth
            && self.refresh_rate_millihertz == other.refresh_rate_millihertz
    }
}

impl Eq for VideoModeHandle {}

impl Hash for VideoModeHandle {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.monitor.hash(state);
        self.size.hash(state);
        self.bit_depth.hash(state);
        self.refresh_rate_millihertz.hash(state);
    }
}

impl PartialOrd for VideoModeHandle {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for VideoModeHandle {
    fn cmp(&self, other: &Self) -> Ordering {
        self.monitor
            .cmp(&other.monitor)
            .then(self.size.cmp(&other.size))
            .then(self.refresh_rate_millihertz.cmp(&other.refresh_rate_millihertz))
            .then(self.bit_depth.cmp(&other.bit_depth))
            .reverse()
    }
}

impl VideoModeHandle {
    pub fn size(&self) -> PhysicalSize<u32> {
        self.size
    }

    pub fn bit_depth(&self) -> u16 {
        self.bit_depth
    }

    pub fn refresh_rate_millihertz(&self) -> u32 {
        self.refresh_rate_millihertz
    }

    pub fn monitor(&self) -> MonitorHandle {
        self.monitor.clone()
    }
}

impl fmt::Display for VideoModeHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}x{} @ {} mHz ({} bpp)",
            self.size.width,
            self.size.height,
            self.refresh_rate_millihertz,
            self.bit_depth
        )
    }
}

/// Handle to a monitor.
#[derive(Clone)]
pub struct MonitorHandle {
    pub(crate) inner: Display,
}

impl fmt::Debug for MonitorHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MonitorHandle")
            .field("id", &self.inner.id)
            .field("name", &self.inner.name)
            .field("bounds", &self.inner.bounds)
            .field("scale_factor", &self.inner.scale_factor)
            .finish()
    }
}

impl PartialEq for MonitorHandle {
    fn eq(&self, other: &Self) -> bool {
        self.inner.id == other.inner.id
    }
}

impl Eq for MonitorHandle {}

impl Hash for MonitorHandle {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.inner.id.0.hash(state);
    }
}

impl PartialOrd for MonitorHandle {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for MonitorHandle {
    fn cmp(&self, other: &Self) -> Ordering {
        self.inner.id.0.cmp(&other.inner.id.0)
    }
}

impl MonitorHandle {
    pub(crate) fn from_display(display: Display) -> Self {
        Self { inner: display }
    }

    pub(crate) fn id(&self) -> nsh_core::desktop::DisplayId {
        self.inner.id
    }

    pub fn name(&self) -> Option<String> {
        (!self.inner.name.is_empty()).then(|| self.inner.name.clone())
    }

    pub fn size(&self) -> PhysicalSize<u32> {
        let scale = self.scale_factor();
        let width = (self.inner.bounds.size.width.0 as f64 * scale).round();
        let height = (self.inner.bounds.size.height.0 as f64 * scale).round();
        PhysicalSize::new(width.max(0.0) as u32, height.max(0.0) as u32)
    }

    pub fn position(&self) -> PhysicalPosition<i32> {
        let scale = self.scale_factor();
        let x = (self.inner.bounds.origin.x.0 as f64 * scale).round();
        let y = (self.inner.bounds.origin.y.0 as f64 * scale).round();
        PhysicalPosition::new(x as i32, y as i32)
    }

    pub fn refresh_rate_millihertz(&self) -> Option<u32> {
        self.inner
            .refresh_rate
            .filter(|rate| rate.is_finite() && *rate > 0.0)
            .map(|rate| (rate * 1000.0).round() as u32)
    }

    pub fn scale_factor(&self) -> f64 {
        let scale = self.inner.scale_factor as f64;
        if scale.is_finite() && scale > 0.0 { scale } else { 1.0 }
    }

    pub fn video_modes(&self) -> impl Iterator<Item = VideoModeHandle> {
        std::iter::empty()
    }
}

#[cfg(target_os = "macos")]
static DISPLAY_CACHE: std::sync::RwLock<Vec<Display>> = std::sync::RwLock::new(Vec::new());

#[cfg(target_os = "macos")]
#[derive(Default)]
struct DisplayProbe;

/// Refreshes the display snapshot while the engine's reactive runtime is
/// entered. Main-thread callers cannot read NSH's ambient displays.
#[cfg(target_os = "macos")]
pub(crate) fn refresh_displays() {
    if nsh_core::element::try_global::<DisplayProbe>().is_none() {
        return;
    }
    let displays = nsh_core::element::desktop::displays();
    *DISPLAY_CACHE
        .write()
        .unwrap_or_else(|e| e.into_inner()) = displays;
}

pub(crate) fn all_monitors() -> Vec<MonitorHandle> {
    #[cfg(target_os = "macos")]
    let displays = DISPLAY_CACHE
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    #[cfg(not(target_os = "macos"))]
    let displays = nsh_core::element::desktop::displays();
    displays
        .into_iter()
        .map(MonitorHandle::from_display)
        .collect()
}

pub(crate) fn primary_monitor() -> Option<MonitorHandle> {
    let monitors = all_monitors();
    monitors
        .iter()
        .find(|monitor| monitor.inner.primary)
        .cloned()
        .or_else(|| monitors.into_iter().next())
}

pub(crate) fn display_scale(display: Option<nsh_core::desktop::DisplayId>) -> f64 {
    let monitors = all_monitors();
    let found = display
        .and_then(|id| monitors.iter().find(|monitor| monitor.inner.id == id))
        .or_else(|| monitors.iter().find(|monitor| monitor.inner.primary))
        .or_else(|| monitors.first());
    found.map_or(1.0, MonitorHandle::scale_factor)
}

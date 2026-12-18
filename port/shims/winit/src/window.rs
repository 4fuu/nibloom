//! Windows, as NSH sees them.
//!
//! This is the part of winit's `window` module the shims share; the winit
//! shim grows it to the full API Winc uses.

/// A window: the NSH window with this id.
#[derive(Clone)]
pub struct Window {
    id: WindowId,
}

impl Window {
    /// The window with `id`.
    pub fn new(id: WindowId) -> Self {
        Self { id }
    }

    /// The window's id.
    pub fn id(&self) -> WindowId {
        self.id
    }
}

impl std::fmt::Debug for Window {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Window").field("id", &self.id).finish()
    }
}

/// Identifies a window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WindowId(pub u64);

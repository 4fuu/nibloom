//! Sizes and positions, in physical pixels or logical units.
//!
//! This is the part of winit's `dpi` module the shims share; the winit shim
//! grows it to the full API Winc uses.

use std::fmt;

/// A size in physical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct PhysicalSize<P> {
    /// The width.
    pub width: P,
    /// The height.
    pub height: P,
}

impl<P> PhysicalSize<P> {
    /// The size with `width` and `height`.
    pub const fn new(width: P, height: P) -> Self {
        Self { width, height }
    }
}

impl<P: fmt::Display> fmt::Display for PhysicalSize<P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}x{}", self.width, self.height)
    }
}

/// A size in logical units.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LogicalSize<P> {
    /// The width.
    pub width: P,
    /// The height.
    pub height: P,
}

impl<P> LogicalSize<P> {
    /// The size with `width` and `height`.
    pub const fn new(width: P, height: P) -> Self {
        Self { width, height }
    }
}

/// A position in physical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct PhysicalPosition<P> {
    /// The x coordinate.
    pub x: P,
    /// The y coordinate.
    pub y: P,
}

impl<P> PhysicalPosition<P> {
    /// The position at `x` and `y`.
    pub const fn new(x: P, y: P) -> Self {
        Self { x, y }
    }
}

/// A position in logical units.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LogicalPosition<P> {
    /// The x coordinate.
    pub x: P,
    /// The y coordinate.
    pub y: P,
}

impl<P> LogicalPosition<P> {
    /// The position at `x` and `y`.
    pub const fn new(x: P, y: P) -> Self {
        Self { x, y }
    }
}

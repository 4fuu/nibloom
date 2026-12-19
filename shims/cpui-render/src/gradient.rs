//! Linear and radial gradients.

use crate::Color;

/// How the colors of a gradient are laid out over its box.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum GradientShape {
    /// Along a line through the center at an angle in degrees, clockwise from pointing up: 90
    /// runs left to right, 180 top to bottom.
    Linear(f32),
    /// Outward from the center in an ellipse of the box's proportions, reaching the last color
    /// at the corners.
    Radial,
}

/// A color at a position along a gradient, from 0 at its start to 1 at its end.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorStop {
    /// The color.
    pub color: Color,
    /// Where, from 0 to 1.
    pub at: f32,
}

impl ColorStop {
    /// `color` at `at`, from 0 to 1.
    pub const fn new(color: Color, at: f32) -> ColorStop {
        ColorStop { color, at }
    }
}

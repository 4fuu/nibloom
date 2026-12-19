//! Rectangles and corner radii in logical pixels.

use nsh_core::geometry::{bounds, point, px, size, Bounds, Corners as NshCorners, Point, Points, Size};

/// A rectangle in logical pixels, with the origin at the top left and `y` pointing down.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    /// Left edge in logical pixels.
    pub x: f32,
    /// Top edge in logical pixels.
    pub y: f32,
    /// Width in logical pixels.
    pub w: f32,
    /// Height in logical pixels.
    pub h: f32,
}

impl Rect {
    /// Creates a rectangle from its top-left corner and size.
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    /// Returns the x coordinate of the right edge.
    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    /// Returns the y coordinate of the bottom edge.
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    /// Returns whether the point `(x, y)` is inside; the right and bottom edges are excluded.
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }

    /// Returns the overlap, with 0 width or height when disjoint.
    pub fn intersect(&self, other: Rect) -> Rect {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        let (right, bottom) = (
            self.right().min(other.right()),
            self.bottom().min(other.bottom()),
        );
        Rect::new(x, y, (right - x).max(0.0), (bottom - y).max(0.0))
    }

    /// Returns the rectangle shrunk by `dx` on each side horizontally and `dy` vertically.
    pub fn inset(&self, dx: f32, dy: f32) -> Rect {
        Rect::new(
            self.x + dx,
            self.y + dy,
            (self.w - 2.0 * dx).max(0.0),
            (self.h - 2.0 * dy).max(0.0),
        )
    }

    pub(crate) fn translate(self, dx: f32, dy: f32) -> Rect {
        Rect::new(self.x + dx, self.y + dy, self.w, self.h)
    }

    pub(crate) fn is_empty(self) -> bool {
        self.w <= 0.0 || self.h <= 0.0
    }

    /// Converts to physical pixels, rounding each edge.
    pub(crate) fn to_pixels(self, scale: f32) -> IntRect {
        IntRect {
            x0: pixel_round(self.x * scale),
            y0: pixel_round(self.y * scale),
            x1: pixel_round(self.right() * scale),
            y1: pixel_round(self.bottom() * scale),
        }
    }

    pub(crate) fn scale(self, factor: f32) -> Rect {
        Rect::new(
            self.x * factor,
            self.y * factor,
            self.w * factor,
            self.h * factor,
        )
    }

    pub(crate) fn to_bounds(self) -> Bounds<Points> {
        bounds(
            point(px(self.x), px(self.y)),
            size(px(self.w), px(self.h)),
        )
    }
}

/// An integer physical pixel rectangle, half-open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct IntRect {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl IntRect {
    pub(crate) fn new(x0: i32, y0: i32, x1: i32, y1: i32) -> Self {
        Self { x0, y0, x1, y1 }
    }

    pub(crate) fn is_empty(self) -> bool {
        self.x1 <= self.x0 || self.y1 <= self.y0
    }

    pub(crate) fn width(self) -> i32 {
        (self.x1 - self.x0).max(0)
    }

    pub(crate) fn height(self) -> i32 {
        (self.y1 - self.y0).max(0)
    }

    pub(crate) fn intersect(self, other: IntRect) -> IntRect {
        IntRect {
            x0: self.x0.max(other.x0),
            y0: self.y0.max(other.y0),
            x1: self.x1.min(other.x1),
            y1: self.y1.min(other.y1),
        }
    }

    pub(crate) fn translate(self, dx: i32, dy: i32) -> IntRect {
        IntRect {
            x0: self.x0 + dx,
            y0: self.y0 + dy,
            x1: self.x1 + dx,
            y1: self.y1 + dy,
        }
    }
}

pub(crate) fn round_half_up(v: f32) -> f32 {
    let floor = v.floor();
    if v - floor >= 0.5 {
        floor + 1.0
    } else {
        floor
    }
}

pub(crate) fn pixel_round(v: f32) -> i32 {
    if !v.is_finite() {
        return 0;
    }
    round_half_up(v.clamp(-(1 << 28) as f32, (1 << 28) as f32)) as i32
}

/// The radii of a rounded rectangle's four corners, in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Corners {
    /// Top left.
    pub top_left: f32,
    /// Top right.
    pub top_right: f32,
    /// Bottom right.
    pub bottom_right: f32,
    /// Bottom left.
    pub bottom_left: f32,
}

impl Corners {
    /// The same `radius` on every corner.
    pub const fn all(radius: f32) -> Corners {
        Corners {
            top_left: radius,
            top_right: radius,
            bottom_right: radius,
            bottom_left: radius,
        }
    }

    /// The largest radius.
    pub fn max(self) -> f32 {
        self.to_array().into_iter().fold(0.0, f32::max)
    }

    /// Applies `f` to every radius.
    pub fn map(self, f: impl Fn(f32) -> f32) -> Corners {
        self.to_array().map(f).into()
    }

    /// The radii from the top left, clockwise.
    pub const fn to_array(self) -> [f32; 4] {
        [
            self.top_left,
            self.top_right,
            self.bottom_right,
            self.bottom_left,
        ]
    }

    pub(crate) fn scale(self, factor: f32) -> Corners {
        self.map(|r| r * factor)
    }

    pub(crate) fn to_nsh(self) -> NshCorners<Points> {
        NshCorners {
            top_left: px(self.top_left),
            top_right: px(self.top_right),
            bottom_right: px(self.bottom_right),
            bottom_left: px(self.bottom_left),
        }
    }
}

impl From<f32> for Corners {
    fn from(radius: f32) -> Corners {
        Corners::all(radius)
    }
}

impl From<[f32; 4]> for Corners {
    fn from([top_left, top_right, bottom_right, bottom_left]: [f32; 4]) -> Corners {
        Corners {
            top_left,
            top_right,
            bottom_right,
            bottom_left,
        }
    }
}

pub(crate) fn point_points(x: f32, y: f32) -> Point<Points> {
    point(px(x), px(y))
}

pub(crate) fn size_points(w: f32, h: f32) -> Size<Points> {
    size(px(w), px(h))
}

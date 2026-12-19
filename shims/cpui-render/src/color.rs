//! Colors: non-premultiplied sRGB components in the range 0-1.

use nsh_core::color::{Hsla, Rgba};

/// A color as non-premultiplied sRGB components in the range 0-1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    /// Red component, 0-1.
    pub r: f32,
    /// Green component, 0-1.
    pub g: f32,
    /// Blue component, 0-1.
    pub b: f32,
    /// Opacity, from 0 (transparent) to 1 (opaque).
    pub a: f32,
}

impl Color {
    /// Creates an opaque color from a `0xRRGGBB` value.
    pub const fn hex(rgb: u32) -> Color {
        Color {
            r: ((rgb >> 16) & 0xff) as f32 / 255.0,
            g: ((rgb >> 8) & 0xff) as f32 / 255.0,
            b: (rgb & 0xff) as f32 / 255.0,
            a: 1.0,
        }
    }

    /// Returns the same color components with the opacity `a`.
    pub const fn alpha(self, a: f32) -> Color {
        Color { a, ..self }
    }

    /// Interpolates each component and the opacity towards `other` by `t` (0-1).
    #[must_use]
    pub fn mix(self, other: Color, t: f32) -> Color {
        let t = t.clamp(0.0, 1.0);
        Color {
            r: self.r + (other.r - self.r) * t,
            g: self.g + (other.g - self.g) * t,
            b: self.b + (other.b - self.b) * t,
            a: self.a + (other.a - self.a) * t,
        }
    }

    /// Packs into `0xAARRGGBB`, clamping to 0-1 and rounding.
    pub(crate) fn argb(self) -> u32 {
        let c = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
        (c(self.a) << 24) | (c(self.r) << 16) | (c(self.g) << 8) | c(self.b)
    }

    /// Converts to NSH's HSLA color.
    pub(crate) fn hsla(self) -> Hsla {
        Rgba {
            r: self.r.clamp(0.0, 1.0),
            g: self.g.clamp(0.0, 1.0),
            b: self.b.clamp(0.0, 1.0),
            a: self.a.clamp(0.0, 1.0),
        }
        .to_hsla()
    }

    /// Converts to NSH's packed color (`0xRRGGBBAA`).
    pub(crate) fn to_nsh(self) -> nsh_core::Color {
        let c = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        nsh_core::Color::rgba(c(self.r), c(self.g), c(self.b), c(self.a))
    }

    /// Converts to tiny-skia RGBA8 (straight alpha).
    pub(crate) fn to_skia(self) -> tiny_skia::Color {
        let c = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        tiny_skia::Color::from_rgba8(c(self.r), c(self.g), c(self.b), c(self.a))
    }
}

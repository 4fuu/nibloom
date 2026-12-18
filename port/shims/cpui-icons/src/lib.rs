//! cpui-icons 0.4's API, drawing Kubai line icons.
//!
//! Winc asks for an [`IconName`] and gets its geometry as [`Shape`]s on a 24
//! unit grid, which the cpui-render shim turns into NSH canvas path operations.
//! The shapes come from the Kubai Icons line set (MIT, see
//! `licenses/LICENSE-KUBAI-ICONS`): the SVGs in `assets/icons/` are the same
//! artwork. Icon names, categories and keywords follow cpui-icons 0.4.0
//! (Apache-2.0); see `NOTICE` in this directory.

mod data;
mod place;

use core::fmt::{self, Write};

pub use data::IconName;
pub use place::Placement;

/// The side length of the grid the icons are drawn on.
pub const GRID: f32 = 24.0;

/// The stroke width, in grid units.
pub const STROKE_WIDTH: f32 = 2.0;

/// The most shapes an icon has.
pub const MAX_SHAPES: usize = 40;

/// The length of a side of an icon's square, in physical pixels.
pub type Side = f32;

/// One stroke of an icon, in grid units: x to the right, y downwards.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    /// A straight line.
    Line {
        /// The start point.
        from: (f32, f32),
        /// The end point.
        to: (f32, f32),
    },
    /// A full circle.
    Circle {
        /// The center.
        center: (f32, f32),
        /// The radius.
        radius: f32,
    },
    /// A circular arc from `start` to `end`, in degrees clockwise from the positive x axis.
    /// `end` is greater than `start`.
    Arc {
        /// The center.
        center: (f32, f32),
        /// The radius.
        radius: f32,
        /// The start angle, in degrees.
        start: f32,
        /// The end angle, in degrees.
        end: f32,
    },
}

/// A group of related icons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[non_exhaustive]
pub enum Category {
    /// Arrows, chevrons and directions.
    Arrows,
    /// Common commands: add, close, copy, edit, search, settings.
    Actions,
    /// Status and feedback: success, information, warning, error.
    Status,
    /// Files and folders.
    Files,
    /// Text and formatting.
    Text,
    /// Layout, panels and windows.
    Layout,
    /// Images, audio and video.
    Media,
    /// Messages, mail and notifications.
    Communication,
    /// Devices, hardware and connectivity.
    Devices,
    /// Code, version control and development tools.
    Development,
    /// People, accounts and security.
    Account,
    /// Maps, places and navigation.
    Places,
    /// Shopping and payment.
    Commerce,
    /// Time and dates.
    Time,
    /// Weather and nature.
    Nature,
    /// Drawing and design tools.
    Design,
    /// Shapes and symbols.
    Symbols,
}

impl Category {
    /// All categories, in display order.
    pub const ALL: &'static [Category] = &[
        Category::Arrows,
        Category::Actions,
        Category::Status,
        Category::Files,
        Category::Text,
        Category::Layout,
        Category::Media,
        Category::Communication,
        Category::Devices,
        Category::Development,
        Category::Account,
        Category::Places,
        Category::Commerce,
        Category::Time,
        Category::Nature,
        Category::Design,
        Category::Symbols,
    ];

    /// The category's name in English, for display.
    pub const fn name(self) -> &'static str {
        match self {
            Category::Arrows => "Arrows",
            Category::Actions => "Actions",
            Category::Status => "Status",
            Category::Files => "Files and folders",
            Category::Text => "Text and formatting",
            Category::Layout => "Layout",
            Category::Media => "Media",
            Category::Communication => "Communication",
            Category::Devices => "Devices",
            Category::Development => "Development",
            Category::Account => "Account and security",
            Category::Places => "Places",
            Category::Commerce => "Commerce",
            Category::Time => "Time",
            Category::Nature => "Weather and nature",
            Category::Design => "Design",
            Category::Symbols => "Shapes and symbols",
        }
    }
}

/// The strokes of an icon, returned by [`IconName::shapes`]. It dereferences to a slice.
#[derive(Debug, Clone, Copy)]
pub struct Shapes(pub(crate) &'static [Shape]);

impl core::ops::Deref for Shapes {
    type Target = [Shape];

    fn deref(&self) -> &[Shape] {
        self.0
    }
}

impl<'a> IntoIterator for &'a Shapes {
    type Item = &'a Shape;
    type IntoIter = core::slice::Iter<'a, Shape>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl IconName {
    /// Writes the icon as an SVG document whose strokes take the current text color
    /// (`currentColor`).
    pub fn write_svg(self, out: &mut impl Write) -> fmt::Result {
        write!(
            out,
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{GRID}" height="{GRID}" viewBox="0 0 {GRID} {GRID}" fill="none" stroke="currentColor" stroke-width="{STROKE_WIDTH}" stroke-linecap="round" stroke-linejoin="round">"#
        )?;
        for shape in &self.shapes() {
            match *shape {
                Shape::Line { from, to } => write!(
                    out,
                    r#"<line x1="{}" y1="{}" x2="{}" y2="{}"/>"#,
                    Num(from.0),
                    Num(from.1),
                    Num(to.0),
                    Num(to.1)
                )?,
                Shape::Circle { center, radius } => write!(
                    out,
                    r#"<circle cx="{}" cy="{}" r="{}"/>"#,
                    Num(center.0),
                    Num(center.1),
                    Num(radius)
                )?,
                Shape::Arc {
                    center,
                    radius,
                    start,
                    end,
                } => {
                    let point = |degrees: f32| {
                        let angle = degrees.to_radians();
                        (
                            center.0 + radius * angle.cos(),
                            center.1 + radius * angle.sin(),
                        )
                    };
                    let (a, b) = (point(start), point(end));
                    let large = u8::from(end - start > 180.0);
                    write!(
                        out,
                        r#"<path d="M{} {}A{r} {r} 0 {large} 1 {} {}"/>"#,
                        Num(a.0),
                        Num(a.1),
                        Num(b.0),
                        Num(b.1),
                        r = Num(radius)
                    )?;
                }
            }
        }
        out.write_str("</svg>")
    }

    /// The icon as an SVG document whose strokes take the current text color
    /// (`currentColor`).
    pub fn to_svg(self) -> String {
        let mut svg = String::new();
        self.write_svg(&mut svg)
            .expect("writing to a String cannot fail");
        svg
    }
}

struct Num(f32);

impl fmt::Display for Num {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0 == 0.0 {
            return f.write_str("0");
        }
        let mut value = format!("{}", self.0);
        if value.contains('.') && value.contains('e') == false {
            while value.ends_with('0') {
                value.pop();
            }
            if value.ends_with('.') {
                value.pop();
            }
        }
        f.write_str(&value)
    }
}

//! Placing an icon on the physical pixel grid, so that its straight lines are sharp.
//!
//! This follows cpui-icons 0.4.0's placement behavior (Apache-2.0, Copyright
//! 2026 Chenyme and DEEIX AI); see `NOTICE`.

use crate::{IconName, Shape, GRID, MAX_SHAPES};

/// Where and how large to draw an icon for its straight lines to fall on whole physical pixels.
///
/// Returned by [`IconName::placement`]. The icon's shape and stroke width stay as they are: only
/// its position, and its size by at most 2% (a pixel at most), change. It is for an icon drawn
/// upright: the lines of a turned one fall off the pixel grid.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct Placement {
    /// The side to draw the icon's square at, in physical pixels: the `side` asked for, or up to
    /// 2% and a pixel more or less.
    pub side: f32,
    /// How far to move the icon's top left corner from where it is, in physical pixels.
    pub offset: (f32, f32),
}

impl IconName {
    /// Returns where and how large to draw the icon, `side` physical pixels across from its top
    /// left corner, which is on a whole pixel, with strokes `width` physical pixels wide at that
    /// side, so that its straight lines fall on whole pixels as far as they can.
    ///
    /// The move is at most half a pixel, the size changes by at most 2% and a pixel, and what is
    /// drawn stays inside the icon's square.
    #[must_use]
    pub fn placement(self, side: f32, width: f32) -> Placement {
        let shapes = self.shapes();
        let (size, offset) = fit(&shapes, side, width);
        Placement {
            side: size * side,
            offset,
        }
    }
}

trait Pixels {
    fn floor_px(self) -> f32;
    fn ceil_px(self) -> f32;
    fn round_px(self) -> f32;
}

impl Pixels for f32 {
    fn floor_px(self) -> f32 {
        let whole = self as i32 as f32;
        if whole > self { whole - 1.0 } else { whole }
    }

    fn ceil_px(self) -> f32 {
        let whole = self as i32 as f32;
        if whole < self { whole + 1.0 } else { whole }
    }

    /// To the nearest, halves away from zero.
    fn round_px(self) -> f32 {
        if self < 0.0 {
            (self - 0.5).ceil_px()
        } else {
            (self + 0.5).floor_px()
        }
    }
}

/// The sizes an icon may take to put more of its edges on whole pixels, the nearest first.
const SIZES: &[f32] = &[1.0, 0.99, 1.01, 0.98, 1.02];

type Stem = (f32, f32);

#[derive(Clone, Copy)]
struct Stems {
    items: [Stem; MAX_SHAPES],
    len: usize,
}

impl Stems {
    fn push(&mut self, stem: Stem) {
        if let Some(slot) = self.items.get_mut(self.len) {
            *slot = stem;
            self.len += 1;
        }
    }

    fn place(&self, unit: f32, width: f32, room: (f32, f32)) -> (f32, f32) {
        let stems = &self.items[..self.len];
        let blur = |at: f32| {
            let part = |edge: f32| (edge - edge.floor_px()) * (edge.ceil_px() - edge);
            part(at - width / 2.0) + part(at + width / 2.0)
        };
        let left = |by: f32| -> f32 {
            let each = stems.iter().map(|&(at, length)| length * blur(at * unit + by));
            each.sum()
        };
        let mut best = (0.0f32, left(0.0));
        for &(at, _) in stems {
            for edge in [at * unit - width / 2.0, at * unit + width / 2.0] {
                let by = edge.round_px() - edge;
                if by < room.0 || by > room.1 {
                    continue;
                }
                let blurred = left(by);
                let nearer = blurred < best.1 + 1e-3 && by.abs() < best.0.abs();
                if blurred < best.1 - 1e-3 || nearer {
                    best = (by, blurred);
                }
            }
        }
        best
    }
}

fn fit(shapes: &[Shape], side: f32, width: f32) -> (f32, (f32, f32)) {
    let none = Stems {
        items: [(0.0, 0.0); MAX_SHAPES],
        len: 0,
    };
    let [mut across, mut down] = [none; 2];
    let mut dots = [none; 2];
    let mut reach = [(f32::MAX, f32::MIN); 2];
    let mut extend = |x: f32, y: f32| {
        for (axis, v) in reach.iter_mut().zip([x, y]) {
            *axis = (axis.0.min(v), axis.1.max(v));
        }
    };
    for shape in shapes {
        match *shape {
            Shape::Line { from, to } => {
                extend(from.0, from.1);
                extend(to.0, to.1);
                if from.0 == to.0 {
                    across.push((from.0, (to.1 - from.1).abs()));
                }
                if from.1 == to.1 {
                    down.push((from.1, (to.0 - from.0).abs()));
                }
            }
            Shape::Circle { center, radius }
                if (width * GRID / side + 2.0 * radius) * side <= 1.5 * GRID =>
            {
                extend(center.0, center.1);
                dots[0].push((center.0, 1.0));
                dots[1].push((center.1, 1.0));
            }
            Shape::Circle { center, radius } | Shape::Arc { center, radius, .. } => {
                extend(center.0 - radius, center.1 - radius);
                extend(center.0 + radius, center.1 + radius);
            }
        }
    }
    let mut widths = [width; 2];
    for ((stems, dots), width) in [&mut across, &mut down].into_iter().zip(dots).zip(&mut widths) {
        if stems.len == 0 && dots.len > 0 {
            (*stems, *width) = (dots, 1.0);
        }
    }
    let mut best = (1.0, (0.0, 0.0), f32::MAX);
    for size in SIZES.iter().copied().filter(|s| (s - 1.0).abs() * side <= 1.0) {
        let unit = size * side / GRID;
        let inset = (1.0 - size) * side / 2.0;
        let place = |stems: &Stems, (from, to): (f32, f32), wide: f32| {
            let mut moved = *stems;
            for stem in &mut moved.items[..moved.len] {
                stem.0 += inset / unit;
            }
            let half = width * GRID / side / 2.0;
            let low = -((from - half) * unit + inset);
            let high = side - ((to + half) * unit + inset);
            moved.place(unit, wide, (low.min(0.0), high.max(0.0)))
        };
        let (x, blur_x) = place(&across, reach[0], widths[0]);
        let (y, blur_y) = place(&down, reach[1], widths[1]);
        if blur_x + blur_y < best.2 * 0.9 {
            best = (size, (x + inset, y + inset), blur_x + blur_y);
        }
    }
    (best.0, best.1)
}

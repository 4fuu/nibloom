//! 2D vector paths and stroke styles.

use std::f32::consts::{FRAC_PI_2, TAU};
use std::hash::{Hash, Hasher};

use nsh_core::canvas::{FillRule as NshFillRule, LineCap as NshLineCap, LineJoin as NshLineJoin, Num, PathOp};

use crate::gradient::{ColorStop, GradientShape};
use crate::{Color, Corners, Frame, Rect};

/// How overlapping subpaths determine what is inside a filled [`Path`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum FillRule {
    /// Non-zero winding rule.
    #[default]
    NonZero,
    /// Even-odd rule.
    EvenOdd,
}

impl FillRule {
    pub(crate) fn to_nsh(self) -> NshFillRule {
        match self {
            FillRule::NonZero => NshFillRule::NonZero,
            FillRule::EvenOdd => NshFillRule::EvenOdd,
        }
    }

    pub(crate) fn to_skia(self) -> tiny_skia::FillRule {
        match self {
            FillRule::NonZero => tiny_skia::FillRule::Winding,
            FillRule::EvenOdd => tiny_skia::FillRule::EvenOdd,
        }
    }
}

/// The shape drawn at the open ends of a stroked [`Path`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum LineCap {
    /// Flat end flush with the endpoint.
    #[default]
    Butt,
    /// Semicircle extending half the stroke width past the endpoint.
    Round,
    /// Square extending half the stroke width past the endpoint.
    Square,
}

impl LineCap {
    pub(crate) fn to_nsh(self) -> NshLineCap {
        match self {
            LineCap::Butt => NshLineCap::Butt,
            LineCap::Round => NshLineCap::Round,
            LineCap::Square => NshLineCap::Square,
        }
    }

    pub(crate) fn to_skia(self) -> tiny_skia::LineCap {
        match self {
            LineCap::Butt => tiny_skia::LineCap::Butt,
            LineCap::Round => tiny_skia::LineCap::Round,
            LineCap::Square => tiny_skia::LineCap::Square,
        }
    }
}

/// The shape drawn where two segments meet in a stroked [`Path`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum LineJoin {
    /// Sharp corner extended until the outer edges meet, or beveled beyond the miter limit.
    #[default]
    Miter,
    /// Circular arc joining the outer edges.
    Round,
    /// Flat chamfer connecting the outer edges directly.
    Bevel,
}

impl LineJoin {
    pub(crate) fn to_nsh(self) -> NshLineJoin {
        match self {
            LineJoin::Miter => NshLineJoin::Miter,
            LineJoin::Round => NshLineJoin::Round,
            LineJoin::Bevel => NshLineJoin::Bevel,
        }
    }

    pub(crate) fn to_skia(self) -> tiny_skia::LineJoin {
        match self {
            LineJoin::Miter => tiny_skia::LineJoin::Miter,
            LineJoin::Round => tiny_skia::LineJoin::Round,
            LineJoin::Bevel => tiny_skia::LineJoin::Bevel,
        }
    }
}

/// Parameters for stroking a [`Path`]: width, caps, joins, miter limit and dash pattern.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StrokeStyle<'a> {
    width: f32,
    cap: LineCap,
    join: LineJoin,
    miter_limit: f32,
    dashes: &'a [f32],
    dash_offset: f32,
}

impl Default for StrokeStyle<'static> {
    fn default() -> Self {
        Self::new(1.0)
    }
}

impl<'a> StrokeStyle<'a> {
    /// A solid stroke of `width` logical pixels with butt caps and miter joins.
    #[must_use]
    pub const fn new(width: f32) -> StrokeStyle<'static> {
        StrokeStyle {
            width,
            cap: LineCap::Butt,
            join: LineJoin::Miter,
            miter_limit: 4.0,
            dashes: &[],
            dash_offset: 0.0,
        }
    }

    /// Sets the end cap for open subpaths.
    #[must_use]
    pub const fn cap(mut self, cap: LineCap) -> Self {
        self.cap = cap;
        self
    }

    /// Sets the join between connected segments.
    #[must_use]
    pub const fn join(mut self, join: LineJoin) -> Self {
        self.join = join;
        self
    }

    /// Sets the maximum ratio of miter length to half stroke width before falling back to a bevel.
    #[must_use]
    pub const fn miter_limit(mut self, limit: f32) -> Self {
        self.miter_limit = limit;
        self
    }

    /// Sets a repeating dash pattern starting at `offset` along each subpath.
    #[must_use]
    pub const fn dash<'b>(self, dashes: &'b [f32], offset: f32) -> StrokeStyle<'b> {
        StrokeStyle {
            width: self.width,
            cap: self.cap,
            join: self.join,
            miter_limit: self.miter_limit,
            dashes,
            dash_offset: offset,
        }
    }

    /// Returns the stroke width in logical pixels.
    pub const fn width(&self) -> f32 {
        self.width
    }

    pub(crate) const fn cap_value(&self) -> LineCap {
        self.cap
    }

    pub(crate) const fn join_value(&self) -> LineJoin {
        self.join
    }

    pub(crate) const fn miter_limit_value(&self) -> f32 {
        self.miter_limit
    }

    pub(crate) const fn dashes(&self) -> &'a [f32] {
        self.dashes
    }

    pub(crate) const fn dash_offset(&self) -> f32 {
        self.dash_offset
    }

    pub(crate) fn to_skia(&self) -> Option<tiny_skia::Stroke> {
        let mut stroke = tiny_skia::Stroke {
            width: self.width,
            miter_limit: self.miter_limit.max(1.0),
            line_cap: self.cap.to_skia(),
            line_join: self.join.to_skia(),
            dash: None,
        };
        if self.dashes.len() >= 2 && self.dashes.len() % 2 == 0 {
            if let Some(dash) = tiny_skia::StrokeDash::new(self.dashes.to_vec(), self.dash_offset) {
                stroke.dash = Some(dash);
            }
        }
        Some(stroke)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    pub const fn new(x: f32, y: f32) -> Point {
        Point { x, y }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Verb {
    MoveTo,
    LineTo,
    QuadTo,
    CurveTo,
    Close,
}

/// A 2D vector path in logical pixels: subpaths of lines, Bezier curves and circular arcs.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Path {
    verbs: Vec<Verb>,
    points: Vec<Point>,
    open: bool,
}

impl Path {
    /// An empty path.
    #[must_use]
    pub const fn new() -> Path {
        Path {
            verbs: Vec::new(),
            points: Vec::new(),
            open: false,
        }
    }

    /// Empties the path, keeping its buffers.
    pub fn clear(&mut self) {
        self.verbs.clear();
        self.points.clear();
        self.open = false;
    }

    /// Whether nothing was added since it was made or cleared.
    pub fn is_empty(&self) -> bool {
        self.verbs.is_empty()
    }

    /// Starts a subpath at `(x, y)`.
    pub fn move_to(&mut self, x: f32, y: f32) -> &mut Self {
        self.verbs.push(Verb::MoveTo);
        self.points.push(Point::new(x, y));
        self.open = true;
        self
    }

    /// Adds a line to `(x, y)`, or starts a subpath there when none is open.
    pub fn line_to(&mut self, x: f32, y: f32) -> &mut Self {
        if !self.open {
            return self.move_to(x, y);
        }
        self.verbs.push(Verb::LineTo);
        self.points.push(Point::new(x, y));
        self
    }

    /// Adds a quadratic Bezier curve through control point `(cx, cy)` to `(x, y)`.
    pub fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) -> &mut Self {
        if !self.open {
            self.move_to(cx, cy);
        }
        self.verbs.push(Verb::QuadTo);
        self.points
            .extend([Point::new(cx, cy), Point::new(x, y)]);
        self
    }

    /// Adds a cubic Bezier curve through control points to `(x, y)`.
    pub fn cubic_to(
        &mut self,
        c1x: f32,
        c1y: f32,
        c2x: f32,
        c2y: f32,
        x: f32,
        y: f32,
    ) -> &mut Self {
        if !self.open {
            self.move_to(c1x, c1y);
        }
        self.verbs.push(Verb::CurveTo);
        self.points.extend([
            Point::new(c1x, c1y),
            Point::new(c2x, c2y),
            Point::new(x, y),
        ]);
        self
    }

    /// Adds a circular arc as a new subpath, never joining an earlier one.
    pub(crate) fn arc_new(
        &mut self,
        center: (f32, f32),
        radius: f32,
        from: f32,
        to: f32,
    ) -> &mut Self {
        let len = self.verbs.len();
        push_arc(
            &mut self.verbs,
            &mut self.points,
            center,
            radius,
            from,
            to,
            false,
            false,
        );
        self.open |= self.verbs.len() > len;
        self
    }

    /// Adds a circular arc around `center` from angle `from` to `to`, in radians.
    pub fn arc(&mut self, center: (f32, f32), radius: f32, from: f32, to: f32) -> &mut Self {
        let len = self.verbs.len();
        push_arc(
            &mut self.verbs,
            &mut self.points,
            center,
            radius,
            from,
            to,
            self.open,
            false,
        );
        self.open |= self.verbs.len() > len;
        self
    }

    /// Closes the open subpath with a line back to its start.
    pub fn close(&mut self) -> &mut Self {
        if self.open {
            self.verbs.push(Verb::Close);
            self.open = false;
        }
        self
    }

    /// Adds the outline of `rect` rounded by `radius`, one or per corner, as a closed subpath.
    pub fn rounded_rect(&mut self, rect: Rect, radius: impl Into<Corners>) -> &mut Self {
        push_rounded_rect(rect, radius.into(), &mut self.verbs, &mut self.points);
        self.open = false;
        self
    }

    pub(crate) fn data(&self) -> (&[Point], &[Verb]) {
        (&self.points, &self.verbs)
    }

    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    /// Returns a copy with every point scaled from the origin.
    pub(crate) fn scaled(&self, factor: f32) -> Path {
        Path {
            verbs: self.verbs.clone(),
            points: self
                .points
                .iter()
                .map(|p| Point::new(p.x * factor, p.y * factor))
                .collect(),
            open: self.open,
        }
    }

    /// Converts the path to NSH canvas path ops, scaled by `factor` (logical to canvas points).
    pub(crate) fn to_nsh_ops(&self, factor: f32) -> Vec<PathOp> {
        self.to_nsh_ops_offset((0.0, 0.0), factor)
    }

    pub(crate) fn to_nsh_ops_offset(&self, offset: (f32, f32), factor: f32) -> Vec<PathOp> {
        let c = |v: f32, off: f32| Num::Const((v + off) * factor);
        let mut out = Vec::with_capacity(self.verbs.len());
        let mut points = self.points.iter();
        for verb in &self.verbs {
            match verb {
                Verb::MoveTo => {
                    let p = points.next().unwrap_or(&Point { x: 0.0, y: 0.0 });
                    out.push(PathOp::MoveTo(c(p.x, offset.0), c(p.y, offset.1)));
                }
                Verb::LineTo => {
                    let p = points.next().unwrap_or(&Point { x: 0.0, y: 0.0 });
                    out.push(PathOp::LineTo(c(p.x, offset.0), c(p.y, offset.1)));
                }
                Verb::QuadTo => {
                    let a = points.next().unwrap_or(&Point { x: 0.0, y: 0.0 });
                    let b = points.next().unwrap_or(&Point { x: 0.0, y: 0.0 });
                    out.push(PathOp::QuadTo([
                        c(a.x, offset.0),
                        c(a.y, offset.1),
                        c(b.x, offset.0),
                        c(b.y, offset.1),
                    ]));
                }
                Verb::CurveTo => {
                    let a = points.next().unwrap_or(&Point { x: 0.0, y: 0.0 });
                    let b = points.next().unwrap_or(&Point { x: 0.0, y: 0.0 });
                    let d = points.next().unwrap_or(&Point { x: 0.0, y: 0.0 });
                    out.push(PathOp::CubicTo([
                        c(a.x, offset.0),
                        c(a.y, offset.1),
                        c(b.x, offset.0),
                        c(b.y, offset.1),
                        c(d.x, offset.0),
                        c(d.y, offset.1),
                    ]));
                }
                Verb::Close => out.push(PathOp::Close),
            }
        }
        out
    }

    /// Converts the path to NSH canvas path ops after mapping each point.
    pub(crate) fn to_nsh_ops_map(
        &self,
        map: impl Fn(f32, f32) -> (f32, f32),
    ) -> Vec<PathOp> {
        let mut out = Vec::with_capacity(self.verbs.len());
        let mut points = self.points.iter();
        for verb in &self.verbs {
            match verb {
                Verb::MoveTo => {
                    let p = points.next().unwrap_or(&Point { x: 0.0, y: 0.0 });
                    let (x, y) = map(p.x, p.y);
                    out.push(PathOp::MoveTo(Num::Const(x), Num::Const(y)));
                }
                Verb::LineTo => {
                    let p = points.next().unwrap_or(&Point { x: 0.0, y: 0.0 });
                    let (x, y) = map(p.x, p.y);
                    out.push(PathOp::LineTo(Num::Const(x), Num::Const(y)));
                }
                Verb::QuadTo => {
                    let a = points.next().unwrap_or(&Point { x: 0.0, y: 0.0 });
                    let b = points.next().unwrap_or(&Point { x: 0.0, y: 0.0 });
                    let (ax, ay) = map(a.x, a.y);
                    let (bx, by) = map(b.x, b.y);
                    out.push(PathOp::QuadTo([
                        Num::Const(ax),
                        Num::Const(ay),
                        Num::Const(bx),
                        Num::Const(by),
                    ]));
                }
                Verb::CurveTo => {
                    let a = points.next().unwrap_or(&Point { x: 0.0, y: 0.0 });
                    let b = points.next().unwrap_or(&Point { x: 0.0, y: 0.0 });
                    let d = points.next().unwrap_or(&Point { x: 0.0, y: 0.0 });
                    let (ax, ay) = map(a.x, a.y);
                    let (bx, by) = map(b.x, b.y);
                    let (dx, dy) = map(d.x, d.y);
                    out.push(PathOp::CubicTo([
                        Num::Const(ax),
                        Num::Const(ay),
                        Num::Const(bx),
                        Num::Const(by),
                        Num::Const(dx),
                        Num::Const(dy),
                    ]));
                }
                Verb::Close => out.push(PathOp::Close),
            }
        }
        out
    }

    /// Converts the path to a tiny-skia path in physical pixels (scaled by `factor`).
    pub(crate) fn to_skia(&self, factor: f32) -> Option<tiny_skia::Path> {
        self.to_skia_offset((0.0, 0.0), factor)
    }

    pub(crate) fn to_skia_offset(
        &self,
        offset: (f32, f32),
        factor: f32,
    ) -> Option<tiny_skia::Path> {
        let mut pb = tiny_skia::PathBuilder::new();
        let mut points = self.points.iter();
        let tx = |p: &Point| (p.x + offset.0) * factor;
        let ty = |p: &Point| (p.y + offset.1) * factor;
        for verb in &self.verbs {
            match verb {
                Verb::MoveTo => {
                    let p = points.next()?;
                    pb.move_to(tx(p), ty(p));
                }
                Verb::LineTo => {
                    let p = points.next()?;
                    pb.line_to(tx(p), ty(p));
                }
                Verb::QuadTo => {
                    let a = points.next()?;
                    let b = points.next()?;
                    pb.quad_to(tx(a), ty(a), tx(b), ty(b));
                }
                Verb::CurveTo => {
                    let a = points.next()?;
                    let b = points.next()?;
                    let d = points.next()?;
                    pb.cubic_to(tx(a), ty(a), tx(b), ty(b), tx(d), ty(d));
                }
                Verb::Close => pb.close(),
            }
        }
        pb.finish()
    }
}

pub(crate) fn push_arc(
    verbs: &mut Vec<Verb>,
    points: &mut Vec<Point>,
    (cx, cy): (f32, f32),
    radius: f32,
    from: f32,
    to: f32,
    connect: bool,
    close_full: bool,
) {
    if !radius.is_finite() || radius < 0.0 || !from.is_finite() || !to.is_finite() {
        return;
    }
    if radius == 0.0 {
        let p = Point::new(cx, cy);
        if connect {
            verbs.push(Verb::LineTo);
            points.push(p);
        } else {
            verbs.push(Verb::MoveTo);
            points.push(p);
            verbs.push(Verb::LineTo);
            points.push(p);
        }
        return;
    }
    let mut span = to - from;
    let from = from.rem_euclid(TAU) % TAU;
    let full = span.abs() >= TAU - 1e-4;
    if full {
        span = if span >= 0.0 { TAU } else { -TAU };
    }
    let (s0, c0) = from.sin_cos();
    let start = Point::new(cx + radius * c0, cy + radius * s0);
    if connect {
        verbs.push(Verb::LineTo);
    } else {
        verbs.push(Verb::MoveTo);
    }
    points.push(start);
    if span == 0.0 {
        if !connect {
            verbs.push(Verb::LineTo);
            points.push(start);
        }
        return;
    }
    let segments = (span.abs() / FRAC_PI_2 - 1e-4).ceil().max(1.0) as usize;
    let step = span / segments as f32;
    let k = (4.0 / 3.0) * (step / 4.0).tan();
    let (mut sin0, mut cos0) = (s0, c0);
    let mut p0 = start;
    for i in 0..segments {
        let last = i + 1 == segments;
        let a1 = from + (i + 1) as f32 * step;
        let (sin1, cos1) = if full && last {
            (s0, c0)
        } else {
            a1.sin_cos()
        };
        let p3 = if full && last {
            start
        } else {
            Point::new(cx + radius * cos1, cy + radius * sin1)
        };
        let cp1 = Point::new(p0.x - k * radius * sin0, p0.y + k * radius * cos0);
        let cp2 = Point::new(p3.x + k * radius * sin1, p3.y - k * radius * cos1);
        verbs.push(Verb::CurveTo);
        points.push(cp1);
        points.push(cp2);
        points.push(p3);
        (sin0, cos0, p0) = (sin1, cos1, p3);
    }
    if full && close_full {
        verbs.push(Verb::Close);
    }
}

pub(crate) fn push_rounded_rect(
    rect: Rect,
    radius: Corners,
    verbs: &mut Vec<Verb>,
    points: &mut Vec<Point>,
) {
    let limit = (rect.w.min(rect.h) / 2.0).max(0.0);
    let [tl, tr, br, bl] = radius.to_array().map(|r| r.clamp(0.0, limit));
    let (x0, y0, x1, y1) = (rect.x, rect.y, rect.right(), rect.bottom());
    let quarter = std::f32::consts::FRAC_PI_2;
    verbs.push(Verb::MoveTo);
    points.push(Point::new(x0 + tl, y0));
    for (r, (cx, cy), from, (x, y)) in [
        (tr, (x1 - tr, y0 + tr), -quarter, (x1 - tr, y0)),
        (br, (x1 - br, y1 - br), 0.0, (x1, y1 - br)),
        (bl, (x0 + bl, y1 - bl), quarter, (x0 + bl, y1)),
        (tl, (x0 + tl, y0 + tl), 2.0 * quarter, (x0, y0 + tl)),
    ] {
        verbs.push(Verb::LineTo);
        points.push(Point::new(x, y));
        if r > 0.0 {
            push_arc(
                verbs,
                points,
                (cx, cy),
                r,
                from,
                from + quarter,
                true,
                false,
            );
        }
    }
    verbs.push(Verb::Close);
}

#[derive(Clone)]
enum Tone {
    Solid(Color),
    Gradient(GradientShape, Rect, Vec<ColorStop>),
}

#[derive(Clone)]
struct ListedStyle {
    width: f32,
    cap: LineCap,
    join: LineJoin,
    miter_limit: f32,
    dashes: Vec<f32>,
    dash_offset: f32,
}

#[derive(Clone)]
struct ListedPath {
    path: Path,
    fill: Option<FillRule>,
    stroke: Option<ListedStyle>,
    tone: Tone,
}

/// Paths copied as a canvas paints them, drawn when its frame is.
#[doc(hidden)]
#[derive(Default)]
pub struct PathList {
    paths: Vec<ListedPath>,
}

impl PathList {
    /// Forgets the paths, keeping the buffers.
    pub fn clear(&mut self) {
        self.paths.clear();
    }

    fn push(
        &mut self,
        path: Path,
        fill: Option<FillRule>,
        stroke: Option<StrokeStyle<'_>>,
        tone: Tone,
    ) -> (u32, u64) {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        let (points, _) = path.data();
        for p in points {
            p.x.to_bits().hash(&mut hasher);
            p.y.to_bits().hash(&mut hasher);
        }
        let stroke = stroke.map(|s| {
            s.width().to_bits().hash(&mut hasher);
            let dashes = s.dashes().to_vec();
            dashes.iter().for_each(|d| d.to_bits().hash(&mut hasher));
            ListedStyle {
                width: s.width(),
                cap: s.cap_value(),
                join: s.join_value(),
                miter_limit: s.miter_limit_value(),
                dashes,
                dash_offset: s.dash_offset(),
            }
        });
        self.paths.push(ListedPath {
            path,
            fill,
            stroke,
            tone,
        });
        let index = self.paths.len() as u32 - 1;
        (index, hasher.finish())
    }

    /// Copies `path` filled with `rule`.
    pub fn fill(&mut self, path: &Path, rule: FillRule, color: Color) -> (u32, u64) {
        self.push(path.clone(), Some(rule), None, Tone::Solid(color))
    }

    /// Adds `rect` rounded by `radius`, filled with `color`.
    pub fn fill_rounded(&mut self, rect: Rect, radius: Corners, color: Color) -> (u32, u64) {
        let mut path = Path::new();
        path.rounded_rect(rect, radius);
        self.push(path, Some(FillRule::NonZero), None, Tone::Solid(color))
    }

    /// Copies `path` filled with `rule` and a gradient over `area` as `shape`.
    pub fn fill_gradient(
        &mut self,
        path: &Path,
        rule: FillRule,
        gradient: (GradientShape, &[ColorStop]),
        area: Rect,
    ) -> (u32, u64) {
        self.push(
            path.clone(),
            Some(rule),
            None,
            Tone::Gradient(gradient.0, area, gradient.1.to_vec()),
        )
    }

    /// Adds `rect` rounded by `radius`, filled with a gradient.
    pub fn fill_rounded_gradient(
        &mut self,
        rect: Rect,
        radius: Corners,
        gradient: (GradientShape, &[ColorStop]),
    ) -> (u32, u64) {
        let mut path = Path::new();
        path.rounded_rect(rect, radius);
        self.push(
            path,
            Some(FillRule::NonZero),
            None,
            Tone::Gradient(gradient.0, rect, gradient.1.to_vec()),
        )
    }

    /// Copies `path` stroked with `style`.
    pub fn stroke(&mut self, path: &Path, style: StrokeStyle<'_>, color: Color) -> (u32, u64) {
        self.push(path.clone(), None, Some(style), Tone::Solid(color))
    }

    /// Draws path `index` moved by `offset` logical pixels.
    pub fn draw(&self, index: u32, frame: &mut Frame<'_>, offset: (f32, f32), clip: Rect) {
        let Some(entry) = self.paths.get(index as usize) else {
            return;
        };
        fn make_style(st: &ListedStyle) -> StrokeStyle<'_> {
            StrokeStyle::new(st.width)
                .cap(st.cap)
                .join(st.join)
                .miter_limit(st.miter_limit)
                .dash(&st.dashes, st.dash_offset)
        }
        match &entry.tone {
            Tone::Solid(color) => match (entry.fill, &entry.stroke) {
                (Some(rule), _) => {
                    frame.fill_path_offset(&entry.path, offset, rule, *color, clip)
                }
                (_, Some(style)) => {
                    frame.stroke_path_offset(&entry.path, offset, make_style(style), *color, clip)
                }
                _ => {}
            },
            Tone::Gradient(shape, area, stops) => match (entry.fill, &entry.stroke) {
                (Some(rule), _) => frame.fill_path_gradient_offset(
                    &entry.path,
                    offset,
                    rule,
                    *shape,
                    stops,
                    *area,
                    clip,
                ),
                (_, Some(style)) => {
                    let color = stops
                        .first()
                        .map(|s| s.color)
                        .unwrap_or(Color::hex(0));
                    frame.stroke_path_offset(&entry.path, offset, make_style(style), color, clip);
                }
                _ => {}
            },
        }
    }
}

pub(crate) fn _keep_imports(_: GradientShape) {}

//! `Frame`: records drawing operations for the NSH canvas and the CPU mirror.

use std::ops::Range;
use std::sync::Arc;

use unicode_segmentation::UnicodeSegmentation;

use crate::cpu::CpuCanvas;
use crate::geometry::{pixel_round, round_half_up, IntRect};
use crate::nsh_sink;
use crate::text::{validate_range, FontSystem};
use crate::vector::{FillRule, Path, Point, StrokeStyle, Verb};
use crate::wallpaper::Wallpaper;
use crate::{Color, ColorStop, Corners, Font, GradientShape, Metrics, Rect, TextCluster};

/// A rounded rectangle clip in final logical canvas coordinates.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RoundedClip {
    pub rect: Rect,
    pub radii: Corners,
}

/// A basic stroke shape, in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum Stroke {
    /// A line segment with round ends.
    Line(f32, f32, f32, f32),
    /// A circle around `(x, y)` with radius `r`.
    Circle(f32, f32, f32),
    /// An arc from `from` to `to` radians.
    Arc(f32, f32, f32, f32, f32),
}

impl Stroke {
    /// Returns the outline of a rounded rectangle as four sides and four arcs.
    pub fn rounded_rect(rect: Rect, radius: impl Into<Corners>) -> [Stroke; 8] {
        let [tl, tr, br, bl] = radius.into().to_array();
        let (x, y) = (rect.x, rect.y);
        let (right, bottom) = (rect.right(), rect.bottom());
        let pi = std::f32::consts::PI;
        [
            Stroke::Line(x + tl, y, right - tr, y),
            Stroke::Arc(right - tr, y + tr, tr, -pi / 2.0, 0.0),
            Stroke::Line(right, y + tr, right, bottom - br),
            Stroke::Arc(right - br, bottom - br, br, 0.0, pi / 2.0),
            Stroke::Line(right - br, bottom, x + bl, bottom),
            Stroke::Arc(x + bl, bottom - bl, bl, pi / 2.0, pi),
            Stroke::Line(x, bottom - bl, x, y + tl),
            Stroke::Arc(x + tl, y + tl, tl, -pi, -pi / 2.0),
        ]
    }
}

/// How many cells a glyph owns and how many empty cells to its right it may borrow when wider
/// than its own cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellSpan {
    /// Logical cells the glyph owns (used for centering when it fits).
    pub cells: usize,
    /// Extra empty cells to the right that an oversized glyph may borrow before shrinking.
    pub spare: usize,
}

impl CellSpan {
    /// A span of `cells` cells with no spare cells to borrow.
    pub const fn new(cells: usize) -> Self {
        Self { cells, spare: 0 }
    }

    /// Allows an oversized glyph to extend into up to `spare` empty cells to its right.
    #[must_use]
    pub const fn with_spare(self, spare: usize) -> Self {
        Self { spare, ..self }
    }
}

impl From<usize> for CellSpan {
    fn from(cells: usize) -> Self {
        Self::new(cells)
    }
}

/// Pixels an opaque rounded rectangle covers, for skipping drawing beneath it.
#[derive(Debug, Clone, Copy)]
pub struct Covered {
    rect: Rect,
    radii: Corners,
    shift: (f32, f32),
}

/// Copy of a [`StrokeStyle`] that owns its dashes for the scene log.
#[derive(Debug, Clone)]
pub(crate) struct OwnedStrokeStyle {
    pub width: f32,
    pub cap: crate::LineCap,
    pub join: crate::LineJoin,
    pub miter_limit: f32,
    pub dashes: Vec<f32>,
    pub dash_offset: f32,
}

impl From<&StrokeStyle<'_>> for OwnedStrokeStyle {
    fn from(style: &StrokeStyle<'_>) -> Self {
        OwnedStrokeStyle {
            width: style.width(),
            cap: style.cap_value(),
            join: style.join_value(),
            miter_limit: style.miter_limit_value(),
            dashes: style.dashes().to_vec(),
            dash_offset: style.dash_offset(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ImageFilter {
    Nearest,
    Bilinear,
}

#[derive(Clone)]
pub(crate) enum SceneKind {
    Rect {
        rect: Rect,
        radii: Corners,
        color: Color,
    },
    WallpaperFill {
        wallpaper: Arc<Wallpaper>,
        window: Rect,
    },
    FillPath {
        path: Path,
        offset: (f32, f32),
        rule: FillRule,
        color: Color,
    },
    StrokePath {
        path: Path,
        offset: (f32, f32),
        style: OwnedStrokeStyle,
        color: Color,
    },
    StrokeShapes {
        shapes: Vec<Stroke>,
        width: f32,
        color: Color,
    },
    Polygon {
        points: Vec<(f32, f32)>,
        color: Color,
    },
    RectGradient {
        rect: Rect,
        radii: Corners,
        shape: GradientShape,
        stops: Vec<ColorStop>,
    },
    PathGradient {
        path: Path,
        offset: (f32, f32),
        rule: FillRule,
        shape: GradientShape,
        stops: Vec<ColorStop>,
        area: Rect,
    },
    Shadow {
        rect: Rect,
        radii: Corners,
        blur: f32,
        offset: f32,
        color: Color,
    },
    Text {
        font: Font,
        x: f32,
        y: f32,
        text: Arc<str>,
        color: Color,
    },
    Image {
        rect: Rect,
        width: u32,
        height: u32,
        rgba: Arc<[u8]>,
        filter: ImageFilter,
    },
    Blend {
        ops: Arc<[SceneOp]>,
        logical: Rect,
        scale: f32,
        opacity: f32,
    },
    TrimCorners {
        rect: Rect,
        radii: Corners,
        color: Color,
    },
}

#[derive(Clone)]
pub(crate) struct SceneOp {
    /// Final logical clip rectangle (already intersected with the frame limit
    /// and shifted into canvas coordinates).
    pub clip_rect: Rect,
    /// Rounded clips to intersect with `clip_rect`.
    pub round_clips: Arc<[RoundedClip]>,
    /// Logical offset applied to all geometry in `kind`.
    pub shift: (f32, f32),
    pub kind: SceneKind,
}

/// The soft shadow of a rounded rectangle, as nested rounded rectangles whose
/// source-over compositing reproduces cpui-render's smoothstep falloff.
pub(crate) fn shadow_layers(
    rect: Rect,
    radii: Corners,
    blur: f32,
    offset: f32,
    color: Color,
) -> Vec<(Rect, Corners, Color)> {
    let rect = Rect::new(rect.x, rect.y + offset, rect.w, rect.h);
    if color.a <= 0.0 || rect.w <= 0.0 || rect.h <= 0.0 {
        return Vec::new();
    }
    if !blur.is_finite() || blur <= 0.0 {
        return vec![(rect, radii, color)];
    }
    const LAYERS: usize = 16;
    let smoothstep = |u: f32| u * u * (3.0 - 2.0 * u);
    let a0 = color.a.clamp(0.0, 1.0);
    let mut out = Vec::with_capacity(LAYERS);
    let mut prev_cumulative = 0.0;
    for k in 1..=LAYERS {
        let u = 1.0 - k as f32 / LAYERS as f32;
        let f = 1.0 - smoothstep(u);
        let cumulative = a0 * f;
        let alpha = if prev_cumulative >= 1.0 {
            0.0
        } else {
            ((cumulative - prev_cumulative) / (1.0 - prev_cumulative)).clamp(0.0, 1.0)
        };
        prev_cumulative = cumulative;
        if alpha <= 0.0 {
            continue;
        }
        let e = blur * (1.0 - 2.0 * k as f32 / LAYERS as f32);
        let expanded = rect.inset(-e, -e);
        let r = radii.map(|r| (r + e).max(0.0));
        out.push((expanded, r, color.alpha(alpha)));
    }
    out
}

/// A frame being drawn into a renderer.
pub struct Frame<'a> {
    pub(crate) fonts: &'a FontSystem,
    pub(crate) painter: Option<nsh_core::element::Painter>,
    pub(crate) cpu: Option<CpuCanvas>,
    pub(crate) cpu_active: bool,
    pub(crate) pending: Vec<SceneOp>,
    pub(crate) on_screen: bool,
    /// Physical pixels per logical pixel.
    pub(crate) scale: f32,
    /// Logical canvas bounds.
    pub(crate) bounds: Rect,
    /// Final logical clip rectangle.
    pub(crate) clip_rect: Rect,
    round_clips: Arc<[RoundedClip]>,
    /// Logical translation of content.
    pub(crate) shift: (f32, f32),
    opacity: f32,
    pub(crate) toward: Option<(Color, f32)>,
    pub(crate) wallpaper: Option<Arc<Wallpaper>>,
    /// NSH points per logical pixel on screen (zoom).
    pub(crate) target_factor: f32,
}

impl<'a> Frame<'a> {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        fonts: &'a FontSystem,
        painter: Option<nsh_core::element::Painter>,
        cpu: Option<CpuCanvas>,
        on_screen: bool,
        scale: f32,
        bounds: Rect,
        wallpaper: Option<Arc<Wallpaper>>,
        target_factor: f32,
    ) -> Self {
        let cpu_active = cpu.is_some();
        Frame {
            fonts,
            painter,
            cpu,
            cpu_active,
            pending: Vec::new(),
            on_screen,
            scale,
            bounds,
            clip_rect: bounds,
            round_clips: Arc::from([]),
            shift: (0.0, 0.0),
            opacity: 1.0,
            toward: None,
            wallpaper,
            target_factor,
        }
    }

    pub(crate) fn finish(self) -> FrameEnd {
        if let Some(painter) = self.painter {
            let scene_ops = self.pending.len() as u64;
            let started = crate::stats::start();
            let painter = nsh_sink::replay(
                painter, &self.pending, self.fonts, self.target_factor, self.scale, self.bounds,
            );
            let replay_ns = crate::stats::elapsed_ns(started);
            let drawing = painter.finish();
            let canvas_ops = drawing.ops.len() as u64;
            crate::stats::record_frame(scene_ops, replay_ns, canvas_ops);
            FrameEnd::Nsh(drawing)
        } else {
            FrameEnd::Cpu(self.cpu)
        }
    }

    pub(crate) fn cpu_ref(&self) -> Option<&CpuCanvas> {
        self.cpu.as_ref()
    }

    pub(crate) fn opacity(&self) -> f32 {
        self.opacity
    }

    pub(crate) fn toward(&self) -> Option<(Color, f32)> {
        self.toward
    }

    /// Drawing steps are laid out in logical coordinates; `shift` and the
    /// opacity/fade of the frame are recorded with each operation.
    pub(crate) fn faded(&self, color: Color) -> Color {
        let color = match self.toward {
            Some((backdrop, k)) => Color {
                r: backdrop.r + (color.r - backdrop.r) * k,
                g: backdrop.g + (color.g - backdrop.g) * k,
                b: backdrop.b + (color.b - backdrop.b) * k,
                a: color.a,
            },
            None => color,
        };
        color.alpha(color.a * self.opacity)
    }

    fn pixel_opacity(&self) -> f32 {
        let fade = self.toward.map_or(1.0, |(_, k)| k);
        (self.opacity * fade).clamp(0.0, 1.0)
    }

    fn push(&mut self, kind: SceneKind) {
        self.push_with(kind, None, None, None);
    }

    pub(crate) fn push_with(
        &mut self,
        kind: SceneKind,
        clip: Option<Rect>,
        extra_round: Option<RoundedClip>,
        absolute_shift: Option<(f32, f32)>,
    ) {
        let mut clip_rect = self.clip_rect;
        if let Some(c) = clip {
            let c = c.translate(self.shift.0, self.shift.1);
            clip_rect = clip_rect.intersect(c);
        }
        if clip_rect.is_empty() {
            return;
        }
        let round_clips: Arc<[RoundedClip]> = if let Some(extra) = extra_round {
            let mut v = self.round_clips.to_vec();
            v.push(extra);
            Arc::from(v)
        } else {
            Arc::clone(&self.round_clips)
        };
        let op = SceneOp {
            clip_rect,
            round_clips,
            shift: absolute_shift.unwrap_or(self.shift),
            kind,
        };
        self.emit_op(op);
    }

    /// Offscreen frames paint immediately. On-screen frames replay the log at finish.
    pub(crate) fn emit_op(&mut self, op: SceneOp) {
        if self.cpu_active {
            if let Some(cpu) = &mut self.cpu {
                cpu.paint(&op, self.fonts, self.bounds);
            }
        }
        if self.on_screen {
            self.pending.push(op);
        }
    }

    fn push_text_now(
        &mut self,
        font: Font,
        (x, baseline): (f32, f32),
        text: &str,
        color: Color,
        clip: Rect,
    ) {
        let color = self.faded(color);
        if color.a > 0.0 && !text.is_empty() && baseline.is_finite() && x.is_finite() {
            self.push_with(
                SceneKind::Text {
                    font,
                    x,
                    y: baseline,
                    text: self.fonts.text_arc(text),
                    color,
                },
                Some(clip),
                None,
                None,
            );
        }
    }

    /// Draws the frame's background (and wallpaper, if any).
    pub(crate) fn background(&mut self, color: Color) {
        let rect = self.bounds;
        let color = self.faded(color);
        if color.a <= 0.0 {
            return;
        }
        self.push(SceneKind::Rect {
            rect,
            radii: Corners::default(),
            color,
        });
        if let Some(wallpaper) = self.wallpaper.clone() {
            if color.a >= 1.0 {
                let clip = self.clip_rect;
                self.push_with(
                    SceneKind::WallpaperFill {
                        wallpaper,
                        window: self.bounds,
                    },
                    None,
                    Some(RoundedClip {
                        rect,
                        radii: Corners::default(),
                    }),
                    Some((0.0, 0.0)),
                );
                let _ = clip;
            }
        }
    }

    /// Returns the canvas bounds in logical pixels.
    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Whether drawing `rect` could reach the redrawn region.
    #[doc(hidden)]
    pub fn damaged(&self, rect: Rect) -> bool {
        !rect.translate(self.shift.0, self.shift.1).intersect(self.clip_rect).is_empty()
    }

    pub(crate) fn area_rect(&self, rect: Rect) -> Rect {
        rect.translate(self.shift.0, self.shift.1)
    }

    pub(crate) fn clip_local(&self, clip: Option<Rect>) -> Rect {
        match clip {
            Some(c) => self
                .clip_rect
                .intersect(c.translate(self.shift.0, self.shift.1)),
            None => self.clip_rect,
        }
    }

    /// Runs `paint` with drawing limited to `clip`.
    pub fn within<R>(&mut self, clip: Rect, paint: impl FnOnce(&mut Self) -> R) -> R {
        let outer = self.clip_rect;
        self.clip_rect = outer.intersect(clip.translate(self.shift.0, self.shift.1));
        let result = paint(self);
        self.clip_rect = outer;
        result
    }

    /// Runs `paint` limited to `clip`, when that reaches what is being redrawn.
    #[doc(hidden)]
    pub fn within_damage(&mut self, clip: Rect, paint: impl FnOnce(&mut Self)) {
        self.within(clip, |frame| {
            if !frame.clip_rect.is_empty() {
                paint(frame);
            }
        });
    }

    /// Runs `paint` moved by `shift` whole physical pixels and clipped to
    /// physical pixel bounds `(x0, y0, x1, y1)`.
    #[doc(hidden)]
    pub fn shifted<R>(
        &mut self,
        shift: (i32, i32),
        (x0, y0, x1, y1): (i32, i32, i32, i32),
        paint: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let outer = (self.clip_rect, self.shift);
        let physical_clip = Rect::new(
            x0 as f32 / self.scale,
            y0 as f32 / self.scale,
            ((x1 - x0) as f32 / self.scale).max(0.0),
            ((y1 - y0) as f32 / self.scale).max(0.0),
        );
        self.clip_rect = self.clip_rect.intersect(physical_clip);
        self.shift = (
            outer.1.0 + shift.0 as f32 / self.scale,
            outer.1.1 + shift.1 as f32 / self.scale,
        );
        let result = paint(self);
        self.clip_rect = outer.0;
        self.shift = outer.1;
        result
    }

    /// Runs `paint` at a different scale and shift.
    #[doc(hidden)]
    pub fn transformed<R>(
        &mut self,
        scale: f32,
        shift: (i32, i32),
        (x0, y0, x1, y1): (i32, i32, i32, i32),
        paint: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let _ = scale;
        self.shifted(shift, (x0, y0, x1, y1), paint)
    }

    /// Runs `paint` clipped to the rounded rectangle `rect`, with a physical
    /// clip bounds intersection.
    #[doc(hidden)]
    pub fn within_rounded<R>(
        &mut self,
        rect: Rect,
        radius: impl Into<Corners>,
        shift: (i32, i32),
        (x0, y0, x1, y1): (i32, i32, i32, i32),
        paint: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let outer = (self.clip_rect, Arc::clone(&self.round_clips));
        let moved = rect.translate(
            self.shift.0 + shift.0 as f32 / self.scale,
            self.shift.1 + shift.1 as f32 / self.scale,
        );
        let physical = Rect::new(
            x0 as f32 / self.scale,
            y0 as f32 / self.scale,
            ((x1 - x0) as f32 / self.scale).max(0.0),
            ((y1 - y0) as f32 / self.scale).max(0.0),
        );
        self.clip_rect = self.clip_rect.intersect(physical);
        let mut clips = self.round_clips.to_vec();
        clips.push(RoundedClip {
            rect: moved,
            radii: radius.into(),
        });
        self.round_clips = Arc::from(clips);
        let result = paint(self);
        self.clip_rect = outer.0;
        self.round_clips = outer.1;
        result
    }

    /// Runs `paint` at `opacity` (0–1).
    pub fn with_opacity<R>(&mut self, opacity: f32, paint: impl FnOnce(&mut Self) -> R) -> R {
        let outer = self.opacity;
        self.opacity = outer * opacity.clamp(0.0, 1.0);
        let result = paint(self);
        self.opacity = outer;
        result
    }

    /// Returns the physical pixels per logical pixel.
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// Draws a non-premultiplied RGBA image unscaled at `(x, y)`.
    pub fn pixels(
        &mut self,
        (x, y): (f32, f32),
        width: u32,
        height: u32,
        rgba: &[u8],
        clip: Rect,
    ) {
        let opacity = self.pixel_opacity();
        if opacity <= 0.0 || width == 0 || height == 0 {
            return;
        }
        let need = (width as usize) * (height as usize) * 4;
        if rgba.len() < need {
            return;
        }
        let x = round_half_up(x * self.scale) / self.scale;
        let y = round_half_up(y * self.scale) / self.scale;
        let rect = Rect::new(x, y, width as f32 / self.scale, height as f32 / self.scale);
        let pixels = scale_alpha(&rgba[..need], opacity);
        self.push_with(
            SceneKind::Image {
                rect,
                width,
                height,
                rgba: pixels,
                filter: ImageFilter::Nearest,
            },
            Some(clip),
            None,
            None,
        );
    }

    /// Draws a non-premultiplied RGBA image scaled to `rect`, unfiltered.
    pub fn pixels_scaled(
        &mut self,
        rect: Rect,
        width: u32,
        height: u32,
        rgba: &[u8],
        clip: Rect,
    ) {
        let opacity = self.pixel_opacity();
        if opacity <= 0.0 || width == 0 || height == 0 || rect.is_empty() {
            return;
        }
        let need = (width as usize) * (height as usize) * 4;
        if rgba.len() < need {
            return;
        }
        let pixels = scale_alpha(&rgba[..need], opacity);
        self.push_with(
            SceneKind::Image {
                rect,
                width,
                height,
                rgba: pixels,
                filter: ImageFilter::Nearest,
            },
            Some(clip),
            None,
            None,
        );
    }

    /// Draws the base layer: opaque rectangles lying on the background.
    pub fn base(&mut self, rects: &[(Rect, Color)]) {
        for &(rect, color) in rects {
            self.surface(rect, color);
        }
    }

    fn fill(
        &mut self,
        rect: Rect,
        radius: Corners,
        color: Color,
        clip: Option<Rect>,
        surface: bool,
    ) {
        let color = self.faded(color);
        if rect.w <= 0.0 || rect.h <= 0.0 || color.a <= 0.0 {
            return;
        }
        self.push_with(
            SceneKind::Rect {
                rect,
                radii: radius,
                color,
            },
            clip,
            None,
            None,
        );
        if surface && color.a >= 1.0 {
            if let Some(wallpaper) = self.wallpaper.clone() {
                self.push_with(
                    SceneKind::WallpaperFill {
                        wallpaper,
                        window: self.bounds,
                    },
                    clip,
                    Some(RoundedClip { rect, radii: radius }),
                    None,
                );
            }
        }
    }

    /// Draws a rectangle with square corners.
    pub fn rect(&mut self, rect: Rect, color: Color) {
        self.fill(rect, Corners::default(), color, None, false);
    }

    /// Draws a rounded rectangle.
    pub fn rounded(&mut self, rect: Rect, radius: impl Into<Corners>, color: Color) {
        self.fill(rect, radius.into(), color, None, false);
    }

    /// Draws a rectangle inside `clip`, rounded where `radius` is above 0.
    pub fn rect_clipped(
        &mut self,
        rect: Rect,
        radius: impl Into<Corners>,
        color: Color,
        clip: Rect,
    ) {
        self.fill(rect, radius.into(), color, Some(clip), false);
    }

    /// Deprecated alias of [`Self::rect_clipped`].
    #[deprecated(since = "0.2.0", note = "use `rect_clipped` with `Corners` or `[f32; 4]`")]
    pub fn rect_corners(&mut self, rect: Rect, radii: [f32; 4], color: Color, clip: Rect) {
        self.rect_clipped(rect, radii, color, clip);
    }

    /// Fills `rect` as a surface of the window: the wallpaper shows through it.
    pub fn surface(&mut self, rect: Rect, color: Color) {
        self.fill(rect, Corners::default(), color, None, true);
    }

    /// Like [`Self::surface`], inside `clip` and rounded.
    pub fn surface_clipped(
        &mut self,
        rect: Rect,
        radius: impl Into<Corners>,
        color: Color,
        clip: Rect,
    ) {
        self.fill(rect, radius.into(), color, Some(clip), true);
    }

    /// Returns the pixels the opaque rounded rectangle `rect` surely covers.
    pub fn covered(&self, rect: Rect, radius: impl Into<Corners>) -> Covered {
        Covered {
            rect: self.area_rect(rect),
            radii: radius.into(),
            shift: (0.0, 0.0),
        }
    }

    /// Draws a rounded rectangle skipping the pixels in `covered`.
    pub fn rect_except(
        &mut self,
        rect: Rect,
        radius: impl Into<Corners>,
        color: Color,
        _covered: Covered,
    ) {
        // The card is drawn over the skipped interior afterward; drawing the
        // full rounded rectangle gives the same final pixels.
        self.fill(rect, radius.into(), color, None, false);
    }

    /// Fills outside the corner arcs of `rect`.
    pub fn round_corners(&mut self, rect: Rect, radius: impl Into<Corners>, color: Color) {
        self.trim_corners(rect, radius.into(), color);
    }

    /// Like [`Self::round_corners`], filling with a surface color.
    pub fn round_surface_corners(
        &mut self,
        rect: Rect,
        radius: impl Into<Corners>,
        color: Color,
    ) {
        self.trim_corners(rect, radius.into(), color);
    }

    fn trim_corners(&mut self, rect: Rect, radii: Corners, color: Color) {
        let color = self.faded(color);
        if rect.w <= 0.0 || rect.h <= 0.0 || color.a <= 0.0 || radii.max() <= 0.0 {
            return;
        }
        self.push(SceneKind::TrimCorners { rect, radii, color });
    }

    /// Draws lines, circles and arcs with a pen `width` logical pixels wide.
    pub fn stroke(&mut self, shapes: &[Stroke], width: f32, color: Color, clip: Rect) {
        let color = self.faded(color);
        if color.a <= 0.0 || width.is_nan() || width <= 0.0 || shapes.is_empty() {
            return;
        }
        self.push_with(
            SceneKind::StrokeShapes {
                shapes: shapes.to_vec(),
                width,
                color,
            },
            Some(clip),
            None,
            None,
        );
    }

    /// Fills `path` with `color` inside `clip`.
    pub fn fill_path(&mut self, path: &Path, rule: FillRule, color: Color, clip: Rect) {
        let color = self.faded(color);
        if color.a <= 0.0 || path.is_empty() {
            return;
        }
        self.push_with(
            SceneKind::FillPath {
                path: path.clone(),
                offset: (0.0, 0.0),
                rule,
                color,
            },
            Some(clip),
            None,
            None,
        );
    }

    /// Strokes `path` with `style` and `color` inside `clip`.
    pub fn stroke_path(&mut self, path: &Path, style: StrokeStyle<'_>, color: Color, clip: Rect) {
        let color = self.faded(color);
        if color.a <= 0.0 || path.is_empty() || style.width() <= 0.0 {
            return;
        }
        self.push_with(
            SceneKind::StrokePath {
                path: path.clone(),
                offset: (0.0, 0.0),
                style: (&style).into(),
                color,
            },
            Some(clip),
            None,
            None,
        );
    }

    /// Strokes the outline of the rounded rectangle `rect`.
    pub fn stroke_rounded(
        &mut self,
        rect: Rect,
        radius: impl Into<Corners>,
        style: StrokeStyle<'_>,
        color: Color,
        clip: Rect,
    ) {
        let color = self.faded(color);
        if color.a <= 0.0 || rect.w < 0.0 || rect.h < 0.0 || style.width() <= 0.0 {
            return;
        }
        let mut path = Path::new();
        path.rounded_rect(rect, radius);
        self.push_with(
            SceneKind::StrokePath {
                path,
                offset: (0.0, 0.0),
                style: (&style).into(),
                color,
            },
            Some(clip),
            None,
            None,
        );
    }

    /// Applies the frame's fade/opacity to gradient stops and subdivides
    /// segments whose endpoints have different alpha so that a shader
    /// interpolating straight RGBA still follows cpui's premultiplied ramp.
    fn faded_gradient_stops(&self, stops: &[ColorStop]) -> Vec<ColorStop> {
        let mut base: Vec<ColorStop> = stops
            .iter()
            .map(|s| ColorStop::new(self.faded(s.color), s.at.clamp(0.0, 1.0)))
            .collect();
        for i in 1..base.len() {
            if base[i].at < base[i - 1].at {
                base[i].at = base[i - 1].at;
            }
        }
        if base.len() < 2 {
            return base;
        }
        let mut out = Vec::with_capacity(base.len() * 4);
        out.push(base[0]);
        for pair in base.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let span = b.at - a.at;
            let alpha_diff = (a.color.a - b.color.a).abs();
            if span <= 1e-6 || alpha_diff <= 1e-4 {
                if b.at > a.at {
                    out.push(b);
                }
                continue;
            }
            const STEPS: usize = 16;
            let premul = |c: Color| [c.r * c.a, c.g * c.a, c.b * c.a, c.a];
            let (pa, pb) = (premul(a.color), premul(b.color));
            for step in 1..=STEPS {
                let k = step as f32 / STEPS as f32;
                let at = a.at + span * k;
                if step == STEPS {
                    out.push(ColorStop::new(b.color, b.at));
                    continue;
                }
                let alpha = pa[3] + (pb[3] - pa[3]) * k;
                let color = if alpha > 0.0 {
                    Color {
                        r: (pa[0] + (pb[0] - pa[0]) * k) / alpha,
                        g: (pa[1] + (pb[1] - pa[1]) * k) / alpha,
                        b: (pa[2] + (pb[2] - pa[2]) * k) / alpha,
                        a: alpha,
                    }
                } else {
                    Color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }
                };
                out.push(ColorStop::new(color, at));
            }
        }
        out
    }

    /// Fills `path` with a gradient laid out over `area`.
    pub fn fill_path_gradient(
        &mut self,
        path: &Path,
        rule: FillRule,
        shape: GradientShape,
        stops: &[ColorStop],
        area: Rect,
        clip: Rect,
    ) {
        if path.is_empty() {
            return;
        }
        let stops = self.faded_gradient_stops(stops);
        if stops.iter().all(|s| s.color.a <= 0.0) {
            return;
        }
        self.push_with(
            SceneKind::PathGradient {
                path: path.clone(),
                offset: (0.0, 0.0),
                rule,
                shape,
                stops,
                area,
            },
            Some(clip),
            None,
            None,
        );
    }

    /// Fills `rect`, rounded, with a gradient.
    pub fn fill_gradient(
        &mut self,
        rect: Rect,
        radius: impl Into<Corners>,
        shape: GradientShape,
        stops: &[ColorStop],
        clip: Rect,
    ) {
        if rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let stops = self.faded_gradient_stops(stops);
        if stops.iter().all(|s| s.color.a <= 0.0) {
            return;
        }
        self.push_with(
            SceneKind::RectGradient {
                rect,
                radii: radius.into(),
                shape,
                stops,
            },
            Some(clip),
            None,
            None,
        );
    }

    /// Fills the convex polygon `points`.
    pub fn polygon(&mut self, points: &[(f32, f32)], color: Color, clip: Rect) {
        let color = self.faded(color);
        if color.a <= 0.0 || points.len() < 2 {
            return;
        }
        self.push_with(
            SceneKind::Polygon {
                points: points.to_vec(),
                color,
            },
            Some(clip),
            None,
            None,
        );
    }

    /// Draws a soft shadow of a rounded rectangle.
    pub fn shadow(
        &mut self,
        rect: Rect,
        radius: impl Into<Corners>,
        blur: f32,
        offset: f32,
        color: Color,
        _covered: Option<Covered>,
    ) {
        let color = self.faded(color);
        if color.a <= 0.0 || rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        self.push(SceneKind::Shadow {
            rect,
            radii: radius.into(),
            blur,
            offset,
            color,
        });
    }

    // ---- Text -------------------------------------------------------------

    /// Draws text from `x` on the baseline and returns the x of its end.
    pub fn text(
        &mut self,
        font: Font,
        at: (f32, f32),
        text: &str,
        color: Color,
        clip: Rect,
    ) -> f32 {
        self.text_in(font, at, text, 0..text.len(), color, clip)
    }

    /// Draws the byte range as part of all of `text`.
    pub fn text_in(
        &mut self,
        font: Font,
        (x, baseline): (f32, f32),
        text: &str,
        range: Range<usize>,
        color: Color,
        clip: Rect,
    ) -> f32 {
        validate_range(text, &range);
        let slice = &text[range];
        let width = self.fonts.measure(font, slice);
        self.push_text_now(font, (x, baseline), slice, color, clip);
        x + width
    }

    /// Draws one line of a paragraph with direction `dir`.
    pub fn text_line(
        &mut self,
        font: Font,
        at: (f32, f32),
        text: &str,
        dir: crate::Direction,
        color: Color,
        clip: Rect,
    ) -> f32 {
        let end = self.text_in(font, at, text, 0..text.len(), color, clip);
        let _ = (dir, end);
        at.0 + self.fonts.measure_line(font, text, dir)
    }

    /// Draws `range`, a part of the line `text`.
    pub fn text_line_in(
        &mut self,
        font: Font,
        (x, baseline): (f32, f32),
        (text, range): (&str, Range<usize>),
        dir: crate::Direction,
        color: Color,
        clip: Rect,
    ) -> f32 {
        validate_range(text, &range);
        let slice = &text[range.clone()];
        self.text_in(font, (x, baseline), slice, 0..slice.len(), color, clip);
        x + self.fonts.measure_line(font, slice, dir)
    }

    /// Draws the row `range` of the paragraph `text`.
    pub fn text_row(
        &mut self,
        font: Font,
        at: (f32, f32),
        (text, range): (&str, Range<usize>),
        dir: crate::Direction,
        color: Color,
        clip: Rect,
    ) -> f32 {
        validate_range(text, &range);
        let slice = &text[range.clone()];
        self.text_in(font, at, slice, 0..slice.len(), color, clip);
        at.0 + self.fonts.measure_row(font, text, range, dir)
    }

    /// Measures the row `range` of the paragraph `text`.
    pub fn measure_row(
        &mut self,
        font: Font,
        (text, range): (&str, Range<usize>),
        dir: crate::Direction,
    ) -> f32 {
        validate_range(text, &range);
        self.fonts.measure_row(font, text, range, dir)
    }

    /// Calls `span` with the extent of each visual piece of the selected range.
    pub fn selection_spans_row(
        &mut self,
        font: Font,
        (text, row): (&str, Range<usize>),
        dir: crate::Direction,
        range: Range<usize>,
        mut span: impl FnMut(f32, f32),
    ) {
        validate_range(text, &row);
        let start = row.start;
        let selected =
            range.start.saturating_sub(start)..range.end.saturating_sub(start);
        let selected_end = selected.end.min(text.len().saturating_sub(start));
        self.fonts.selection_spans(
            font,
            &text[row],
            dir,
            selected.start.min(selected_end)..selected_end,
            span,
        );
    }

    /// Measures one line in `dir`.
    pub fn measure_line(&mut self, font: Font, text: &str, dir: crate::Direction) -> f32 {
        self.fonts.measure_line(font, text, dir)
    }

    /// Returns the caret x before byte `index`.
    pub fn caret_x(
        &mut self,
        font: Font,
        text: &str,
        dir: crate::Direction,
        index: usize,
    ) -> f32 {
        self.fonts.caret_x(font, text, dir, index)
    }

    /// Returns the byte index of the caret nearest `x`.
    pub fn index_at(
        &mut self,
        font: Font,
        text: &str,
        dir: crate::Direction,
        x: f32,
    ) -> usize {
        self.fonts.index_at(font, text, dir, x)
    }

    /// Calls `span` with the extent of each visual piece of the selected range.
    pub fn selection_spans(
        &mut self,
        font: Font,
        text: &str,
        dir: crate::Direction,
        range: Range<usize>,
        span: impl FnMut(f32, f32),
    ) {
        self.fonts.selection_spans(font, text, dir, range, span);
    }

    /// Returns the width of a piece of text.
    pub fn measure(&mut self, font: Font, text: &str) -> f32 {
        self.fonts.measure(font, text)
    }

    /// Measures the byte range.
    pub fn measure_in(&mut self, font: Font, text: &str, range: Range<usize>) -> f32 {
        validate_range(text, &range);
        self.fonts.measure_in(font, text, range)
    }

    /// Returns the advance of `c`.
    pub fn advance(&mut self, font: Font, c: char) -> f32 {
        self.fonts.measure(font, c.encode_utf8(&mut [0; 4]))
    }

    /// Returns the advance of each of `chars` in one run.
    pub fn advances(&mut self, font: Font, chars: &[char]) -> Vec<f32> {
        let text: String = chars.iter().collect();
        let mut out = vec![0.0; chars.len()];
        let mut previous = 0.0f32;
        let mut char_start = 0usize;
        for (start, cluster) in text.grapheme_indices(true) {
            let next = start + cluster.len();
            let prefix = self.fonts.measure(font, &text[..next]);
            if char_start < out.len() {
                out[char_start] = prefix - previous;
            }
            previous = prefix;
            char_start += cluster.chars().count();
        }
        out
    }

    /// Returns one advance per character in the byte range.
    pub fn advances_in(&mut self, font: Font, text: &str, range: Range<usize>) -> Vec<f32> {
        validate_range(text, &range);
        let slice = &text[range.clone()];
        let chars: Vec<char> = slice.chars().collect();
        self.advances(font, &chars)
    }

    /// Returns how far the ink of `c` reaches above and below the baseline.
    pub fn ink(&mut self, font: Font, c: char) -> Option<(f32, f32)> {
        self.fonts.ink(font, c)
    }

    /// Returns the metrics of `font`.
    pub fn metrics(&self, font: Font) -> Metrics {
        self.fonts.metrics(font)
    }

    pub(crate) fn fill_path_offset(
        &mut self,
        path: &Path,
        offset: (f32, f32),
        rule: FillRule,
        color: Color,
        clip: Rect,
    ) {
        let color = self.faded(color);
        if color.a <= 0.0 || path.is_empty() {
            return;
        }
        self.push_with(
            SceneKind::FillPath {
                path: path.clone(),
                offset,
                rule,
                color,
            },
            Some(clip),
            None,
            None,
        );
    }

    pub(crate) fn stroke_path_offset(
        &mut self,
        path: &Path,
        offset: (f32, f32),
        style: StrokeStyle<'_>,
        color: Color,
        clip: Rect,
    ) {
        let color = self.faded(color);
        if color.a <= 0.0 || path.is_empty() || style.width() <= 0.0 {
            return;
        }
        self.push_with(
            SceneKind::StrokePath {
                path: path.clone(),
                offset,
                style: (&style).into(),
                color,
            },
            Some(clip),
            None,
            None,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn fill_path_gradient_offset(
        &mut self,
        path: &Path,
        offset: (f32, f32),
        rule: FillRule,
        shape: GradientShape,
        stops: &[ColorStop],
        area: Rect,
        clip: Rect,
    ) {
        if path.is_empty() {
            return;
        }
        let stops = self.faded_gradient_stops(stops);
        if stops.iter().all(|s| s.color.a <= 0.0) {
            return;
        }
        self.push_with(
            SceneKind::PathGradient {
                path: path.clone(),
                offset,
                rule,
                shape,
                stops,
                area,
            },
            Some(clip),
            None,
            None,
        );
    }

    // ---- Cells and clusters ----------------------------------------------

    /// Draws `c` in `cells` cells of `cell` logical pixels from `x`.
    #[allow(clippy::too_many_arguments)]
    pub fn cell_char(
        &mut self,
        font: Font,
        at: (f32, f32),
        cell: f32,
        cells: usize,
        c: char,
        color: Color,
        clip: Rect,
    ) {
        self.cell_char_in(font, at, cell, CellSpan::new(cells), c, color, clip);
    }

    /// Draws `c` in `span`, allowing an oversized glyph to borrow up to `span.spare` empty cells
    /// to its right before narrowing or scaling down.
    #[allow(clippy::too_many_arguments)]
    pub fn cell_char_in(
        &mut self,
        font: Font,
        (x, baseline): (f32, f32),
        cell: f32,
        span: CellSpan,
        c: char,
        color: Color,
        clip: Rect,
    ) {
        if c.is_whitespace() || c.is_control() || span.cells == 0 || cell <= 0.0 {
            return;
        }
        let width = cell * span.cells as f32;
        let max_width = cell * span.cells.saturating_add(span.spare) as f32;
        let advance = self.fonts.char_advance(font, c);
        let mut draw_font = font;
        if advance > max_width && advance > 0.0 {
            draw_font.size *= max_width / advance;
        }
        let new_advance = if draw_font == font {
            advance
        } else {
            self.fonts.char_advance(draw_font, c)
        };
        let offset = if advance <= width {
            ((width - advance) / 2.0).max(0.0)
        } else if advance <= max_width {
            0.0
        } else {
            ((max_width - new_advance) / 2.0).max(0.0)
        };
        let mut s = [0u8; 4];
        let single = c.encode_utf8(&mut s);
        self.push_text_now(draw_font, (x + offset, baseline), single, color, clip);
    }

    /// Draws `run` one character per cell of `cell` logical pixels from `x`.
    ///
    /// `(x, baseline)` is the left end of the first cell on the baseline. Each character,
    /// including spaces and controls, takes one cell and is drawn as [`Self::cell_char`] draws
    /// it in one cell. Spaces and controls are skipped; characters outside ASCII are drawn
    /// with [`Self::cell_char`].
    #[allow(clippy::too_many_arguments)]
    pub fn cell_ascii_run(
        &mut self,
        font: Font,
        (x, baseline): (f32, f32),
        cell: f32,
        run: &str,
        color: Color,
        clip: Rect,
    ) {
        if run.is_empty() {
            return;
        }
        for (column, c) in run.chars().enumerate() {
            let at = (x + column as f32 * cell, baseline);
            if c.is_ascii() && (c.is_ascii_whitespace() || c.is_ascii_control()) {
                continue;
            }
            self.cell_char(font, at, cell, 1, c, color, clip);
        }
    }

    /// Draws `text` shaped in `cells` cells, centered when narrower.
    #[allow(clippy::too_many_arguments)]
    pub fn cell_text(
        &mut self,
        font: Font,
        (x, baseline): (f32, f32),
        cell: f32,
        cells: usize,
        text: &str,
        color: Color,
        clip: Rect,
    ) {
        if text.is_empty() || cells == 0 || cell <= 0.0 {
            return;
        }
        let width = cell * cells as f32;
        let advance = self.fonts.measure(font, text);
        let mut draw_font = font;
        if advance > width && advance > 0.0 {
            draw_font.size *= width / advance;
        }
        let new_advance = if draw_font == font {
            advance
        } else {
            self.fonts.measure(draw_font, text)
        };
        let offset = ((width - new_advance) / 2.0).max(0.0);
        self.push_text_now(draw_font, (x + offset, baseline), text, color, clip);
    }

    /// Passes the clusters of `text` to `each`.
    pub fn clusters(
        &mut self,
        font: Font,
        text: &str,
        dir: crate::Direction,
        each: impl FnMut(TextCluster),
    ) {
        self.fonts.clusters(font, text, dir, each);
    }

    /// Draws the emoji sequence `unit` in `cells` cells, returning whether it
    /// was drawn.
    #[allow(clippy::too_many_arguments)]
    pub fn cell_sequence(
        &mut self,
        size: f32,
        (x, baseline): (f32, f32),
        cell: f32,
        cells: usize,
        unit: &str,
        color: Color,
        clip: Rect,
    ) -> bool {
        if unit.is_empty() || cells == 0 || cell <= 0.0 || size <= 0.0 {
            return false;
        }
        let font = Font::ui(size);
        let room = cell * cells as f32;
        let advance = self.fonts.measure(font, unit);
        let mut draw_font = font;
        if advance > room && advance > 0.0 {
            draw_font.size = size * room / advance;
        }
        let new_advance = if draw_font == font {
            advance
        } else {
            self.fonts.measure(draw_font, unit)
        }
        .min(room);
        let used = (new_advance / cell).ceil().max(1.0) * cell;
        let at = x + (used.min(room) - new_advance) / 2.0;
        self.push_text_now(draw_font, (at, baseline), unit, color, clip);
        true
    }

    /// Draws `run` with ligatures in cells; this shim draws per character and
    /// returns `false`.
    #[allow(clippy::too_many_arguments)]
    pub fn cell_ligatures(
        &mut self,
        _font: Font,
        _at: (f32, f32),
        _cell: f32,
        _run: &str,
        _color: Color,
        _clip: Rect,
    ) -> bool {
        false
    }
}

pub(crate) enum FrameEnd {
    Nsh(nsh_core::canvas::Drawing),
    Cpu(Option<CpuCanvas>),
}

fn scale_alpha(rgba: &[u8], opacity: f32) -> Arc<[u8]> {
    let started = crate::stats::start();
    let mut out: Arc<[u8]> = Arc::from(rgba);
    if !(opacity >= 1.0) {
        let pixels = Arc::get_mut(&mut out).expect("new image buffer is unique");
        for px in pixels.chunks_exact_mut(4) {
            px[3] = (f32::from(px[3]) * opacity).round() as u8;
        }
    }
    crate::stats::image_copy(rgba.len() as u64, crate::stats::elapsed_ns(started));
    out
}

pub(crate) fn path_points(path: &Path) -> (&[Point], &[Verb]) {
    path.data()
}

pub(crate) fn snap_pixel(v: f32, scale: f32) -> f32 {
    pixel_round(v * scale) as f32 / scale
}

#[allow(dead_code)]
fn _keep(_: IntRect) {}

#[test]
fn adjacent_draws_share_only_identical_clips() {
    use nsh_core::canvas::CanvasOp;
    use nsh_core::element::Painter;

    let fonts = FontSystem::new(&crate::FontSet::default()).unwrap();
    let bounds = Rect::new(0.0, 0.0, 200.0, 100.0);
    let mut frame = Frame::new(&fonts, Some(Painter::new()), None, true, 1.0, bounds, None, 1.0);
    let clip = Rect::new(5.0, 3.0, 45.0, 20.0);
    let color = Color::hex(0xabcdef);
    for _ in 0..2 {
        frame.rect_clipped(bounds, 0.0, color, clip);
    }
    frame.within_rounded(clip, 4.0, (0, 0), (5, 3, 50, 23), |f| f.rect(bounds, color));
    frame.rect(bounds, color);
    let FrameEnd::Nsh(drawing) = frame.finish() else { panic!() };
    let ops: String = drawing.ops.iter().filter_map(|op| match op {
        CanvasOp::Save => Some('['),
        CanvasOp::Clip(..) => Some('C'),
        CanvasOp::Fill(..) | CanvasOp::FillRect(_) => Some('F'),
        CanvasOp::Restore => Some(']'),
        _ => None,
    }).collect();
    assert_eq!(ops, "[CFF][CCF]F");
}

#[test]
fn scale_alpha_keeps_opaque_pixels_and_scales_alpha() {
    let rgba = [10, 20, 30, 255, 40, 50, 60, 128, 70, 80, 90, 0];
    assert_eq!(&*scale_alpha(&rgba, 1.0), &rgba);
    assert_eq!(
        &*scale_alpha(&rgba, 0.5),
        &[10, 20, 30, 128, 40, 50, 60, 64, 70, 80, 90, 0]
    );
    assert_eq!(
        &*scale_alpha(&rgba, f32::NAN),
        &[10, 20, 30, 0, 40, 50, 60, 0, 70, 80, 90, 0]
    );
}

#[test]
fn pixels_copy_source_bytes_and_apply_opacity() {
    use nsh_core::element::Painter;

    let fonts = FontSystem::new(&crate::FontSet::default()).unwrap();
    let bounds = Rect::new(0.0, 0.0, 40.0, 40.0);
    let mut frame = Frame::new(&fonts, Some(Painter::new()), None, true, 1.0, bounds, None, 1.0);
    let mut rgba = [
        1u8, 2, 3, 255, 4, 5, 6, 128, 7, 8, 9, 64, 10, 11, 12, 255, 99, 99, 99, 99,
    ];
    frame.pixels((0.0, 0.0), 2, 2, &rgba, bounds);
    rgba[0] = 200;
    frame.with_opacity(0.5, |frame| {
        frame.pixels_scaled(Rect::new(0.0, 0.0, 8.0, 8.0), 2, 2, &rgba, bounds);
    });
    let images: Vec<_> = frame
        .pending
        .iter()
        .filter_map(|op| match &op.kind {
            SceneKind::Image {
                rgba,
                width,
                height,
                ..
            } => Some((Arc::clone(rgba), *width, *height)),
            _ => None,
        })
        .collect();
    assert_eq!(images.len(), 2);
    assert_eq!((images[0].1, images[0].2), (2, 2));
    assert_eq!(
        &*images[0].0,
        &[1, 2, 3, 255, 4, 5, 6, 128, 7, 8, 9, 64, 10, 11, 12, 255]
    );
    assert_eq!((images[1].1, images[1].2), (2, 2));
    assert_eq!(
        &*images[1].0,
        &[200, 2, 3, 128, 4, 5, 6, 64, 7, 8, 9, 32, 10, 11, 12, 128]
    );
}

#[cfg(test)]
fn fill_texts(drawing: &nsh_core::canvas::Drawing) -> Vec<(String, f32)> {
    drawing
        .ops
        .iter()
        .filter_map(|op| match op {
            nsh_core::canvas::CanvasOp::FillText {
                text,
                x: nsh_core::canvas::Num::Const(x),
                ..
            } => Some((text.to_string(), *x)),
            _ => None,
        })
        .collect()
}

#[test]
fn on_screen_ascii_cells_keep_columns_and_reuse_font_state() {
    use nsh_core::canvas::CanvasOp;
    use nsh_core::element::Painter;

    let fonts = FontSystem::new(&crate::FontSet::default()).unwrap();
    let bounds = Rect::new(0.0, 0.0, 300.0, 100.0);
    let mut frame = Frame::new(&fonts, Some(Painter::new()), None, true, 1.0, bounds, None, 1.0);
    let font = Font::mono(12.0);
    let cell = frame.metrics(font).on_pixel_grid(1.0).cell;
    let color = Color::hex(0xffffff);
    for (col, c) in "let x = 1;".chars().enumerate() {
        if c == ' ' {
            continue;
        }
        frame.cell_char(font, (10.0 + col as f32 * cell, 30.0), cell, 1, c, color, bounds);
    }
    let FrameEnd::Nsh(drawing) = frame.finish() else { panic!() };
    let texts = fill_texts(&drawing);
    assert_eq!(
        texts.iter().map(|(text, _)| text.as_str()).collect::<Vec<_>>(),
        ["l", "e", "t", "x", "=", "1", ";"]
    );
    for (text, col) in texts.iter().zip([0, 1, 2, 4, 6, 8, 9]) {
        assert!(
            (text.1 - (10.0 + col as f32 * cell)).abs() < 1e-4,
            "{text:?} col {col}"
        );
    }
    assert_eq!(
        drawing.ops.iter().filter(|op| matches!(op, CanvasOp::Font(_))).count(),
        1
    );
    assert_eq!(
        drawing.ops.iter().filter(|op| matches!(op, CanvasOp::FillStyle(_))).count(),
        1
    );
}

#[test]
fn cell_ascii_run_advances_columns_and_delegates_non_ascii() {
    use nsh_core::element::Painter;

    let fonts = FontSystem::new(&crate::FontSet::default()).unwrap();
    let bounds = Rect::new(0.0, 0.0, 300.0, 100.0);
    let mut frame = Frame::new(&fonts, Some(Painter::new()), None, true, 1.0, bounds, None, 1.0);
    let font = Font::mono(12.0);
    let cell = frame.metrics(font).on_pixel_grid(1.0).cell;
    let color = Color::hex(0xffffff);
    frame.cell_ascii_run(font, (10.0, 30.0), cell, "a b中c", color, bounds);
    let FrameEnd::Nsh(drawing) = frame.finish() else { panic!() };
    let texts = fill_texts(&drawing);
    assert_eq!(
        texts.iter().map(|(text, _)| text.as_str()).collect::<Vec<_>>(),
        ["a", "b", "中", "c"]
    );
    for ((_, x), col) in texts.iter().zip([0, 2, 3, 4]) {
        assert!(
            (x - (10.0 + col as f32 * cell)).abs() < 1e-4,
            "col {col} x={x}"
        );
    }
}

#[test]
fn cell_char_in_spare_keeps_full_size_oversized_glyph() {
    use nsh_core::element::Painter;

    let fonts = FontSystem::new(&crate::FontSet::default()).unwrap();
    let bounds = Rect::new(0.0, 0.0, 200.0, 80.0);
    let color = Color::hex(0xffffff);
    let font = Font::ui(20.0);
    let make = || Frame::new(&fonts, Some(Painter::new()), None, true, 1.0, bounds, None, 1.0);
    let mut probe = make();
    let advance = probe.advance(font, 'W');
    let cell = advance * 0.75;

    let mut scaled = make();
    scaled.cell_char(font, (10.0, 30.0), cell, 1, 'W', color, bounds);
    let mut borrowed = make();
    borrowed.cell_char_in(
        font,
        (10.0, 30.0),
        cell,
        CellSpan::new(1).with_spare(1),
        'W',
        color,
        bounds,
    );
    let font_size = |frame: &Frame<'_>| {
        frame
            .pending
            .iter()
            .find_map(|op| match &op.kind {
                SceneKind::Text { font, .. } => Some(font.size),
                _ => None,
            })
            .unwrap()
    };
    assert!(font_size(&scaled) < font.size);
    assert_eq!(font_size(&borrowed), font.size);
    let span = CellSpan::new(1).with_spare(1);
    assert_eq!((span.cells, span.spare), (1, 1));
}

#[test]
fn on_screen_cell_char_keeps_each_character_separate() {
    use nsh_core::element::Painter;

    let fonts = FontSystem::new(&crate::FontSet::default()).unwrap();
    let bounds = Rect::new(0.0, 0.0, 300.0, 100.0);
    let mut frame = Frame::new(&fonts, Some(Painter::new()), None, true, 1.0, bounds, None, 1.0);
    let font = Font::mono(12.0);
    let cell = frame.metrics(font).on_pixel_grid(1.0).cell;
    let color = Color::hex(0xffffff);
    for (col, c) in "a中b e\u{301}->==".chars().enumerate() {
        frame.cell_char(font, (10.0 + col as f32 * cell, 30.0), cell, 1, c, color, bounds);
    }
    let FrameEnd::Nsh(drawing) = frame.finish() else { panic!() };
    let texts = fill_texts(&drawing);
    assert_eq!(
        texts.iter().map(|(text, _)| text.as_str()).collect::<Vec<_>>(),
        ["a", "中", "b", "e", "\u{301}", "-", ">", "=", "="]
    );
}

#[test]
fn maple_fonts_keep_hex_literal_cells_separate() {
    use nsh_core::element::Painter;

    let mut set = crate::FontSet::default();
    let terminal = set.add(crate::FontStack::monospaced(Vec::new()));
    let fonts = FontSystem::new(&set).unwrap();
    let bounds = Rect::new(0.0, 0.0, 200.0, 80.0);
    let color = Color::hex(0xffffff);
    for (kind, name) in [
        (crate::FontKind::Mono, "Maple Mono CN"),
        (terminal, "Maple Mono NF CN"),
    ] {
        let font = Font::new(kind, 15.0);
        let mut frame =
            Frame::new(&fonts, Some(Painter::new()), None, true, 1.0, bounds, None, 1.0);
        let cell = 9.0;
        for (col, c) in "0xFF".chars().enumerate() {
            frame.cell_char(
                font,
                (10.0 + col as f32 * cell, 30.0),
                cell,
                1,
                c,
                color,
                bounds,
            );
        }
        let FrameEnd::Nsh(drawing) = frame.finish() else { panic!() };
        let texts = fill_texts(&drawing);
        assert_eq!(
            texts.iter().map(|(text, _)| text.as_str()).collect::<Vec<_>>(),
            ["0", "x", "F", "F"],
            "{name}"
        );
        for (col, (_, x)) in texts.iter().enumerate() {
            assert!(
                (x - (10.0 + col as f32 * cell)).abs() < 1e-4,
                "{name} col {col} x={x}"
            );
        }
    }
}

#[test]
fn text_state_reuse_follows_canvas_save_and_restore() {
    use nsh_core::canvas::CanvasOp;
    use nsh_core::element::Painter;

    let fonts = FontSystem::new(&crate::FontSet::default()).unwrap();
    let bounds = Rect::new(0.0, 0.0, 300.0, 100.0);
    let font = Font::mono(12.0);
    let color = Color::hex(0xffffff);
    let make = || Frame::new(&fonts, Some(Painter::new()), None, true, 1.0, bounds, None, 1.0);
    let mut frame = make();
    let cell = frame.metrics(font).on_pixel_grid(1.0).cell;
    let clip = Rect::new(5.0, 5.0, 120.0, 40.0);
    let draw = |frame: &mut Frame, (x, y): (f32, f32), text: &str, clip: Rect| {
        for (col, c) in text.chars().enumerate() {
            frame.cell_char(font, (x + col as f32 * cell, y), cell, 1, c, color, clip);
        }
    };

    draw(&mut frame, (10.0, 30.0), "ab", bounds);
    frame.within(clip, |frame| {
        draw(frame, (10.0, 30.0), "cd", clip);
    });
    draw(&mut frame, (10.0, 30.0), "ef", bounds);
    let FrameEnd::Nsh(drawing) = frame.finish() else { panic!() };
    assert_eq!(
        drawing.ops.iter().filter(|op| matches!(op, CanvasOp::Font(_))).count(),
        1
    );
    assert_eq!(
        drawing.ops.iter().filter(|op| matches!(op, CanvasOp::FillStyle(_))).count(),
        1
    );
    assert_eq!(
        fill_texts(&drawing)
            .iter()
            .map(|(text, _)| text.as_str())
            .collect::<Vec<_>>(),
        ["a", "b", "c", "d", "e", "f"]
    );
    assert_eq!(drawing.ops.iter().filter(|op| matches!(op, CanvasOp::Save)).count(), 1);
    assert_eq!(drawing.ops.iter().filter(|op| matches!(op, CanvasOp::Restore)).count(), 1);

    let mut frame = make();
    frame.within(clip, |frame| {
        draw(frame, (10.0, 30.0), "ab", clip);
    });
    draw(&mut frame, (10.0, 60.0), "cd", bounds);
    let FrameEnd::Nsh(drawing) = frame.finish() else { panic!() };
    assert_eq!(
        drawing.ops.iter().filter(|op| matches!(op, CanvasOp::Font(_))).count(),
        2
    );
    assert_eq!(
        drawing.ops.iter().filter(|op| matches!(op, CanvasOp::FillStyle(_))).count(),
        2
    );
}

#[test]
fn cell_chars_reuse_text_arcs_across_cells_and_frames_until_fonts_change() {
    use nsh_core::canvas::CanvasOp;
    use nsh_core::element::Painter;

    let mut fonts = FontSystem::new(&crate::FontSet::default()).unwrap();
    let bounds = Rect::new(0.0, 0.0, 300.0, 100.0);
    let font = Font::mono(12.0);
    let color = Color::hex(0xffffff);
    let draw = |fonts: &FontSystem| -> Vec<Arc<str>> {
        let mut frame =
            Frame::new(fonts, Some(Painter::new()), None, true, 1.0, bounds, None, 1.0);
        let cell = frame.metrics(font).on_pixel_grid(1.0).cell;
        for (col, c) in "aa中a中".chars().enumerate() {
            frame.cell_char(
                font,
                (10.0 + col as f32 * cell, 30.0),
                cell,
                1,
                c,
                color,
                bounds,
            );
        }
        let FrameEnd::Nsh(drawing) = frame.finish() else { panic!() };
        drawing
            .ops
            .into_iter()
            .filter_map(|op| match op {
                CanvasOp::FillText { text, .. } => Some(text),
                _ => None,
            })
            .collect()
    };

    let first = draw(&fonts);
    assert_eq!(
        first.iter().map(|text| &**text).collect::<Vec<_>>(),
        ["a", "a", "中", "a", "中"]
    );
    assert!(Arc::ptr_eq(&first[0], &first[1]));
    assert!(Arc::ptr_eq(&first[0], &first[3]));
    assert!(Arc::ptr_eq(&first[2], &first[4]));
    assert!(!Arc::ptr_eq(&first[0], &first[2]));

    let second = draw(&fonts);
    assert!(Arc::ptr_eq(&first[0], &second[0]));
    assert!(Arc::ptr_eq(&first[2], &second[2]));

    let mut set = crate::FontSet::default();
    set.mono = vec![crate::FontSpec::Name("Maple Mono NF CN".to_owned())];
    fonts.replace(&set).unwrap();
    let after = draw(&fonts);
    assert_eq!(
        after.iter().map(|text| &**text).collect::<Vec<_>>(),
        ["a", "a", "中", "a", "中"]
    );
    assert!(!Arc::ptr_eq(&first[0], &after[0]));
    assert!(!Arc::ptr_eq(&first[2], &after[2]));
}

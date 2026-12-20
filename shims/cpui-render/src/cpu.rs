//! CPU rasterization through `tiny-skia` for offscreen frames and captures.

use tiny_skia::{
    FillRule as SkFillRule, GradientStop as SkStop, Mask, Paint as SkPaint, Path as SkPath,
    PathBuilder as SkPathBuilder, PathStroker, Pixmap, PixmapMut, Point as SkPoint,
    Shader as SkShader, SpreadMode, Stroke as SkStroke, StrokeDash, Transform,
};

use crate::frame::{
    shadow_layers, ImageFilter, SceneKind, SceneOp,
};
use crate::geometry::{pixel_round, IntRect};
use crate::text::FontSystem;
use crate::vector::{FillRule, Path};
use crate::frame::RoundedClip;
use crate::{Color, ColorStop, Corners, Font, GradientShape, Rect, Snapshot, Stroke};

/// A CPU canvas: premultiplied RGBA pixels and the last clip mask.
pub struct CpuCanvas {
    pub(crate) pixmap: Pixmap,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) scale: f32,
    /// The region of the full frame this canvas holds, in physical pixels.
    origin_px: (i32, i32),
    last_mask: Option<(MaskKey, Option<Mask>)>,
}

#[derive(Clone, PartialEq)]
struct MaskKey {
    clip_rect: Rect,
    round_clips: Vec<RoundedClip>,
    width: u32,
    height: u32,
}

impl CpuCanvas {
    pub(crate) fn new(width: u32, height: u32, scale: f32) -> Self {
        Self::new_region(
            IntRect::new(0, 0, width as i32, height as i32),
            scale,
        )
    }

    /// A canvas holding just `region`, in physical pixels of the full frame.
    pub(crate) fn new_region(region: IntRect, scale: f32) -> Self {
        let region = IntRect::new(
            region.x0,
            region.y0,
            region.x0 + region.width().max(1),
            region.y0 + region.height().max(1),
        );
        let width = region.width() as u32;
        let height = region.height() as u32;
        let pixmap = Pixmap::new(width, height)
            .unwrap_or_else(|| Pixmap::new(1, 1).expect("1x1 pixmap"));
        let mut canvas = CpuCanvas {
            pixmap,
            width,
            height,
            scale: if scale.is_finite() && scale > 0.0 { scale } else { 1.0 },
            origin_px: (region.x0, region.y0),
            last_mask: None,
        };
        canvas.clear();
        canvas
    }

    fn origin(&self) -> (f32, f32) {
        (
            self.origin_px.0 as f32 / self.scale,
            self.origin_px.1 as f32 / self.scale,
        )
    }

    fn clear(&mut self) {
        self.pixmap.fill(tiny_skia::Color::TRANSPARENT);
    }

    pub(crate) fn paint(&mut self, op: &SceneOp, fonts: &FontSystem, _bounds: Rect) {
        if self.width == 0 || self.height == 0 {
            return;
        }
        let origin = self.origin();
        let clip_rect = op.clip_rect.translate(-origin.0, -origin.1);
        let visible_bounds = Rect::new(
            0.0,
            0.0,
            self.width as f32 / self.scale,
            self.height as f32 / self.scale,
        );
        if clip_rect.intersect(visible_bounds).is_empty() {
            return;
        }
        let round_clips: Vec<RoundedClip> = op
            .round_clips
            .iter()
            .map(|clip| RoundedClip {
                rect: clip.rect.translate(-origin.0, -origin.1),
                radii: clip.radii,
            })
            .collect();
        let key = MaskKey {
            clip_rect,
            round_clips,
            width: self.width,
            height: self.height,
        };
        let needs_new = self.last_mask.as_ref().is_none_or(|(k, _)| *k != key);
        if needs_new {
            let mask = self.build_mask(&key.clip_rect, &key.round_clips, visible_bounds);
            self.last_mask = Some((key, mask));
        }
        let mask = self
            .last_mask
            .as_ref()
            .and_then(|(_, mask)| mask.as_ref());
        let scale = self.scale;
        apply_cpu(&mut self.pixmap, scale, origin, op, fonts, mask);
    }

    fn build_mask(
        &self,
        clip_rect: &Rect,
        round_clips: &[RoundedClip],
        bounds: Rect,
    ) -> Option<Mask> {
        let full_rect = clip_rect.x <= bounds.x + 1e-3
            && clip_rect.y <= bounds.y + 1e-3
            && clip_rect.right() >= bounds.right() - 1e-3
            && clip_rect.bottom() >= bounds.bottom() - 1e-3;
        if full_rect && round_clips.is_empty() {
            return None;
        }
        let w = self.width;
        let h = self.height;
        let s = self.scale;
        let x0 = (clip_rect.x * s).floor().max(0.0) as u32;
        let y0 = (clip_rect.y * s).floor().max(0.0) as u32;
        let x1 = (clip_rect.right() * s).ceil().clamp(0.0, w as f32) as u32;
        let y1 = (clip_rect.bottom() * s).ceil().clamp(0.0, h as f32) as u32;
        let mut mask = Mask::new(w, h)?;
        if x1 <= x0 || y1 <= y0 {
            return Some(mask);
        }
        let data = mask.data_mut();
        for y in y0..y1 {
            let row = y as usize * w as usize;
            let start = row + x0 as usize;
            let end = row + x1 as usize;
            data[start..end].fill(255);
        }
        for clip in round_clips {
            let mut temp = Mask::new(w, h)?;
            if let Some(path) = Path::new()
                .rounded_rect(clip.rect, clip.radii)
                .to_skia(s)
            {
                temp.fill_path(&path, SkFillRule::Winding, true, Transform::identity());
            }
            let a = mask.data_mut();
            let b = temp.data();
            for (a, &b) in a.iter_mut().zip(b.iter()) {
                if *a != 0 && b != 0 {
                    *a = ((u32::from(*a) * u32::from(b) + 127) / 255) as u8;
                } else {
                    *a = 0;
                }
            }
        }
        Some(mask)
    }

    /// Copies premultiplied RGBA bytes in `area` (physical pixels, clipped to
    /// the canvas).
    pub(crate) fn copy_pixels(&self, area: IntRect) -> (IntRect, Vec<u8>) {
        let local = area.translate(-self.origin_px.0, -self.origin_px.1);
        let all = IntRect::new(0, 0, self.width as i32, self.height as i32);
        let local = local.intersect(all);
        let mut out = Vec::new();
        if !local.is_empty() {
            let w = local.width() as usize;
            let stride = self.width as usize * 4;
            let data = self.pixmap.data();
            for y in local.y0..local.y1 {
                let start = y as usize * stride + local.x0 as usize * 4;
                out.extend_from_slice(&data[start..start + w * 4]);
            }
        }
        let area = local.translate(self.origin_px.0, self.origin_px.1);
        (area, out)
    }

    pub(crate) fn snapshot(&self) -> Snapshot {
        let mut pixels = Vec::with_capacity((self.width * self.height) as usize);
        for px in self.pixmap.data().chunks_exact(4) {
            let [r, g, b, a] = [px[0], px[1], px[2], px[3]];
            pixels.push(
                (u32::from(a) << 24)
                    | (u32::from(r) << 16)
                    | (u32::from(g) << 8)
                    | u32::from(b),
            );
        }
        Snapshot {
            pixels,
            width: self.width,
            height: self.height,
        }
    }
}

fn solid_paint(color: Color) -> SkPaint<'static> {
    let mut paint = SkPaint::default();
    paint.anti_alias = true;
    paint.set_color(color.to_skia());
    paint
}

fn sk_rect(rect: Rect, scale: f32) -> Option<tiny_skia::Rect> {
    tiny_skia::Rect::from_ltrb(
        rect.x * scale,
        rect.y * scale,
        rect.right() * scale,
        rect.bottom() * scale,
    )
}

fn fill_rounded_rect(
    pixmap: &mut Pixmap,
    rect: Rect,
    radii: Corners,
    color: Color,
    scale: f32,
    mask: Option<&Mask>,
) {
    if rect.w <= 0.0 || rect.h <= 0.0 || color.a <= 0.0 {
        return;
    }
    let paint = solid_paint(color);
    if radii.max() <= 0.0 {
        let Some(r) = sk_rect(rect, scale) else {
            return;
        };
        pixmap.fill_rect(r, &paint, Transform::identity(), mask);
        return;
    }
    let mut rounded = Path::new();
    rounded.rounded_rect(rect, radii);
    if let Some(path) = rounded.to_skia(scale) {
        pixmap.fill_path(
            &path,
            &paint,
            SkFillRule::Winding,
            Transform::identity(),
            mask,
        );
    }
}

fn fill_skia_path(
    pixmap: &mut Pixmap,
    path: &SkPath,
    rule: FillRule,
    color: Color,
    mask: Option<&Mask>,
) {
    let paint = solid_paint(color);
    let rule = match rule {
        FillRule::NonZero => SkFillRule::Winding,
        FillRule::EvenOdd => SkFillRule::EvenOdd,
    };
    pixmap.fill_path(path, &paint, rule, Transform::identity(), mask);
}

fn gradient_shader(
    shape: GradientShape,
    stops: &[ColorStop],
    area: Rect,
    scale: f32,
) -> Option<SkShader<'static>> {
    if stops.is_empty() {
        return None;
    }
    let stops: Vec<SkStop> = stops
        .iter()
        .map(|s| SkStop::new(s.at.clamp(0.0, 1.0), s.color.to_skia()))
        .collect();
    match shape {
        GradientShape::Linear(angle) => {
            let theta = angle.to_radians();
            let (sin, cos) = theta.sin_cos();
            let (dx, dy) = (sin as f32, -cos as f32);
            let len = area.w * dx.abs() + area.h * dy.abs();
            let half = len.max(0.0) / 2.0;
            let cx = area.x + area.w / 2.0;
            let cy = area.y + area.h / 2.0;
            let start = SkPoint::from_xy((cx - dx * half) * scale, (cy - dy * half) * scale);
            let end = SkPoint::from_xy((cx + dx * half) * scale, (cy + dy * half) * scale);
            tiny_skia::LinearGradient::new(start, end, stops, SpreadMode::Pad, Transform::identity())
        }
        GradientShape::Radial => {
            // cpui's radial gradient is an ellipse of the box's proportions,
            // reaching the last color at the corners: normalized radius
            // sqrt(2) in units of the box's half extents.
            let rx = area.w.abs() / 2.0 * std::f32::consts::SQRT_2 * scale;
            let ry = area.h.abs() / 2.0 * std::f32::consts::SQRT_2 * scale;
            if rx <= 0.0 || ry <= 0.0 || !rx.is_finite() || !ry.is_finite() {
                return None;
            }
            let cx = (area.x + area.w / 2.0) * scale;
            let cy = (area.y + area.h / 2.0) * scale;
            let transform = Transform::from_row(rx, 0.0, 0.0, ry, cx, cy);
            tiny_skia::RadialGradient::new(
                SkPoint::from_xy(0.0, 0.0),
                0.0,
                SkPoint::from_xy(0.0, 0.0),
                1.0,
                stops,
                SpreadMode::Pad,
                transform,
            )
        }
    }
}

fn apply_cpu(
    pixmap: &mut Pixmap,
    scale: f32,
    origin: (f32, f32),
    op: &SceneOp,
    fonts: &FontSystem,
    mask: Option<&Mask>,
) {
    let shift = (op.shift.0 - origin.0, op.shift.1 - origin.1);
    match &op.kind {
        SceneKind::Rect { rect, radii, color } => {
            let rect = rect.translate(shift.0, shift.1);
            fill_rounded_rect(pixmap, rect, *radii, *color, scale, mask);
        }
        SceneKind::WallpaperFill { wallpaper, window } => {
            for piece in wallpaper.pieces(*window) {
                let source = piece.source;
                let dest = piece.dest.translate(shift.0, shift.1);
                blit_region(
                    pixmap,
                    scale,
                    &wallpaper.rgba,
                    wallpaper.size().0,
                    wallpaper.size().1,
                    source,
                    dest,
                    mask,
                    ImageFilter::Nearest,
                );
            }
        }
        SceneKind::FillPath {
            path,
            offset,
            rule,
            color,
        } => {
            let off = (offset.0 + shift.0, offset.1 + shift.1);
            if let Some(sk) = path.to_skia_offset(off, scale) {
                fill_skia_path(pixmap, &sk, *rule, *color, mask);
            }
        }
        SceneKind::StrokePath {
            path,
            offset,
            style,
            color,
        } => {
            let off = (offset.0 + shift.0, offset.1 + shift.1);
            let Some(sk) = path.to_skia_offset(off, scale) else {
                return;
            };
            let mut stroke = SkStroke {
                width: style.width * scale,
                miter_limit: style.miter_limit.max(1.0),
                line_cap: style.cap.to_skia(),
                line_join: style.join.to_skia(),
                dash: None,
            };
            if style.dashes.len() >= 2 && style.dashes.len() % 2 == 0 {
                stroke.dash = StrokeDash::new(
                    style.dashes.iter().map(|d| d * scale).collect(),
                    style.dash_offset * scale,
                );
            }
            let paint = solid_paint(*color);
            pixmap.stroke_path(&sk, &paint, &stroke, Transform::identity(), mask);
        }
        SceneKind::StrokeShapes {
            shapes,
            width,
            color,
        } => {
            let mut path = Path::new();
            for shape in shapes {
                match *shape {
                    Stroke::Line(x0, y0, x1, y1) => {
                        let (x0, y0) = (x0 + shift.0, y0 + shift.1);
                        let (x1, y1) = (x1 + shift.0, y1 + shift.1);
                        if (x1 - x0).abs() < 1e-6 && (y1 - y0).abs() < 1e-6 {
                            path.arc_new((x0, y0), width / 2.0, 0.0, std::f32::consts::TAU);
                        } else {
                            path.move_to(x0, y0);
                            path.line_to(x1, y1);
                        }
                    }
                    Stroke::Circle(cx, cy, r) => {
                        path.arc_new((cx + shift.0, cy + shift.1), r, 0.0, std::f32::consts::TAU);
                        path.close();
                    }
                    Stroke::Arc(cx, cy, r, from, to) => {
                        path.arc_new((cx + shift.0, cy + shift.1), r, from, to);
                    }
                }
            }
            if let Some(sk) = path.to_skia(scale) {
                let stroke = SkStroke {
                    width: width * scale,
                    miter_limit: 4.0,
                    line_cap: tiny_skia::LineCap::Round,
                    line_join: tiny_skia::LineJoin::Round,
                    dash: None,
                };
                pixmap.stroke_path(&sk, &solid_paint(*color), &stroke, Transform::identity(), mask);
            }
        }
        SceneKind::Polygon { points, color } => {
            if points.len() < 2 {
                return;
            }
            let mut path = Path::new();
            let (x, y) = points[0];
            path.move_to(x + shift.0, y + shift.1);
            for &(x, y) in points.iter().skip(1) {
                path.line_to(x + shift.0, y + shift.1);
            }
            path.close();
            if let Some(sk) = path.to_skia(scale) {
                fill_skia_path(pixmap, &sk, FillRule::NonZero, *color, mask);
            }
        }
        SceneKind::RectGradient {
            rect,
            radii,
            shape,
            stops,
        } => {
            let area = rect.translate(shift.0, shift.1);
            let Some(shader) = gradient_shader(*shape, stops, area, scale) else {
                return;
            };
            let mut paint = SkPaint::default();
            paint.anti_alias = true;
            paint.shader = shader;
            if radii.max() <= 0.0 {
                if let Some(r) = sk_rect(area, scale) {
                    pixmap.fill_rect(r, &paint, Transform::identity(), mask);
                }
            } else {
                let mut rounded = Path::new();
                rounded.rounded_rect(area, *radii);
                if let Some(path) = rounded.to_skia(scale) {
                    pixmap.fill_path(&path, &paint, SkFillRule::Winding, Transform::identity(), mask);
                }
            }
        }
        SceneKind::PathGradient {
            path,
            offset,
            rule,
            shape,
            stops,
            area,
        } => {
            let off = (offset.0 + shift.0, offset.1 + shift.1);
            let area = area.translate(off.0, off.1);
            let Some(shader) = gradient_shader(*shape, stops, area, scale) else {
                return;
            };
            let Some(path) = path.to_skia_offset(off, scale) else {
                return;
            };
            let mut paint = SkPaint::default();
            paint.anti_alias = true;
            paint.shader = shader;
            let rule = match rule {
                FillRule::NonZero => SkFillRule::Winding,
                FillRule::EvenOdd => SkFillRule::EvenOdd,
            };
            pixmap.fill_path(&path, &paint, rule, Transform::identity(), mask);
        }
        SceneKind::Shadow {
            rect,
            radii,
            blur,
            offset,
            color,
        } => {
            let moved = rect.translate(shift.0, shift.1);
            let layers = shadow_layers(moved, *radii, *blur, *offset, *color);
            // The layers are nested, draw their rings once with the cumulative
            // opacity instead of painting every larger rounded rect 16 times.
            let mut remaining = 1.0f32;
            for i in 0..layers.len() {
                let (r, radii, layer_color) = layers[i];
                remaining *= 1.0 - layer_color.a.clamp(0.0, 1.0);
                let total = (1.0 - remaining).clamp(0.0, 1.0);
                if total <= 0.0 {
                    continue;
                }
                let ring_color = Color {
                    a: total,
                    ..layer_color
                };
                if let Some((inner_r, inner_radii, _)) = layers.get(i + 1).copied() {
                    let mut path = Path::new();
                    path.rounded_rect(r, radii);
                    path.rounded_rect(inner_r, inner_radii);
                    if let Some(sk) = path.to_skia(scale) {
                        fill_skia_path(pixmap, &sk, FillRule::EvenOdd, ring_color, mask);
                    }
                } else {
                    fill_rounded_rect(pixmap, r, radii, ring_color, scale, mask);
                }
            }
        }
        SceneKind::Text {
            font,
            x,
            y,
            text,
            color,
        } => {
            draw_text(
                pixmap,
                scale,
                fonts,
                *font,
                (*x + shift.0) * scale,
                (*y + shift.1) * scale,
                text,
                *color,
                mask,
            );
        }
        SceneKind::Image {
            rect,
            width,
            height,
            rgba,
            filter,
        } => {
            if *width == 0 || *height == 0 {
                return;
            }
            let dest = rect.translate(shift.0, shift.1);
            blit_region(
                pixmap,
                scale,
                rgba,
                *width,
                *height,
                (0.0, 0.0, *width as f32, *height as f32),
                dest,
                mask,
                *filter,
            );
        }
        // Blend is only recorded for on-screen frames; offscreen blends
        // rasterize the capture to an Image instead.
        SceneKind::Blend { .. } => {}
        SceneKind::TrimCorners { rect, radii, color } => {
            let area = rect.translate(shift.0, shift.1);
            let mut path = Path::new();
            path.move_to(area.x, area.y)
                .line_to(area.right(), area.y)
                .line_to(area.right(), area.bottom())
                .line_to(area.x, area.bottom())
                .close();
            path.rounded_rect(area, *radii);
            if let Some(sk) = path.to_skia(scale) {
                fill_skia_path(pixmap, &sk, FillRule::EvenOdd, *color, mask);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_text(
    pixmap: &mut Pixmap,
    scale: f32,
    fonts: &FontSystem,
    font: Font,
    x: f32,
    baseline: f32,
    text: &str,
    color: Color,
    mask: Option<&Mask>,
) {
    if text.is_empty() || color.a <= 0.0 || font.size <= 0.0 || !font.size.is_finite() {
        return;
    }
    let em = font.size * scale;
    let height = pixmap.height() as f32;
    let width = pixmap.width() as f32;
    // Nothing outside this vertical band can reach the canvas region.
    if baseline + em * 2.0 < 0.0 || baseline - em * 2.0 > height {
        return;
    }
    let chain = fonts.cpu_chain_for(font);
    let spacing = if font.letter_spacing.is_finite() {
        font.letter_spacing * scale
    } else {
        0.0
    };
    let mut pen = x;
    let chars: Vec<char> = text.chars().collect();
    for (index, c) in chars.iter().copied().enumerate() {
        let glyph = chain.resolve_glyph(c);
        let advance = glyph
            .and_then(|(face, _)| {
                crate::fonts_cpu::advance_em(face.id, c, face.wght).map(|mut advance| {
                    if !c.is_whitespace() {
                        advance += face.advance_extra_em;
                    }
                    advance
                })
            })
            .unwrap_or(0.0)
            * em;
        if !c.is_whitespace()
            && !c.is_control()
            && pen + em * 2.0 >= 0.0
            && pen - em * 2.0 <= width
        {
            if let Some((face, _)) = glyph {
                if let Some(commands) = crate::fonts_cpu::outline_em(face.id, c, face.wght) {
                    let italic_shear = if face.synthetic_italic {
                        // cpui slants upright faces by ten degrees when the font lacks italic.
                        10.0f32.to_radians().tan()
                    } else {
                        0.0
                    };
                    let bold_widen = (face.embolden_em * em).max(0.0);
                    let mut pb = SkPathBuilder::new();
                    for command in commands.iter() {
                        match *command {
                            zeno::Command::MoveTo(p) => {
                                let (px, py) = glyph_pt(p, pen, baseline, em, italic_shear);
                                pb.move_to(px, py);
                            }
                            zeno::Command::LineTo(p) => {
                                let (px, py) = glyph_pt(p, pen, baseline, em, italic_shear);
                                pb.line_to(px, py);
                            }
                            zeno::Command::QuadTo(a, b) => {
                                let (ax, ay) = glyph_pt(a, pen, baseline, em, italic_shear);
                                let (bx, by) = glyph_pt(b, pen, baseline, em, italic_shear);
                                pb.quad_to(ax, ay, bx, by);
                            }
                            zeno::Command::CurveTo(a, b, d) => {
                                let (ax, ay) = glyph_pt(a, pen, baseline, em, italic_shear);
                                let (bx, by) = glyph_pt(b, pen, baseline, em, italic_shear);
                                let (dx, dy) = glyph_pt(d, pen, baseline, em, italic_shear);
                                pb.cubic_to(ax, ay, bx, by, dx, dy);
                            }
                            zeno::Command::Close => pb.close(),
                        }
                    }
                    if let Some(path) = pb.finish() {
                        if bold_widen > 0.0 {
                            draw_emboldened_glyph(
                                pixmap,
                                &path,
                                bold_widen,
                                color,
                                mask,
                            );
                        } else {
                            let paint = solid_paint(color);
                            pixmap.fill_path(
                                &path,
                                &paint,
                                SkFillRule::Winding,
                                Transform::identity(),
                                mask,
                            );
                        }
                    }
                }
            }
        }
        pen += advance;
        if index + 1 < chars.len() {
            pen += spacing;
        }
    }
}


/// Draws `path` with its fill and a miter-joined stroke of `widen` merged by
/// maximum coverage, as cpui emboldens glyphs the font has no weight for.
fn draw_emboldened_glyph(
    pixmap: &mut Pixmap,
    path: &SkPath,
    widen: f32,
    color: Color,
    clip: Option<&Mask>,
) {
    if widen <= 0.0 || !widen.is_finite() {
        return;
    }
    let bounds = path.bounds();
    let pad = widen * 2.5 + 1.0;
    let x0 = (bounds.left() - pad).floor().max(0.0) as i32;
    let y0 = (bounds.top() - pad).floor().max(0.0) as i32;
    let x1 = (bounds.right() + pad).ceil().clamp(0.0, pixmap.width() as f32) as i32;
    let y1 = (bounds.bottom() + pad).ceil().clamp(0.0, pixmap.height() as f32) as i32;
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let w = (x1 - x0) as u32;
    let h = (y1 - y0) as u32;
    let Some(local) = path
        .clone()
        .transform(Transform::from_translate(-x0 as f32, -y0 as f32))
    else {
        return;
    };
    let Some(mut fill) = Mask::new(w, h) else {
        return;
    };
    fill.fill_path(&local, SkFillRule::Winding, true, Transform::identity());
    let stroke = SkStroke {
        width: widen,
        miter_limit: 4.0,
        line_cap: tiny_skia::LineCap::Butt,
        line_join: tiny_skia::LineJoin::Miter,
        dash: None,
    };
    if let Some(stroked) = PathStroker::new().stroke(&local, &stroke, 1.0) {
        if let Some(mut stroke_mask) = Mask::new(w, h) {
            stroke_mask.fill_path(
                &stroked,
                SkFillRule::Winding,
                true,
                Transform::identity(),
            );
            for (f, &s) in fill.data_mut().iter_mut().zip(stroke_mask.data()) {
                *f = (*f).max(s);
            }
        }
    }
    let full_w = pixmap.width() as usize;
    let cov = fill.data_mut();
    if let Some(clip) = clip {
        let clip_data = clip.data();
        for row in 0..h as usize {
            let dest_row = row * w as usize;
            let src_row = (y0 as usize + row) * full_w + x0 as usize;
            for col in 0..w as usize {
                let c = cov[dest_row + col];
                if c != 0 {
                    cov[dest_row + col] =
                        ((u32::from(c) * u32::from(clip_data[src_row + col]) + 127) / 255) as u8;
                }
            }
        }
    }
    composite_coverage(pixmap, x0 as u32, y0 as u32, w, h, color, cov);
}

/// Composites straight `color` through 8-bit coverage values into a premultiplied
/// RGBA pixmap using source-over.
fn composite_coverage(
    pixmap: &mut Pixmap,
    x0: u32,
    y0: u32,
    w: u32,
    h: u32,
    color: Color,
    cov: &[u8],
) {
    let premul = color.to_skia().to_color_u8().premultiply();
    let (sr, sg, sb, sa) = (
        u32::from(premul.red()),
        u32::from(premul.green()),
        u32::from(premul.blue()),
        u32::from(premul.alpha()),
    );
    let stride = pixmap.width() as usize * 4;
    let data = pixmap.data_mut();
    for row in 0..h as usize {
        let cov_row = row * w as usize;
        let base = (y0 as usize + row) * stride + x0 as usize * 4;
        for col in 0..w as usize {
            let c = u32::from(cov[cov_row + col]);
            if c == 0 {
                continue;
            }
            let a = (sa * c + 127) / 255;
            if a == 0 {
                continue;
            }
            let r = (sr * c + 127) / 255;
            let g = (sg * c + 127) / 255;
            let b = (sb * c + 127) / 255;
            let idx = base + col * 4;
            let inv = 255 - a;
            let dr = u32::from(data[idx]);
            let dg = u32::from(data[idx + 1]);
            let db = u32::from(data[idx + 2]);
            let da = u32::from(data[idx + 3]);
            data[idx] = (r + (dr * inv + 127) / 255).min(255) as u8;
            data[idx + 1] = (g + (dg * inv + 127) / 255).min(255) as u8;
            data[idx + 2] = (b + (db * inv + 127) / 255).min(255) as u8;
            data[idx + 3] = (a + (da * inv + 127) / 255).min(255) as u8;
        }
    }
}

fn glyph_pt(p: zeno::Point, pen: f32, baseline: f32, em: f32, shear: f32) -> (f32, f32) {
    let y = p.y;
    let x = p.x + (-y) * shear;
    (pen + x * em, baseline + y * em)
}

#[allow(clippy::too_many_arguments)]
fn blit_region(
    pixmap: &mut Pixmap,
    scale: f32,
    rgba: &[u8],
    sw: u32,
    sh: u32,
    source: (f32, f32, f32, f32),
    dest: Rect,
    mask: Option<&Mask>,
    filter: ImageFilter,
) {
    if sw == 0 || sh == 0 || dest.w <= 0.0 || dest.h <= 0.0 {
        return;
    }
    let need = sw as usize * sh as usize * 4;
    if rgba.len() < need {
        return;
    }
    let dw = pixmap.width();
    let dh = pixmap.height();
    let x0 = pixel_round(dest.x * scale).clamp(0, dw as i32);
    let y0 = pixel_round(dest.y * scale).clamp(0, dh as i32);
    let x1 = pixel_round(dest.right() * scale).clamp(0, dw as i32);
    let y1 = pixel_round(dest.bottom() * scale).clamp(0, dh as i32);
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let (sx0, sy0, src_w, src_h) = source;
    if src_w <= 0.0 || src_h <= 0.0 {
        return;
    }
    let dest_w = (x1 - x0) as f32;
    let dest_h = (y1 - y0) as f32;
    let stride = dw as usize;
    let exact_nearest = matches!(filter, ImageFilter::Nearest)
        && (dest_w - src_w).abs() < 0.01
        && (dest_h - src_h).abs() < 0.01
        && (sx0.fract().abs() < 0.01 && sy0.fract().abs() < 0.01);
    let direct_bilinear = matches!(filter, ImageFilter::Bilinear)
        && dest_w == src_w
        && dest_h == src_h
        && (sx0.fract().abs() < 0.01 && sy0.fract().abs() < 0.01);
    let exact = exact_nearest || direct_bilinear;

    if exact {
        let sx_start = sx0 as i32;
        let sy_start = sy0 as i32;
        let xmap: Vec<usize> = (x0..x1)
            .map(|dx| (sx_start + (dx - x0)).clamp(0, sw as i32 - 1) as usize)
            .collect();
        let data = pixmap.data_mut();
        let mask_data = mask.map(|m| m.data());
        let all_opaque = mask_data.is_none()
            && rgba.chunks_exact(4).all(|px| px[3] == 255)
            && sx_start >= 0
            && sy_start >= 0
            && sx_start + (x1 - x0) <= sw as i32
            && sy_start + (y1 - y0) <= sh as i32;
        if all_opaque {
            // Opaque capture restore: rows are already straight RGBA, which is
            // also premultiplied RGBA at alpha 255.
            let width = (x1 - x0) as usize;
            for dy in y0..y1 {
                let sy = (sy_start + (dy - y0)) as usize;
                let src = (sy * sw as usize + sx_start as usize) * 4;
                let dst = (dy as usize * stride + x0 as usize) * 4;
                data[dst..dst + width * 4].copy_from_slice(&rgba[src..src + width * 4]);
            }
            return;
        }
        for dy in y0..y1 {
            let sy = (sy_start + (dy - y0)).clamp(0, sh as i32 - 1) as usize;
            let dest_row = dy as usize * stride;
            let mask_row = mask_data.map(|m| &m[dest_row..dest_row + stride]);
            for (ci, dx) in (x0..x1).enumerate() {
                let coverage = mask_row.map_or(1.0, |m| f32::from(m[dx as usize]) / 255.0);
                if coverage <= 0.0 {
                    continue;
                }
                let sx = xmap[ci];
                let src = (sy * sw as usize + sx) * 4;
                let (r, g, b, a) = (
                    f32::from(rgba[src]),
                    f32::from(rgba[src + 1]),
                    f32::from(rgba[src + 2]),
                    f32::from(rgba[src + 3]),
                );
                let alpha = (a / 255.0) * coverage;
                if alpha <= 0.0 {
                    continue;
                }
                let idx = (dest_row + dx as usize) * 4;
                let dr = f32::from(data[idx]);
                let dg = f32::from(data[idx + 1]);
                let db = f32::from(data[idx + 2]);
                let da = f32::from(data[idx + 3]);
                let inv = 1.0 - alpha;
                let out_a = alpha + (da / 255.0) * inv;
                data[idx] = (r * alpha + dr * inv).round().clamp(0.0, 255.0) as u8;
                data[idx + 1] = (g * alpha + dg * inv).round().clamp(0.0, 255.0) as u8;
                data[idx + 2] = (b * alpha + db * inv).round().clamp(0.0, 255.0) as u8;
                data[idx + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
        return;
    }

    if matches!(filter, ImageFilter::Bilinear) {
        let xs: Vec<(usize, usize, f32)> = (0..(x1 - x0))
            .map(|i| {
                let fx = (sx0 + (i as f32 + 0.5) / dest_w * src_w - 0.5)
                    .clamp(0.0, sw as f32 - 1.0);
                let i0 = fx.floor() as usize;
                (i0, (i0 + 1).min(sw as usize - 1), fx - i0 as f32)
            })
            .collect();
        let ys: Vec<(usize, usize, f32)> = (0..(y1 - y0))
            .map(|i| {
                let fy = (sy0 + (i as f32 + 0.5) / dest_h * src_h - 0.5)
                    .clamp(0.0, sh as f32 - 1.0);
                let i0 = fy.floor() as usize;
                (i0, (i0 + 1).min(sh as usize - 1), fy - i0 as f32)
            })
            .collect();
        let data = pixmap.data_mut();
        let mask_data = mask.map(|m| m.data());
        for dy in y0..y1 {
            let (iy0, iy1, ty) = ys[(dy - y0) as usize];
            let row0 = &rgba[iy0 * sw as usize * 4..];
            let row1 = &rgba[iy1 * sw as usize * 4..];
            let dest_row = dy as usize * stride;
            let mask_row = mask_data.map(|m| &m[dest_row..dest_row + stride]);
            for (ci, &(ix0, ix1, tx)) in xs.iter().enumerate() {
                let dx = x0 as usize + ci;
                let coverage = mask_row.map_or(1.0, |m| f32::from(m[dx]) / 255.0);
                if coverage <= 0.0 {
                    continue;
                }
                let at = |row: &[u8], x: usize, ch: usize| f32::from(row[x * 4 + ch]);
                let bilerp = |ch: usize| {
                    let a = at(row0, ix0, ch);
                    let b = at(row0, ix1, ch);
                    let c = at(row1, ix0, ch);
                    let d = at(row1, ix1, ch);
                    let top = a + (b - a) * tx;
                    let bot = c + (d - c) * tx;
                    top + (bot - top) * ty
                };
                let (r, g, b) = (bilerp(0), bilerp(1), bilerp(2));
                let alpha = (bilerp(3) / 255.0) * coverage;
                if alpha <= 0.0 {
                    continue;
                }
                let idx = (dest_row + dx) * 4;
                let dr = f32::from(data[idx]);
                let dg = f32::from(data[idx + 1]);
                let db = f32::from(data[idx + 2]);
                let da = f32::from(data[idx + 3]);
                let inv = 1.0 - alpha;
                let out_a = alpha + (da / 255.0) * inv;
                data[idx] = (r * alpha + dr * inv).round().clamp(0.0, 255.0) as u8;
                data[idx + 1] = (g * alpha + dg * inv).round().clamp(0.0, 255.0) as u8;
                data[idx + 2] = (b * alpha + db * inv).round().clamp(0.0, 255.0) as u8;
                data[idx + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
        return;
    }

    // Nearest neighbour at a different scale, or a fractional source offset.
    let xmap: Vec<usize> = (x0..x1)
        .map(|dx| {
            let u = (dx - x0) as f32 / dest_w;
            ((sx0 + u * src_w).floor() as i32).clamp(0, sw as i32 - 1) as usize
        })
        .collect();
    let data = pixmap.data_mut();
    let mask_data = mask.map(|m| m.data());
    for dy in y0..y1 {
        let v = (dy - y0) as f32 / dest_h;
        let sy = ((sy0 + v * src_h).floor() as i32).clamp(0, sh as i32 - 1) as usize;
        let dest_row = dy as usize * stride;
        let mask_row = mask_data.map(|m| &m[dest_row..dest_row + stride]);
        for (ci, dx) in (x0..x1).enumerate() {
            let coverage = mask_row.map_or(1.0, |m| f32::from(m[dx as usize]) / 255.0);
            if coverage <= 0.0 {
                continue;
            }
            let sx = xmap[ci];
            let src = (sy * sw as usize + sx) * 4;
            let (r, g, b, a) = (
                f32::from(rgba[src]),
                f32::from(rgba[src + 1]),
                f32::from(rgba[src + 2]),
                f32::from(rgba[src + 3]),
            );
            let alpha = (a / 255.0) * coverage;
            if alpha <= 0.0 {
                continue;
            }
            let idx = (dest_row + dx as usize) * 4;
            let dr = f32::from(data[idx]);
            let dg = f32::from(data[idx + 1]);
            let db = f32::from(data[idx + 2]);
            let da = f32::from(data[idx + 3]);
            let inv = 1.0 - alpha;
            let out_a = alpha + (da / 255.0) * inv;
            data[idx] = (r * alpha + dr * inv).round().clamp(0.0, 255.0) as u8;
            data[idx + 1] = (g * alpha + dg * inv).round().clamp(0.0, 255.0) as u8;
            data[idx + 2] = (b * alpha + db * inv).round().clamp(0.0, 255.0) as u8;
            data[idx + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
}

#[allow(dead_code)]
fn _keep(_: (PixmapMut<'_>, &Path, &SkStop)) {}

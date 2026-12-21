//! Records scene operations into an NSH `Painter`.

use std::sync::{Arc, LazyLock, Mutex};

use nsh_core::canvas::{
    CanvasFont, CanvasGradient, CanvasImage, CanvasOp, FillRule as NshFillRule,
    LineCap as NshLineCap, LineJoin as NshLineJoin, Num, Paint as NshPaint, PathOp,
};
use nsh_core::color::Hsla;
use nsh_core::element::Painter as NshPainter;
use nsh_core::geometry::{bounds as nsh_bounds, point, px, size, Percentage, ScaledPixels};
use nsh_core::Color as NshColor;

use crate::frame::{shadow_layers, ImageFilter, SceneKind, SceneOp};
use crate::text::FontSystem;
use crate::vector::{FillRule, Path};
use crate::frame::RoundedClip;
use crate::{Color, ColorStop, Corners, GradientShape, LineCap, LineJoin, Rect};

/// A canvas recording sink that skips repeated font and fill state changes.
struct Sink {
    painter: NshPainter,
    font: Option<Arc<str>>,
    fill: Option<Color>,
    stack: Vec<(Option<Arc<str>>, Option<Color>)>,
}

impl Sink {
    fn new(painter: NshPainter) -> Self {
        Sink {
            painter,
            font: None,
            fill: None,
            stack: Vec::new(),
        }
    }

    fn finish(self) -> NshPainter {
        self.painter
    }

    fn op(mut self, op: CanvasOp) -> Self {
        match &op {
            CanvasOp::Save => self.stack.push((self.font.clone(), self.fill)),
            CanvasOp::Restore => {
                if let Some((font, fill)) = self.stack.pop() {
                    self.font = font;
                    self.fill = fill;
                }
            }
            CanvasOp::Font(_) => self.font = None,
            CanvasOp::FillStyle(_) => self.fill = None,
            _ => {}
        }
        self.painter = self.painter.op(op);
        self
    }

    fn save(self) -> Self {
        self.op(CanvasOp::Save)
    }

    fn restore(self) -> Self {
        self.op(CanvasOp::Restore)
    }

    fn fill_color(mut self, color: Color) -> Self {
        if self.fill == Some(color) {
            return self;
        }
        self.painter = self.painter.op(CanvasOp::FillStyle(NshPaint::Color(color.to_nsh())));
        self.fill = Some(color);
        self
    }

    fn font_css(mut self, css: &Arc<str>) -> Self {
        if self
            .font
            .as_ref()
            .is_some_and(|font| font.as_ref() == css.as_ref())
        {
            return self;
        }
        if let Some(font) = CanvasFont::parse(css) {
            self.painter = self.painter.op(CanvasOp::Font(font));
            self.font = Some(Arc::clone(css));
        }
        self
    }
}

type Painter = Sink;

fn push(p: Painter, op: CanvasOp) -> Painter {
    p.op(op)
}

fn path_ops_rounded(rect: Rect, radii: Corners, factor: f32) -> Arc<[PathOp]> {
    let mut path = Path::new();
    path.rounded_rect(rect, radii);
    path.to_nsh_ops(factor).into()
}

fn path_ops_rect(rect: Rect, factor: f32) -> Arc<[PathOp]> {
    path_ops_rounded(rect, Corners::default(), factor)
}

fn set_fill(p: Painter, color: Color) -> Painter {
    p.fill_color(color)
}

fn set_stroke(p: Painter, color: Color) -> Painter {
    push(p, CanvasOp::StrokeStyle(NshPaint::Color(color.to_nsh())))
}

fn gradient(shape: GradientShape, stops: &[ColorStop], area: Rect, factor: f32) -> Option<CanvasGradient> {
    if stops.is_empty() || area.w.is_nan() || area.h.is_nan() {
        return None;
    }
    let cx = (area.x + area.w / 2.0) * factor;
    let cy = (area.y + area.h / 2.0) * factor;
    let gradient = match shape {
        GradientShape::Linear(angle) => {
            let theta = angle.to_radians();
            let (sin, cos) = theta.sin_cos();
            let (dx, dy) = (sin as f32, -cos as f32);
            let len = area.w * dx.abs() + area.h * dy.abs();
            let half = len.max(0.0) / 2.0 * factor;
            CanvasGradient::linear(
                point(px(cx - dx * half), px(cy - dy * half)),
                point(px(cx + dx * half), px(cy + dy * half)),
            )
        }
        GradientShape::Radial => {
            let rx = area.w.abs() / 2.0 * factor;
            let ry = area.h.abs() / 2.0 * factor;
            let radius = (rx * rx + ry * ry).sqrt().max(0.0);
            let center = point(px(cx), px(cy));
            CanvasGradient::radial(center, px(0.0), center, px(radius))
        }
    };
    let mut gradient = gradient;
    for stop in stops {
        let at = Percentage(stop.at.clamp(0.0, 1.0));
        let hsla: Hsla = stop.color.hsla();
        gradient = gradient.add_color_stop(at, hsla);
    }
    Some(gradient)
}

fn rounded_path(rect: Rect, radii: Corners, factor: f32) -> Arc<[PathOp]> {
    path_ops_rounded(rect, radii, factor)
}

/// Draws a radial gradient whose normalized radius is `sqrt(2)` over the
/// box's half extents, so the last stop lands at the corners (cpui's ellipse).
/// The canvas CTM maps the unit circle to the box ellipse while `ops` are
/// already in that normalized space.
fn radial_gradient_fill(
    p: Painter,
    area: Rect,
    ops: Arc<[PathOp]>,
    rule: NshFillRule,
    stops: &[ColorStop],
    factor: f32,
) -> Painter {
    let rx = area.w.abs() / 2.0;
    let ry = area.h.abs() / 2.0;
    if rx <= 0.0 || ry <= 0.0 || stops.is_empty() {
        return p;
    }
    let cx = area.x + area.w / 2.0;
    let cy = area.y + area.h / 2.0;
    let mut gradient = CanvasGradient::radial(
        point(px(0.0), px(0.0)),
        px(0.0),
        point(px(0.0), px(0.0)),
        px(std::f32::consts::SQRT_2),
    );
    for stop in stops {
        let at = Percentage(stop.at.clamp(0.0, 1.0));
        let hsla: Hsla = stop.color.hsla();
        gradient = gradient.add_color_stop(at, hsla);
    }
    let p = p.save();
    let mut p = push(
        p,
        CanvasOp::Translate(Num::Const(cx * factor), Num::Const(cy * factor)),
    );
    p = push(
        p,
        CanvasOp::Scale(Num::Const(rx * factor), Num::Const(ry * factor)),
    );
    p = push(p, CanvasOp::FillStyle(NshPaint::Gradient(Arc::new(gradient))));
    p = push(p, CanvasOp::Fill(Some(ops), rule));
    p.restore()
}

fn clip_wrapper(
    p: Painter,
    op: &SceneOp,
    factor: f32,
    bounds: Rect,
    body: impl FnOnce(Painter) -> Painter,
) -> Painter {
    let full_clip = op.clip_rect.x <= bounds.x + 1e-3
        && op.clip_rect.y <= bounds.y + 1e-3
        && op.clip_rect.right() >= bounds.right() - 1e-3
        && op.clip_rect.bottom() >= bounds.bottom() - 1e-3;
    if full_clip && op.round_clips.is_empty() {
        return body(p);
    }
    let mut p = p.save();
    if !full_clip {
        p = push(
            p,
            CanvasOp::Clip(Some(path_ops_rect(op.clip_rect, factor)), NshFillRule::NonZero),
        );
    }
    for clip in op.round_clips.iter() {
        p = push(
            p,
            CanvasOp::Clip(
                Some(rounded_path(clip.rect, clip.radii, factor)),
                NshFillRule::NonZero,
            ),
        );
    }
    body(p).restore()
}

const IMAGE_CACHE_BYTES: usize = 32 << 20;
const IMAGE_CACHE_ENTRIES: usize = 64;
const IMAGE_CACHE_OUTPUTS: usize = 8;
const IMAGE_FILES_MAX: usize = 4096;

struct CachedOutput {
    size: (u32, u32),
    uri: Arc<str>,
}

struct CachedImage {
    width: u32,
    height: u32,
    fingerprint: u64,
    rgba: Arc<[u8]>,
    outputs: Vec<CachedOutput>,
}

struct ImageCache {
    entries: Vec<CachedImage>,
    bytes: usize,
    max_bytes: usize,
    max_entries: usize,
    max_outputs: usize,
}

impl ImageCache {
    fn new(max_bytes: usize, max_entries: usize, max_outputs: usize) -> Self {
        ImageCache {
            entries: Vec::new(),
            bytes: 0,
            max_bytes,
            max_entries,
            max_outputs,
        }
    }

    fn touch(&mut self, index: usize) {
        if index != 0 {
            let entry = self.entries.remove(index);
            self.entries.insert(0, entry);
        }
    }

    fn find(&mut self, width: u32, height: u32, rgba: &Arc<[u8]>) -> bool {
        let len = rgba.len();
        let pointer = self.entries.iter().position(|entry| {
            entry.width == width
                && entry.height == height
                && entry.rgba.len() == len
                && Arc::ptr_eq(&entry.rgba, rgba)
        });
        let index = pointer.or_else(|| {
            let fingerprint = image_fingerprint(width, height, rgba);
            self.entries.iter().position(|entry| {
                entry.width == width
                    && entry.height == height
                    && entry.rgba.len() == len
                    && entry.fingerprint == fingerprint
                    && entry.rgba.as_ref() == rgba.as_ref()
            })
        });
        if let Some(index) = index {
            self.touch(index);
            true
        } else {
            false
        }
    }

    fn lookup(
        &mut self,
        width: u32,
        height: u32,
        rgba: &Arc<[u8]>,
        out: (u32, u32),
    ) -> Option<Arc<str>> {
        if !self.find(width, height, rgba) {
            return None;
        }
        let entry = &mut self.entries[0];
        let pos = entry.outputs.iter().position(|o| o.size == out)?;
        let output = entry.outputs.remove(pos);
        let uri = Arc::clone(&output.uri);
        entry.outputs.push(output);
        Some(uri)
    }

    fn remember(
        &mut self,
        width: u32,
        height: u32,
        rgba: &Arc<[u8]>,
        out: (u32, u32),
        uri: Arc<str>,
    ) {
        if self.max_entries == 0 || self.max_outputs == 0 || rgba.len() > self.max_bytes {
            return;
        }
        if !self.find(width, height, rgba) {
            while !self.entries.is_empty()
                && (self.entries.len() >= self.max_entries
                    || self.bytes + rgba.len() > self.max_bytes)
            {
                if let Some(old) = self.entries.pop() {
                    self.bytes -= old.rgba.len();
                }
            }
            let fingerprint = image_fingerprint(width, height, rgba);
            self.bytes += rgba.len();
            self.entries.insert(
                0,
                CachedImage {
                    width,
                    height,
                    fingerprint,
                    rgba: Arc::clone(rgba),
                    outputs: Vec::new(),
                },
            );
        }
        let entry = &mut self.entries[0];
        if let Some(pos) = entry.outputs.iter().position(|o| o.size == out) {
            let mut output = entry.outputs.remove(pos);
            output.uri = uri;
            entry.outputs.push(output);
        } else {
            while entry.outputs.len() >= self.max_outputs {
                entry.outputs.remove(0);
            }
            entry.outputs.push(CachedOutput { size: out, uri });
        }
    }
}

fn image_fingerprint(width: u32, height: u32, rgba: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    let mut mix = |value: u64| {
        hash ^= value;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    };
    mix(u64::from(width));
    mix(u64::from(height));
    mix(rgba.len() as u64);
    let words = rgba.len() / 8;
    if words == 0 {
        for &byte in rgba {
            mix(u64::from(byte));
        }
    } else {
        let stride = (words / 64).max(1);
        let mut i = 0;
        while i < words {
            let bytes: [u8; 8] = rgba[i * 8..i * 8 + 8].try_into().unwrap();
            mix(u64::from_le_bytes(bytes));
            i += stride;
        }
        let last: [u8; 8] = rgba[(words - 1) * 8..words * 8].try_into().unwrap();
        mix(u64::from_le_bytes(last));
        for &byte in &rgba[words * 8..] {
            mix(u64::from(byte));
        }
    }
    hash
}

fn resample_nearest(rgba: &[u8], width: u32, height: u32, tw: u32, th: u32) -> Vec<u8> {
    let mut out = vec![0u8; (tw as usize) * (th as usize) * 4];
    for y in 0..th {
        let sy = ((u64::from(y) * u64::from(height)) / u64::from(th)) as u32;
        for x in 0..tw {
            let sx = ((u64::from(x) * u64::from(width)) / u64::from(tw)) as u32;
            let src = ((sy * width + sx) * 4) as usize;
            let dst = ((y * tw + x) * 4) as usize;
            out[dst..dst + 4].copy_from_slice(&rgba[src..src + 4]);
        }
    }
    out
}

static IMAGE_CACHE: LazyLock<Mutex<ImageCache>> = LazyLock::new(|| {
    Mutex::new(ImageCache::new(
        IMAGE_CACHE_BYTES,
        IMAGE_CACHE_ENTRIES,
        IMAGE_CACHE_OUTPUTS,
    ))
});

static IMAGE_FILES: LazyLock<Mutex<std::collections::HashMap<u64, Arc<str>>>> =
    LazyLock::new(Default::default);

fn image_hash(width: u32, height: u32, rgba: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for value in [u64::from(width), u64::from(height), rgba.len() as u64] {
        hash = (hash ^ value).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        hash ^= hash >> 32;
    }
    let mut chunks = rgba.chunks_exact(8);
    for chunk in &mut chunks {
        let word = u64::from_le_bytes(chunk.try_into().unwrap());
        hash = (hash ^ word).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        hash ^= hash >> 32;
    }
    for &byte in chunks.remainder() {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        hash ^= hash >> 32;
    }
    hash ^= hash >> 33;
    hash = hash.wrapping_mul(0xff51_afd7_ed55_8ccd);
    hash ^ (hash >> 33)
}

fn image_uri(width: u32, height: u32, rgba: &[u8]) -> Arc<str> {
    let hash = image_hash(width, height, rgba);
    let mut files = IMAGE_FILES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(uri) = files.get(&hash) {
        return Arc::clone(uri);
    }
    let dir = std::env::temp_dir().join("nibloom-cpui-render");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(format!("image-{hash:016x}.png"));
    if !path.is_file() {
        let png = nsh_core::image::rgba_png(width, height, rgba);
        let _ = std::fs::write(&path, png);
    }
    let uri: Arc<str> = Arc::from(path.to_string_lossy().as_ref());
    if files.len() >= IMAGE_FILES_MAX {
        files.clear();
    }
    files.insert(hash, Arc::clone(&uri));
    uri
}

fn image_uri_for(
    cache: &Mutex<ImageCache>,
    width: u32,
    height: u32,
    rgba: &Arc<[u8]>,
    out: (u32, u32),
) -> Option<Arc<str>> {
    {
        let mut cache = cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(uri) = cache.lookup(width, height, rgba, out) {
            return Some(uri);
        }
    }
    let uri = if out == (width, height) {
        image_uri(width, height, rgba)
    } else {
        let need = (width as usize) * (height as usize) * 4;
        if rgba.len() < need {
            return None;
        }
        let scaled = resample_nearest(&rgba[..need], width, height, out.0, out.1);
        image_uri(out.0, out.1, &scaled)
    };
    {
        let mut cache = cache.lock().unwrap_or_else(|e| e.into_inner());
        cache.remember(width, height, rgba, out, Arc::clone(&uri));
    }
    Some(uri)
}

fn wallpaper_pieces(
    wallpaper: &Arc<crate::Wallpaper>,
    window: Rect,
    factor: f32,
) -> Vec<(Rect, Option<(f32, f32, f32, f32)>)> {
    wallpaper
        .pieces(window)
        .into_iter()
        .map(|piece| {
            let dest = Rect::new(
                piece.dest.x * factor,
                piece.dest.y * factor,
                piece.dest.w * factor,
                piece.dest.h * factor,
            );
            (dest, Some(piece.source))
        })
        .collect()
}

pub(crate) fn replay(
    painter: NshPainter,
    ops: &[SceneOp],
    fonts: &FontSystem,
    factor: f32,
    density: f32,
    bounds: Rect,
) -> NshPainter {
    replay_sink(
        Sink::new(painter),
        ops,
        fonts,
        factor,
        density,
        bounds,
    )
    .finish()
}

fn replay_sink(
    mut p: Sink,
    ops: &[SceneOp],
    fonts: &FontSystem,
    factor: f32,
    density: f32,
    bounds: Rect,
) -> Sink {
    for run in ops
        .chunk_by(|a, b| a.clip_rect == b.clip_rect && a.round_clips == b.round_clips)
    {
        p = clip_wrapper(p, &run[0], factor, bounds, |p| {
            run.iter()
                .fold(p, |p, op| paint(p, op, fonts, factor, density, bounds))
        });
    }
    p
}

fn paint(
    p: Painter,
    op: &SceneOp,
    fonts: &FontSystem,
    factor: f32,
    density: f32,
    bounds: Rect,
) -> Painter {
    match &op.kind {
        SceneKind::Rect { rect, radii, color } => {
            let area = rect.translate(op.shift.0, op.shift.1);
            let p = set_fill(p, *color);
            push(
                p,
                CanvasOp::Fill(
                    Some(rounded_path(area, *radii, factor)),
                    NshFillRule::NonZero,
                ),
            )
        }
        SceneKind::WallpaperFill { wallpaper, window } => {
            let png = wallpaper.png_path();
            let mut p = p;
            for (dest, source) in wallpaper_pieces(wallpaper, *window, factor) {
                if dest.is_empty() {
                    continue;
                }
                let src = source.map(|(x, y, w, h)| {
                    nsh_bounds(
                        point(ScaledPixels(x), ScaledPixels(y)),
                        size(ScaledPixels(w), ScaledPixels(h)),
                    )
                });
                p = push(
                    p,
                    CanvasOp::DrawImage {
                        image: CanvasImage { uri: png.to_string_lossy().into() },
                        source: src,
                        dest: [
                            Num::Const(dest.x),
                            Num::Const(dest.y),
                            Num::Const(dest.w),
                            Num::Const(dest.h),
                        ],
                    },
                );
            }
            p
        }
        SceneKind::FillPath {
            path,
            offset,
            rule,
            color,
        } => {
            let off = (offset.0 + op.shift.0, offset.1 + op.shift.1);
            let p = set_fill(p, *color);
            push(
                p,
                CanvasOp::Fill(Some(path.to_nsh_ops_offset(off, factor).into()), rule.to_nsh()),
            )
        }
        SceneKind::StrokePath {
            path,
            offset,
            style,
            color,
        } => {
            let off = (offset.0 + op.shift.0, offset.1 + op.shift.1);
            let mut p = set_stroke(p, *color);
            p = push(p, CanvasOp::LineWidth(Num::Const(style.width * factor)));
            p = push(p, CanvasOp::LineCap(style.cap.to_nsh()));
            p = push(p, CanvasOp::LineJoin(style.join.to_nsh()));
            p = push(p, CanvasOp::MiterLimit(style.miter_limit.max(1.0)));
            let dashes: Arc<[nsh_core::geometry::Points]> = if style.dashes.len() >= 2
                && style.dashes.len() % 2 == 0
            {
                style.dashes.iter().map(|d| px(d * factor)).collect()
            } else {
                Arc::from([])
            };
            p = push(p, CanvasOp::LineDash(dashes));
            p = push(
                p,
                CanvasOp::LineDashOffset(Num::Const(style.dash_offset * factor)),
            );
            push(
                p,
                CanvasOp::Stroke(Some(path.to_nsh_ops_offset(off, factor).into())),
            )
        }
        SceneKind::StrokeShapes {
            shapes,
            width,
            color,
        } => {
            let mut path = Path::new();
            for shape in shapes {
                match *shape {
                    crate::Stroke::Line(x0, y0, x1, y1) => {
                        let (x0, y0, x1, y1) = (x0 + op.shift.0, y0 + op.shift.1, x1 + op.shift.0, y1 + op.shift.1);
                        if (x1 - x0).abs() < 1e-6 && (y1 - y0).abs() < 1e-6 {
                            let r = width / 2.0;
                            path.arc_new((x0, y0), r, 0.0, std::f32::consts::TAU);
                        } else {
                            path.move_to(x0, y0);
                            path.line_to(x1, y1);
                        }
                    }
                    crate::Stroke::Circle(cx, cy, r) => {
                        path.arc_new(
                            (cx + op.shift.0, cy + op.shift.1),
                            r,
                            0.0,
                            std::f32::consts::TAU,
                        );
                        path.close();
                    }
                    crate::Stroke::Arc(cx, cy, r, from, to) => {
                        path.arc_new((cx + op.shift.0, cy + op.shift.1), r, from, to);
                    }
                }
            }
            let mut p = set_stroke(p, *color);
            p = push(p, CanvasOp::LineWidth(Num::Const(width * factor)));
            p = push(p, CanvasOp::LineCap(NshLineCap::Round));
            p = push(p, CanvasOp::LineJoin(NshLineJoin::Round));
            p = push(p, CanvasOp::LineDash(Arc::from([])));
            p = push(p, CanvasOp::Stroke(Some(path.to_nsh_ops(factor).into())));
            p
        }
        SceneKind::Polygon { points, color } => {
            let mut path = Path::new();
            if let Some(&(x, y)) = points.first() {
                path.move_to(x + op.shift.0, y + op.shift.1);
                for &(x, y) in points.iter().skip(1) {
                    path.line_to(x + op.shift.0, y + op.shift.1);
                }
                path.close();
            }
            let p = set_fill(p, *color);
            push(
                p,
                CanvasOp::Fill(Some(path.to_nsh_ops(factor).into()), NshFillRule::NonZero),
            )
        }
        SceneKind::RectGradient {
            rect,
            radii,
            shape,
            stops,
        } => {
            let area = rect.translate(op.shift.0, op.shift.1);
            if matches!(shape, GradientShape::Radial) {
                let rx = area.w.abs() / 2.0;
                let ry = area.h.abs() / 2.0;
                if rx <= 0.0 || ry <= 0.0 {
                    return p;
                }
                let cx = area.x + area.w / 2.0;
                let cy = area.y + area.h / 2.0;
                let mut path = Path::new();
                path.rounded_rect(area, *radii);
                let ops: Arc<[PathOp]> = path
                    .to_nsh_ops_map(|x, y| ((x - cx) / rx, (y - cy) / ry))
                    .into();
                return radial_gradient_fill(
                    p,
                    area,
                    ops,
                    NshFillRule::NonZero,
                    stops,
                    factor,
                );
            }
            let Some(g) = gradient(*shape, stops, area, factor) else {
                return p;
            };
            let p = push(p, CanvasOp::FillStyle(NshPaint::Gradient(Arc::new(g))));
            push(
                p,
                CanvasOp::Fill(
                    Some(rounded_path(area, *radii, factor)),
                    NshFillRule::NonZero,
                ),
            )
        }
        SceneKind::PathGradient {
            path,
            offset,
            rule,
            shape,
            stops,
            area,
        } => {
            let off = (offset.0 + op.shift.0, offset.1 + op.shift.1);
            let area = area.translate(off.0, off.1);
            if matches!(shape, GradientShape::Radial) {
                let rx = area.w.abs() / 2.0;
                let ry = area.h.abs() / 2.0;
                if rx <= 0.0 || ry <= 0.0 {
                    return p;
                }
                let cx = area.x + area.w / 2.0;
                let cy = area.y + area.h / 2.0;
                let ops: Arc<[PathOp]> = path
                    .to_nsh_ops_map(|x, y| {
                        ((x + off.0 - cx) / rx, (y + off.1 - cy) / ry)
                    })
                    .into();
                return radial_gradient_fill(
                    p,
                    area,
                    ops,
                    rule.to_nsh(),
                    stops,
                    factor,
                );
            }
            let Some(g) = gradient(*shape, stops, area, factor) else {
                return p;
            };
            let p = push(p, CanvasOp::FillStyle(NshPaint::Gradient(Arc::new(g))));
            push(
                p,
                CanvasOp::Fill(
                    Some(path.to_nsh_ops_offset(off, factor).into()),
                    rule.to_nsh(),
                ),
            )
        }
        SceneKind::Shadow {
            rect,
            radii,
            blur,
            offset,
            color,
        } => {
            let moved = rect.translate(op.shift.0, op.shift.1);
            let mut p = p;
            for (layer_rect, layer_radii, layer_color) in
                shadow_layers(moved, *radii, *blur, *offset, *color)
            {
                p = set_fill(p, layer_color);
                p = push(
                    p,
                    CanvasOp::Fill(
                        Some(rounded_path(layer_rect, layer_radii, factor)),
                        NshFillRule::NonZero,
                    ),
                );
            }
            p
        }
        SceneKind::Text {
            font,
            x,
            y,
            text,
            color,
        } => {
            if text.is_empty() || color.a <= 0.0 {
                return p;
            }
            let css = fonts.css_font(*font, factor);
            let x = (x + op.shift.0) * factor;
            let y = (y + op.shift.1) * factor;
            let p = p.font_css(&css).fill_color(*color);
            push(
                p,
                CanvasOp::FillText {
                    text: text.clone(),
                    x: Num::Const(x),
                    y: Num::Const(y),
                    max_width: None,
                },
            )
        }
        SceneKind::Image {
            rect,
            width,
            height,
            rgba,
            filter,
        } => {
            let dest = rect.translate(op.shift.0, op.shift.1);
            if dest.is_empty() || *width == 0 || *height == 0 {
                return p;
            }
            let out = if matches!(filter, ImageFilter::Nearest) {
                (
                    (dest.w * density).round().max(1.0) as u32,
                    (dest.h * density).round().max(1.0) as u32,
                )
            } else {
                (*width, *height)
            };
            let Some(uri) = image_uri_for(&IMAGE_CACHE, *width, *height, rgba, out) else {
                return p;
            };
            let dest = [
                Num::Const(dest.x * factor),
                Num::Const(dest.y * factor),
                Num::Const(dest.w * factor),
                Num::Const(dest.h * factor),
            ];
            push(
                p,
                CanvasOp::DrawImage {
                    image: CanvasImage { uri },
                    source: None,
                    dest,
                },
            )
        }
        SceneKind::Blend {
            ops,
            logical,
            scale,
            opacity,
        } => {
            let k = *scale;
            let dest = Rect::new(
                logical.x + logical.w * (1.0 - k) / 2.0,
                logical.y + logical.h * (1.0 - k) / 2.0,
                logical.w * k,
                logical.h * k,
            );
            let t = (dest.x - logical.x * k, dest.y - logical.y * k);
            let p = p.save();
            let p = push(p, CanvasOp::GlobalAlpha(Num::Const(*opacity)));
            let p = push(
                p,
                CanvasOp::Translate(Num::Const(t.0 * factor), Num::Const(t.1 * factor)),
            );
            let p = push(p, CanvasOp::Scale(Num::Const(k), Num::Const(k)));
            let p = replay_sink(p, ops, fonts, factor, density, bounds);
            p.restore()
        }
        SceneKind::TrimCorners { rect, radii, color } => {
            let area = rect.translate(op.shift.0, op.shift.1);
            let mut path = Path::new();
            path.move_to(area.x, area.y)
                .line_to(area.right(), area.y)
                .line_to(area.right(), area.bottom())
                .line_to(area.x, area.bottom())
                .close();
            path.rounded_rect(area, *radii);
            let p = set_fill(p, *color);
            push(
                p,
                CanvasOp::Fill(Some(path.to_nsh_ops(factor).into()), NshFillRule::EvenOdd),
            )
        }
    }
}

#[allow(dead_code)]
fn _keep(_: (NshColor, ImageFilter, RoundedClip, LineCap, LineJoin)) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::{Frame, FrameEnd};
    use crate::{FontSet, Rect};
    use nsh_core::canvas::{CanvasOp, Drawing};
    use nsh_core::element::Painter as NshPainter;

    const BOUNDS: Rect = Rect::new(0.0, 0.0, 200.0, 200.0);

    fn fonts() -> FontSystem {
        FontSystem::new(&FontSet::default()).unwrap()
    }

    fn uris(drawing: &Drawing) -> Vec<String> {
        drawing
            .ops
            .iter()
            .filter_map(|op| match op {
                CanvasOp::DrawImage { image, .. } => Some(image.uri.to_string()),
                _ => None,
            })
            .collect()
    }

    fn frame_uris(fonts: &FontSystem, paint: impl FnOnce(&mut Frame<'_>)) -> Vec<String> {
        let mut frame = Frame::new(
            fonts,
            Some(NshPainter::new()),
            None,
            true,
            1.0,
            BOUNDS,
            None,
            1.0,
        );
        paint(&mut frame);
        let FrameEnd::Nsh(drawing) = frame.finish() else {
            panic!("expected an NSH drawing")
        };
        uris(&drawing)
    }

    fn draw_image(
        fonts: &FontSystem,
        rect: Rect,
        width: u32,
        height: u32,
        rgba: &[u8],
        filter: ImageFilter,
    ) -> String {
        let op = SceneOp {
            clip_rect: BOUNDS,
            round_clips: Arc::from([]),
            shift: (0.0, 0.0),
            kind: SceneKind::Image {
                rect,
                width,
                height,
                rgba: Arc::from(rgba),
                filter,
            },
        };
        let drawing = replay(NshPainter::new(), &[op], fonts, 1.0, 1.0, BOUNDS).finish();
        let uris = uris(&drawing);
        assert_eq!(uris.len(), 1, "{uris:?}");
        uris[0].clone()
    }

    #[test]
    fn image_uris_follow_content_not_source_address_or_size() {
        let fonts = fonts();
        let mut rgba = vec![
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
        ];
        let first = frame_uris(&fonts, |f| f.pixels((0.0, 0.0), 2, 2, &rgba, BOUNDS));
        assert_eq!(first.len(), 1);
        assert!(std::path::Path::new(&first[0]).is_file(), "{}", first[0]);
        assert_eq!(
            std::fs::read(&first[0]).unwrap(),
            nsh_core::image::rgba_png(2, 2, &rgba)
        );

        rgba[0] = 1;
        let changed = frame_uris(&fonts, |f| f.pixels((0.0, 0.0), 2, 2, &rgba, BOUNDS));
        assert_ne!(first[0], changed[0]);
        assert_eq!(
            std::fs::read(&changed[0]).unwrap(),
            nsh_core::image::rgba_png(2, 2, &rgba)
        );

        let copy = rgba.clone();
        let copied = frame_uris(&fonts, |f| f.pixels((0.0, 0.0), 2, 2, &copy, BOUNDS));
        assert_eq!(changed[0], copied[0]);

        let reshaped = frame_uris(&fonts, |f| f.pixels((0.0, 0.0), 4, 1, &rgba, BOUNDS));
        assert_ne!(changed[0], reshaped[0]);
        assert_eq!(
            std::fs::read(&reshaped[0]).unwrap(),
            nsh_core::image::rgba_png(4, 1, &rgba)
        );

        let half = frame_uris(&fonts, |f| {
            f.with_opacity(0.5, |f| f.pixels((0.0, 0.0), 2, 2, &copy, BOUNDS));
        });
        assert_ne!(copied[0], half[0]);
        let mut half_rgba = copy.clone();
        for px in half_rgba.chunks_exact_mut(4) {
            px[3] = (f32::from(px[3]) * 0.5).round() as u8;
        }
        assert_eq!(
            std::fs::read(&half[0]).unwrap(),
            nsh_core::image::rgba_png(2, 2, &half_rgba)
        );
        let half_again = frame_uris(&fonts, |f| {
            f.with_opacity(0.5, |f| f.pixels((0.0, 0.0), 2, 2, &copy, BOUNDS));
        });
        assert_eq!(half[0], half_again[0]);

        let scaled = frame_uris(&fonts, |f| {
            f.pixels_scaled(Rect::new(0.0, 0.0, 4.0, 4.0), 2, 2, &rgba, BOUNDS);
        });
        rgba[0] = 2;
        let scaled_changed = frame_uris(&fonts, |f| {
            f.pixels_scaled(Rect::new(0.0, 0.0, 4.0, 4.0), 2, 2, &rgba, BOUNDS);
        });
        assert_ne!(scaled[0], scaled_changed[0]);
    }

    #[test]
    fn scaled_images_keep_nearest_pixels_and_reuse_by_content_and_size() {
        let fonts = fonts();
        let source = [
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
        ];
        let a = [255u8, 0, 0, 255];
        let b = [0u8, 255, 0, 255];
        let c = [0u8, 0, 255, 255];
        let d = [255u8, 255, 255, 255];
        let mut expected = Vec::new();
        for row in [[a, a, b, b], [a, a, b, b], [c, c, d, d], [c, c, d, d]] {
            for px in row {
                expected.extend_from_slice(&px);
            }
        }
        let rect = Rect::new(0.0, 0.0, 4.0, 4.0);
        let first = draw_image(&fonts, rect, 2, 2, &source, ImageFilter::Nearest);
        assert_eq!(
            std::fs::read(&first).unwrap(),
            nsh_core::image::rgba_png(4, 4, &expected)
        );
        let second = draw_image(&fonts, rect, 2, 2, &source.to_vec(), ImageFilter::Nearest);
        assert_eq!(first, second);

        let small = draw_image(
            &fonts,
            Rect::new(0.0, 0.0, 1.0, 1.0),
            2,
            2,
            &source,
            ImageFilter::Nearest,
        );
        assert_ne!(first, small);
        assert_eq!(
            std::fs::read(&small).unwrap(),
            nsh_core::image::rgba_png(1, 1, &a)
        );

        let bilinear = draw_image(&fonts, rect, 2, 2, &source, ImageFilter::Bilinear);
        assert_eq!(
            std::fs::read(&bilinear).unwrap(),
            nsh_core::image::rgba_png(2, 2, &source)
        );
        assert_ne!(first, bilinear);

        let mut changed = source;
        changed[0] = 1;
        let changed_uri = draw_image(&fonts, rect, 2, 2, &changed, ImageFilter::Nearest);
        assert_ne!(first, changed_uri);
        for offset in [0, 4, 16, 20] {
            expected[offset] = 1;
        }
        assert_eq!(
            std::fs::read(&changed_uri).unwrap(),
            nsh_core::image::rgba_png(4, 4, &expected)
        );
    }

    #[test]
    fn image_cache_bounds_entries_outputs_and_keeps_files() {
        let a: Arc<[u8]> = Arc::from([1u8, 2, 3, 255].as_slice());
        let b: Arc<[u8]> = Arc::from([4u8, 5, 6, 255].as_slice());
        let c: Arc<[u8]> = Arc::from([7u8, 8, 9, 255].as_slice());
        let a_again: Arc<[u8]> = Arc::from([1u8, 2, 3, 255].as_slice());
        assert!(!Arc::ptr_eq(&a, &a_again));

        let cache = Mutex::new(ImageCache::new(8, 2, 2));
        let uri_a = image_uri_for(&cache, 1, 1, &a, (1, 1)).unwrap();
        assert_eq!(
            image_uri_for(&cache, 1, 1, &a_again, (1, 1)).unwrap(),
            uri_a
        );
        assert_eq!(cache.lock().unwrap().entries.len(), 1);

        let uri_a2 = image_uri_for(&cache, 1, 1, &a, (2, 2)).unwrap();
        let uri_a3 = image_uri_for(&cache, 1, 1, &a, (3, 3)).unwrap();
        assert_ne!(uri_a, uri_a2);
        assert_ne!(uri_a2, uri_a3);
        assert_eq!(cache.lock().unwrap().entries[0].outputs.len(), 2);
        assert!(std::path::Path::new(&*uri_a).is_file());
        assert_eq!(
            image_uri_for(&cache, 1, 1, &a, (1, 1)).unwrap(),
            uri_a
        );
        assert_eq!(
            std::fs::read(&*uri_a).unwrap(),
            nsh_core::image::rgba_png(1, 1, &a)
        );

        let uri_b = image_uri_for(&cache, 1, 1, &b, (1, 1)).unwrap();
        assert_ne!(uri_b, uri_a);
        {
            let state = cache.lock().unwrap();
            assert_eq!(state.entries.len(), 2);
            assert_eq!(state.bytes, 8);
        }
        let uri_c = image_uri_for(&cache, 1, 1, &c, (1, 1)).unwrap();
        assert_ne!(uri_c, uri_b);
        assert!(std::path::Path::new(&*uri_c).is_file());
        {
            let mut state = cache.lock().unwrap();
            assert_eq!(state.entries.len(), 2);
            assert_eq!(state.bytes, 8);
            assert!(state.lookup(1, 1, &a, (1, 1)).is_none());
        }
        assert!(std::path::Path::new(&*uri_a).is_file());
        assert!(std::path::Path::new(&*uri_a2).is_file());
        assert!(std::path::Path::new(&*uri_a3).is_file());
        assert_eq!(
            std::fs::read(&*uri_a).unwrap(),
            nsh_core::image::rgba_png(1, 1, &a)
        );

        let big: Arc<[u8]> = Arc::from([0u8; 12].as_slice());
        let uri_big = image_uri_for(&cache, 3, 1, &big, (3, 1)).unwrap();
        assert!(std::path::Path::new(&*uri_big).is_file());
        {
            let mut state = cache.lock().unwrap();
            assert_eq!(state.entries.len(), 2);
            assert_eq!(state.bytes, 8);
            assert!(state.lookup(3, 1, &big, (3, 1)).is_none());
        }
    }

    #[test]
    fn image_cache_compares_full_content_when_fingerprint_matches() {
        let fonts = fonts();
        let mut pixels = vec![0u8; 16 * 16 * 4];
        for (i, byte) in pixels.iter_mut().enumerate() {
            *byte = (i % 251) as u8;
        }
        let original = frame_uris(&fonts, |f| f.pixels((0.0, 0.0), 16, 16, &pixels, BOUNDS));
        pixels[8] ^= 0xff;
        let changed = frame_uris(&fonts, |f| f.pixels((0.0, 0.0), 16, 16, &pixels, BOUNDS));
        assert_ne!(original[0], changed[0]);
        assert_eq!(
            std::fs::read(&changed[0]).unwrap(),
            nsh_core::image::rgba_png(16, 16, &pixels)
        );

        let shared: Arc<[u8]> = Arc::from(
            [9u8, 8, 7, 255, 6, 5, 4, 255, 3, 2, 1, 255, 0, 1, 2, 255].as_slice(),
        );
        let cache = Mutex::new(ImageCache::new(64, 4, 2));
        let square = image_uri_for(&cache, 2, 2, &shared, (2, 2)).unwrap();
        let wide = image_uri_for(&cache, 4, 1, &shared, (4, 1)).unwrap();
        assert_ne!(square, wide);
        assert_eq!(
            std::fs::read(&*wide).unwrap(),
            nsh_core::image::rgba_png(4, 1, &shared)
        );
    }

    #[test]
    fn image_uri_shares_its_cached_path() {
        let rgba = [
            10u8, 20, 30, 255, 40, 50, 60, 255, 70, 80, 90, 255, 100, 110, 120, 255,
        ];
        let first = image_uri(2, 2, &rgba);
        let second = image_uri(2, 2, &rgba);
        assert!(Arc::ptr_eq(&first, &second));
        assert!(std::path::Path::new(&*first).is_file());
        assert_eq!(
            std::fs::read(&*first).unwrap(),
            nsh_core::image::rgba_png(2, 2, &rgba)
        );
        let mut tail = vec![0u8; 17 * 13 * 4];
        let before = image_uri(17, 13, &tail);
        *tail.last_mut().unwrap() = 1;
        let after = image_uri(17, 13, &tail);
        assert_ne!(before, after);
    }
}

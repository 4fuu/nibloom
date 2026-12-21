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
    hash: u64,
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

    fn matches(&self, index: usize, width: u32, height: u32, rgba: &Arc<[u8]>) -> bool {
        let entry = &self.entries[index];
        entry.width == width
            && entry.height == height
            && entry.rgba.len() == rgba.len()
            && (Arc::ptr_eq(&entry.rgba, rgba) || entry.rgba.as_ref() == rgba.as_ref())
    }

    fn output_uri(&mut self, index: usize, out: (u32, u32)) -> Option<Arc<str>> {
        let entry = &mut self.entries[index];
        let pos = entry.outputs.iter().position(|o| o.size == out)?;
        let output = entry.outputs.remove(pos);
        let uri = Arc::clone(&output.uri);
        entry.outputs.push(output);
        Some(uri)
    }

    fn forget_uri(&mut self, uri: &str) {
        for entry in &mut self.entries {
            entry.outputs.retain(|output| &*output.uri != uri);
        }
    }

    fn lookup(
        &mut self,
        width: u32,
        height: u32,
        rgba: &Arc<[u8]>,
        out: (u32, u32),
    ) -> Result<Arc<str>, u64> {
        if !self.entries.is_empty() && self.matches(0, width, height, rgba) {
            let hash = self.entries[0].hash;
            return match self.output_uri(0, out) {
                Some(uri) => Ok(uri),
                None => Err(hash),
            };
        }
        let hash = image_hash(width, height, rgba);
        let index = self.entries.iter().enumerate().find_map(|(index, entry)| {
            (entry.width == width
                && entry.height == height
                && entry.rgba.len() == rgba.len()
                && entry.hash == hash
                && self.matches(index, width, height, rgba))
            .then_some(index)
        });
        let Some(index) = index else {
            return Err(hash);
        };
        self.touch(index);
        match self.output_uri(0, out) {
            Some(uri) => Ok(uri),
            None => Err(hash),
        }
    }

    fn remember(
        &mut self,
        width: u32,
        height: u32,
        rgba: &Arc<[u8]>,
        hash: u64,
        out: (u32, u32),
        uri: Arc<str>,
    ) {
        if self.max_entries == 0 || self.max_outputs == 0 || rgba.len() > self.max_bytes {
            return;
        }
        let index = self.entries.iter().enumerate().find_map(|(index, entry)| {
            (entry.width == width
                && entry.height == height
                && entry.rgba.len() == rgba.len()
                && entry.hash == hash
                && self.matches(index, width, height, rgba))
            .then_some(index)
        });
        let index = match index {
            Some(index) => {
                self.touch(index);
                0
            }
            None => {
                while !self.entries.is_empty()
                    && (self.entries.len() >= self.max_entries
                        || self.bytes + rgba.len() > self.max_bytes)
                {
                    if let Some(old) = self.entries.pop() {
                        self.bytes -= old.rgba.len();
                    }
                }
                self.bytes += rgba.len();
                self.entries.insert(
                    0,
                    CachedImage {
                        width,
                        height,
                        hash,
                        rgba: Arc::clone(rgba),
                        outputs: Vec::new(),
                    },
                );
                0
            }
        };
        let entry = &mut self.entries[index];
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

use std::collections::hash_map::DefaultHasher;
use std::hash::Hasher;
use std::sync::atomic::{AtomicU64, Ordering};

fn image_hash_state(width: u32, height: u32, len: usize) -> DefaultHasher {
    let mut hasher = DefaultHasher::new();
    hasher.write_u32(width);
    hasher.write_u32(height);
    hasher.write_usize(len);
    hasher
}

fn image_file_ready(path: &std::path::Path) -> bool {
    std::fs::metadata(path).is_ok_and(|meta| meta.is_file() && meta.len() > 0)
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
    let mut hasher = image_hash_state(width, height, rgba.len());
    hasher.write(rgba);
    hasher.finish()
}

static IMAGE_TEMP: AtomicU64 = AtomicU64::new(0);

fn image_dir() -> std::path::PathBuf {
    std::env::temp_dir().join("nibloom-cpui-render")
}

fn write_image_file(path: &std::path::Path, png: &[u8]) -> bool {
    let Some(dir) = path.parent() else {
        return false;
    };
    let tmp = dir.join(format!(
        ".image-{}-{}.tmp",
        std::process::id(),
        IMAGE_TEMP.fetch_add(1, Ordering::Relaxed)
    ));
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .and_then(|mut file| {
            use std::io::Write;
            file.write_all(png)
        });
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
        return false;
    }
    if std::fs::rename(&tmp, path).is_ok() {
        return true;
    }
    let _ = std::fs::remove_file(&tmp);
    image_file_ready(path)
}

fn image_uri(width: u32, height: u32, rgba: &[u8]) -> Option<Arc<str>> {
    image_uri_in(&image_dir(), width, height, rgba)
}

fn image_uri_in(
    dir: &std::path::Path,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> Option<Arc<str>> {
    let hash = image_hash(width, height, rgba);
    image_uri_hashed(dir, width, height, rgba, hash)
}

fn image_uri_hashed(
    dir: &std::path::Path,
    width: u32,
    height: u32,
    rgba: &[u8],
    hash: u64,
) -> Option<Arc<str>> {
    let cached = IMAGE_FILES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&hash)
        .cloned();
    if let Some(uri) = cached {
        if image_file_ready(std::path::Path::new(&*uri)) {
            return Some(uri);
        }
        let mut files = IMAGE_FILES.lock().unwrap_or_else(|e| e.into_inner());
        if files.get(&hash).is_some_and(|current| Arc::ptr_eq(current, &uri)) {
            files.remove(&hash);
        }
    }
    std::fs::create_dir_all(dir).ok()?;
    let path = dir.join(format!("image-{hash:016x}.png"));
    if !image_file_ready(&path) {
        let png = nsh_core::image::rgba_png(width, height, rgba);
        if !write_image_file(&path, &png) {
            return None;
        }
    }
    let uri: Arc<str> = Arc::from(path.to_string_lossy().as_ref());
    let mut files = IMAGE_FILES.lock().unwrap_or_else(|e| e.into_inner());
    if files.len() >= IMAGE_FILES_MAX {
        files.clear();
    }
    let uri = Arc::clone(files.entry(hash).or_insert(uri));
    Some(uri)
}

fn image_uri_for(
    cache: &Mutex<ImageCache>,
    width: u32,
    height: u32,
    rgba: &Arc<[u8]>,
    out: (u32, u32),
) -> Option<Arc<str>> {
    image_uri_for_in(cache, &image_dir(), width, height, rgba, out)
}

fn image_uri_for_in(
    cache: &Mutex<ImageCache>,
    dir: &std::path::Path,
    width: u32,
    height: u32,
    rgba: &Arc<[u8]>,
    out: (u32, u32),
) -> Option<Arc<str>> {
    let lookup = {
        let mut cache = cache.lock().unwrap_or_else(|e| e.into_inner());
        cache.lookup(width, height, rgba, out)
    };
    let hash = match lookup {
        Ok(uri) => {
            if image_file_ready(std::path::Path::new(&*uri)) {
                return Some(uri);
            }
            {
                let mut cache = cache.lock().unwrap_or_else(|e| e.into_inner());
                cache.forget_uri(&uri);
            }
            image_hash(width, height, rgba)
        }
        Err(hash) => hash,
    };
    let uri = if out == (width, height) {
        image_uri_hashed(dir, width, height, rgba, hash)?
    } else {
        let need = (width as usize) * (height as usize) * 4;
        if rgba.len() < need {
            return None;
        }
        let scaled = resample_nearest(&rgba[..need], width, height, out.0, out.1);
        image_uri_in(dir, out.0, out.1, &scaled)?
    };
    {
        let mut cache = cache.lock().unwrap_or_else(|e| e.into_inner());
        cache.remember(width, height, rgba, hash, out, Arc::clone(&uri));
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
mod image_tests;

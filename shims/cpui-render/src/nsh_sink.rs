//! Records scene operations into an NSH `Painter`.

use std::collections::hash_map::DefaultHasher;
use std::hash::Hasher;
use std::io::Write;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use nsh_core::canvas::{
    CanvasFont, CanvasGradient, CanvasImage, CanvasOp, FillRule as NshFillRule,
    LineCap as NshLineCap, LineJoin as NshLineJoin, Num, Paint as NshPaint, PathOp,
};
use nsh_core::color::Hsla;
use nsh_core::element::Painter as NshPainter;
use nsh_core::geometry::{bounds as nsh_bounds, point, px, size, Percentage, Points, ScaledPixels};
use nsh_core::Color as NshColor;

use crate::frame::{shadow_layers, ImageFilter, SceneKind, SceneOp};
use crate::text::FontSystem;
use crate::vector::Path;
use crate::frame::RoundedClip;
use crate::{Color, ColorStop, Corners, GradientShape, LineCap, LineJoin, Rect};

#[derive(Clone, Default)]
struct CanvasState {
    font: Option<Arc<str>>,
    fill: Option<Color>,
    stroke: Option<Color>,
    line_width: Option<f32>,
    cap: Option<NshLineCap>,
    join: Option<NshLineJoin>,
    miter_limit: Option<f32>,
    dash: Option<Arc<[Points]>>,
    dash_offset: Option<f32>,
    transformed: bool,
}

/// A canvas recording sink that skips repeated state changes.
struct Sink {
    painter: NshPainter,
    state: CanvasState,
    stack: Vec<CanvasState>,
    rect_device_scale: Option<f64>,
}

fn plain_rect_scale(factor: f32, density: f32) -> Option<f64> {
    if !(factor.is_finite() && factor > 0.0 && density.is_finite() && density > 0.0) {
        return None;
    }
    let scale = f64::from(density) / f64::from(factor);
    (scale.is_finite() && scale >= 1.0 && scale.fract() == 0.0).then_some(scale)
}

impl Sink {
    fn new(painter: NshPainter, factor: f32, density: f32) -> Self {
        Sink {
            painter,
            state: CanvasState::default(),
            stack: Vec::new(),
            rect_device_scale: plain_rect_scale(factor, density),
        }
    }

    fn finish(self) -> NshPainter {
        self.painter
    }

    fn op(mut self, op: CanvasOp) -> Self {
        match &op {
            CanvasOp::Save => self.stack.push(self.state.clone()),
            CanvasOp::Restore => {
                if let Some(state) = self.stack.pop() {
                    self.state = state;
                }
            }
            CanvasOp::Font(_) => self.state.font = None,
            CanvasOp::FillStyle(_) => self.state.fill = None,
            CanvasOp::StrokeStyle(_) => self.state.stroke = None,
            CanvasOp::LineWidth(_) => self.state.line_width = None,
            CanvasOp::LineCap(_) => self.state.cap = None,
            CanvasOp::LineJoin(_) => self.state.join = None,
            CanvasOp::MiterLimit(_) => self.state.miter_limit = None,
            CanvasOp::LineDash(_) => self.state.dash = None,
            CanvasOp::LineDashOffset(_) => self.state.dash_offset = None,
            CanvasOp::Translate(..)
            | CanvasOp::Scale(..)
            | CanvasOp::Rotate(_)
            | CanvasOp::Transform(_)
            | CanvasOp::SetTransform(_) => self.state.transformed = true,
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
        if self.state.fill == Some(color) {
            return self;
        }
        self = self.op(CanvasOp::FillStyle(NshPaint::Color(color.to_nsh())));
        self.state.fill = Some(color);
        self
    }

    fn stroke_color(mut self, color: Color) -> Self {
        if self.state.stroke == Some(color) {
            return self;
        }
        self = self.op(CanvasOp::StrokeStyle(NshPaint::Color(color.to_nsh())));
        self.state.stroke = Some(color);
        self
    }

    fn line_width(mut self, width: f32) -> Self {
        if !(width > 0.0 && width.is_finite()) || self.state.line_width == Some(width) {
            return self;
        }
        self = self.op(CanvasOp::LineWidth(Num::Const(width)));
        self.state.line_width = Some(width);
        self
    }

    fn line_cap(mut self, cap: NshLineCap) -> Self {
        if self.state.cap == Some(cap) {
            return self;
        }
        self = self.op(CanvasOp::LineCap(cap));
        self.state.cap = Some(cap);
        self
    }

    fn line_join(mut self, join: NshLineJoin) -> Self {
        if self.state.join == Some(join) {
            return self;
        }
        self = self.op(CanvasOp::LineJoin(join));
        self.state.join = Some(join);
        self
    }

    fn miter_limit(mut self, limit: f32) -> Self {
        if self.state.miter_limit == Some(limit) {
            return self;
        }
        self = self.op(CanvasOp::MiterLimit(limit));
        self.state.miter_limit = Some(limit);
        self
    }

    fn line_dash(mut self, dashes: Arc<[Points]>) -> Self {
        if self.state.dash.as_deref() == Some(dashes.as_ref()) {
            return self;
        }
        self = self.op(CanvasOp::LineDash(Arc::clone(&dashes)));
        self.state.dash = Some(dashes);
        self
    }

    fn line_dash_offset(mut self, offset: f32) -> Self {
        if self.state.dash_offset == Some(offset) {
            return self;
        }
        self = self.op(CanvasOp::LineDashOffset(Num::Const(offset)));
        self.state.dash_offset = Some(offset);
        self
    }

    fn font_css(mut self, css: &Arc<str>) -> Self {
        if self
            .state
            .font
            .as_ref()
            .is_some_and(|font| font.as_ref() == css.as_ref())
        {
            return self;
        }
        if let Some(font) = CanvasFont::parse(css) {
            self = self.op(CanvasOp::Font(font));
            self.state.font = Some(Arc::clone(css));
        }
        self
    }

    fn plain_rect_args(&self, rect: Rect, radii: Corners, factor: f32) -> Option<[Num; 4]> {
        if self.state.transformed {
            return None;
        }
        exact_rect_args(rect, radii, factor, self.rect_device_scale?)
    }

    fn rect_path_ops(&self, rect: Rect, factor: f32) -> Arc<[PathOp]> {
        if let Some([x, y, w, h]) = self.plain_rect_args(rect, Corners::default(), factor) {
            Arc::from([PathOp::Rect([x, y, w, h])])
        } else {
            plain_rect_path(rect, factor)
        }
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

fn plain_rect_path(rect: Rect, factor: f32) -> Arc<[PathOp]> {
    let scaled = |v: f32| Num::Const((v + 0.0) * factor);
    let (x0, y0) = (scaled(rect.x), scaled(rect.y));
    let (x1, y1) = (scaled(rect.right()), scaled(rect.bottom()));
    Arc::from([
        PathOp::MoveTo(x0, y0),
        PathOp::LineTo(x1, y0),
        PathOp::LineTo(x1, y1),
        PathOp::LineTo(x0, y1),
        PathOp::LineTo(x0, y0),
        PathOp::Close,
    ])
}

fn zero_radii(radii: Corners) -> bool {
    radii.to_array().into_iter().all(|r| r <= 0.0)
}

fn cairo_fixed(v: f32, device_scale: f64) -> Option<i64> {
    let fixed = f64::from(v) * device_scale * 256.0;
    if !fixed.is_finite() || fixed.abs() > 100_000_000.0 {
        return None;
    }
    Some(fixed.round_ties_even() as i64)
}

fn exact_rect_args(
    rect: Rect,
    radii: Corners,
    factor: f32,
    device_scale: f64,
) -> Option<[Num; 4]> {
    if !zero_radii(radii)
        || !(rect.w > 0.0 && rect.h > 0.0)
        || !(rect.x.is_finite() && rect.y.is_finite() && rect.w.is_finite() && rect.h.is_finite())
    {
        return None;
    }
    let x = (rect.x + 0.0) * factor;
    let y = (rect.y + 0.0) * factor;
    let w = rect.w * factor;
    let h = rect.h * factor;
    let right = (rect.right() + 0.0) * factor;
    let bottom = (rect.bottom() + 0.0) * factor;
    if !(x.is_finite() && y.is_finite() && w.is_finite() && h.is_finite()
        && right.is_finite() && bottom.is_finite())
        || !(w > 0.0 && h > 0.0)
    {
        return None;
    }
    if f64::from(x) + f64::from(w) != f64::from(right)
        || f64::from(y) + f64::from(h) != f64::from(bottom)
    {
        return None;
    }
    // Cairo's rectangle uses relative edges quantized separately from its
    // origin, while the old path quantizes each corner. Use the rectangle
    // only when both produce the same fixed-point corners.
    let fx = cairo_fixed(x, device_scale)?;
    let fy = cairo_fixed(y, device_scale)?;
    let fw = cairo_fixed(w, device_scale)?;
    let fh = cairo_fixed(h, device_scale)?;
    let fright = cairo_fixed(right, device_scale)?;
    let fbottom = cairo_fixed(bottom, device_scale)?;
    if fx + fw != fright || fy + fh != fbottom {
        return None;
    }
    Some([Num::Const(x), Num::Const(y), Num::Const(w), Num::Const(h)])
}

fn fill_rect_or_rounded(p: Painter, rect: Rect, radii: Corners, factor: f32) -> Painter {
    if let Some(args) = p.plain_rect_args(rect, radii, factor) {
        push(p, CanvasOp::FillRect(args))
    } else {
        push(
            p,
            CanvasOp::Fill(
                Some(rounded_path(rect, radii, factor)),
                NshFillRule::NonZero,
            ),
        )
    }
}

fn set_fill(p: Painter, color: Color) -> Painter {
    p.fill_color(color)
}

fn set_stroke(p: Painter, color: Color) -> Painter {
    p.stroke_color(color)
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
    if zero_radii(radii) {
        plain_rect_path(rect, factor)
    } else {
        path_ops_rounded(rect, radii, factor)
    }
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
        let clip_path = p.rect_path_ops(op.clip_rect, factor);
        p = push(
            p,
            CanvasOp::Clip(Some(clip_path), NshFillRule::NonZero),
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
        if entry.width != width || entry.height != height || entry.rgba.len() != rgba.len() {
            return false;
        }
        if Arc::ptr_eq(&entry.rgba, rgba) {
            return true;
        }
        crate::stats::image_compare(entry.rgba.len() as u64);
        entry.rgba.as_ref() == rgba.as_ref()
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

fn image_file_ready(path: &std::path::Path) -> bool {
    let started = crate::stats::start();
    let ready = std::fs::metadata(path).is_ok_and(|meta| meta.is_file() && meta.len() > 0);
    crate::stats::image_stat(crate::stats::elapsed_ns(started));
    ready
}

fn resample_nearest(rgba: &[u8], width: u32, height: u32, tw: u32, th: u32) -> Vec<u8> {
    let started = crate::stats::start();
    let result = resample_nearest_inner(rgba, width, height, tw, th);
    crate::stats::image_scale(crate::stats::elapsed_ns(started));
    result
}

fn resample_nearest_inner(rgba: &[u8], width: u32, height: u32, tw: u32, th: u32) -> Vec<u8> {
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

fn image_hash(width: u32, height: u32, rgba: &[u8]) -> u64 {
    let started = crate::stats::start();
    let mut hasher = DefaultHasher::new();
    hasher.write_u32(width);
    hasher.write_u32(height);
    hasher.write_usize(rgba.len());
    hasher.write(rgba);
    let hash = hasher.finish();
    crate::stats::image_hash(rgba.len() as u64, crate::stats::elapsed_ns(started));
    hash
}

const CRC_TABLES: [[u32; 256]; 8] = {
    let mut tables = [[0u32; 256]; 8];
    let mut n = 0usize;
    while n < 256 {
        let mut c = n as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 == 1 {
                0xedb8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
            k += 1;
        }
        tables[0][n] = c;
        n += 1;
    }
    let mut k = 1usize;
    while k < 8 {
        let mut n = 0usize;
        while n < 256 {
            let prev = tables[k - 1][n];
            tables[k][n] = tables[0][(prev & 0xff) as usize] ^ (prev >> 8);
            n += 1;
        }
        k += 1;
    }
    tables
};

fn crc32_update(mut crc: u32, mut bytes: &[u8]) -> u32 {
    let t = &CRC_TABLES;
    while bytes.len() >= 8 {
        let one = u32::from_le_bytes(bytes[..4].try_into().unwrap());
        let two = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
        crc ^= one;
        crc = t[7][(crc & 0xff) as usize]
            ^ t[6][((crc >> 8) & 0xff) as usize]
            ^ t[5][((crc >> 16) & 0xff) as usize]
            ^ t[4][((crc >> 24) & 0xff) as usize]
            ^ t[3][(two & 0xff) as usize]
            ^ t[2][((two >> 8) & 0xff) as usize]
            ^ t[1][((two >> 16) & 0xff) as usize]
            ^ t[0][((two >> 24) & 0xff) as usize];
        bytes = &bytes[8..];
    }
    for &byte in bytes {
        let index = ((crc ^ u32::from(byte)) & 0xff) as usize;
        crc = t[0][index] ^ (crc >> 8);
    }
    crc
}

fn crc32(parts: &[&[u8]]) -> u32 {
    let mut crc = !0u32;
    for part in parts {
        crc = crc32_update(crc, part);
    }
    !crc
}

fn adler32(bytes: &[u8]) -> u32 {
    const NMAX: usize = 5500;
    let mut a = 1u64;
    let mut b = 0u64;
    for chunk in bytes.chunks(NMAX) {
        for &byte in chunk {
            a += u64::from(byte);
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    (((b % 65521) << 16) | (a % 65521)) as u32
}

fn write_png_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    out.extend_from_slice(&crc32(&[kind, data]).to_be_bytes());
}

/// Uncompressed RGBA PNG, byte-identical to `nsh_core::image::rgba_png` but
/// written with slice copies and tight checksum loops.
fn fast_rgba_png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let row = width as usize * 4;
    let raw_len = (row + 1) * height as usize;
    let mut raw = vec![0u8; raw_len];
    if row > 0 {
        for (src, dst) in rgba
            .chunks_exact(row)
            .take(height as usize)
            .zip(raw.chunks_exact_mut(row + 1))
        {
            dst[1..].copy_from_slice(src);
        }
    }
    let blocks = raw_len.div_ceil(0xffff);
    let mut zlib = Vec::with_capacity(raw_len + blocks * 5 + 6);
    zlib.extend_from_slice(&[0x78, 0x01]);
    let mut offset = 0usize;
    while offset < raw_len {
        let n = (raw_len - offset).min(0xffff);
        let last = offset + n == raw_len;
        zlib.push(u8::from(last));
        zlib.extend_from_slice(&(n as u16).to_le_bytes());
        zlib.extend_from_slice(&(!(n as u16)).to_le_bytes());
        zlib.extend_from_slice(&raw[offset..offset + n]);
        offset += n;
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());
    let mut out = Vec::with_capacity(zlib.len() + 57);
    out.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    let mut ihdr = [0u8; 13];
    ihdr[..4].copy_from_slice(&width.to_be_bytes());
    ihdr[4..8].copy_from_slice(&height.to_be_bytes());
    ihdr[8..].copy_from_slice(&[8, 6, 0, 0, 0]);
    write_png_chunk(&mut out, b"IHDR", &ihdr);
    write_png_chunk(&mut out, b"IDAT", &zlib);
    write_png_chunk(&mut out, b"IEND", &[]);
    out
}

static IMAGE_TEMP: AtomicU64 = AtomicU64::new(0);

fn image_dir() -> std::path::PathBuf {
    std::env::temp_dir().join("nibloom-cpui-render")
}

fn write_image_file(path: &std::path::Path, png: &[u8]) -> bool {
    let started = crate::stats::start();
    let written = write_image_file_inner(path, png);
    if written {
        crate::stats::image_write(png.len() as u64, crate::stats::elapsed_ns(started));
    }
    written
}

fn write_image_file_inner(path: &std::path::Path, png: &[u8]) -> bool {
    let Some(dir) = path.parent() else {
        return false;
    };
    let tmp = dir.join(format!(
        ".image-{}-{}.tmp",
        std::process::id(),
        IMAGE_TEMP.fetch_add(1, Ordering::Relaxed)
    ));
    let mut file = match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
    {
        Ok(file) => file,
        Err(_) => return false,
    };
    let written = file.write_all(png);
    drop(file);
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

fn image_uri(
    dir: &std::path::Path,
    width: u32,
    height: u32,
    rgba: &[u8],
    hash: u64,
) -> Option<Arc<str>> {
    std::fs::create_dir_all(dir).ok()?;
    let path = dir.join(format!("image-{hash:016x}.png"));
    if !image_file_ready(&path) {
        let started = crate::stats::start();
        let png = fast_rgba_png(width, height, rgba);
        crate::stats::image_encode(crate::stats::elapsed_ns(started));
        if !write_image_file(&path, &png) {
            return None;
        }
    }
    Some(Arc::from(path.to_string_lossy().as_ref()))
}

fn image_uri_for_in(
    cache: &Mutex<ImageCache>,
    dir: &std::path::Path,
    width: u32,
    height: u32,
    rgba: &Arc<[u8]>,
    out: (u32, u32),
) -> Option<Arc<str>> {
    let started = crate::stats::start();
    let result = image_uri_for_in_inner(cache, dir, width, height, rgba, out);
    crate::stats::image_uri_time(crate::stats::elapsed_ns(started));
    result
}

fn image_uri_for_in_inner(
    cache: &Mutex<ImageCache>,
    dir: &std::path::Path,
    width: u32,
    height: u32,
    rgba: &Arc<[u8]>,
    out: (u32, u32),
) -> Option<Arc<str>> {
    let limit = cache.lock().unwrap_or_else(|e| e.into_inner()).max_bytes;
    if out != (width, height) && rgba.len() > limit {
        let need = (width as usize) * (height as usize) * 4;
        if rgba.len() < need {
            return None;
        }
        let scaled = resample_nearest(&rgba[..need], width, height, out.0, out.1);
        let hash = image_hash(out.0, out.1, &scaled);
        let uri = image_uri(dir, out.0, out.1, &scaled, hash)?;
        crate::stats::image_miss();
        return Some(uri);
    }
    let lookup = {
        let mut cache = cache.lock().unwrap_or_else(|e| e.into_inner());
        cache.lookup(width, height, rgba, out)
    };
    let hash = match lookup {
        Ok(uri) => {
            if image_file_ready(std::path::Path::new(&*uri)) {
                crate::stats::image_hit();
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
        image_uri(dir, width, height, rgba, hash)?
    } else {
        let need = (width as usize) * (height as usize) * 4;
        if rgba.len() < need {
            return None;
        }
        let scaled = resample_nearest(&rgba[..need], width, height, out.0, out.1);
        let out_hash = image_hash(out.0, out.1, &scaled);
        image_uri(dir, out.0, out.1, &scaled, out_hash)?
    };
    {
        let mut cache = cache.lock().unwrap_or_else(|e| e.into_inner());
        cache.remember(width, height, rgba, hash, out, Arc::clone(&uri));
    }
    crate::stats::image_miss();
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
        Sink::new(painter, factor, density),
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
            fill_rect_or_rounded(p, area, *radii, factor)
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
            p = p.line_width(style.width * factor);
            p = p.line_cap(style.cap.to_nsh());
            p = p.line_join(style.join.to_nsh());
            p = p.miter_limit(style.miter_limit.max(1.0));
            let dashes: Arc<[Points]> = if style.dashes.len() >= 2
                && style.dashes.len() % 2 == 0
            {
                style.dashes.iter().map(|d| px(d * factor)).collect()
            } else {
                Arc::from([])
            };
            p = p.line_dash(dashes);
            p = p.line_dash_offset(style.dash_offset * factor);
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
            p = p.line_width(width * factor);
            p = p.line_cap(NshLineCap::Round);
            p = p.line_join(NshLineJoin::Round);
            p = p.line_dash(Arc::from([]));
            push(p, CanvasOp::Stroke(Some(path.to_nsh_ops(factor).into())))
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
            fill_rect_or_rounded(p, area, *radii, factor)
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
                p = fill_rect_or_rounded(p, layer_rect, layer_radii, factor);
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
            crate::stats::image_op();
            let Some(uri) =
                image_uri_for_in(&IMAGE_CACHE, &image_dir(), *width, *height, rgba, out)
            else {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::{FrameEnd, OwnedStrokeStyle};
    use crate::{Capture, Frame};
    use nsh_core::canvas::Drawing;
    use nsh_core::element::Painter as NshPainter;

    fn op(kind: SceneKind, bounds: Rect) -> SceneOp {
        SceneOp {
            clip_rect: bounds,
            round_clips: Arc::from([]),
            shift: (0.0, 0.0),
            kind,
        }
    }

    fn replay_drawing_at(
        ops: &[SceneOp],
        factor: f32,
        density: f32,
        bounds: Rect,
    ) -> Drawing {
        let fonts = FontSystem::new(&crate::FontSet::default()).unwrap();
        replay(NshPainter::new(), ops, &fonts, factor, density, bounds).finish()
    }

    fn replay_drawing(ops: &[SceneOp], factor: f32, bounds: Rect) -> Drawing {
        replay_drawing_at(ops, factor, 1.0, bounds)
    }

    fn count(drawing: &Drawing, f: impl Fn(&CanvasOp) -> bool) -> usize {
        drawing.ops.iter().filter(|op| f(*op)).count()
    }

    fn style(
        width: f32,
        cap: LineCap,
        join: LineJoin,
        miter_limit: f32,
        dashes: Vec<f32>,
        dash_offset: f32,
    ) -> OwnedStrokeStyle {
        OwnedStrokeStyle {
            width,
            cap,
            join,
            miter_limit,
            dashes,
            dash_offset,
        }
    }

    fn stroke_path_op(
        bounds: Rect,
        color: Color,
        style: OwnedStrokeStyle,
    ) -> SceneOp {
        let mut path = Path::new();
        path.move_to(2.0, 2.0);
        path.line_to(20.0, 2.0);
        op(
            SceneKind::StrokePath {
                path,
                offset: (0.0, 0.0),
                style,
                color,
            },
            bounds,
        )
    }

    fn stroke_shapes_op(bounds: Rect, color: Color, width: f32) -> SceneOp {
        op(
            SceneKind::StrokeShapes {
                shapes: vec![crate::Stroke::Line(2.0, 2.0, 20.0, 2.0)],
                width,
                color,
            },
            bounds,
        )
    }

    #[test]
    fn plain_rects_use_fill_rect_without_paths() {
        let bounds = Rect::new(0.0, 0.0, 200.0, 100.0);
        let color = Color::hex(0x112233);
        let ops = vec![
            op(
                SceneKind::Rect {
                    rect: Rect::new(4.0, 6.0, 30.0, 20.0),
                    radii: Corners::default(),
                    color,
                },
                bounds,
            ),
            op(
                SceneKind::Rect {
                    rect: Rect::new(40.0, 6.0, 30.0, 20.0),
                    radii: Corners::default(),
                    color,
                },
                bounds,
            ),
            op(
                SceneKind::Rect {
                    rect: Rect::new(4.0, 30.0, 30.0, 20.0),
                    radii: Corners::all(4.0),
                    color,
                },
                bounds,
            ),
            op(
                SceneKind::Rect {
                    rect: Rect::new(0.1, 0.2, 0.2, 0.1),
                    radii: Corners::default(),
                    color,
                },
                bounds,
            ),
        ];
        let drawing = replay_drawing(&ops, 1.0, bounds);
        let fill_rects: Vec<[Num; 4]> = drawing
            .ops
            .iter()
            .filter_map(|op| match op {
                CanvasOp::FillRect(rect) => Some(*rect),
                _ => None,
            })
            .collect();
        assert_eq!(
            fill_rects,
            vec![
                [Num::Const(4.0), Num::Const(6.0), Num::Const(30.0), Num::Const(20.0)],
                [Num::Const(40.0), Num::Const(6.0), Num::Const(30.0), Num::Const(20.0)],
            ]
        );
        let fills: Vec<usize> = drawing
            .ops
            .iter()
            .filter_map(|op| match op {
                CanvasOp::Fill(Some(path), _) => Some(path.len()),
                _ => None,
            })
            .collect();
        assert_eq!(fills.len(), 2);
        assert!(fills[0] > 6);
        assert_eq!(fills[1], 6);
        assert_eq!(
            count(&drawing, |op| matches!(op, CanvasOp::FillStyle(_))),
            1
        );
    }

    #[test]
    fn plain_rect_path_matches_the_zero_radius_path() {
        for rect in [
            Rect::new(0.1, 0.2, 0.3, 0.4),
            Rect::new(4.0, 6.0, 30.0, 20.0),
            Rect::new(-2.5, 7.25, 0.1, 3.3),
        ] {
            for factor in [1.0, 1.25, 2.0] {
                let expected = path_ops_rounded(rect, Corners::default(), factor);
                assert_eq!(plain_rect_path(rect, factor), expected, "{rect:?} x {factor}");
                assert_eq!(
                    rounded_path(rect, Corners::all(-1.0), factor),
                    expected,
                    "{rect:?} x {factor}"
                );
            }
        }
    }

    #[test]
    fn fixed_rounding_mismatch_uses_old_paths() {
        let bounds = Rect::new(0.0, 0.0, 64.0, 64.0);
        let color = Color::hex(0xffffff);
        let mismatched = Rect::new(0.2, 0.1, 0.2, 0.1);
        let mut mismatched_op = op(
            SceneKind::Rect {
                rect: mismatched,
                radii: Corners::default(),
                color,
            },
            bounds,
        );
        mismatched_op.clip_rect = mismatched;
        let drawing = replay_drawing(&[mismatched_op], 1.0, bounds);
        assert_eq!(count(&drawing, |op| matches!(op, CanvasOp::FillRect(_))), 0);
        let fills: Vec<usize> = drawing
            .ops
            .iter()
            .filter_map(|op| match op {
                CanvasOp::Fill(Some(path), _) => Some(path.len()),
                _ => None,
            })
            .collect();
        assert_eq!(fills, vec![6]);
        let clip_path = drawing
            .ops
            .iter()
            .find_map(|op| match op {
                CanvasOp::Clip(Some(path), NshFillRule::NonZero) => Some(Arc::clone(path)),
                _ => None,
            })
            .expect("clip path");
        assert_eq!(clip_path.len(), 6);
        assert!(matches!(clip_path[0], PathOp::MoveTo(..)));

        let aligned = Rect::new(0.25, 0.25, 0.5, 0.5);
        let mut aligned_op = op(
            SceneKind::Rect {
                rect: aligned,
                radii: Corners::default(),
                color,
            },
            bounds,
        );
        aligned_op.clip_rect = aligned;
        let drawing = replay_drawing(&[aligned_op], 1.0, bounds);
        assert_eq!(count(&drawing, |op| matches!(op, CanvasOp::FillRect(_))), 1);
        let clip_path = drawing
            .ops
            .iter()
            .find_map(|op| match op {
                CanvasOp::Clip(Some(path), NshFillRule::NonZero) => Some(Arc::clone(path)),
                _ => None,
            })
            .expect("clip path");
        assert_eq!(
            clip_path.as_ref(),
            &[PathOp::Rect([
                Num::Const(0.25),
                Num::Const(0.25),
                Num::Const(0.5),
                Num::Const(0.5),
            ])]
        );
    }

    #[test]
    fn non_integer_dpi_uses_old_paths() {
        let bounds = Rect::new(0.0, 0.0, 64.0, 64.0);
        let rect = Rect::new(4.0, 10.0, 4.0, 20.0);
        let color = Color::hex(0xffffff);
        let mut clipped_op = op(
            SceneKind::Rect {
                rect,
                radii: Corners::default(),
                color,
            },
            bounds,
        );
        clipped_op.clip_rect = rect;
        for density in [1.1, 1.25, 1.5] {
            let drawing = replay_drawing_at(&[clipped_op.clone()], 1.0, density, bounds);
            assert_eq!(
                count(&drawing, |op| matches!(op, CanvasOp::FillRect(_))),
                0,
                "density {density}"
            );
            let fills: Vec<usize> = drawing
                .ops
                .iter()
                .filter_map(|op| match op {
                    CanvasOp::Fill(Some(path), _) => Some(path.len()),
                    _ => None,
                })
                .collect();
            assert_eq!(fills, vec![6], "density {density}");
            let clip_path = drawing
                .ops
                .iter()
                .find_map(|op| match op {
                    CanvasOp::Clip(Some(path), NshFillRule::NonZero) => Some(Arc::clone(path)),
                    _ => None,
                })
                .expect("clip path");
            assert_eq!(clip_path.len(), 6, "density {density}");
            assert!(matches!(clip_path[0], PathOp::MoveTo(..)), "density {density}");
        }

        let drawing = replay_drawing_at(&[clipped_op], 1.0, 2.0, bounds);
        assert_eq!(count(&drawing, |op| matches!(op, CanvasOp::FillRect(_))), 1);
        let clip_path = drawing
            .ops
            .iter()
            .find_map(|op| match op {
                CanvasOp::Clip(Some(path), NshFillRule::NonZero) => Some(Arc::clone(path)),
                _ => None,
            })
            .expect("clip path");
        assert_eq!(
            clip_path.as_ref(),
            &[PathOp::Rect([
                Num::Const(4.0),
                Num::Const(10.0),
                Num::Const(4.0),
                Num::Const(20.0),
            ])]
        );
    }

    #[test]
    fn nested_blend_uses_old_paths_for_rects_and_clips() {
        let fonts = FontSystem::new(&crate::FontSet::default()).unwrap();
        let bounds = Rect::new(0.0, 0.0, 64.0, 64.0);
        let rect = Rect::new(4.0, 10.0, 4.0, 20.0);
        let color = Color::hex(0xffffff).alpha(0.5);
        let k = 0.95_f32 + 0.05_f32 * 0.5;
        assert_eq!(k, 0.974999964237_f32);
        let inner = {
            let mut frame = Frame::new(
                &fonts,
                Some(NshPainter::new()),
                None,
                true,
                1.0,
                bounds,
                None,
                1.0,
            );
            let mut capture = Capture::default();
            frame.capture_draw(bounds, &mut capture, |frame| {
                frame.rect_clipped(rect, 0.0, color, rect);
            });
            capture
        };
        let outer = {
            let mut frame = Frame::new(
                &fonts,
                Some(NshPainter::new()),
                None,
                true,
                1.0,
                bounds,
                None,
                1.0,
            );
            let mut capture = Capture::default();
            frame.capture_draw(bounds, &mut capture, |frame| {
                frame.blend(&inner, 0.0, 0.5, k);
            });
            capture
        };
        let mut frame = Frame::new(
            &fonts,
            Some(NshPainter::new()),
            None,
            true,
            1.0,
            bounds,
            None,
            1.0,
        );
        frame.blend(&outer, 0.0, 0.5, k);
        frame.rect_clipped(rect, 0.0, color, rect);
        let FrameEnd::Nsh(drawing) = frame.finish() else {
            panic!("expected an NSH drawing");
        };

        let mut transformed = false;
        let mut stack = Vec::new();
        let mut inside_fills = 0;
        let mut inside_clips = 0;
        let mut outside_fill_rects = 0;
        let mut outside_rect_clips = 0;
        let mut scales = Vec::new();
        let mut translates = Vec::new();
        for op in &drawing.ops {
            match op {
                CanvasOp::Save => stack.push(transformed),
                CanvasOp::Restore => {
                    if let Some(previous) = stack.pop() {
                        transformed = previous;
                    }
                }
                CanvasOp::Translate(Num::Const(x), Num::Const(y)) => {
                    translates.push((*x, *y));
                    transformed = true;
                }
                CanvasOp::Scale(Num::Const(x), Num::Const(y)) => {
                    scales.push((*x, *y));
                    transformed = true;
                }
                CanvasOp::Rotate(_) | CanvasOp::Transform(_) | CanvasOp::SetTransform(_) => {
                    transformed = true;
                }
                CanvasOp::FillRect(rect) => {
                    assert!(!transformed, "FillRect inside a Blend transform: {rect:?}");
                    outside_fill_rects += 1;
                }
                CanvasOp::Fill(Some(path), _) if transformed => {
                    inside_fills += 1;
                    assert_eq!(path.len(), 6);
                }
                CanvasOp::Clip(Some(path), _) => {
                    if transformed {
                        inside_clips += 1;
                        assert_eq!(path.len(), 6);
                        assert!(!path.iter().any(|op| matches!(op, PathOp::Rect(_))));
                    } else if path.len() == 1 && matches!(path[0], PathOp::Rect(_)) {
                        outside_rect_clips += 1;
                    }
                }
                _ => {}
            }
        }
        assert_eq!(outside_fill_rects, 1);
        assert_eq!(outside_rect_clips, 1);
        assert_eq!(inside_fills, 1);
        assert!(inside_clips >= 2, "expected nested clips, got {inside_clips}");
        assert_eq!(scales, vec![(k, k), (k, k)]);
        assert_eq!(translates.len(), 2);
        assert!(translates
            .iter()
            .all(|&(x, y)| x == 0.800001144409_f32 && y == 0.800001144409_f32));
    }

    #[test]
    fn plain_rect_clip_uses_single_rect_path_op() {
        let bounds = Rect::new(0.0, 0.0, 200.0, 100.0);
        let color = Color::hex(0xffffff);
        let mut exact = op(
            SceneKind::Rect {
                rect: Rect::new(10.0, 10.0, 20.0, 10.0),
                radii: Corners::default(),
                color,
            },
            bounds,
        );
        exact.clip_rect = Rect::new(5.0, 3.0, 45.0, 20.0);
        let drawing = replay_drawing(&[exact], 1.0, bounds);
        let clip_path = drawing
            .ops
            .iter()
            .find_map(|op| match op {
                CanvasOp::Clip(Some(path), NshFillRule::NonZero) => Some(Arc::clone(path)),
                _ => None,
            })
            .expect("clip path");
        assert_eq!(
            clip_path.as_ref(),
            &[PathOp::Rect([
                Num::Const(5.0),
                Num::Const(3.0),
                Num::Const(45.0),
                Num::Const(20.0),
            ])]
        );

        let mut fractional = op(
            SceneKind::Rect {
                rect: Rect::new(10.0, 10.0, 20.0, 10.0),
                radii: Corners::default(),
                color,
            },
            bounds,
        );
        fractional.clip_rect = Rect::new(0.1, 0.2, 0.2, 0.1);
        let drawing = replay_drawing(&[fractional], 1.0, bounds);
        let clip_path = drawing
            .ops
            .iter()
            .find_map(|op| match op {
                CanvasOp::Clip(Some(path), NshFillRule::NonZero) => Some(Arc::clone(path)),
                _ => None,
            })
            .expect("clip path");
        assert_eq!(clip_path.len(), 6);
        assert!(matches!(clip_path[0], PathOp::MoveTo(..)));
    }

    #[test]
    fn repeated_stroke_state_is_emitted_once() {
        let bounds = Rect::new(0.0, 0.0, 200.0, 100.0);
        let red = Color::hex(0xff0000);
        let blue = Color::hex(0x0000ff);
        let first = style(2.0, LineCap::Butt, LineJoin::Miter, 4.0, vec![4.0, 2.0], 1.5);
        let second = style(3.0, LineCap::Round, LineJoin::Bevel, 6.0, vec![], 0.0);
        let ops = vec![
            stroke_shapes_op(bounds, red, 2.0),
            stroke_shapes_op(bounds, red, 2.0),
            stroke_path_op(bounds, red, first.clone()),
            stroke_path_op(bounds, red, first),
            stroke_path_op(bounds, blue, second.clone()),
            stroke_path_op(bounds, blue, second),
        ];
        let drawing = replay_drawing(&ops, 1.0, bounds);
        assert_eq!(count(&drawing, |op| matches!(op, CanvasOp::StrokeStyle(_))), 2);
        assert_eq!(count(&drawing, |op| matches!(op, CanvasOp::LineWidth(_))), 2);
        assert_eq!(count(&drawing, |op| matches!(op, CanvasOp::LineCap(_))), 3);
        assert_eq!(count(&drawing, |op| matches!(op, CanvasOp::LineJoin(_))), 3);
        assert_eq!(count(&drawing, |op| matches!(op, CanvasOp::MiterLimit(_))), 2);
        assert_eq!(count(&drawing, |op| matches!(op, CanvasOp::LineDash(_))), 3);
        assert_eq!(
            count(&drawing, |op| matches!(op, CanvasOp::LineDashOffset(_))),
            2
        );
        assert_eq!(count(&drawing, |op| matches!(op, CanvasOp::Stroke(_))), 6);
        let dashes: Vec<Vec<Points>> = drawing
            .ops
            .iter()
            .filter_map(|op| match op {
                CanvasOp::LineDash(dash) => Some(dash.to_vec()),
                _ => None,
            })
            .collect();
        assert_eq!(dashes.len(), 3);
        assert!(dashes[0].is_empty());
        assert_eq!(dashes[1].len(), 2);
        assert_eq!((dashes[1][0].0, dashes[1][1].0), (4.0, 2.0));
        assert!(dashes[2].is_empty());
    }

    #[test]
    fn stroke_state_follows_nested_save_and_restore() {
        let bounds = Rect::new(0.0, 0.0, 200.0, 100.0);
        let red = Color::hex(0xff0000);
        let blue = Color::hex(0x0000ff);
        let outer_style = style(2.0, LineCap::Butt, LineJoin::Miter, 4.0, vec![4.0, 2.0], 1.0);
        let inner_style = style(3.0, LineCap::Round, LineJoin::Bevel, 6.0, vec![], 0.0);
        let outer = stroke_path_op(bounds, red, outer_style);
        let inner = stroke_path_op(bounds, blue, inner_style);
        let blend = op(
            SceneKind::Blend {
                ops: Arc::from([inner]),
                logical: bounds,
                scale: 1.0,
                opacity: 1.0,
            },
            bounds,
        );
        let ops = vec![outer.clone(), blend, outer];
        let drawing = replay_drawing(&ops, 1.0, bounds);
        assert_eq!(count(&drawing, |op| matches!(op, CanvasOp::StrokeStyle(_))), 2);
        assert_eq!(count(&drawing, |op| matches!(op, CanvasOp::LineWidth(_))), 2);
        assert_eq!(count(&drawing, |op| matches!(op, CanvasOp::LineCap(_))), 2);
        assert_eq!(count(&drawing, |op| matches!(op, CanvasOp::LineJoin(_))), 2);
        assert_eq!(count(&drawing, |op| matches!(op, CanvasOp::MiterLimit(_))), 2);
        assert_eq!(count(&drawing, |op| matches!(op, CanvasOp::LineDash(_))), 2);
        assert_eq!(
            count(&drawing, |op| matches!(op, CanvasOp::LineDashOffset(_))),
            2
        );
        assert_eq!(count(&drawing, |op| matches!(op, CanvasOp::Stroke(_))), 3);
        let restore = drawing
            .ops
            .iter()
            .rposition(|op| matches!(op, CanvasOp::Restore))
            .unwrap();
        assert!(matches!(
            drawing.ops.get(restore + 1),
            Some(CanvasOp::Stroke(_))
        ));
        assert_eq!(restore + 2, drawing.ops.len());
    }

    #[test]
    fn gradient_fills_keep_color_state_and_use_fill_rect_when_plain() {
        let bounds = Rect::new(0.0, 0.0, 200.0, 100.0);
        let color = Color::hex(0xabcdef);
        let stops = [
            ColorStop::new(Color::hex(0x000000), 0.0),
            ColorStop::new(Color::hex(0xffffff), 1.0),
        ];
        let ops = vec![
            op(
                SceneKind::Rect {
                    rect: Rect::new(4.0, 4.0, 20.0, 10.0),
                    radii: Corners::default(),
                    color,
                },
                bounds,
            ),
            op(
                SceneKind::RectGradient {
                    rect: Rect::new(30.0, 4.0, 20.0, 10.0),
                    radii: Corners::default(),
                    shape: GradientShape::Linear(90.0),
                    stops: stops.to_vec(),
                },
                bounds,
            ),
            op(
                SceneKind::Rect {
                    rect: Rect::new(60.0, 4.0, 20.0, 10.0),
                    radii: Corners::default(),
                    color,
                },
                bounds,
            ),
            op(
                SceneKind::RectGradient {
                    rect: Rect::new(90.0, 4.0, 20.0, 10.0),
                    radii: Corners::all(3.0),
                    shape: GradientShape::Linear(90.0),
                    stops: stops.to_vec(),
                },
                bounds,
            ),
        ];
        let drawing = replay_drawing(&ops, 1.0, bounds);
        assert_eq!(
            count(&drawing, |op| matches!(op, CanvasOp::FillStyle(_))),
            4
        );
        assert_eq!(count(&drawing, |op| matches!(op, CanvasOp::FillRect(_))), 3);
        assert_eq!(count(&drawing, |op| matches!(op, CanvasOp::Fill(..))), 1);
    }

    #[test]
    fn plain_shadow_layers_use_fill_rect() {
        let bounds = Rect::new(0.0, 0.0, 200.0, 100.0);
        let color = Color::hex(0x000000).alpha(0.5);
        let ops = [op(
            SceneKind::Shadow {
                rect: Rect::new(10.0, 10.0, 40.0, 20.0),
                radii: Corners::default(),
                blur: 0.0,
                offset: 2.0,
                color,
            },
            bounds,
        )];
        let drawing = replay_drawing(&ops, 1.0, bounds);
        assert_eq!(count(&drawing, |op| matches!(op, CanvasOp::FillRect(_))), 1);
        assert_eq!(count(&drawing, |op| matches!(op, CanvasOp::Fill(..))), 0);
    }
}

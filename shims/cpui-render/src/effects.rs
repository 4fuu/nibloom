//! Captures, fades, blends and checkerboards.

use std::sync::{Arc, OnceLock};

use crate::cpu::CpuCanvas;
use crate::frame::{Frame, ImageFilter, SceneKind, SceneOp};
use crate::frame::RoundedClip;
use crate::geometry::IntRect;
use crate::text::FontSystem;
use crate::{Color, Rect};

/// Pixels or a recorded scene copied from a frame by [`Frame::capture`], to
/// draw again without repainting them.
pub struct Capture {
    area: IntRect,
    /// Scale factor when captured.
    scale: f32,
    /// The recorded frame prefix for an on-screen capture, replayed as a
    /// clipped scene by [`Frame::restore`] and only rasterized when a scaled
    /// or translucent [`Frame::blend`] needs pixels.
    scene: Option<Arc<[SceneOp]>>,
    /// Premultiplied RGBA bytes, row-major; filled immediately for offscreen
    /// captures and lazily for on-screen blends.
    px: OnceLock<Vec<u8>>,
}

impl Default for Capture {
    fn default() -> Self {
        Capture {
            area: IntRect::default(),
            scale: 0.0,
            scene: None,
            px: OnceLock::new(),
        }
    }
}

impl Capture {
    /// Returns whether the capture holds exactly `rect` (logical pixels) at
    /// `scale`.
    pub fn covers(&self, rect: Rect, scale: f32) -> bool {
        self.scale == scale && self.area == rect.to_pixels(scale)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.area.is_empty()
            || (self.scene.is_none() && self.px.get().is_none_or(Vec::is_empty))
    }

    fn pixels(&self, fonts: &FontSystem) -> Option<&[u8]> {
        if self.px.get().is_none() {
            let scene = self.scene.as_ref()?;
            let mut canvas = CpuCanvas::new_region(self.area, self.scale);
            for op in scene.iter() {
                canvas.paint(op, fonts, Rect::default());
            }
            let (_, bytes) = canvas.copy_pixels(self.area);
            let _ = self.px.set(bytes);
        }
        self.px.get().map(Vec::as_slice)
    }
}

impl std::fmt::Debug for Capture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Capture")
            .field("area", &self.area)
            .field("scale", &self.scale)
            .field("scene", &self.scene.as_ref().map(|s| s.len()))
            .finish_non_exhaustive()
    }
}

fn capture_to_rgba(
    px: &[u8],
    tint: Option<(Color, f32)>,
    opacity: f32,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(px.len());
    for px in px.chunks_exact(4) {
        let [pr, pg, pb, a] = [px[0], px[1], px[2], px[3]];
        let a_f = f32::from(a);
        let straight = |c: u8| {
            if a == 0 {
                0.0
            } else {
                (f32::from(c) * 255.0 / a_f).clamp(0.0, 255.0)
            }
        };
        let (mut r, mut g, mut b) = (straight(pr), straight(pg), straight(pb));
        if let Some((tint, amount)) = tint {
            let k = amount.clamp(0.0, 1.0);
            r = r + (tint.r * 255.0 - r) * k;
            g = g + (tint.g * 255.0 - g) * k;
            b = b + (tint.b * 255.0 - b) * k;
        }
        let alpha = (a_f * opacity.clamp(0.0, 1.0)).round().clamp(0.0, 255.0) as u8;
        out.extend_from_slice(&[
            r.round().clamp(0.0, 255.0) as u8,
            g.round().clamp(0.0, 255.0) as u8,
            b.round().clamp(0.0, 255.0) as u8,
            alpha,
        ]);
    }
    out
}

impl Frame<'_> {
    /// Runs `paint` with colors mixed toward the solid `backdrop`.
    pub fn with_fade<R>(
        &mut self,
        backdrop: Color,
        amount: f32,
        paint: impl FnOnce(&mut Self) -> R,
    ) -> R {
        if amount >= 1.0 {
            return paint(self);
        }
        if self.wallpaper.is_some() {
            return self.with_opacity(amount, paint);
        }
        let outer = self.toward.replace((backdrop, amount.clamp(0.0, 1.0)));
        let result = paint(self);
        self.toward = outer;
        result
    }

    /// Copies the pixels now in `rect` (logical pixels).
    pub fn capture(&mut self, rect: Rect) -> Capture {
        let mut capture = Capture::default();
        self.capture_into(rect, &mut capture);
        capture
    }

    /// Like [`Self::capture`], reusing the buffer of `capture`.
    pub fn capture_into(&mut self, rect: Rect, capture: &mut Capture) {
        let area = self.area_rect(rect).to_pixels(self.scale);
        let w = (self.bounds.w * self.scale).round().max(0.0) as i32;
        let h = (self.bounds.h * self.scale).round().max(0.0) as i32;
        let wanted = area.intersect(IntRect::new(0, 0, w, h));
        capture.px = OnceLock::new();
        if wanted.is_empty() {
            capture.area = IntRect::default();
            capture.scene = None;
            capture.scale = self.scale;
            return;
        }
        capture.area = wanted;
        capture.scale = self.scale;
        if self.on_screen {
            capture.scene = Some(Arc::from(self.pending.clone()));
            return;
        }
        capture.scene = None;
        if let Some(cpu) = self.cpu_ref() {
            let px = cpu.copy_pixels(area).1;
            let _ = capture.px.set(px);
        }
    }

    /// Draws `capture` back where it was taken with `tint` over it.
    pub fn restore(&mut self, capture: &Capture, tint: Color) {
        if capture.scale != self.scale || capture.is_empty() {
            return;
        }
        let tint = self.faded(tint);
        if tint.a <= 0.0 {
            if let Some(scene) = &capture.scene {
                let s = self.scale;
                let area = capture.area;
                let rect = Rect::new(
                    area.x0 as f32 / s,
                    area.y0 as f32 / s,
                    area.width() as f32 / s,
                    area.height() as f32 / s,
                );
                let visible = rect.intersect(self.clip_rect);
                if visible.is_empty() {
                    return;
                }
                for recorded in scene.iter() {
                    let mut op = recorded.clone();
                    op.clip_rect = op.clip_rect.intersect(visible);
                    if !op.clip_rect.is_empty() {
                        self.emit_op(op);
                    }
                }
                return;
            }
        }
        let amount = tint.a.clamp(0.0, 1.0);
        let Some(px) = capture.pixels(self.fonts) else {
            return;
        };
        let rgba = capture_to_rgba(px, Some((tint, amount)), 1.0);
        let s = self.scale;
        let area = capture.area;
        let rect = Rect::new(
            area.x0 as f32 / s,
            area.y0 as f32 / s,
            area.width() as f32 / s,
            area.height() as f32 / s,
        );
        let (w, h) = (area.width() as u32, area.height() as u32);
        self.push_with(
            SceneKind::Image {
                rect,
                width: w,
                height: h,
                rgba: rgba.into(),
                filter: ImageFilter::Nearest,
            },
            None,
            None,
            Some((0.0, 0.0)),
        );
    }

    /// Blends `capture` over the frame as a card with corner radius `radius`,
    /// scaled by `scale` about its center, at `opacity`.
    pub fn blend(&mut self, capture: &Capture, radius: f32, opacity: f32, scale: f32) {
        if capture.scale != self.scale || capture.is_empty() || opacity <= 0.0 {
            return;
        }
        let scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            0.01
        };
        let opacity = opacity.clamp(0.0, 1.0);
        let Some(px) = capture.pixels(self.fonts) else {
            return;
        };
        let rgba = capture_to_rgba(px, None, opacity);
        let s = self.scale;
        let area = capture.area;
        let logical = Rect::new(
            area.x0 as f32 / s,
            area.y0 as f32 / s,
            area.width() as f32 / s,
            area.height() as f32 / s,
        );
        let dest = Rect::new(
            logical.x + logical.w * (1.0 - scale) / 2.0,
            logical.y + logical.h * (1.0 - scale) / 2.0,
            logical.w * scale,
            logical.h * scale,
        );
        let radius = (radius * scale).max(0.0);
        let clip = RoundedClip {
            rect: dest,
            radii: crate::Corners::all(radius),
        };
        self.push_with(
            SceneKind::Image {
                rect: dest,
                width: area.width() as u32,
                height: area.height() as u32,
                rgba: rgba.into(),
                filter: ImageFilter::Bilinear,
            },
            None,
            Some(clip),
            Some((0.0, 0.0)),
        );
    }

    /// Fills `rect` with a checkerboard of `cell`-sized squares.
    pub fn checker(&mut self, rect: Rect, cell: f32, (first, second): (Color, Color), clip: Rect) {
        let shift = self.area_rect(Rect::default()).x;
        let limit_local = self
            .clip_rect
            .translate(-self.shift.0, -self.shift.1);
        let seen = rect.intersect(clip).intersect(limit_local);
        if seen.w <= 0.0 || seen.h <= 0.0 {
            return;
        }
        let _ = shift;
        let cell = cell.max(1.0 / self.scale);
        if !cell.is_finite() || cell <= 0.0 {
            return;
        }
        self.rect_clipped(rect, 0.0, second, clip);
        let span = |from: f32, to: f32| {
            let start = (from / cell).floor().max(0.0) as usize;
            (start, ((to / cell).ceil() as usize).max(start + 1))
        };
        let (left, right) = span(seen.x - rect.x, seen.right() - rect.x);
        let (top, bottom) = span(seen.y - rect.y, seen.bottom() - rect.y);
        let max_squares = 4096usize;
        if (bottom - top).saturating_mul(right - left) > max_squares {
            return;
        }
        for row in top..bottom {
            for col in (left + (left + row) % 2..right).step_by(2) {
                let x = rect.x + col as f32 * cell;
                let square = Rect::new(x, rect.y + row as f32 * cell, cell, cell);
                self.rect_clipped(square.intersect(rect), 0.0, first, clip);
            }
        }
    }
}

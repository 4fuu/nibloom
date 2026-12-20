//! Captures, fades, blends and checkerboards.

use std::sync::{Arc, OnceLock};

use crate::cpu::CpuCanvas;
use crate::frame::{Frame, ImageFilter, RoundedClip, SceneKind, SceneOp};
use crate::geometry::IntRect;
use crate::text::FontSystem;
use crate::{Color, Corners, Rect};

/// Pixels or a recorded scene copied from a frame by [`Frame::capture`], to
/// draw again without repainting them.
pub struct Capture {
    area: IntRect,
    /// Scale factor when captured.
    scale: f32,
    /// The recorded scene for an on-screen capture, replayed as a clipped
    /// scene by [`Frame::restore`] and under a canvas transform by
    /// [`Frame::blend`], and only rasterized when a tinted restore needs pixels.
    scene: Option<Arc<[SceneOp]>>,
    /// Premultiplied RGBA bytes, row-major; filled immediately for offscreen
    /// captures and lazily for tinted restores.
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
        self.capture_scene_into(rect, capture, 0);
    }

    /// Captures `rect` with only the scene operations drawn by `paint`.
    pub fn capture_draw<R>(
        &mut self,
        rect: Rect,
        capture: &mut Capture,
        paint: impl FnOnce(&mut Self) -> R,
    ) -> R {
        self.flush_pending_text();
        let start = self.pending.len();
        let result = paint(self);
        self.flush_pending_text();
        self.capture_scene_into(rect, capture, start);
        result
    }

    fn capture_scene_into(&mut self, rect: Rect, capture: &mut Capture, start: usize) {
        self.flush_pending_text();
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
            capture.scene = Some(Arc::from(&self.pending[start..]));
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
        let clip = RoundedClip {
            rect: dest,
            radii: Corners::all((radius * scale).max(0.0)),
        };
        if let Some(scene) = &capture.scene {
            self.push_with(
                SceneKind::Blend {
                    ops: Arc::clone(scene),
                    logical,
                    scale,
                    opacity,
                },
                None,
                Some(clip),
                Some((0.0, 0.0)),
            );
            return;
        }
        let Some(px) = capture.pixels(self.fonts) else {
            return;
        };
        let rgba = capture_to_rgba(px, None, opacity);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::FrameEnd;
    use crate::{Font, FontSet};
    use nsh_core::canvas::{CanvasOp, Drawing, Num, Paint};
    use nsh_core::element::Painter;

    const MENU_TEXT: &str = "Nibloom Night Flight 夜间";
    const UNDER_TEXT: &str = "UNDER CONTRAST 888";

    fn menu_blend(opacity: f32, scale: f32) -> Drawing {
        let fonts = FontSystem::new(&FontSet::default()).unwrap();
        let bounds = Rect::new(0.0, 0.0, 240.0, 120.0);
        let card = Rect::new(40.0, 20.0, 160.0, 70.0);
        let mut frame = Frame::new(
            &fonts,
            Some(Painter::new()),
            None,
            true,
            1.0,
            bounds,
            None,
            1.0,
        );
        frame.rect(bounds, Color::hex(0x101010));
        frame.text(
            Font::ui(18.0),
            (54.0, 82.0),
            UNDER_TEXT,
            Color::hex(0xff3030),
            bounds,
        );
        let under_image = [0xff, 0xe0, 0x20, 0xff].repeat(4);
        frame.pixels_scaled(
            Rect::new(150.0, 28.0, 24.0, 24.0),
            2,
            2,
            &under_image,
            bounds,
        );

        let mut shot = Capture::default();
        frame.capture_draw(card, &mut shot, |frame| {
            frame.rounded(card, 6.0, Color::hex(0x202020));
            frame.text(
                Font::ui(13.0),
                (54.0, 50.0),
                MENU_TEXT,
                Color::hex(0xffffff),
                card,
            );
            let menu_image = [0x30, 0xff, 0x90, 0xff].repeat(9);
            frame.pixels_scaled(
                Rect::new(150.0, 60.0, 24.0, 24.0),
                3,
                3,
                &menu_image,
                card,
            );
        });
        frame.blend(&shot, 6.0, opacity, scale);
        let FrameEnd::Nsh(drawing) = frame.finish() else {
            panic!("expected an NSH drawing");
        };
        drawing
    }

    fn text_ops(drawing: &Drawing, text: &str) -> Vec<(usize, f32, f32)> {
        let mut out = Vec::new();
        for (index, op) in drawing.ops.iter().enumerate() {
            if let CanvasOp::FillText {
                text: drawn,
                x,
                y,
                ..
            } = op
            {
                if &**drawn != text {
                    continue;
                }
                let (Num::Const(x), Num::Const(y)) = (*x, *y) else {
                    panic!("expected constant text position");
                };
                out.push((index, x, y));
            }
        }
        out
    }

    fn image_uris(drawing: &Drawing) -> Vec<String> {
        drawing
            .ops
            .iter()
            .filter_map(|op| match op {
                CanvasOp::DrawImage { image, .. } => Some(image.uri.to_string()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn blended_card_replays_only_the_card_with_stable_images() {
        let first = menu_blend(0.25, 0.94);
        let second = menu_blend(0.75, 0.98);

        for (drawing, opacity, scale) in [(&first, 0.25, 0.94), (&second, 0.75, 0.98)] {
            let under = text_ops(drawing, UNDER_TEXT);
            assert_eq!(
                under.len(),
                1,
                "page text under the menu must not replay: {:?}",
                drawing.ops
            );
            let menu = text_ops(drawing, MENU_TEXT);
            assert_eq!(
                menu.len(),
                2,
                "direct menu text plus one replay: {:?}",
                drawing.ops
            );
            let (index, x, y) = menu[1];
            assert!((x - 54.0).abs() < 0.01, "{x}");
            assert!((y - 50.0).abs() < 0.01, "{y}");

            let font = drawing.ops[..index]
                .iter()
                .rev()
                .find_map(|op| match op {
                    CanvasOp::Font(font) => Some(font),
                    _ => None,
                })
                .unwrap();
            assert!((font.size.0 - 13.0).abs() < 0.01, "{:?}", font.size);
            let family = font.family.as_deref().unwrap();
            assert!(family.contains("\"Inter Variable\""), "{family}");
            assert!(family.contains("\"Noto Sans SC\""), "{family}");

            let fill = drawing.ops[..index]
                .iter()
                .rev()
                .find_map(|op| match op {
                    CanvasOp::FillStyle(Paint::Color(color)) => Some(*color),
                    _ => None,
                })
                .unwrap();
            assert_eq!(fill.0 & 0xff, 255, "opacity belongs to the canvas state");
            assert!(drawing.ops.iter().any(|op| matches!(
                op,
                CanvasOp::GlobalAlpha(Num::Const(v)) if (*v - opacity).abs() < 1e-6
            )));
            assert!(drawing.ops.iter().any(|op| matches!(
                op,
                CanvasOp::Scale(Num::Const(x), Num::Const(y))
                    if (*x - scale).abs() < 1e-6 && (*y - scale).abs() < 1e-6
            )));
            assert!(drawing
                .ops
                .iter()
                .any(|op| matches!(op, CanvasOp::Translate(..))));
            assert!(drawing
                .ops
                .iter()
                .any(|op| matches!(op, CanvasOp::Clip(..))));

            let uris = image_uris(drawing);
            assert_eq!(uris.len(), 3, "{uris:?}");
            assert_ne!(uris[0], uris[1]);
            assert_eq!(uris[1], uris[2], "replay must reuse the card image URI");
        }

        let first_images = image_uris(&first);
        let second_images = image_uris(&second);
        assert_eq!(
            first_images, second_images,
            "fade and scale must not create new image URIs"
        );
    }

    #[test]
    fn full_capture_still_includes_the_base_after_an_earlier_capture() {
        let fonts = FontSystem::new(&FontSet::default()).unwrap();
        let bounds = Rect::new(0.0, 0.0, 200.0, 100.0);
        let card = Rect::new(40.0, 20.0, 120.0, 50.0);
        let mut frame = Frame::new(
            &fonts,
            Some(Painter::new()),
            None,
            true,
            1.0,
            bounds,
            None,
            1.0,
        );
        frame.rect(bounds, Color::hex(0x101010));
        frame.text(
            Font::ui(18.0),
            (50.0, 80.0),
            "BASE",
            Color::hex(0xff3030),
            bounds,
        );
        let _base = frame.capture(bounds);
        frame.rounded(card, 6.0, Color::hex(0x202020));
        frame.text(
            Font::ui(13.0),
            (50.0, 50.0),
            "CARD",
            Color::hex(0xffffff),
            card,
        );
        let shot = frame.capture(card);
        frame.blend(&shot, 6.0, 0.5, 0.9);
        let FrameEnd::Nsh(drawing) = frame.finish() else {
            panic!("expected an NSH drawing");
        };
        assert_eq!(text_ops(&drawing, "BASE").len(), 2, "{:?}", drawing.ops);
        assert_eq!(text_ops(&drawing, "CARD").len(), 2, "{:?}", drawing.ops);
    }

    #[test]
    fn capture_draw_excludes_earlier_ascii_and_keeps_adjacent_run() {
        let fonts = FontSystem::new(&FontSet::default()).unwrap();
        let bounds = Rect::new(0.0, 0.0, 200.0, 100.0);
        let card = Rect::new(0.0, 0.0, 100.0, 100.0);
        let font = Font::mono(12.0);
        let color = Color::hex(0xffffff);
        let mut frame = Frame::new(
            &fonts,
            Some(Painter::new()),
            None,
            true,
            1.0,
            bounds,
            None,
            1.0,
        );
        let cell = frame.metrics(font).on_pixel_grid(1.0).cell;
        frame.cell_char(font, (10.0, 30.0), cell, 1, 'A', color, bounds);
        let mut shot = Capture::default();
        frame.capture_draw(card, &mut shot, |frame| {
            frame.cell_char(font, (10.0 + cell, 30.0), cell, 1, 'B', color, bounds);
        });
        let mut replay = Frame::new(
            &fonts,
            Some(Painter::new()),
            None,
            true,
            1.0,
            bounds,
            None,
            1.0,
        );
        replay.restore(&shot, Color::hex(0x000000).alpha(0.0));
        let FrameEnd::Nsh(drawing) = replay.finish() else {
            panic!("expected an NSH drawing");
        };
        assert_eq!(text_ops(&drawing, "B").len(), 1, "{:?}", drawing.ops);
        assert_eq!(text_ops(&drawing, "A").len(), 0, "{:?}", drawing.ops);
    }

    #[test]
    fn capture_includes_trailing_ascii_run() {
        let fonts = FontSystem::new(&FontSet::default()).unwrap();
        let bounds = Rect::new(0.0, 0.0, 200.0, 100.0);
        let font = Font::mono(12.0);
        let color = Color::hex(0xffffff);
        let mut frame = Frame::new(
            &fonts,
            Some(Painter::new()),
            None,
            true,
            1.0,
            bounds,
            None,
            1.0,
        );
        let cell = frame.metrics(font).on_pixel_grid(1.0).cell;
        frame.cell_char(font, (10.0, 30.0), cell, 1, 'A', color, bounds);
        frame.cell_char(font, (10.0 + cell, 30.0), cell, 1, 'B', color, bounds);
        let shot = frame.capture(bounds);
        let mut replay = Frame::new(
            &fonts,
            Some(Painter::new()),
            None,
            true,
            1.0,
            bounds,
            None,
            1.0,
        );
        replay.restore(&shot, Color::hex(0x000000).alpha(0.0));
        let FrameEnd::Nsh(drawing) = replay.finish() else {
            panic!("expected an NSH drawing");
        };
        assert_eq!(text_ops(&drawing, "AB").len(), 1, "{:?}", drawing.ops);
    }
}

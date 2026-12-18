//! Window background images, shown through chosen surface colors.

use std::path::PathBuf;
use std::sync::Mutex;

use crate::geometry::Rect;

/// How a [`Wallpaper`] fits the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum WallpaperFit {
    /// Scaled to cover the window, keeping its aspect ratio, and cropped at the center.
    #[default]
    Fill,
    /// Scaled to show whole, keeping its aspect ratio, centered between bands of surface color.
    Fit,
    /// Stretched to the window, ignoring its aspect ratio.
    Stretch,
    /// Repeated from the top left, one image pixel per logical pixel.
    Tile,
}

/// A window background image.
pub struct Wallpaper {
    width: u32,
    height: u32,
    opacity: f32,
    fit: WallpaperFit,
    /// Straight RGBA for drawing over a surface: color folded with each pixel's
    /// alpha, alpha set to the wallpaper's opacity.
    pub(crate) rgba: Vec<u8>,
    png: Mutex<Option<PathBuf>>,
}

impl std::fmt::Debug for Wallpaper {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Wallpaper")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("opacity", &self.opacity)
            .field("fit", &self.fit)
            .finish_non_exhaustive()
    }
}

impl Wallpaper {
    /// Creates an image from `width` × `height` non-premultiplied RGBA pixels,
    /// shown at `opacity` (0–1) over the surfaces.
    pub fn new(
        width: u32,
        height: u32,
        rgba: &[u8],
        opacity: f32,
        fit: WallpaperFit,
    ) -> Option<Wallpaper> {
        let (w, h) = (width as usize, height as usize);
        if w == 0 || h == 0 || rgba.len() < w * h * 4 {
            return None;
        }
        let opacity = opacity.clamp(0.0, 1.0);
        let alpha = (opacity * 255.0 + 0.5) as u8;
        let mut out = Vec::with_capacity(w * h * 4);
        for px in rgba[..w * h * 4].chunks_exact(4) {
            let [r, g, b, a] = [px[0], px[1], px[2], px[3]];
            let fold = |c: u8| ((u32::from(c) * u32::from(a) + 127) / 255) as u8;
            out.extend_from_slice(&[fold(r), fold(g), fold(b), alpha]);
        }
        Some(Wallpaper {
            width,
            height,
            opacity,
            fit,
            rgba: out,
            png: Mutex::new(None),
        })
    }

    /// Returns the width and height in pixels.
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub(crate) fn opacity(&self) -> f32 {
        self.opacity
    }

    pub(crate) fn fit(&self) -> WallpaperFit {
        self.fit
    }

    /// The PNG file holding this wallpaper's prepared pixels, cached for the
    /// NSH canvas `drawImage` operations.
    pub(crate) fn png_path(self: &std::sync::Arc<Self>) -> PathBuf {
        if let Some(path) = self.png.lock().unwrap_or_else(|e| e.into_inner()).clone() {
            return path;
        }
        let png = nsh_core::image::rgba_png(self.width, self.height, &self.rgba);
        let hash = fnv(&self.rgba) ^ (u64::from(self.width) << 32) ^ u64::from(self.height);
        let dir = std::env::temp_dir().join("winc-nsh-cpui-render");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join(format!("wallpaper-{hash:016x}.png"));
        if !path.is_file() {
            let _ = std::fs::write(&path, png);
        }
        *self.png.lock().unwrap_or_else(|e| e.into_inner()) = Some(path.clone());
        path
    }
}

pub(crate) fn fnv(data: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for &b in data {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// One rectangle of the wallpaper image placed on the window: destination in
/// logical pixels and source in image pixels `(x, y, w, h)`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct WallpaperPiece {
    pub dest: Rect,
    pub source: (f32, f32, f32, f32),
}

impl Wallpaper {
    /// Places the image over `window` (logical pixels).
    pub(crate) fn pieces(&self, window: Rect) -> Vec<WallpaperPiece> {
        let (iw, ih) = (self.width as f32, self.height as f32);
        if window.w <= 0.0 || window.h <= 0.0 {
            return Vec::new();
        }
        match self.fit {
            WallpaperFit::Fill => {
                let canvas_aspect = window.w / window.h;
                let image_aspect = iw / ih;
                let source = if image_aspect > canvas_aspect {
                    let sw = ih * canvas_aspect;
                    ((iw - sw) / 2.0, 0.0, sw, ih)
                } else {
                    let sh = iw / canvas_aspect;
                    (0.0, (ih - sh) / 2.0, iw, sh)
                };
                vec![WallpaperPiece {
                    dest: window,
                    source,
                }]
            }
            WallpaperFit::Fit => {
                let scale = (window.w / iw).min(window.h / ih);
                let (dw, dh) = (iw * scale, ih * scale);
                let dest = Rect::new(
                    window.x + (window.w - dw) / 2.0,
                    window.y + (window.h - dh) / 2.0,
                    dw,
                    dh,
                );
                vec![WallpaperPiece {
                    dest,
                    source: (0.0, 0.0, iw, ih),
                }]
            }
            WallpaperFit::Stretch => vec![WallpaperPiece {
                dest: window,
                source: (0.0, 0.0, iw, ih),
            }],
            WallpaperFit::Tile => {
                let mut pieces = Vec::new();
                let cols = (window.w / iw).ceil().max(1.0) as usize;
                let rows = (window.h / ih).ceil().max(1.0) as usize;
                if cols.saturating_mul(rows) > 4096 {
                    // An enormous tile count would swamp the canvas; draw one
                    // tile stretched instead rather than allocating unbounded.
                    return self.pieces_scaled_fallback(window);
                }
                for row in 0..rows {
                    for col in 0..cols {
                        let x = window.x + col as f32 * iw;
                        let y = window.y + row as f32 * ih;
                        let pw = iw.min(window.right() - x);
                        let ph = ih.min(window.bottom() - y);
                        pieces.push(WallpaperPiece {
                            dest: Rect::new(x, y, pw, ph),
                            // One image pixel per logical pixel: the partial
                            // last tile only shows the matching image pixels.
                            source: (0.0, 0.0, pw, ph),
                        });
                    }
                }
                pieces
            }
        }
    }

    fn pieces_scaled_fallback(&self, window: Rect) -> Vec<WallpaperPiece> {
        vec![WallpaperPiece {
            dest: window,
            source: (0.0, 0.0, self.width as f32, self.height as f32),
        }]
    }
}

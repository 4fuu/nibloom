//! The renderer and offscreen snapshots.

use std::sync::Arc;
use std::time::Instant;

use crate::cpu::CpuCanvas;
use crate::frame::{Frame, FrameEnd};
pub use crate::text::FontSystem;
use crate::{Color, Error, FontPreload, FontSet, Rect, TextAntialias, Wallpaper};

/// A frame rendered offscreen; each pixel is `0xAARRGGBB`, premultiplied.
pub struct Snapshot {
    /// The pixel data in row-major order.
    pub pixels: Vec<u32>,
    /// The width in physical pixels.
    pub width: u32,
    /// The height in physical pixels.
    pub height: u32,
}

pub struct Renderer {
    window_id: Option<u64>,
    window: Option<Arc<winit::window::Window>>,
    background: Color,
    fonts: FontSystem,
    text_antialias: TextAntialias,
    transparent: bool,
    stale: bool,
    wallpaper: Option<Arc<Wallpaper>>,
    /// Display scale (without zoom) and zoom.
    display: f32,
    zoom: f32,
    scale: f32,
    /// NSH window size in points, for a window renderer.
    window_points: (f32, f32),
    /// The offscreen surface's physical pixel size.
    offscreen: Option<(u32, u32)>,
    snapshot: Option<Snapshot>,
    threads: usize,
    _hinting: bool,
}

/// The window's content size in points and its scale, as the winit shim
/// reports them.
fn window_geometry(window: &winit::window::Window) -> (f32, f32, f32) {
    let scale = window.scale_factor() as f32;
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    let size = window.inner_size();
    (
        size.width as f32 / scale,
        size.height as f32 / scale,
        scale,
    )
}

impl Renderer {
    /// Creates a renderer presenting to `window`, with the fonts in `fonts`.
    pub fn new(window: Arc<winit::window::Window>, background: Color, fonts: &FontSet) -> Result<Renderer, Error> {
        Self::with_font_system(window, background, FontSystem::new(fonts)?)
    }

    /// Replaces the fonts with `fonts`.
    pub fn set_fonts(&mut self, fonts: &FontSet) -> Result<(), Error> {
        self.fonts.replace(fonts)?;
        self.stale = true;
        Ok(())
    }

    /// Like [`Self::new`], with fonts already loaded.
    pub fn with_font_system(
        window: Arc<winit::window::Window>,
        background: Color,
        fonts: FontSystem,
    ) -> Result<Renderer, Error> {
        let (w, h, display) = window_geometry(&window);
        Ok(Renderer {
            window_id: Some(window.id().0),
            window: Some(window),
            background,
            fonts,
            text_antialias: TextAntialias::System,
            transparent: false,
            stale: true,
            wallpaper: None,
            display,
            zoom: 1.0,
            scale: display,
            window_points: (w, h),
            offscreen: None,
            snapshot: None,
            threads: 0,
            _hinting: true,
        })
    }

    /// Creates a renderer presenting to `window`, with fonts loaded ahead by [`FontPreload`].
    pub fn with_preload(
        window: Arc<winit::window::Window>,
        background: Color,
        fonts: FontPreload,
    ) -> Result<Renderer, Error> {
        Self::with_font_system(window, background, FontSystem::from_preload(fonts))
    }

    /// Returns the fonts and glyph caches.
    pub fn font_system(&self) -> &FontSystem {
        &self.fonts
    }

    /// Switches to the fonts in `fonts`.
    pub fn set_font_system(&mut self, fonts: FontSystem) {
        self.fonts = fonts;
        self.stale = true;
    }

    /// Creates an offscreen renderer.
    pub fn offscreen(
        width: f32,
        height: f32,
        scale: f32,
        background: Color,
    ) -> Result<Renderer, Error> {
        Self::offscreen_with(width, height, scale, background, &FontSet::default())
    }

    /// Like [`Self::offscreen`], with the fonts in `fonts`.
    pub fn offscreen_with(
        width: f32,
        height: f32,
        scale: f32,
        background: Color,
        fonts: &FontSet,
    ) -> Result<Renderer, Error> {
        let scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        let w = ((width * scale) as u32).max(0);
        let h = ((height * scale) as u32).max(0);
        let fonts = FontSystem::new(fonts)?;
        let snapshot = Snapshot {
            pixels: vec![0; (w as usize) * (h as usize)],
            width: w,
            height: h,
        };
        Ok(Renderer {
            window_id: None,
            window: None,
            background,
            fonts,
            text_antialias: TextAntialias::Grayscale,
            transparent: false,
            stale: true,
            wallpaper: None,
            display: scale,
            zoom: 1.0,
            scale,
            window_points: (width, height),
            offscreen: Some((w, h)),
            snapshot: Some(snapshot),
            threads: 0,
            _hinting: true,
        })
    }

    /// Creates an offscreen renderer with fonts loaded ahead by [`FontPreload`].
    pub fn offscreen_with_preload(
        width: f32,
        height: f32,
        scale: f32,
        background: Color,
        fonts: FontPreload,
    ) -> Renderer {
        let scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        let w = ((width * scale) as u32).max(0);
        let h = ((height * scale) as u32).max(0);
        let snapshot = Snapshot {
            pixels: vec![0; (w as usize) * (h as usize)],
            width: w,
            height: h,
        };
        Renderer {
            window_id: None,
            window: None,
            background,
            fonts: FontSystem::from_preload(fonts),
            text_antialias: TextAntialias::Grayscale,
            transparent: false,
            stale: true,
            wallpaper: None,
            display: scale,
            zoom: 1.0,
            scale,
            window_points: (width, height),
            offscreen: Some((w, h)),
            snapshot: Some(snapshot),
            threads: 0,
            _hinting: true,
        }
    }

    /// Rotates `buffers` offscreen images (accepted for compatibility).
    #[doc(hidden)]
    #[must_use]
    pub fn with_buffers(self, _buffers: usize) -> Renderer {
        self
    }

    /// Returns the last completed offscreen frame.
    pub fn snapshot(&self) -> Option<&Snapshot> {
        if self.window_id.is_none() {
            self.snapshot.as_ref()
        } else {
            None
        }
    }

    /// Keeps per-pixel alpha in frames.
    pub fn set_transparent(&mut self, transparent: bool) {
        self.stale |= transparent != self.transparent;
        self.transparent = transparent;
    }

    /// Returns whether frames keep per-pixel alpha.
    pub fn is_transparent(&self) -> bool {
        self.transparent
    }

    /// Returns whether the next frame is drawn whole.
    pub fn is_invalidated(&self) -> bool {
        self.stale
    }

    /// Tells the renderer the window state changed.
    pub fn window_changed(&mut self) {}

    /// Sets the background color.
    pub fn set_background(&mut self, background: Color) {
        if self.background != background {
            self.stale = true;
            self.background = background;
        }
    }

    /// Sets how text is antialiased.
    pub fn set_text_antialias(&mut self, antialias: TextAntialias) {
        self.stale |= antialias != self.text_antialias;
        self.text_antialias = antialias;
    }

    /// Returns how text is antialiased.
    pub fn text_antialias(&self) -> TextAntialias {
        self.text_antialias
    }

    /// Returns the scale factor: physical pixels per logical pixel.
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// Returns the zoom factor.
    pub fn zoom(&self) -> f32 {
        self.zoom
    }

    /// Sets the zoom (1 for none).
    pub fn set_zoom(&mut self, zoom: f32) {
        let zoom = if zoom.is_finite() && zoom > 0.0 {
            zoom
        } else {
            1.0
        };
        if zoom == self.zoom {
            return;
        }
        self.stale = true;
        self.scale = self.display * zoom;
        self.zoom = zoom;
    }

    /// Sets or removes the window background image.
    pub fn set_wallpaper(&mut self, wallpaper: Option<Arc<Wallpaper>>) {
        self.wallpaper = wallpaper;
        self.stale = true;
    }

    /// Returns the background image, if any.
    pub fn wallpaper(&self) -> Option<&Arc<Wallpaper>> {
        self.wallpaper.as_ref()
    }

    /// Draws with `threads` threads.
    #[doc(hidden)]
    #[must_use]
    pub fn with_threads(mut self, threads: usize) -> Renderer {
        self.threads = threads;
        self
    }

    /// Hints glyph outlines or not.
    #[doc(hidden)]
    #[must_use]
    pub fn with_hinting(mut self, hinting: bool) -> Renderer {
        self._hinting = hinting;
        self
    }

    /// Redraws the whole next frame.
    pub fn invalidate(&mut self) {
        self.stale = true;
    }

    /// Updates the size and scale factor; call when either changes.
    pub fn resize(&mut self) {
        if self.window_id.is_none() {
            return;
        }
        if let Some(window) = self.window.clone() {
            let info = window_geometry(&window);
            let before = (self.window_points, self.scale, self.display);
            self.window_points = (info.0, info.1);
            self.display = info.2;
            self.scale = self.display * self.zoom;
            self.stale |= (self.window_points, self.scale, self.display) != before;
        }
    }

    /// Returns when to call [`Self::make_idle_purgeable`], or `None`.
    pub fn purgeable_at(&self) -> Option<Instant> {
        None
    }

    /// Releases idle drawing buffers.
    pub fn make_idle_purgeable(&mut self) {}

    /// Returns the number of presentation buffers reclaimed by the system.
    pub fn take_reclaimed(&mut self) -> u32 {
        0
    }

    /// Sets whether the window is in the foreground.
    pub fn set_foreground(&mut self, _foreground: bool) {}

    /// Sets whether the window is fully occluded.
    pub fn set_occluded(&mut self, _occluded: bool) {}

    /// Returns the size of the window or offscreen image in logical pixels.
    pub fn logical_size(&self) -> (f32, f32) {
        if let Some((w, h)) = self.offscreen {
            (w as f32 / self.scale, h as f32 / self.scale)
        } else {
            (
                self.window_points.0 / self.zoom,
                self.window_points.1 / self.zoom,
            )
        }
    }

    /// Declares that the next draw covers `rect` with opaque content.
    pub fn cover_next_frame(&mut self, _rect: Rect) {}

    /// Declares base rectangles filled with the background.
    pub fn base_next_frame(&mut self, _rects: &[(Rect, Color)]) {}

    /// Declares the area that changes next frame.
    pub fn damage_next_frame(&mut self, _rect: Rect) {}

    /// Declares that pixels in `area` move by `(dx, dy)` next frame.
    pub fn scroll_next_frame(&mut self, _area: Rect, _dx: f32, _dy: f32) {}

    /// Draws a frame and presents it.
    pub fn draw(&mut self, user: impl FnMut(&mut Frame<'_>)) -> bool {
        self.draw_frame(false, user)
    }

    /// Draws a frame.
    #[doc(hidden)]
    pub fn draw_frame(
        &mut self,
        _app_frame: bool,
        mut user: impl FnMut(&mut Frame<'_>),
    ) -> bool {
        let background = self.background;
        let wallpaper = self.wallpaper.clone();
        let scale = self.scale;
        let target_factor = self.zoom;
        let transparent = self.transparent;
        let antialias = self.text_antialias;
        let _ = (antialias, self.threads);

        if self.window_id.is_none() {
            let (w, h) = self.offscreen.unwrap_or((0, 0));
            if w == 0 || h == 0 {
                return true;
            }
            let bounds = Rect::new(0.0, 0.0, w as f32 / scale, h as f32 / scale);
            let canvas = CpuCanvas::new(w, h, scale);
            let mut frame = Frame::new(
                &self.fonts,
                None,
                Some(canvas),
                false,
                scale,
                bounds,
                wallpaper,
                target_factor,
            );
            if !transparent {
                frame.background(background.alpha(1.0));
            }
            user(&mut frame);
            match frame.finish() {
                FrameEnd::Cpu(Some(canvas)) => {
                    let snapshot = canvas.snapshot();
                    self.snapshot = Some(snapshot);
                }
                FrameEnd::Cpu(None) => {}
                FrameEnd::Nsh(_) => {}
            }
            self.stale = false;
            return true;
        }

        let bounds = Rect::new(0.0, 0.0, self.logical_size().0, self.logical_size().1);
        let painter = nsh_core::element::Painter::new();
        let mut frame = Frame::new(
            &self.fonts,
            Some(painter),
            None,
            true,
            scale,
            bounds,
            wallpaper,
            target_factor,
        );
        if !transparent {
            frame.background(background.alpha(1.0));
        }
        user(&mut frame);
        if let FrameEnd::Nsh(drawing) = frame.finish() {
            if let Some(window) = &self.window {
                window.present_drawing(drawing);
            }
        }
        self.stale = false;
        true
    }

    /// Draws a `width` × `height` logical image on a transparent background.
    pub fn draw_transparent(
        &mut self,
        width: f32,
        height: f32,
        mut paint: impl FnMut(&mut Frame<'_>),
    ) -> Snapshot {
        let w = (width * self.scale).round().max(0.0) as u32;
        let h = (height * self.scale).round().max(0.0) as u32;
        if w == 0 || h == 0 {
            return Snapshot {
                pixels: Vec::new(),
                width: 0,
                height: 0,
            };
        }
        let bounds = Rect::new(0.0, 0.0, width, height);
        let canvas = CpuCanvas::new(w, h, self.scale);
        let mut frame = Frame::new(
            &self.fonts,
            None,
            Some(canvas),
            false,
            self.scale,
            bounds,
            None,
            1.0,
        );
        paint(&mut frame);
        match frame.finish() {
            FrameEnd::Cpu(Some(canvas)) => canvas.snapshot(),
            _ => Snapshot {
                pixels: Vec::new(),
                width: 0,
                height: 0,
            },
        }
    }

    pub(crate) fn background(&self) -> Color {
        self.background
    }
}


//! cpui-render 0.4's API, drawing through NSH's canvas.
//!
//! Winc lays out and paints with `Frame`; this shim records those operations
//! into an NSH [`Painter`](nsh_core::element::Painter) instead of rasterizing
//! them itself, and measures text with NSH's text engine so what it measures
//! is what NSH draws. `Renderer` presents into the NSH canvas of a window the
//! winit shim owns.
//!
//! `Snapshot` is synchronous, while NSH's `Painter::render` is asynchronous.
//! Offscreen renderers, `draw_transparent` and captures therefore rasterize on
//! the CPU with the same font database (`fontdb`/`skrifa`) and `tiny-skia`.
//! On screen, every frame and every text measure goes through NSH; a CPU mirror
//! of the recorded operations is only materialized when a frame captures
//! pixels.

#[cfg(target_os = "linux")]
mod canvas_fonts;
mod color;
mod cpu;
mod effects;
mod error;
mod fonts_cpu;
mod frame;
mod geometry;
mod gradient;
mod nsh_sink;
mod renderer;
mod text;
mod vector;
mod wallpaper;

pub mod doctest {
    //! Support for documentation examples.
    use crate::{Color, Frame, Renderer};

    /// Draws one frame with `paint` on a 300 × 200 offscreen canvas.
    pub fn frame(paint: impl FnOnce(&mut Frame<'_>)) {
        let Ok(mut renderer) = Renderer::offscreen(300.0, 200.0, 1.0, Color::hex(0xffffff))
        else {
            return;
        };
        let mut paint = Some(paint);
        renderer.draw(|frame| {
            if let Some(paint) = paint.take() {
                paint(frame);
            }
        });
    }
}

pub use color::Color;
pub use effects::Capture;
pub use error::Error;
pub use frame::{Covered, Frame, Stroke};
pub use geometry::{Corners, Rect};
pub use gradient::{ColorStop, GradientShape};
pub use renderer::{Renderer, Snapshot};
pub use text::FontSystem;
pub use text::{
    DesktopAntialias, DesktopTextSettings, Direction, Font, FontError, FontFamily, FontKind,
    FontSet, FontSpec, FontStack, FontWeight, FontWeights, GenericFamily, Metrics,
    OutlineFont, OutlineFonts, OutlineGlyph, OutlineMetrics, SubpixelOrder, TextAntialias,
    TextCluster, installed_fonts, refresh_installed_fonts, squeezable, tab_stop,
};
pub use vector::{FillRule, LineCap, LineJoin, Path, PathList, StrokeStyle};
pub use wallpaper::{Wallpaper, WallpaperFit};

/// The bundled font files found beside the app or in `assets/fonts`, in
/// default stack order, with their contents for registration before the first
/// NSH render.
pub fn bundled_font_data() -> Vec<(std::path::PathBuf, Vec<u8>)> {
    fonts_cpu::bundled_font_data()
}

/// Loads `paths` into the CPU font database before the first measurement and
/// records them as registered with NSH. Call it for the files passed to
/// `Root::font`, before starting NSH.
pub fn preload_fonts(paths: &[std::path::PathBuf]) {
    fonts_cpu::preload_fonts(paths);
}

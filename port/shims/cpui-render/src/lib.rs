//! cpui-render 0.4's API, drawing through NSH's canvas.
//!
//! Winc lays out and paints with `Frame`; this shim records those operations
//! into an NSH [`Painter`](nsh_core::element::Painter) instead of rasterizing
//! them itself, and measures text with NSH's text engine so what it measures
//! is what NSH draws. `Renderer` presents into the NSH canvas of a window the
//! winit shim owns.

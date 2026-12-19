//! Scenes shared by the offscreen CPU golden run and the NSH-canvas golden run.
//! Only uses cpui-render 0.4.0's public API.

use cpui_render::{
    Color, ColorStop, FillRule, Font, Frame, GradientShape, Path, Rect, Stroke, StrokeStyle,
    Wallpaper, WallpaperFit,
};

pub const WIDTH: f32 = 800.0;
pub const HEIGHT: f32 = 600.0;

fn ink() -> Color {
    Color::hex(0x18181b)
}
fn muted() -> Color {
    Color::hex(0x71717a)
}

pub fn scenes() -> Vec<&'static str> {
    vec![
        "text",
        "shapes",
        "gradients",
        "editor",
        "capture",
        "wallpaper",
    ]
}

pub fn background_color(scene: &str) -> Color {
    match scene {
        "editor" => Color::hex(0x0f1117),
        _ => Color::hex(0xffffff),
    }
}

pub fn wallpaper_for_scene(scene: &str) -> Option<Wallpaper> {
    if scene != "wallpaper" {
        return None;
    }
    let mut rgba = Vec::new();
    let (w, h) = (64u32, 48u32);
    for y in 0..h {
        for x in 0..w {
            let band = ((x / 8) + (y / 8)) % 2;
            let (r, g, b) = if band == 0 { (37, 99, 235) } else { (124, 58, 237) };
            rgba.extend_from_slice(&[r, g, b, 255]);
        }
    }
    Wallpaper::new(w, h, &rgba, 0.45, WallpaperFit::Fill)
}

pub fn draw(scene: &str, frame: &mut Frame<'_>) {
    match scene {
        "text" => draw_text(frame),
        "shapes" => draw_shapes(frame),
        "gradients" => draw_gradients(frame),
        "editor" => draw_editor(frame),
        "capture" => draw_capture(frame),
        "wallpaper" => draw_wallpaper_scene(frame),
        _ => draw_text(frame),
    }
}

fn draw_text(frame: &mut Frame<'_>) {
    let clip = frame.bounds();
    frame.rect(clip, Color::hex(0xffffff));
    let header = Font::ui(24.0).weight(cpui_render::FontWeight(600));
    frame.text(header, (28.0, 48.0), "Winc on NSH", ink(), clip);
    frame.text(Font::ui(16.0), (28.0, 78.0), "Interface text at 16px regular", ink(), clip);
    frame.text(Font::ui(16.0).bold(), (28.0, 104.0), "Interface text at 16px bold", ink(), clip);
    frame.text(Font::ui(16.0).italic(), (28.0, 130.0), "Interface text at 16px italic", ink(), clip);
    frame.text(
        Font::ui(16.0).weight(cpui_render::FontWeight(500)),
        (28.0, 156.0),
        "Interface text at 16px medium",
        ink(),
        clip,
    );
    for (i, size) in [10.0f32, 11.0, 12.0, 13.0, 14.0, 18.0, 28.0].into_iter().enumerate() {
        let y = 188.0 + i as f32 * 24.0;
        frame.text(
            Font::ui(size),
            (28.0, y),
            &format!("The quick brown fox jumps over the lazy dog 0123456789 — {size}px"),
            ink(),
            clip,
        );
    }
    let mono = Font::mono(13.0);
    frame.text(mono, (28.0, 380.0), "fn main() { println!(\"hello, winc\"); }", ink(), clip);
    frame.text(mono.bold(), (28.0, 404.0), "const MAX: usize = 4096; // bold mono", ink(), clip);
    frame.text(mono.italic(), (28.0, 428.0), "let italic_mono = true; // italic", ink(), clip);
    frame.text(Font::mono(15.0), (28.0, 456.0), "0O1lI  rn m  => != === !== -> ::", ink(), clip);
    frame.text(
        Font::ui(14.0).tabular_nums(),
        (28.0, 486.0),
        "Tabular: 01:59:59   12:34:56   99:00:01",
        muted(),
        clip,
    );
    // Mixed styles in one baseline, clipping and text_in.
    let text = "中文——mixed shaped text";
    let part_end = frame.text_in(
        Font::ui(18.0),
        (28.0, 524.0),
        text,
        "中文".len()..text.len(),
        Color::hex(0x2563eb),
        clip,
    );
    frame.text(Font::ui(12.0), (28.0, 548.0), &format!("text_in ended at {part_end:.1}"), muted(), clip);
    frame.text(Font::ui(14.0), (420.0, 548.0), "שלום world", ink(), clip);
    let width = frame.measure(Font::ui(14.0), "measure width");
    frame.text(Font::ui(12.0), (420.0, 572.0), &format!("measure: {width:.2}"), muted(), clip);
}

fn draw_shapes(frame: &mut Frame<'_>) {
    let clip = frame.bounds();
    frame.rect(clip, Color::hex(0xfafafa));
    // Rounded rectangles, varying radii and per-corner radii.
    frame.rounded(Rect::new(20.0, 20.0, 120.0, 64.0), 4.0, Color::hex(0x2563eb));
    frame.rounded(Rect::new(156.0, 20.0, 120.0, 64.0), 12.0, Color::hex(0x7c3aed));
    frame.rounded(Rect::new(292.0, 20.0, 120.0, 64.0), 28.0, Color::hex(0x059669));
    frame.rounded(
        Rect::new(428.0, 20.0, 140.0, 64.0),
        [16.0, 4.0, 16.0, 4.0],
        Color::hex(0xd97706),
    );
    frame.rounded(Rect::new(584.0, 20.0, 120.0, 64.0), 6.0, Color::hex(0xef4444).alpha(0.55));
    frame.rect(Rect::new(20.0, 100.0, 684.0, 1.0), Color::hex(0xe4e4e7));

    // Strokes: rounded rects, dashed, lines/circles/arcs.
    frame.stroke_rounded(
        Rect::new(20.0, 116.0, 140.0, 60.0),
        10.0,
        StrokeStyle::new(2.0),
        Color::hex(0x18181b),
        clip,
    );
    frame.stroke_rounded(
        Rect::new(180.0, 116.0, 140.0, 60.0),
        10.0,
        StrokeStyle::new(2.0).cap(cpui_render::LineCap::Round),
        Color::hex(0x71717a),
        clip,
    );
    let dashes = [8.0f32, 5.0];
    frame.stroke_rounded(
        Rect::new(340.0, 116.0, 140.0, 60.0),
        10.0,
        StrokeStyle::new(1.5).dash(&dashes, 0.0),
        Color::hex(0x2563eb),
        clip,
    );
    let shapes = [
        Stroke::Line(510.0, 136.0, 570.0, 136.0),
        Stroke::Line(540.0, 126.0, 540.0, 166.0),
        Stroke::Circle(610.0, 146.0, 16.0),
        Stroke::Arc(664.0, 146.0, 16.0, -std::f32::consts::FRAC_PI_2, std::f32::consts::FRAC_PI_2),
    ];
    frame.stroke(&shapes, 2.5, Color::hex(0x16a34a), clip);
    let closed = Stroke::rounded_rect(Rect::new(700.0, 126.0, 64.0, 40.0), 8.0);
    frame.stroke(&closed, 1.5, Color::hex(0xdc2626), clip);

    // Paths, polygon.
    let mut path = Path::new();
    path.move_to(30.0, 240.0)
        .quad_to(70.0, 190.0, 110.0, 240.0)
        .cubic_to(130.0, 260.0, 150.0, 250.0, 170.0, 220.0)
        .line_to(170.0, 280.0)
        .line_to(30.0, 280.0)
        .close();
    frame.fill_path(&path, FillRule::NonZero, Color::hex(0x0891b2).alpha(0.5), clip);
    frame.stroke_path(
        &path,
        StrokeStyle::new(2.0).join(cpui_render::LineJoin::Round),
        Color::hex(0x0e7490),
        clip,
    );
    let mut diamond = Path::new();
    diamond
        .move_to(230.0, 220.0)
        .line_to(280.0, 250.0)
        .line_to(230.0, 280.0)
        .line_to(180.0, 250.0)
        .close()
        .move_to(230.0, 236.0)
        .line_to(260.0, 250.0)
        .line_to(230.0, 264.0)
        .line_to(200.0, 250.0)
        .close();
    frame.fill_path(&diamond, FillRule::EvenOdd, Color::hex(0xbe185d), clip);
    frame.polygon(
        &[(310.0, 220.0), (350.0, 220.0), (330.0, 280.0)],
        Color::hex(0x65a30d),
        clip,
    );

    // Clipping and opacity.
    frame.within(Rect::new(400.0, 210.0, 100.0, 80.0), |frame| {
        frame.rounded(
            Rect::new(390.0, 200.0, 140.0, 110.0),
            16.0,
            Color::hex(0xf97316),
        );
        frame.rect(Rect::new(400.0, 220.0, 100.0, 2.0), Color::hex(0xffffff).alpha(0.7));
    });
    frame.rect_clipped(
        Rect::new(520.0, 210.0, 100.0, 80.0),
        0.0,
        Color::hex(0x0ea5e9),
        Rect::new(540.0, 215.0, 70.0, 60.0),
    );
    frame.with_opacity(0.5, |frame| {
        frame.rounded(Rect::new(640.0, 210.0, 80.0, 80.0), 12.0, Color::hex(0x18181b));
        frame.rounded(Rect::new(660.0, 230.0, 80.0, 80.0), 12.0, Color::hex(0x18181b));
    });
    frame.with_fade(Color::hex(0xfafafa), 0.35, |frame| {
        frame.rounded(Rect::new(720.0, 210.0, 60.0, 80.0), 10.0, Color::hex(0x2563eb));
    });

    // Shadows and rounded corners.
    for (i, (blur, offset)) in [(0.0f32, 0.0f32), (6.0, 2.0), (12.0, 4.0), (20.0, 6.0)]
        .into_iter()
        .enumerate()
    {
        let rect = Rect::new(30.0 + i as f32 * 180.0, 340.0, 140.0, 70.0);
        let covered = frame.covered(rect, 10.0);
        frame.shadow(
            rect,
            10.0,
            blur,
            offset,
            Color::hex(0x000000).alpha(0.18),
            Some(covered),
        );
        frame.rounded(rect, 10.0, Color::hex(0xffffff));
        frame.stroke_rounded(rect, 10.0, StrokeStyle::new(1.0), Color::hex(0xe4e4e7), clip);
    }
    // round_corners: trim blue square with white surface
    let photo = Rect::new(40.0, 450.0, 120.0, 80.0);
    frame.rect(photo, Color::hex(0x2563eb));
    frame.round_corners(photo, 18.0, Color::hex(0xfafafa));
    let photo2 = Rect::new(200.0, 450.0, 120.0, 80.0);
    frame.rect(photo2, Color::hex(0x7c3aed));
    frame.round_surface_corners(photo2, 18.0, Color::hex(0xffffff));
    // Checkerboard
    frame.checker(
        Rect::new(370.0, 450.0, 160.0, 80.0),
        10.0,
        (Color::hex(0xffffff), Color::hex(0xe4e4e7)),
        clip,
    );
    // Pixels and pixels_scaled
    let rgba = [
        255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
    ];
    frame.pixels((580.0, 450.0), 2, 2, &rgba, clip);
    frame.pixels_scaled(Rect::new(620.0, 450.0, 64.0, 48.0), 2, 2, &rgba, clip);
    // shift + clip
    frame.shifted((12, 8), (0, 0, 1600, 1200), |frame| {
        frame.rounded(Rect::new(710.0, 450.0, 60.0, 40.0), 8.0, Color::hex(0xec4899));
    });
}

fn draw_gradients(frame: &mut Frame<'_>) {
    let clip = frame.bounds();
    frame.rect(clip, Color::hex(0xffffff));
    let blue = ColorStop::new(Color::hex(0x2563eb), 0.0);
    let purple = ColorStop::new(Color::hex(0x7c3aed), 1.0);
    let multi = [
        ColorStop::new(Color::hex(0xef4444), 0.0),
        ColorStop::new(Color::hex(0xf59e0b), 0.35),
        ColorStop::new(Color::hex(0x22c55e), 0.65),
        ColorStop::new(Color::hex(0x3b82f6), 1.0),
    ];
    frame.fill_gradient(
        Rect::new(20.0, 20.0, 160.0, 80.0),
        8.0,
        GradientShape::Linear(90.0),
        &[blue, purple],
        clip,
    );
    frame.fill_gradient(
        Rect::new(200.0, 20.0, 160.0, 80.0),
        8.0,
        GradientShape::Linear(180.0),
        &multi,
        clip,
    );
    frame.fill_gradient(
        Rect::new(380.0, 20.0, 160.0, 80.0),
        [12.0, 0.0, 12.0, 0.0],
        GradientShape::Linear(135.0),
        &[blue, purple],
        clip,
    );
    frame.fill_gradient(
        Rect::new(20.0, 130.0, 160.0, 160.0),
        16.0,
        GradientShape::Radial,
        &[blue, purple],
        clip,
    );
    frame.fill_gradient(
        Rect::new(200.0, 130.0, 240.0, 120.0),
        12.0,
        GradientShape::Radial,
        &[
            ColorStop::new(Color::hex(0xfef08a), 0.0),
            ColorStop::new(Color::hex(0xf97316).alpha(0.7), 0.6),
            ColorStop::new(Color::hex(0x7c3aed).alpha(0.1), 1.0),
        ],
        clip,
    );
    // Path gradient
    let mut path = Path::new();
    path.move_to(470.0, 250.0)
        .quad_to(530.0, 110.0, 590.0, 250.0)
        .line_to(590.0, 270.0)
        .line_to(470.0, 270.0)
        .close();
    frame.fill_path_gradient(
        &path,
        FillRule::NonZero,
        GradientShape::Linear(180.0),
        &[ColorStop::new(Color::hex(0x2563eb).alpha(0.6), 0.0), ColorStop::new(Color::hex(0x2563eb).alpha(0.0), 1.0)],
        Rect::new(470.0, 130.0, 120.0, 140.0),
        clip,
    );
    // Gradients under opacity and fade.
    frame.with_opacity(0.6, |frame| {
        frame.fill_gradient(
            Rect::new(630.0, 130.0, 140.0, 80.0),
            8.0,
            GradientShape::Linear(90.0),
            &[blue, purple],
            clip,
        );
    });
    frame.with_fade(Color::hex(0xffffff), 0.4, |frame| {
        frame.fill_gradient(
            Rect::new(630.0, 230.0, 140.0, 80.0),
            8.0,
            GradientShape::Linear(180.0),
            &multi,
            clip,
        );
    });
    // a strip of gradient clipped
    frame.within(Rect::new(20.0, 330.0, 300.0, 80.0), |frame| {
        frame.fill_gradient(
            Rect::new(0.0, 320.0, 400.0, 100.0),
            0.0,
            GradientShape::Linear(90.0),
            &[
                ColorStop::new(Color::hex(0x0f172a), 0.0),
                ColorStop::new(Color::hex(0x22d3ee), 0.5),
                ColorStop::new(Color::hex(0xf43f5e), 1.0),
            ],
            frame.bounds(),
        );
    });
    // linear with rounded square radial in a card
    frame.rounded(Rect::new(360.0, 330.0, 220.0, 100.0), 14.0, Color::hex(0xf4f4f5));
    frame.fill_gradient(
        Rect::new(372.0, 342.0, 196.0, 76.0),
        10.0,
        GradientShape::Linear(45.0),
        &[blue, purple],
        clip,
    );
}

fn draw_editor(frame: &mut Frame<'_>) {
    let bounds = frame.bounds();
    frame.rect(bounds, Color::hex(0x0f1117));
    // Title bar gradient accent
    frame.fill_gradient(
        Rect::new(0.0, 0.0, 800.0, 4.0),
        0.0,
        GradientShape::Linear(90.0),
        &[
            ColorStop::new(Color::hex(0x2563eb), 0.0),
            ColorStop::new(Color::hex(0x7c3aed), 0.55),
            ColorStop::new(Color::hex(0xec4899), 1.0),
        ],
        bounds,
    );
    // Sidebar
    frame.surface(Rect::new(0.0, 4.0, 168.0, 560.0), Color::hex(0x151821));
    frame.rect(Rect::new(168.0, 4.0, 1.0, 560.0), Color::hex(0x262a36));
    frame.text(Font::ui(11.0).bold(), (14.0, 30.0), "EXPLORER", Color::hex(0x8b93a7), bounds);
    let files = [
        ("src", 0, true),
        ("app.rs", 1, false),
        ("editor.rs", 1, false),
        ("terminal.rs", 1, false),
        ("tests", 1, true),
        ("golden.rs", 2, false),
        ("Cargo.toml", 0, false),
        ("README.md", 0, false),
    ];
    for (i, (name, depth, dir)) in files.into_iter().enumerate() {
        let y = 58.0 + i as f32 * 24.0;
        if i == 2 {
            frame.rounded(Rect::new(8.0, y - 15.0, 152.0, 22.0), 5.0, Color::hex(0x1e293b));
        }
        let color = if i == 2 { Color::hex(0xe2e8f0) } else { Color::hex(0x9aa4b2) };
        let label = if dir { format!("{name}/") } else { name.to_string() };
        frame.text(
            Font::ui(13.0),
            (18.0 + depth as f32 * 14.0, y),
            &label,
            color,
            bounds,
        );
    }
    // Editor surface + tab bar
    frame.surface(Rect::new(169.0, 4.0, 631.0, 560.0), Color::hex(0x0f1117));
    frame.rect(Rect::new(169.0, 4.0, 631.0, 36.0), Color::hex(0x12151d));
    let tab = Rect::new(180.0, 10.0, 132.0, 34.0);
    frame.rounded(tab, 8.0, Color::hex(0x0f1117));
    frame.text(Font::ui(13.0), (196.0, 32.0), "app.rs", Color::hex(0xe2e8f0), bounds);
    frame.text(Font::ui(13.0), (338.0, 32.0), "editor.rs", Color::hex(0x7b8496), bounds);
    frame.rect(Rect::new(169.0, 43.0, 631.0, 1.0), Color::hex(0x262a36));
    // Line numbers and code
    let mono = Font::mono(13.0);
    let gutter = Color::hex(0x525c70);
    let text = Color::hex(0xd7dde8);
    let keyword = Color::hex(0xc084fc);
    let string = Color::hex(0x86efac);
    let number = Color::hex(0xfbbf24);
    let comment = Color::hex(0x64748b);
    // active line
    frame.rect(Rect::new(169.0, 76.0, 631.0, 22.0), Color::hex(0x161b26));
    for line in 0..20 {
        let y = 92.0 + line as f32 * 22.0;
        if line == 3 {
            frame.rect(Rect::new(169.0, y - 18.0, 631.0, 22.0), Color::hex(0x172033));
            frame.rect(Rect::new(174.0, y - 16.0, 2.0, 20.0), Color::hex(0x60a5fa));
        }
        frame.text(Font::mono(12.0), (196.0, y), &format!("{:>3}", line + 1), gutter, bounds);
        let (code, color): (&str, Color) = match line {
            0 => ("use std::sync::Arc;", keyword),
            1 => ("", text),
            2 => ("pub struct Editor {", keyword),
            3 => ("    pub scale: f32,", text),
            4 => ("    pub title: String,", text),
            5 => ("}", keyword),
            6 => ("", text),
            7 => ("impl Editor {", keyword),
            8 => ("    pub fn draw(&self, frame: &mut Frame) {", text),
            9 => ("        // paint the visible rows", comment),
            10 => ("        for row in 0..80 {", keyword),
            11 => ("            frame.cell_char(font, at, cell, 1, 'x', ink, clip);", text),
            12 => ("        }", keyword),
            13 => ("        let footer = \"NSH canvas\";", string),
            14 => ("        let limit = 16384;", number),
            15 => ("    }", keyword),
            _ => ("", text),
        };
        if !code.is_empty() {
            frame.text(mono, (216.0, y), code, color, bounds);
        }
    }
    // selection and caret
    frame.within(Rect::new(216.0, 136.0, 240.0, 20.0), |frame| {
        frame.rounded(Rect::new(214.0, 136.0, 320.0, 20.0), 3.0, Color::hex(0x2563eb).alpha(0.35));
    });
    frame.rect(Rect::new(330.0, 136.0, 1.5, 20.0), Color::hex(0xf8fafc));
    // floating card popup with shadow
    let card = Rect::new(520.0, 180.0, 230.0, 150.0);
    let covered = frame.covered(card, 12.0);
    frame.shadow(card, 12.0, 20.0, 6.0, Color::hex(0x000000).alpha(0.45), Some(covered));
    frame.rounded(card, 12.0, Color::hex(0x1c2030));
    frame.stroke_rounded(card, 12.0, StrokeStyle::new(1.0), Color::hex(0x334155), bounds);
    frame.text(Font::ui(14.0).bold(), (536.0, 212.0), "Command Palette", Color::hex(0xf1f5f9), bounds);
    frame.fill_gradient(
        Rect::new(536.0, 226.0, 198.0, 2.0),
        0.0,
        GradientShape::Linear(90.0),
        &[
            ColorStop::new(Color::hex(0x3b82f6), 0.0),
            ColorStop::new(Color::hex(0x8b5cf6), 1.0),
        ],
        bounds,
    );
    for (i, (label, key)) in [("Open file", "⌘P"), ("Search", "⌘⇧F"), ("Toggle terminal", "⌘J")]
        .into_iter()
        .enumerate()
    {
        let y = 252.0 + i as f32 * 24.0;
        if i == 0 {
            frame.rounded(Rect::new(530.0, y - 16.0, 210.0, 22.0), 5.0, Color::hex(0x2563eb).alpha(0.22));
        }
        frame.text(Font::ui(13.0), (540.0, y), label, Color::hex(0xe2e8f0), bounds);
        let kw = frame.measure(Font::mono(11.0), key);
        frame.text(Font::mono(11.0), (730.0 - kw, y), key, Color::hex(0x94a3b8), bounds);
    }
    // scrollbar
    frame.rounded(Rect::new(784.0, 60.0, 8.0, 300.0), 4.0, Color::hex(0x1f2633));
    frame.rounded(Rect::new(784.0, 90.0, 8.0, 110.0), 4.0, Color::hex(0x475569));
    // status bar
    frame.rect(Rect::new(0.0, 564.0, 800.0, 36.0), Color::hex(0x0b0d13));
    frame.fill_gradient(
        Rect::new(0.0, 564.0, 800.0, 1.0),
        0.0,
        GradientShape::Linear(90.0),
        &[
            ColorStop::new(Color::hex(0x1d4ed8).alpha(0.8), 0.0),
            ColorStop::new(Color::hex(0x7c3aed).alpha(0.8), 1.0),
        ],
        bounds,
    );
    frame.text(Font::ui(12.0), (14.0, 587.0), "main", Color::hex(0x93c5fd), bounds);
    frame.text(Font::ui(12.0), (52.0, 587.0), "0 errors  2 warnings", Color::hex(0x94a3b8), bounds);
    frame.text(Font::mono(12.0), (560.0, 587.0), "Ln 4, Col 18   Rust   UTF-8", Color::hex(0x94a3b8), bounds);
    // cell drawing sample in sidebar bottom
    let cell = frame.metrics(Font::mono(13.0)).cell;
    for (col, c) in "> git status".chars().enumerate() {
        let x = 14.0 + col as f32 * cell;
        frame.cell_char(Font::mono(13.0), (x, 548.0), cell, 1, c, Color::hex(0x86efac), bounds);
    }
}

fn draw_capture(frame: &mut Frame<'_>) {
    let bounds = frame.bounds();
    frame.rect(bounds, Color::hex(0xf1f5f9));
    frame.text(Font::ui(14.0), (24.0, 32.0), "Capture / restore / blend", ink(), bounds);
    let card = Rect::new(60.0, 70.0, 260.0, 150.0);
    frame.fill_gradient(
        card,
        16.0,
        GradientShape::Linear(135.0),
        &[
            ColorStop::new(Color::hex(0x2563eb), 0.0),
            ColorStop::new(Color::hex(0x7c3aed), 1.0),
        ],
        bounds,
    );
    frame.text(Font::ui(18.0).bold(), (82.0, 118.0), "Saved card", Color::hex(0xffffff), bounds);
    frame.text(Font::ui(13.0), (82.0, 146.0), "capture keeps these pixels", Color::hex(0xe0e7ff), bounds);
    frame.rounded(Rect::new(82.0, 166.0, 84.0, 24.0), 12.0, Color::hex(0xffffff).alpha(0.22));
    frame.text(Font::ui(12.0), (96.0, 182.0), "Action", Color::hex(0xffffff), bounds);
    let shot = frame.capture(card);
    // Replace the card area with a ghost and blend the capture back at 94% and alpha.
    frame.rounded(card, 16.0, Color::hex(0xcbd5e1));
    frame.rect(Rect::new(60.0, 248.0, 260.0, 1.0), Color::hex(0x94a3b8));
    frame.text(Font::ui(12.0), (60.0, 268.0), "capture + restore tint", muted(), bounds);
    frame.restore(&shot, Color::hex(0x000000).alpha(0.25));
    // Blend the capture again smaller on the right.
    frame.blend(&shot, 16.0, 0.75, 0.86);
    // moved clone position illustration: draw a second card and capture into it
    let card2 = Rect::new(470.0, 300.0, 220.0, 100.0);
    frame.rounded(card2, 14.0, Color::hex(0x0f172a));
    frame.text(Font::ui(14.0), (488.0, 342.0), "Second card", Color::hex(0xffffff), bounds);
    let mut saved = cpui_render::Capture::default();
    frame.capture_into(card2, &mut saved);
    frame.rect(Rect::new(470.0, 300.0, 220.0, 100.0), Color::hex(0x94a3b8));
    frame.blend(&saved, 14.0, 0.4, 1.0);
    frame.text(Font::ui(11.0), (470.0, 426.0), &format!("covers: {}", saved.covers(card2, frame.scale())), muted(), bounds);
}

fn draw_wallpaper_scene(frame: &mut Frame<'_>) {
    let bounds = frame.bounds();
    frame.surface(Rect::new(0.0, 0.0, 800.0, 600.0), Color::hex(0xffffff));
    frame.surface(Rect::new(0.0, 0.0, 180.0, 600.0), Color::hex(0xf8fafc));
    frame.surface(Rect::new(180.0, 44.0, 620.0, 556.0), Color::hex(0xffffff));
    frame.rounded(Rect::new(210.0, 80.0, 280.0, 160.0), 18.0, Color::hex(0xffffff));
    frame.shadow(
        Rect::new(210.0, 80.0, 280.0, 160.0),
        18.0,
        16.0,
        4.0,
        Color::hex(0x000000).alpha(0.2),
        None,
    );
    frame.text(Font::ui(20.0).bold(), (234.0, 118.0), "Card over wallpaper", ink(), bounds);
    frame.text(Font::ui(13.0), (234.0, 146.0), "Surfaces show it; cards do not.", muted(), bounds);
    frame.surface_clipped(
        Rect::new(540.0, 80.0, 220.0, 120.0),
        16.0,
        Color::hex(0x34d399),
        bounds,
    );
}

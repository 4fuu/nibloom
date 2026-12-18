use cpui_icons::{IconName, Shape, GRID, MAX_SHAPES};
use std::fmt::Write;
use std::fs;
use std::path::PathBuf;

fn check_shapes() -> usize {
    let mut max_shapes = 0;
    for &icon in IconName::ALL {
        let shapes = icon.shapes();
        assert!(!shapes.is_empty(), "{icon:?} has no shapes");
        assert!(shapes.len() <= MAX_SHAPES, "{icon:?} has {} shapes", shapes.len());
        max_shapes = max_shapes.max(shapes.len());
        for shape in &shapes {
            match *shape {
                Shape::Line { from, to } => {
                    for (x, y) in [from, to] {
                        assert!(x.is_finite() && y.is_finite(), "{icon:?} has a non-finite line");
                        assert!(
                            (0.0..=GRID).contains(&x) && (0.0..=GRID).contains(&y),
                            "{icon:?} leaves the grid"
                        );
                    }
                }
                Shape::Circle { center, radius } => {
                    assert!(radius.is_finite() && radius > 0.0, "{icon:?} has a bad circle");
                    for (x, y) in [
                        (center.0 - radius, center.1 - radius),
                        (center.0 + radius, center.1),
                        (center.0, center.1 + radius),
                    ] {
                        assert!(
                            x.is_finite()
                                && y.is_finite()
                                && (0.0..=GRID).contains(&x)
                                && (0.0..=GRID).contains(&y),
                            "{icon:?} leaves the grid"
                        );
                    }
                }
                Shape::Arc {
                    center,
                    radius,
                    start,
                    end,
                } => {
                    assert!(radius.is_finite() && radius > 0.0, "{icon:?} has a bad arc");
                    assert!(
                        (0.0..=GRID).contains(&center.0) && (0.0..=GRID).contains(&center.1),
                        "{icon:?} has an arc center outside the grid"
                    );
                    assert!(end > start && end - start <= 360.001, "{icon:?} has a bad arc range");
                    let steps = ((end - start) / 2.0).ceil().max(8.0) as usize;
                    for i in 0..=steps {
                        let a = (start + (end - start) * i as f32 / steps as f32).to_radians();
                        let (x, y) = (center.0 + radius * a.cos(), center.1 + radius * a.sin());
                        assert!(
                            x.is_finite()
                                && y.is_finite()
                                && (0.0..=GRID).contains(&x)
                                && (0.0..=GRID).contains(&y),
                            "{icon:?} leaves the grid"
                        );
                    }
                }
            }
        }
    }
    max_shapes
}

fn shape_svg(shape: Shape, ox: f32, oy: f32, scale: f32, out: &mut String) {
    let sx = |x: f32| ox + x * scale;
    let sy = |y: f32| oy + y * scale;
    let width = 2.0 * scale;
    let style = format!(
        r##"fill="none" stroke="#111111" stroke-width="{width}" stroke-linecap="round" stroke-linejoin="round""##
    );
    match shape {
        Shape::Line { from, to } => {
            let _ = writeln!(
                out,
                r#"<line x1="{}" y1="{}" x2="{}" y2="{}" {style}/>"#,
                sx(from.0),
                sy(from.1),
                sx(to.0),
                sy(to.1)
            );
        }
        Shape::Circle { center, radius } => {
            let _ = writeln!(
                out,
                r#"<circle cx="{}" cy="{}" r="{}" {style}/>"#,
                sx(center.0),
                sy(center.1),
                radius * scale
            );
        }
        Shape::Arc {
            center,
            radius,
            start,
            end,
        } => {
            let point = |degrees: f32| {
                let a = degrees.to_radians();
                (
                    sx(center.0 + radius * a.cos()),
                    sy(center.1 + radius * a.sin()),
                )
            };
            let (a, b) = (point(start), point(end));
            let large = u8::from(end - start > 180.0);
            let r = radius * scale;
            let _ = writeln!(
                out,
                r#"<path d="M{} {}A{r} {r} 0 {large} 1 {} {}" {style}/>"#,
                a.0, a.1, b.0, b.1
            );
        }
    }
}

fn main() {
    let max_shapes = check_shapes();
    println!("{} icons checked, max {max_shapes} shapes, limit {MAX_SHAPES}", IconName::ALL.len());

    let path: PathBuf = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("../.amp/in/artifacts/cpui-icons-contact-sheet.svg"));
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent directory");
    }

    let cols = 10usize;
    let cell_w = 120.0f32;
    let cell_h = 94.0f32;
    let icon_scale = 2.0f32;
    let icon_origin = (16.0f32, 10.0f32);
    let rows = (IconName::ALL.len() + cols - 1) / cols;
    let width = cols as f32 * cell_w;
    let height = rows as f32 * cell_h;
    let mut svg = String::new();
    let _ = writeln!(
        svg,
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}">"##
    );
    let _ = writeln!(svg, r##"<rect width="{width}" height="{height}" fill="#ffffff"/>"##);
    for (i, &icon) in IconName::ALL.iter().enumerate() {
        let col = i % cols;
        let row = i / cols;
        let x = col as f32 * cell_w + icon_origin.0;
        let y = row as f32 * cell_h + icon_origin.1;
        for shape in &icon.shapes() {
            shape_svg(*shape, x, y, icon_scale, &mut svg);
        }
    }
    svg.push_str(
        r##"<g fill="#333333" font-family="ui-monospace, SFMono-Regular, Menlo, monospace" font-size="7">"##,
    );
    svg.push('\n');
    for (i, &icon) in IconName::ALL.iter().enumerate() {
        let col = i % cols;
        let row = i / cols;
        let x = col as f32 * cell_w + 4.0;
        let y = row as f32 * cell_h + 78.0;
        let _ = writeln!(
            svg,
            r#"<text x="{x}" y="{y}">{}</text>"#,
            icon.name()
        );
    }
    svg.push_str("</g>\n</svg>\n");
    fs::write(&path, svg).expect("write contact sheet");
    println!("wrote {}", path.display());
}

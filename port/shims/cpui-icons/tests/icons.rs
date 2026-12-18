use cpui_icons::{Category, IconName, Shape, GRID, MAX_SHAPES};
use std::collections::HashMap;
use std::path::Path;

fn shape_points(shape: Shape) -> Vec<(f32, f32)> {
    match shape {
        Shape::Line { from, to } => vec![from, to],
        Shape::Circle { center, radius } => {
            let mut pts = vec![
                (center.0 - radius, center.1 - radius),
                (center.0 + radius, center.1 + radius),
                center,
            ];
            pts.extend((0..64).map(|i| {
                let a = i as f32 * std::f32::consts::TAU / 64.0;
                (center.0 + radius * a.cos(), center.1 + radius * a.sin())
            }));
            pts
        }
        Shape::Arc {
            center,
            radius,
            start,
            end,
        } => {
            assert!(end > start, "arc from {start} to {end}");
            assert!(end - start <= 360.0 + 1e-3, "arc wraps more than a turn");
            let steps = ((end - start) / 2.0).ceil().max(8.0) as usize;
            (0..=steps)
                .map(|i| {
                    let a = (start + (end - start) * i as f32 / steps as f32).to_radians();
                    (center.0 + radius * a.cos(), center.1 + radius * a.sin())
                })
                .collect()
        }
    }
}

#[test]
fn every_icon_has_finite_shapes_inside_the_grid() {
    assert_eq!(IconName::ALL.len(), 313);
    let mut max_shapes = 0;
    for &icon in IconName::ALL {
        let shapes = icon.shapes();
        assert!(!shapes.is_empty(), "{icon:?} has no shapes");
        assert!(
            shapes.len() <= MAX_SHAPES,
            "{icon:?} has {} shapes",
            shapes.len()
        );
        max_shapes = max_shapes.max(shapes.len());
        for &shape in &shapes {
            match shape {
                Shape::Line { from, to } => {
                    for (x, y) in [from, to] {
                        assert!(x.is_finite() && y.is_finite(), "{icon:?} has non-finite line");
                    }
                }
                Shape::Circle { center, radius } => {
                    assert!(radius.is_finite() && radius > 0.0, "{icon:?} has bad circle");
                    assert!(
                        (0.0..=GRID).contains(&center.0) && (0.0..=GRID).contains(&center.1),
                        "{icon:?} has a circle center outside the grid"
                    );
                }
                Shape::Arc {
                    center,
                    radius,
                    start,
                    end,
                } => {
                    assert!(
                        radius.is_finite() && radius > 0.0,
                        "{icon:?} has bad arc"
                    );
                    assert!(
                        center.0.is_finite() && center.1.is_finite(),
                        "{icon:?} has non-finite arc"
                    );
                    assert!(
                        start.is_finite() && end.is_finite(),
                        "{icon:?} has non-finite arc angles"
                    );
                    assert!(
                        (0.0..=GRID).contains(&center.0) && (0.0..=GRID).contains(&center.1),
                        "{icon:?} has an arc center outside the grid"
                    );
                }
            }
            for (x, y) in shape_points(shape) {
                assert!(
                    (0.0..=GRID).contains(&x) && (0.0..=GRID).contains(&y),
                    "{icon:?} ({shape:?}) leaves the grid at ({x}, {y})"
                );
            }
        }
    }
    println!("max shapes per icon: {max_shapes}");
}

#[test]
fn names_keywords_and_categories_are_present() {
    for (i, &icon) in IconName::ALL.iter().enumerate() {
        assert!(!icon.name().is_empty());
        assert!(!icon.keywords().is_empty(), "{icon:?} has no keywords");
        assert!(Category::ALL.contains(&icon.category()));
        assert!(
            IconName::ALL[..i].iter().all(|other| other.name() != icon.name()),
            "{icon:?} is listed twice"
        );
    }
}

#[test]
fn svg_has_one_element_per_shape() {
    for &icon in IconName::ALL {
        let svg = icon.to_svg();
        let elements = svg.matches("<line").count()
            + svg.matches("<circle").count()
            + svg.matches("<path").count();
        assert_eq!(elements, icon.shapes().len(), "{icon:?}");
        assert!(svg.starts_with("<svg"));
        assert!(svg.ends_with("</svg>"));
    }
}

#[test]
fn placement_puts_an_edge_of_a_straight_line_on_a_whole_pixel() {
    for side in 12..=32 {
        let side = side as f32;
        for width in [cpui_icons::STROKE_WIDTH * side / GRID, 1.25] {
            let place = IconName::Minus.placement(side, width);
            let y = place.offset.1 + 12.0 * place.side / GRID;
            let whole = |edge: f32| (edge - edge.round()).abs() < 1e-3;
            assert!(
                whole(y - width / 2.0) || whole(y + width / 2.0),
                "side {side}: the line is at {y}, {width} wide"
            );
        }
    }
}

#[test]
fn placement_keeps_size_within_a_pixel_and_2_percent() {
    for &icon in IconName::ALL {
        for side in (24..=80).map(|n| n as f32 / 2.0) {
            for width in [cpui_icons::STROKE_WIDTH * side / GRID, side / 4.0] {
                let place = icon.placement(side, width);
                assert!(
                    (place.side / side - 1.0).abs() <= 0.02 + 1e-4
                        && (place.side - side).abs() <= 1.0 + 1e-3,
                    "{icon:?} at {side}: {}",
                    place.side
                );
                assert!(place.offset.0.abs() <= 1.0 && place.offset.1.abs() <= 1.0);
            }
        }
    }
}

fn upstream_extents() -> HashMap<String, f32> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("upstream-extents.json");
    let text = std::fs::read_to_string(&path).expect("read upstream-extents.json");
    let mut extents = HashMap::new();
    for line in text.lines() {
        let Some(rest) = line.trim().strip_prefix('"') else {
            continue;
        };
        let Some((name, rest)) = rest.split_once("\": {") else {
            continue;
        };
        let Some((_, value)) = rest.split_once("\"larger\": ") else {
            continue;
        };
        let number = value
            .split(|c: char| c.is_whitespace() || c == ',' || c == '}')
            .next()
            .expect("larger value");
        extents.insert(
            name.to_string(),
            number.parse::<f32>().expect("parse larger extent"),
        );
    }
    extents
}

fn ink_extent(icon: IconName) -> f32 {
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    let mut add = |x: f32, y: f32| {
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
    };
    for &shape in &icon.shapes() {
        match shape {
            Shape::Line { from, to } => {
                add(from.0, from.1);
                add(to.0, to.1);
            }
            Shape::Circle { center, radius } => {
                add(center.0 - radius, center.1 - radius);
                add(center.0 + radius, center.1 + radius);
            }
            Shape::Arc {
                center,
                radius,
                start,
                end,
            } => {
                let steps = ((end - start) * 4.0).ceil().max(8.0) as usize;
                for i in 0..=steps {
                    let a = (start + (end - start) * i as f32 / steps as f32).to_radians();
                    add(center.0 + radius * a.cos(), center.1 + radius * a.sin());
                }
            }
        }
    }
    (max_x - min_x).max(max_y - min_y)
}

#[test]
fn ink_extent_matches_upstream_within_two_percent() {
    let upstream = upstream_extents();
    assert_eq!(upstream.len(), IconName::ALL.len());
    let mut worst = (0.0f32, "");
    for &icon in IconName::ALL {
        let expected = upstream
            .get(icon.name())
            .copied()
            .unwrap_or_else(|| panic!("{icon:?} missing from upstream-extents.json"));
        let actual = ink_extent(icon);
        let ratio = actual / expected;
        let deviation = (ratio - 1.0).abs();
        assert!(
            deviation <= 0.02,
            "{icon:?}: ink extent {actual:.3} vs upstream {expected:.3} (ratio {ratio:.3})"
        );
        if deviation > worst.0 {
            worst = (deviation, icon.name());
        }
    }
    println!("worst ink-extent deviation: {:.3}% ({})", worst.0 * 100.0, worst.1);
}

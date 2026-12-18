//! Draws the golden scenes through the real NSH canvas path (`Renderer::new`
//! on screen -> NSH `Painter` -> `Painter::render`) and saves PNGs.

mod common;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use cpui_render::{FontSet, Renderer, Snapshot};
use nsh_core::canvas::render::RenderOptions;
use nsh_core::element::Painter;
use nsh_core::prelude::*;

fn save_png(snapshot: &Snapshot, path: &PathBuf) {
    let mut rgba = Vec::with_capacity(snapshot.pixels.len() * 4);
    for &p in &snapshot.pixels {
        let a = (p >> 24) & 0xff;
        let r = (p >> 16) & 0xff;
        let g = (p >> 8) & 0xff;
        let b = p & 0xff;
        if a == 0 {
            rgba.extend_from_slice(&[0, 0, 0, 0]);
        } else {
            let un = |c: u32| ((c * 255 + a / 2) / a).min(255) as u8;
            rgba.extend_from_slice(&[un(r), un(g), un(b), a as u8]);
        }
    }
    let png = nsh_core::image::rgba_png(snapshot.width, snapshot.height, &rgba);
    std::fs::write(path, png).unwrap();
}

async fn run(out: PathBuf, scale: f32) {
    let window = Arc::new(winit::window::Window::new(winit::window::WindowId(1)));
    for scene in common::scenes() {
        let bg = common::background_color(scene);
        let mut renderer = Renderer::new(window.clone(), bg, &FontSet::default()).unwrap();
        if let Some(wallpaper) = common::wallpaper_for_scene(scene) {
            renderer.set_wallpaper(Some(Arc::new(wallpaper)));
        }
        renderer.draw(|frame| common::draw(scene, frame));
        let frames = nsh_core::element::global::<HashMap<u64, Arc<nsh_core::canvas::Drawing>>>();
        let map = frames.get();
        let Some(drawing) = map.get(&1).cloned() else {
            eprintln!("no NSH drawing for scene {scene}");
            continue;
        };
        let painter = Painter::from((*drawing).clone());
        let mut options = RenderOptions::default();
        options.scale = Some(scale);
        options.format = nsh_core::canvas::render::ImageFormat::Png;
        let answer = painter.render(
            nsh_core::geometry::size(nsh_core::geometry::px(common::WIDTH), nsh_core::geometry::px(common::HEIGHT)),
            options,
        );
        match answer.await {
            Ok(png) => {
                let path = out.join(format!("{scene}-nsh.png"));
                std::fs::write(&path, &png).unwrap();
                println!("rendered {}", path.display());
            }
            Err(e) => eprintln!("render failed for {scene}: {e:?}"),
        }
    }
}

#[component]
pub fn App() -> impl IntoElement {
    let out = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(".amp/in/artifacts/nsh-golden"));
    let scale = std::env::args()
        .nth(2)
        .and_then(|s| s.parse().ok())
        .unwrap_or(2.0);
    let _ = std::fs::create_dir_all(&out);
    nsh_core::element::spawn(run(out, scale));
    view()
}

fn main() {
    nsh_platform_linux::run_app(
        nsh_platform_linux::AppSource::Rust(nsh_platform_linux::Root::of::<App>()),
        nsh_platform_linux::AppOptions {
            app_id: "com.example.cpui-golden".into(),
            title: "cpui-render golden".into(),
            size: (common::WIDTH as i32, common::HEIGHT as i32),
            ..Default::default()
        },
    );
}

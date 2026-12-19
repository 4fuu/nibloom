//! Offscreen CPU golden renderer (same scenes as the reference cpui-render).

mod common;

use std::path::PathBuf;

use cpui_render::Renderer;

fn save_png(snapshot: &cpui_render::Snapshot, path: &PathBuf) {
    let mut rgba = Vec::with_capacity(snapshot.pixels.len() * 4);
    for &p in &snapshot.pixels {
        let a = (p >> 24) & 0xff;
        let r = (p >> 16) & 0xff;
        let g = (p >> 8) & 0xff;
        let b = p & 0xff;
        if a == 0 {
            rgba.extend_from_slice(&[0, 0, 0, 0]);
        } else if a == 255 {
            rgba.extend_from_slice(&[r as u8, g as u8, b as u8, 255]);
        } else {
            let un = |c: u32| ((c * 255 + a / 2) / a).min(255) as u8;
            rgba.extend_from_slice(&[un(r), un(g), un(b), a as u8]);
        }
    }
    let png = nsh_core::image::rgba_png(snapshot.width, snapshot.height, &rgba);
    std::fs::write(path, png).unwrap();
}

fn main() {
    let out = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(".amp/in/orb-backup/golden-shim-cpu"));
    let scale = std::env::args()
        .nth(2)
        .and_then(|s| s.parse().ok())
        .unwrap_or(2.0);
    std::fs::create_dir_all(&out).unwrap();
    for scene in common::scenes() {
        let bg = common::background_color(scene);
        let mut renderer = Renderer::offscreen(common::WIDTH, common::HEIGHT, scale, bg).unwrap();
        if let Some(wallpaper) = common::wallpaper_for_scene(scene) {
            renderer.set_wallpaper(Some(std::sync::Arc::new(wallpaper)));
        }
        renderer.draw(|frame| common::draw(scene, frame));
        let snapshot = renderer.snapshot().unwrap();
        let path = out.join(format!("{scene}.png"));
        save_png(snapshot, &path);
        println!("{} {}x{}", path.display(), snapshot.width, snapshot.height);
    }
}

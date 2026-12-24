use super::*;
use crate::frame::{Frame, FrameEnd};
use crate::{FontSet, Rect};
use nsh_core::canvas::{CanvasOp, Drawing};
use nsh_core::element::Painter as NshPainter;

const BOUNDS: Rect = Rect::new(0.0, 0.0, 200.0, 200.0);

fn fonts() -> FontSystem {
    FontSystem::new(&FontSet::default()).unwrap()
}

fn uris(drawing: &Drawing) -> Vec<String> {
    drawing
        .ops
        .iter()
        .filter_map(|op| match op {
            CanvasOp::DrawImage { image, .. } => Some(image.uri.to_string()),
            _ => None,
        })
        .collect()
}

fn frame_uris(fonts: &FontSystem, paint: impl FnOnce(&mut Frame<'_>)) -> Vec<String> {
    let mut frame = Frame::new(
        fonts,
        Some(NshPainter::new()),
        None,
        true,
        1.0,
        BOUNDS,
        None,
        1.0,
    );
    paint(&mut frame);
    let FrameEnd::Nsh(drawing) = frame.finish() else {
        panic!("expected an NSH drawing")
    };
    uris(&drawing)
}

fn draw_image(
    fonts: &FontSystem,
    rect: Rect,
    width: u32,
    height: u32,
    rgba: &[u8],
    filter: ImageFilter,
) -> String {
    let op = SceneOp {
        clip_rect: BOUNDS,
        round_clips: Arc::from([]),
        shift: (0.0, 0.0),
        kind: SceneKind::Image {
            rect,
            width,
            height,
            rgba: Arc::from(rgba),
            filter,
        },
    };
    let drawing = replay(NshPainter::new(), &[op], fonts, 1.0, 1.0, BOUNDS).finish();
    let uris = uris(&drawing);
    assert_eq!(uris.len(), 1, "{uris:?}");
    uris[0].clone()
}

#[test]
fn fast_rgba_png_matches_core_byte_for_byte() {
    for (width, height) in [
        (1, 1),
        (2, 2),
        (17, 13),
        (84, 600),
        (16, 1008),
        (16, 1009),
        (16, 2018),
        (4, 0),
    ] {
        let len = width as usize * height as usize * 4;
        let mut rgba = Vec::with_capacity(len);
        let mut value = 0x1234_5678u32;
        for _ in 0..len {
            value = value.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            rgba.push((value >> 24) as u8);
        }
        assert_eq!(
            fast_rgba_png(width, height, &rgba),
            nsh_core::image::rgba_png(width, height, &rgba),
            "{width}x{height}"
        );
    }
}

#[test]
fn image_uris_follow_content_not_source_address_or_size() {
    let fonts = fonts();
    let mut rgba = vec![
        255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
    ];
    let first = frame_uris(&fonts, |f| f.pixels((0.0, 0.0), 2, 2, &rgba, BOUNDS));
    assert_eq!(first.len(), 1);
    assert!(std::path::Path::new(&first[0]).is_file(), "{}", first[0]);
    assert_eq!(
        std::fs::read(&first[0]).unwrap(),
        nsh_core::image::rgba_png(2, 2, &rgba)
    );

    rgba[0] = 1;
    let changed = frame_uris(&fonts, |f| f.pixels((0.0, 0.0), 2, 2, &rgba, BOUNDS));
    assert_ne!(first[0], changed[0]);
    assert_eq!(
        std::fs::read(&changed[0]).unwrap(),
        nsh_core::image::rgba_png(2, 2, &rgba)
    );

    let copy = rgba.clone();
    let copied = frame_uris(&fonts, |f| f.pixels((0.0, 0.0), 2, 2, &copy, BOUNDS));
    assert_eq!(changed[0], copied[0]);

    let reshaped = frame_uris(&fonts, |f| f.pixels((0.0, 0.0), 4, 1, &rgba, BOUNDS));
    assert_ne!(changed[0], reshaped[0]);
    assert_eq!(
        std::fs::read(&reshaped[0]).unwrap(),
        nsh_core::image::rgba_png(4, 1, &rgba)
    );

    let half = frame_uris(&fonts, |f| {
        f.with_opacity(0.5, |f| f.pixels((0.0, 0.0), 2, 2, &copy, BOUNDS));
    });
    assert_ne!(copied[0], half[0]);
    let mut half_rgba = copy.clone();
    for px in half_rgba.chunks_exact_mut(4) {
        px[3] = (f32::from(px[3]) * 0.5).round() as u8;
    }
    assert_eq!(
        std::fs::read(&half[0]).unwrap(),
        nsh_core::image::rgba_png(2, 2, &half_rgba)
    );
    let half_again = frame_uris(&fonts, |f| {
        f.with_opacity(0.5, |f| f.pixels((0.0, 0.0), 2, 2, &copy, BOUNDS));
    });
    assert_eq!(half[0], half_again[0]);

    let scaled = frame_uris(&fonts, |f| {
        f.pixels_scaled(Rect::new(0.0, 0.0, 4.0, 4.0), 2, 2, &rgba, BOUNDS);
    });
    rgba[0] = 2;
    let scaled_changed = frame_uris(&fonts, |f| {
        f.pixels_scaled(Rect::new(0.0, 0.0, 4.0, 4.0), 2, 2, &rgba, BOUNDS);
    });
    assert_ne!(scaled[0], scaled_changed[0]);
}

#[test]
fn scaled_images_keep_nearest_pixels_and_reuse_by_content_and_size() {
    let fonts = fonts();
    let source = [
        255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
    ];
    let a = [255u8, 0, 0, 255];
    let b = [0u8, 255, 0, 255];
    let c = [0u8, 0, 255, 255];
    let d = [255u8, 255, 255, 255];
    let mut expected = Vec::new();
    for row in [[a, a, b, b], [a, a, b, b], [c, c, d, d], [c, c, d, d]] {
        for px in row {
            expected.extend_from_slice(&px);
        }
    }
    let rect = Rect::new(0.0, 0.0, 4.0, 4.0);
    let first = draw_image(&fonts, rect, 2, 2, &source, ImageFilter::Nearest);
    assert_eq!(
        std::fs::read(&first).unwrap(),
        nsh_core::image::rgba_png(4, 4, &expected)
    );
    let second = draw_image(&fonts, rect, 2, 2, &source.to_vec(), ImageFilter::Nearest);
    assert_eq!(first, second);

    let small = draw_image(
        &fonts,
        Rect::new(0.0, 0.0, 1.0, 1.0),
        2,
        2,
        &source,
        ImageFilter::Nearest,
    );
    assert_ne!(first, small);
    assert_eq!(
        std::fs::read(&small).unwrap(),
        nsh_core::image::rgba_png(1, 1, &a)
    );

    let bilinear = draw_image(&fonts, rect, 2, 2, &source, ImageFilter::Bilinear);
    assert_eq!(
        std::fs::read(&bilinear).unwrap(),
        nsh_core::image::rgba_png(2, 2, &source)
    );
    assert_ne!(first, bilinear);

    let mut changed = source;
    changed[0] = 1;
    let changed_uri = draw_image(&fonts, rect, 2, 2, &changed, ImageFilter::Nearest);
    assert_ne!(first, changed_uri);
    for offset in [0, 4, 16, 20] {
        expected[offset] = 1;
    }
    assert_eq!(
        std::fs::read(&changed_uri).unwrap(),
        nsh_core::image::rgba_png(4, 4, &expected)
    );
}

#[test]
fn image_cache_bounds_entries_outputs_and_keeps_files() {
    let a: Arc<[u8]> = Arc::from([1u8, 2, 3, 255].as_slice());
    let b: Arc<[u8]> = Arc::from([4u8, 5, 6, 255].as_slice());
    let c: Arc<[u8]> = Arc::from([7u8, 8, 9, 255].as_slice());
    let a_again: Arc<[u8]> = Arc::from([1u8, 2, 3, 255].as_slice());
    assert!(!Arc::ptr_eq(&a, &a_again));

    let cache = Mutex::new(ImageCache::new(8, 2, 2));
    let uri_a = image_uri_for_in(&cache, &image_dir(), 1, 1, &a, (1, 1)).unwrap();
    assert_eq!(
        image_uri_for_in(&cache, &image_dir(), 1, 1, &a_again, (1, 1)).unwrap(),
        uri_a
    );
    assert_eq!(cache.lock().unwrap().entries.len(), 1);

    let uri_a2 = image_uri_for_in(&cache, &image_dir(), 1, 1, &a, (2, 2)).unwrap();
    let uri_a3 = image_uri_for_in(&cache, &image_dir(), 1, 1, &a, (3, 3)).unwrap();
    assert_ne!(uri_a, uri_a2);
    assert_ne!(uri_a2, uri_a3);
    assert_eq!(cache.lock().unwrap().entries[0].outputs.len(), 2);
    assert!(std::path::Path::new(&*uri_a).is_file());
    assert_eq!(
        image_uri_for_in(&cache, &image_dir(), 1, 1, &a, (1, 1)).unwrap(),
        uri_a
    );
    assert_eq!(
        std::fs::read(&*uri_a).unwrap(),
        nsh_core::image::rgba_png(1, 1, &a)
    );

    let uri_b = image_uri_for_in(&cache, &image_dir(), 1, 1, &b, (1, 1)).unwrap();
    assert_ne!(uri_b, uri_a);
    {
        let state = cache.lock().unwrap();
        assert_eq!(state.entries.len(), 2);
        assert_eq!(state.bytes, 8);
    }
    let uri_c = image_uri_for_in(&cache, &image_dir(), 1, 1, &c, (1, 1)).unwrap();
    assert_ne!(uri_c, uri_b);
    assert!(std::path::Path::new(&*uri_c).is_file());
    {
        let mut state = cache.lock().unwrap();
        assert_eq!(state.entries.len(), 2);
        assert_eq!(state.bytes, 8);
        assert!(state.lookup(1, 1, &a, (1, 1)).is_err());
    }
    assert!(std::path::Path::new(&*uri_a).is_file());
    assert!(std::path::Path::new(&*uri_a2).is_file());
    assert!(std::path::Path::new(&*uri_a3).is_file());
    assert_eq!(
        std::fs::read(&*uri_a).unwrap(),
        nsh_core::image::rgba_png(1, 1, &a)
    );

    let big: Arc<[u8]> = Arc::from([0u8; 12].as_slice());
    let uri_big = image_uri_for_in(&cache, &image_dir(), 3, 1, &big, (3, 1)).unwrap();
    assert!(std::path::Path::new(&*uri_big).is_file());
    {
        let mut state = cache.lock().unwrap();
        assert_eq!(state.entries.len(), 2);
        assert_eq!(state.bytes, 8);
        assert!(state.lookup(3, 1, &big, (3, 1)).is_err());
    }
}

#[test]
fn image_cache_verifies_full_content_on_hash_match() {
    let fonts = fonts();
    let mut pixels = vec![0u8; 16 * 16 * 4];
    for (i, byte) in pixels.iter_mut().enumerate() {
        *byte = (i % 251) as u8;
    }
    let original = frame_uris(&fonts, |f| f.pixels((0.0, 0.0), 16, 16, &pixels, BOUNDS));
    pixels[8] ^= 0xff;
    let changed = frame_uris(&fonts, |f| f.pixels((0.0, 0.0), 16, 16, &pixels, BOUNDS));
    assert_ne!(original[0], changed[0]);
    assert_eq!(
        std::fs::read(&changed[0]).unwrap(),
        nsh_core::image::rgba_png(16, 16, &pixels)
    );

    let shared: Arc<[u8]> = Arc::from(
        [9u8, 8, 7, 255, 6, 5, 4, 255, 3, 2, 1, 255, 0, 1, 2, 255].as_slice(),
    );
    let cache = Mutex::new(ImageCache::new(64, 4, 2));
    let hash = image_hash(2, 2, &shared);
    let stale: Arc<str> = Arc::from("stale-uri");
    {
        let mut state = cache.lock().unwrap();
        state.entries.push(CachedImage {
            width: 2,
            height: 2,
            hash,
            rgba: Arc::from([0u8; 16].as_slice()),
            outputs: vec![CachedOutput {
                size: (2, 2),
                uri: Arc::clone(&stale),
            }],
        });
        state.bytes = 16;
    }
    let square = image_uri_for_in(&cache, &image_dir(), 2, 2, &shared, (2, 2)).unwrap();
    assert_ne!(square, stale);
    assert_eq!(
        std::fs::read(&*square).unwrap(),
        nsh_core::image::rgba_png(2, 2, &shared)
    );
    let wide = image_uri_for_in(&cache, &image_dir(), 4, 1, &shared, (4, 1)).unwrap();
    assert_ne!(square, wide);
    assert_eq!(
        std::fs::read(&*wide).unwrap(),
        nsh_core::image::rgba_png(4, 1, &shared)
    );
}

#[test]
fn oversized_scaled_image_skips_cache() {
    let root = std::env::temp_dir().join(format!(
        "nibloom-image-tests-{}-oversized-scaled",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let rgba = [
        255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
    ];
    let shared: Arc<[u8]> = Arc::from(rgba.as_slice());
    let cache = Mutex::new(ImageCache::new(8, 8, 4));
    let uri = image_uri_for_in(&cache, &root, 2, 2, &shared, (1, 1)).unwrap();
    assert!(cache.lock().unwrap().entries.is_empty());
    assert_eq!(
        std::fs::read(&*uri).unwrap(),
        nsh_core::image::rgba_png(1, 1, &[255, 0, 0, 255])
    );
    let again = image_uri_for_in(&cache, &root, 2, 2, &shared, (1, 1)).unwrap();
    assert_eq!(uri, again);
    assert!(cache.lock().unwrap().entries.is_empty());

    let fake = root.join("fake.png");
    std::fs::write(&fake, b"fake").unwrap();
    let hash = image_hash(2, 2, &shared);
    {
        let mut state = cache.lock().unwrap();
        state.entries.push(CachedImage {
            width: 2,
            height: 2,
            hash,
            rgba: Arc::clone(&shared),
            outputs: vec![CachedOutput {
                size: (1, 1),
                uri: Arc::from(fake.to_string_lossy().as_ref()),
            }],
        });
        state.bytes = 16;
    }
    let bypassed = image_uri_for_in(&cache, &root, 2, 2, &shared, (1, 1)).unwrap();
    assert_ne!(bypassed.as_ref(), fake.to_string_lossy().as_ref());
    assert_eq!(
        std::fs::read(&*bypassed).unwrap(),
        nsh_core::image::rgba_png(1, 1, &[255, 0, 0, 255])
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn image_uri_uses_content_addressed_path() {
    let root = std::env::temp_dir().join(format!(
        "nibloom-image-tests-{}-content-path",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let rgba = [
        10u8, 20, 30, 255, 40, 50, 60, 255, 70, 80, 90, 255, 100, 110, 120, 255,
    ];
    let hash = image_hash(2, 2, &rgba);
    let expected = root.join(format!("image-{hash:016x}.png"));
    let uri = image_uri(&root, 2, 2, &rgba, hash).unwrap();
    assert_eq!(std::path::Path::new(&*uri), expected);
    assert!(expected.is_file());
    assert_eq!(
        std::fs::read(&expected).unwrap(),
        nsh_core::image::rgba_png(2, 2, &rgba)
    );
    let mut tail = vec![0u8; 17 * 13 * 4];
    let before_hash = image_hash(17, 13, &tail);
    let before = image_uri(&root, 17, 13, &tail, before_hash).unwrap();
    *tail.last_mut().unwrap() = 1;
    let after_hash = image_hash(17, 13, &tail);
    assert_ne!(before_hash, after_hash);
    let after = image_uri(&root, 17, 13, &tail, after_hash).unwrap();
    assert_ne!(before, after);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn missing_image_file_is_rebuilt_and_failures_are_not_retained() {
    let root = std::env::temp_dir().join(format!(
        "nibloom-image-tests-{}-missing-file",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let rgba = [
        21u8, 22, 23, 255, 24, 25, 26, 255, 27, 28, 29, 255, 30, 31, 32, 255,
    ];
    let hash = image_hash(2, 2, &rgba);
    let shared: Arc<[u8]> = Arc::from(rgba.as_slice());
    let cache = Mutex::new(ImageCache::new(1 << 20, 8, 4));

    let uri = image_uri_for_in(&cache, &root, 2, 2, &shared, (2, 2)).unwrap();
    let path = std::path::PathBuf::from(&*uri);
    assert_eq!(path, root.join(format!("image-{hash:016x}.png")));
    assert!(path.is_file());
    assert_eq!(cache.lock().unwrap().entries.len(), 1);

    std::fs::remove_file(&path).unwrap();
    let rebuilt = image_uri_for_in(&cache, &root, 2, 2, &shared, (2, 2)).unwrap();
    assert_eq!(rebuilt, uri);
    assert!(path.is_file());
    assert_eq!(
        std::fs::read(&path).unwrap(),
        nsh_core::image::rgba_png(2, 2, &rgba)
    );

    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    assert!(image_uri_for_in(&cache, &root, 2, 2, &shared, (2, 2)).is_none());
    assert!(cache
        .lock()
        .unwrap()
        .entries
        .iter()
        .all(|entry| entry.outputs.is_empty()));
    std::fs::remove_dir(&path).unwrap();

    let retried = image_uri_for_in(&cache, &root, 2, 2, &shared, (2, 2)).unwrap();
    assert_eq!(retried, uri);
    assert!(path.is_file());
    assert_eq!(
        std::fs::read(&path).unwrap(),
        nsh_core::image::rgba_png(2, 2, &rgba)
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn many_changed_images_have_distinct_uris() {
    let root = std::env::temp_dir().join(format!(
        "nibloom-image-tests-{}-many-changed",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let (width, height) = (512u32, 256u32);
    let len = width as usize * height as usize * 4;
    let mut pixels = vec![0u8; len];
    for (i, byte) in pixels.iter_mut().enumerate() {
        *byte = (i % 251) as u8;
    }
    let cache = Mutex::new(ImageCache::new(32 << 20, 64, 8));
    let mut uris = std::collections::HashSet::new();
    for step in 0..64u64 {
        if step > 0 {
            let at = len - 16;
            pixels[at..at + 8].copy_from_slice(&step.to_le_bytes());
        }
        let shared: Arc<[u8]> = Arc::from(pixels.as_slice());
        let uri = image_uri_for_in(&cache, &root, width, height, &shared, (width, height))
            .unwrap();
        assert!(std::path::Path::new(&*uri).is_file());
        assert!(uris.insert(uri.to_string()));
    }
    assert_eq!(uris.len(), 64);
    assert_eq!(cache.lock().unwrap().entries.len(), 64);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn failed_image_writes_are_not_cached_and_retry_succeeds() {
    let root = std::env::temp_dir().join(format!(
        "nibloom-image-tests-{}-failed-write",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let rgba = [
        11u8, 22, 33, 255, 44, 55, 66, 255, 77, 88, 99, 255, 100, 110, 120, 255,
    ];
    let hash = image_hash(2, 2, &rgba);
    let cache = Mutex::new(ImageCache::new(1 << 20, 8, 4));
    let shared: Arc<[u8]> = Arc::from(rgba.as_slice());

    let blocker = root.join("blocker");
    std::fs::write(&blocker, b"not a directory").unwrap();
    let blocked_dir = blocker.join("images");
    assert!(image_uri(&blocked_dir, 2, 2, &rgba, hash).is_none());
    assert!(image_uri_for_in(&cache, &blocked_dir, 2, 2, &shared, (2, 2)).is_none());
    assert!(cache.lock().unwrap().entries.is_empty());

    let dir = root.join("images");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("image-{hash:016x}.png"));
    std::fs::create_dir(&path).unwrap();
    assert!(image_uri(&dir, 2, 2, &rgba, hash).is_none());
    assert!(image_uri_for_in(&cache, &dir, 2, 2, &shared, (2, 2)).is_none());
    assert!(cache.lock().unwrap().entries.is_empty());
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    std::fs::remove_dir(&path).unwrap();

    let uri = image_uri_for_in(&cache, &dir, 2, 2, &shared, (2, 2)).unwrap();
    assert!(std::path::Path::new(&*uri).is_file());
    assert_eq!(
        std::fs::read(&*uri).unwrap(),
        nsh_core::image::rgba_png(2, 2, &rgba)
    );
    assert_eq!(cache.lock().unwrap().entries.len(), 1);
    let _ = std::fs::remove_dir_all(&root);
}

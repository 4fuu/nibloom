//! Opt-in per-frame drawing statistics for performance measurement.
//!
//! Enabled by `NIBLOOM_RENDER_STATS`; prints a summary every 100 on-screen
//! frames to stderr. Off by default and costs one atomic load per frame.

use std::sync::LazyLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

static ENABLED: LazyLock<bool> = LazyLock::new(|| {
    std::env::var_os("NIBLOOM_RENDER_STATS").is_some_and(|v| v != "0" && v != "false")
});

const REPORT_FRAMES: u64 = 100;

#[derive(Default)]
struct Counters {
    frames: AtomicU64,
    scene_ops: AtomicU64,
    canvas_ops: AtomicU64,
    draw_ns: AtomicU64,
    replay_ns: AtomicU64,
    measure_calls: AtomicU64,
    measure_hits: AtomicU64,
    measure_misses: AtomicU64,
    measure_ns: AtomicU64,
    text_arcs: AtomicU64,
    text_arc_hits: AtomicU64,
    images: AtomicU64,
    image_hits: AtomicU64,
    image_misses: AtomicU64,
    image_stats: AtomicU64,
    image_compare_bytes: AtomicU64,
    image_hash_calls: AtomicU64,
    image_hash_bytes: AtomicU64,
    image_hash_ns: AtomicU64,
    image_scale_ns: AtomicU64,
    image_encode_ns: AtomicU64,
    image_write_calls: AtomicU64,
    image_write_bytes: AtomicU64,
    image_write_ns: AtomicU64,
    image_uri_ns: AtomicU64,
    copy_bytes: AtomicU64,
    copy_ns: AtomicU64,
}

static COUNTERS: Counters = Counters {
    frames: AtomicU64::new(0),
    scene_ops: AtomicU64::new(0),
    canvas_ops: AtomicU64::new(0),
    draw_ns: AtomicU64::new(0),
    replay_ns: AtomicU64::new(0),
    measure_calls: AtomicU64::new(0),
    measure_hits: AtomicU64::new(0),
    measure_misses: AtomicU64::new(0),
    measure_ns: AtomicU64::new(0),
    text_arcs: AtomicU64::new(0),
    text_arc_hits: AtomicU64::new(0),
    images: AtomicU64::new(0),
    image_hits: AtomicU64::new(0),
    image_misses: AtomicU64::new(0),
    image_stats: AtomicU64::new(0),
    image_compare_bytes: AtomicU64::new(0),
    image_hash_calls: AtomicU64::new(0),
    image_hash_bytes: AtomicU64::new(0),
    image_hash_ns: AtomicU64::new(0),
    image_scale_ns: AtomicU64::new(0),
    image_encode_ns: AtomicU64::new(0),
    image_write_calls: AtomicU64::new(0),
    image_write_bytes: AtomicU64::new(0),
    image_write_ns: AtomicU64::new(0),
    image_uri_ns: AtomicU64::new(0),
    copy_bytes: AtomicU64::new(0),
    copy_ns: AtomicU64::new(0),
};

#[inline]
pub(crate) fn enabled() -> bool {
    *ENABLED
}

#[inline]
pub(crate) fn start() -> Option<Instant> {
    enabled().then(Instant::now)
}

#[inline]
pub(crate) fn elapsed_ns(start: Option<Instant>) -> u64 {
    start.map_or(0, |s| s.elapsed().as_nanos() as u64)
}

#[inline]
fn add(counter: &AtomicU64, value: u64) {
    if enabled() {
        counter.fetch_add(value, Ordering::Relaxed);
    }
}

#[inline]
pub(crate) fn add_draw_ns(ns: u64) {
    add(&COUNTERS.draw_ns, ns);
}

#[inline]
pub(crate) fn record_frame(scene_ops: u64, replay_ns: u64, canvas_ops: u64) {
    if !enabled() {
        return;
    }
    add(&COUNTERS.scene_ops, scene_ops);
    add(&COUNTERS.replay_ns, replay_ns);
    add(&COUNTERS.canvas_ops, canvas_ops);
    let frames = COUNTERS.frames.fetch_add(1, Ordering::Relaxed) + 1;
    if frames % REPORT_FRAMES == 0 {
        report(frames);
    }
}

#[inline]
pub(crate) fn measure(calls: u64, hits: u64, misses: u64, ns: u64) {
    if !enabled() {
        return;
    }
    add(&COUNTERS.measure_calls, calls);
    add(&COUNTERS.measure_hits, hits);
    add(&COUNTERS.measure_misses, misses);
    add(&COUNTERS.measure_ns, ns);
}

#[inline]
pub(crate) fn text_arc(hit: bool) {
    if !enabled() {
        return;
    }
    add(&COUNTERS.text_arcs, 1);
    if hit {
        add(&COUNTERS.text_arc_hits, 1);
    }
}

#[inline]
pub(crate) fn image_op() {
    add(&COUNTERS.images, 1);
}

#[inline]
pub(crate) fn image_hit() {
    add(&COUNTERS.image_hits, 1);
}

#[inline]
pub(crate) fn image_miss() {
    add(&COUNTERS.image_misses, 1);
}

#[inline]
pub(crate) fn image_stat(ns: u64) {
    if !enabled() {
        return;
    }
    add(&COUNTERS.image_stats, 1);
    let _ = ns;
}

#[inline]
pub(crate) fn image_compare(bytes: u64) {
    add(&COUNTERS.image_compare_bytes, bytes);
}

#[inline]
pub(crate) fn image_hash(bytes: u64, ns: u64) {
    if !enabled() {
        return;
    }
    add(&COUNTERS.image_hash_calls, 1);
    add(&COUNTERS.image_hash_bytes, bytes);
    add(&COUNTERS.image_hash_ns, ns);
}

#[inline]
pub(crate) fn image_scale(ns: u64) {
    add(&COUNTERS.image_scale_ns, ns);
}

#[inline]
pub(crate) fn image_encode(ns: u64) {
    add(&COUNTERS.image_encode_ns, ns);
}

#[inline]
pub(crate) fn image_write(bytes: u64, ns: u64) {
    if !enabled() {
        return;
    }
    add(&COUNTERS.image_write_calls, 1);
    add(&COUNTERS.image_write_bytes, bytes);
    add(&COUNTERS.image_write_ns, ns);
}

#[inline]
pub(crate) fn image_uri_time(ns: u64) {
    add(&COUNTERS.image_uri_ns, ns);
}

#[inline]
pub(crate) fn image_copy(bytes: u64, ns: u64) {
    if !enabled() {
        return;
    }
    add(&COUNTERS.copy_bytes, bytes);
    add(&COUNTERS.copy_ns, ns);
}

fn take(counter: &AtomicU64) -> u64 {
    counter.swap(0, Ordering::Relaxed)
}

fn ms(ns: u64, frames: u64) -> f64 {
    if frames == 0 {
        0.0
    } else {
        ns as f64 / 1e6 / frames as f64
    }
}

fn report(total_frames: u64) {
    let frames = REPORT_FRAMES;
    let scene_ops = take(&COUNTERS.scene_ops);
    let canvas_ops = take(&COUNTERS.canvas_ops);
    let draw_ns = take(&COUNTERS.draw_ns);
    let replay_ns = take(&COUNTERS.replay_ns);
    let measure_calls = take(&COUNTERS.measure_calls);
    let measure_hits = take(&COUNTERS.measure_hits);
    let measure_misses = take(&COUNTERS.measure_misses);
    let measure_ns = take(&COUNTERS.measure_ns);
    let text_arcs = take(&COUNTERS.text_arcs);
    let text_arc_hits = take(&COUNTERS.text_arc_hits);
    let images = take(&COUNTERS.images);
    let image_hits = take(&COUNTERS.image_hits);
    let image_misses = take(&COUNTERS.image_misses);
    let image_stats = take(&COUNTERS.image_stats);
    let image_compare_bytes = take(&COUNTERS.image_compare_bytes);
    let image_hash_calls = take(&COUNTERS.image_hash_calls);
    let image_hash_bytes = take(&COUNTERS.image_hash_bytes);
    let image_hash_ns = take(&COUNTERS.image_hash_ns);
    let image_scale_ns = take(&COUNTERS.image_scale_ns);
    let image_encode_ns = take(&COUNTERS.image_encode_ns);
    let image_write_calls = take(&COUNTERS.image_write_calls);
    let image_write_bytes = take(&COUNTERS.image_write_bytes);
    let image_write_ns = take(&COUNTERS.image_write_ns);
    let image_uri_ns = take(&COUNTERS.image_uri_ns);
    let copy_bytes = take(&COUNTERS.copy_bytes);
    let copy_ns = take(&COUNTERS.copy_ns);
    eprintln!(
        "nibloom-stats frames={total_frames} scene_ops={:.1} canvas_ops={:.1} \
         draw_ms={:.3} replay_ms={:.3} measure_avg_ms={:.4} measure_calls={:.1} \
         measure_hits={:.1} measure_misses={:.1} text_arcs={:.1} text_hits={:.1} \
         images={:.1} img_hits={:.1} img_misses={:.1} img_stats={:.1} \
         img_compare_kb={:.1} img_hash={:.1} img_hash_kb={:.1} img_hash_ms={:.3} \
         img_scale_ms={:.3} img_encode_ms={:.3} img_writes={:.1} img_write_kb={:.1} \
         img_write_ms={:.3} img_uri_ms={:.3} copy_kb={:.1} copy_ms={:.3}",
        scene_ops as f64 / frames as f64,
        canvas_ops as f64 / frames as f64,
        ms(draw_ns, frames),
        ms(replay_ns, frames),
        if measure_calls == 0 { 0.0 } else { measure_ns as f64 / 1e6 / measure_calls as f64 },
        measure_calls as f64 / frames as f64,
        measure_hits as f64 / frames as f64,
        measure_misses as f64 / frames as f64,
        text_arcs as f64 / frames as f64,
        text_arc_hits as f64 / frames as f64,
        images as f64 / frames as f64,
        image_hits as f64 / frames as f64,
        image_misses as f64 / frames as f64,
        image_stats as f64 / frames as f64,
        image_compare_bytes as f64 / 1024.0 / frames as f64,
        image_hash_calls as f64 / frames as f64,
        image_hash_bytes as f64 / 1024.0 / frames as f64,
        ms(image_hash_ns, frames),
        ms(image_scale_ns, frames),
        ms(image_encode_ns, frames),
        image_write_calls as f64 / frames as f64,
        image_write_bytes as f64 / 1024.0 / frames as f64,
        ms(image_write_ns, frames),
        ms(image_uri_ns, frames),
        copy_bytes as f64 / 1024.0 / frames as f64,
        ms(copy_ns, frames),
    );
}

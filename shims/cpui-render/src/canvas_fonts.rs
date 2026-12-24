//! App fonts for NSH's canvas text and layout on Linux.
//!
//! NSH draws canvas text through PangoCairo's default font map, but only
//! applies registered app fonts to that map when an element text view is
//! built. Winc draws through the canvas alone, so we give the default map an
//! `FcConfig` holding the system fonts and the same app font files.
//!
//! [`measure_text`] measures through a thread-local PangoFT2 map with the same
//! configuration, like NSH's engine thread, so layout widths keep fractional
//! advances and the font's optical size.

use std::collections::hash_map::DefaultHasher;
use std::ffi::{c_char, c_int, c_void, CString};
use std::hash::{Hash, Hasher};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex, OnceLock, PoisonError};
use std::thread::ThreadId;

use nsh_core::canvas::CanvasFont;
use nsh_core::FamilyName;
use pangocairo::glib::translate::ToGlibPtr;
use pangocairo::pango::prelude::*;
use pangocairo::{cairo, pango};

#[link(name = "fontconfig")]
unsafe extern "C" {
    fn FcInitLoadConfigAndFonts() -> *mut c_void;
    fn FcConfigAppFontAddFile(config: *mut c_void, file: *const c_char) -> c_int;
    fn FcConfigReference(config: *mut c_void) -> *mut c_void;
    fn FcConfigDestroy(config: *mut c_void);
}

#[link(name = "pango-1.0")]
unsafe extern "C" {
    fn pango_font_map_changed(map: *mut c_void);
    #[cfg(test)]
    fn pango_font_map_list_families(
        map: *mut c_void,
        families: *mut *mut *mut c_void,
        n_families: *mut c_int,
    );
    #[cfg(test)]
    fn pango_font_family_get_name(family: *mut c_void) -> *const c_char;
}

#[link(name = "pangocairo-1.0")]
unsafe extern "C" {
    fn pango_cairo_font_map_get_default() -> *mut c_void;
}

#[link(name = "pangoft2-1.0")]
unsafe extern "C" {
    fn pango_fc_font_map_set_config(map: *mut c_void, config: *mut c_void);
    fn pango_ft2_font_map_new() -> *mut c_void;
    fn pango_ft2_font_map_set_resolution(map: *mut c_void, dpi_x: f64, dpi_y: f64);
}

struct FontConfig(*mut c_void);

// Fontconfig counts references atomically; a config is not changed after it is
// shared, so threads may hold it.
unsafe impl Send for FontConfig {}

impl Drop for FontConfig {
    fn drop(&mut self) {
        unsafe { FcConfigDestroy(self.0) };
    }
}

impl FontConfig {
    fn apply_canvas(self) {
        unsafe { apply_canvas(self.0) };
    }
}

static PATHS: LazyLock<Mutex<Vec<PathBuf>>> = LazyLock::new(|| Mutex::new(Vec::new()));
static CONFIGURED: AtomicBool = AtomicBool::new(false);
static CURRENT_CONFIG: LazyLock<Mutex<Option<FontConfig>>> = LazyLock::new(|| Mutex::new(None));
static CANVAS_THREAD: OnceLock<ThreadId> = OnceLock::new();

/// PangoCairo's default font map belongs to each thread; the canvas draws on
/// the main thread, so remember it before engine-thread registrations.
pub(crate) fn bind_canvas_thread() {
    let _ = CANVAS_THREAD.set(std::thread::current().id());
}

fn canvas_thread() -> ThreadId {
    *CANVAS_THREAD.get_or_init(|| std::thread::current().id())
}

thread_local! {
    static MEASURE_MAP: std::cell::RefCell<Option<pango::FontMap>> =
        const { std::cell::RefCell::new(None) };
}

/// Adds `paths` to the PangoCairo default font map's Fontconfig configuration.
pub(crate) fn add_paths(paths: &[PathBuf]) {
    let mut registered = PATHS.lock().unwrap_or_else(PoisonError::into_inner);
    let first = !CONFIGURED.load(Ordering::Acquire);
    let mut changed = false;
    for path in paths {
        if !registered.contains(path) {
            registered.push(path.clone());
            changed = true;
        }
    }
    if changed || first {
        CONFIGURED.store(true, Ordering::Release);
        apply(&registered);
    }
}

/// Materializes the embedded and user fonts together, then adds them to the
/// canvas font map in one configuration rebuild.
pub(crate) fn add_bundled_and_paths(bundled: &[(&str, &[u8])], paths: &[PathBuf]) {
    let mut all = Vec::with_capacity(bundled.len() + paths.len());
    for (_, data) in bundled {
        if let Some(path) = materialize(data) {
            all.push(path);
        }
    }
    for path in paths {
        if path.is_file() {
            all.push(path.clone());
        }
    }
    add_paths(&all);
}

/// Whether the default font map has been given the app's fonts.
pub(crate) fn configured() -> bool {
    CONFIGURED.load(Ordering::Acquire)
}

pub(crate) fn contains_path(path: &Path) -> bool {
    PATHS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .any(|registered| registered == path)
}

pub(crate) fn add_path(path: &Path) {
    add_paths(&[path.to_path_buf()]);
}

/// Writes `data` to NSH's content-addressed user cache path, reusing the
/// file NSH itself would create for the same bytes.
fn materialize(data: &[u8]) -> Option<PathBuf> {
    let mut hasher = DefaultHasher::new();
    data.hash(&mut hasher);
    let dir = pangocairo::glib::user_cache_dir().join("nsh").join("fonts");
    let path = dir.join(format!("{:016x}.ttf", hasher.finish()));
    if !path.exists() {
        std::fs::create_dir_all(&dir).ok()?;
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        std::fs::write(&tmp, data).ok()?;
        std::fs::rename(&tmp, &path).ok()?;
    }
    Some(path)
}

/// Materializes `data` so Fontconfig can load it and adds it to the canvas
/// font map. Returns the file written.
pub(crate) fn add_bytes(data: &[u8]) -> Option<PathBuf> {
    let path = materialize(data)?;
    add_path(&path);
    Some(path)
}

fn apply(paths: &[PathBuf]) {
    unsafe {
        let raw = FcInitLoadConfigAndFonts();
        if raw.is_null() {
            return;
        }
        let config = FontConfig(raw);
        for path in paths {
            if !path.is_file() {
                continue;
            }
            let Ok(cpath) = CString::new(path.as_os_str().as_bytes()) else {
                continue;
            };
            FcConfigAppFontAddFile(config.0, cpath.as_ptr());
        }
        MEASURE_MAP.with(|slot| {
            if let Some(map) = slot.borrow().as_ref() {
                let map: *mut pango::ffi::PangoFontMap = map.to_glib_none().0;
                pango_fc_font_map_set_config(map.cast(), config.0);
            }
        });
        let previous = CURRENT_CONFIG
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .replace(FontConfig(FcConfigReference(config.0)));
        drop(previous);
        apply_canvas(config.0);
        if std::thread::current().id() != canvas_thread() {
            let config = FontConfig(FcConfigReference(config.0));
            pangocairo::glib::MainContext::default().invoke(move || config.apply_canvas());
        }
    }
}

unsafe fn apply_canvas(config: *mut c_void) {
    let map = pango_cairo_font_map_get_default();
    if !map.is_null() {
        pango_fc_font_map_set_config(map, config);
        pango_font_map_changed(map);
    }
}

pub(crate) const SPACE_MARK: &str = "x";

pub(crate) fn hangs(text: &str) -> bool {
    text.ends_with(|c: char| c.is_whitespace() && !nsh_core::TextLineBreak::is_mandatory(c))
}

/// Measures `text` on a line as NSH's canvas lays it out, without the integer
/// ceiling of the NSH text engine's `measureText`. Uses a PangoFT2 map on
/// this thread, like NSH's engine, so measuring never touches the main
/// thread's Cairo font map.
pub(crate) fn measure_text(font_css: &str, text: &str) -> Option<f32> {
    let font = CanvasFont::parse(font_css)?;
    let style = font.text_style();
    let mut desc = pango::FontDescription::new();
    let family = match style.font_family {
        Some(family) => resolve_family(&family.name(), "Sans"),
        None => "Sans".to_owned(),
    };
    desc.set_family(&family);
    desc.set_weight(pango_weight(style.font_weight));
    desc.set_style(if style.italic {
        pango::Style::Italic
    } else {
        pango::Style::Normal
    });
    desc.set_absolute_size(f64::from(style.font_size.0) * f64::from(pango::SCALE));

    MEASURE_MAP.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.is_none() {
            let raw = unsafe { pango_ft2_font_map_new() };
            if raw.is_null() {
                return None;
            }
            unsafe { pango_ft2_font_map_set_resolution(raw, 96.0, 96.0) };
            let map = unsafe {
                use pangocairo::glib::translate::FromGlibPtrFull;
                pango::FontMap::from_glib_full(raw.cast::<pango::ffi::PangoFontMap>())
            };
            let config = CURRENT_CONFIG
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref()
                .map(|config| FontConfig(unsafe { FcConfigReference(config.0) }));
            if let Some(config) = config {
                unsafe {
                    let map: *mut pango::ffi::PangoFontMap = map.to_glib_none().0;
                    pango_fc_font_map_set_config(map.cast(), config.0);
                }
            }
            *slot = Some(map);
        }
        let map = slot.as_ref()?;
        let context = map.create_context();
        if let Ok(mut options) = cairo::FontOptions::new() {
            options.set_hint_metrics(cairo::HintMetrics::Off);
            options.set_hint_style(cairo::HintStyle::None);
            pangocairo::functions::context_set_font_options(&context, Some(&options));
        }
        context.set_round_glyph_positions(false);
        let layout = pango::Layout::new(&context);
        layout.set_font_description(Some(&desc));
        if font.variant.0 != 0 {
            let features: Vec<String> = font.variant.tags().map(|t| format!("{t}=1")).collect();
            let attrs = pango::AttrList::new();
            attrs.insert(pango::AttrFontFeatures::new(&features.join(",")));
            layout.set_attributes(Some(&attrs));
        }
        let width = |text: &str| -> f32 {
            layout.set_text(text);
            let (_, logical) = layout.extents();
            logical.width() as f32 / pango::SCALE as f32
        };
        if !hangs(text) {
            return Some(width(text));
        }
        let mut marked = String::with_capacity(text.len() + SPACE_MARK.len());
        marked.push_str(text);
        marked.push_str(SPACE_MARK);
        Some((width(&marked) - width(SPACE_MARK)).max(0.0))
    })
}

fn resolve_family(name: &str, ui: &str) -> String {
    let mut out = String::with_capacity(name.len());
    nsh_core::for_each_font_family(name, |family| {
        let family = match family {
            FamilyName::Monospace => "monospace",
            FamilyName::Serif => "serif",
            FamilyName::Named(family) if family.contains(',') => return,
            FamilyName::Named(family) => family,
            _ => ui,
        };
        if !out.is_empty() {
            out.push(',');
        }
        out.push_str(family);
    });
    if out.is_empty() {
        out.push_str(ui);
    }
    out
}

fn pango_weight(weight: u16) -> pango::Weight {
    match (weight + 50) / 100 {
        0 | 1 => pango::Weight::Thin,
        2 => pango::Weight::Ultralight,
        3 => pango::Weight::Light,
        4 => pango::Weight::Normal,
        5 => pango::Weight::Medium,
        6 => pango::Weight::Semibold,
        7 => pango::Weight::Bold,
        8 => pango::Weight::Ultrabold,
        _ => pango::Weight::Heavy,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_pango_map_gets_bundled_families() {
        let bundled = crate::fonts_cpu::bundled_font_data();
        add_bundled_and_paths(bundled, &[]);
        // Another test in this process may have registered the paths and
        // claimed the canvas thread first; apply the map on this thread too.
        let paths: Vec<PathBuf> = bundled
            .iter()
            .filter_map(|(_, data)| materialize(data))
            .collect();
        apply(&paths);

        let mut families: Vec<String> = Vec::new();
        unsafe {
            let map = pango_cairo_font_map_get_default();
            assert!(!map.is_null());
            let mut list = std::ptr::null_mut();
            let mut count = 0;
            pango_font_map_list_families(map, &mut list, &mut count);
            for i in 0..count {
                let family = *list.add(i as usize);
                let name = pango_font_family_get_name(family);
                if !name.is_null() {
                    families.push(std::ffi::CStr::from_ptr(name).to_string_lossy().into_owned());
                }
            }
        }
        for expected in ["Inter Variable", "Noto Sans SC", "Maple Mono CN", "Maple Mono NF CN"] {
            assert!(
                families.iter().any(|name| name == expected),
                "default Pango canvas map lacks {expected}: {families:?}"
            );
        }
        let inter = measure_text("400 12px \"Inter Variable\", monospace", "0").unwrap();
        assert!(
            (inter - 7.57).abs() < 0.02,
            "Inter cell should keep its fractional advance, got {inter}"
        );
        let maple = measure_text("400 12px \"Maple Mono CN\", monospace", "0").unwrap();
        assert!(
            (maple - 7.2).abs() < 0.02,
            "Maple Mono CN cell should keep its fractional advance, got {maple}"
        );
    }
}

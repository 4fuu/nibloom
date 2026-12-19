//! Text API of cpui-render 0.4: fonts, metrics, shaping helpers and outlines.
//!
//! Measurement and drawing on screen go through NSH's text engine when the
//! reactive runtime is entered (the NSH app's engine thread). Outside it
//! (offscreen images and Winc's plain unit tests), measurement falls back to
//! the same CPU font database the offscreen rasterizer uses.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use unicode_segmentation::UnicodeSegmentation;

use crate::error::Error;
use crate::fonts_cpu::{self, CpuChain};

/// Font metrics in logical pixels.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct Metrics {
    /// The height above the baseline, in logical pixels (positive).
    pub ascent: f32,
    /// The depth below the baseline, in logical pixels (positive).
    pub descent: f32,
    /// The advance of the character `0` in logical pixels.
    pub cell: f32,
    /// The height of the lowercase `x` in logical pixels.
    pub x_height: f32,
    /// The height of capital letters in logical pixels.
    pub cap_height: f32,
}

impl Metrics {
    /// Returns the metrics with [`cell`](Metrics::cell) rounded to a whole
    /// number of physical pixels at `scale`, at least one.
    #[must_use]
    pub fn on_pixel_grid(self, scale: f32) -> Metrics {
        if scale.is_nan() || scale <= 0.0 {
            return self;
        }
        Metrics {
            cell: (self.cell * scale).round().max(1.0) / scale,
            ..self
        }
    }
}

/// The font of a piece of text: its kind, size and style.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct Font {
    /// The kind, which picks the fonts.
    pub kind: FontKind,
    /// The size in logical pixels.
    pub size: f32,
    /// The weight, as a distance from [`FontWeight::NORMAL`].
    pub weight: FontWeight,
    /// Italic.
    pub italic: bool,
    /// Digits of one width.
    pub tabular_nums: bool,
    /// Extra space between adjacent text units, in logical pixels.
    pub letter_spacing: f32,
}

impl Font {
    /// Returns regular text of `kind` at `size` logical pixels.
    pub const fn new(kind: FontKind, size: f32) -> Font {
        Font {
            kind,
            size,
            weight: FontWeight::NORMAL,
            italic: false,
            tabular_nums: false,
            letter_spacing: 0.0,
        }
    }

    /// Returns interface text at `size` logical pixels.
    pub const fn ui(size: f32) -> Font {
        Font::new(FontKind::Ui, size)
    }

    /// Returns monospaced text at `size` logical pixels.
    pub const fn mono(size: f32) -> Font {
        Font::new(FontKind::Mono, size)
    }

    /// Sets the weight.
    #[must_use]
    pub const fn weight(mut self, weight: FontWeight) -> Font {
        self.weight = weight;
        self
    }

    /// Makes the text bold.
    #[must_use]
    pub const fn bold(self) -> Font {
        self.weight(FontWeight::BOLD)
    }

    /// Makes the text italic.
    #[must_use]
    pub const fn italic(mut self) -> Font {
        self.italic = true;
        self
    }

    /// Returns the font with tabular figures.
    #[must_use]
    pub const fn tabular_nums(mut self) -> Font {
        self.tabular_nums = true;
        self
    }

    /// Sets extra spacing between text units, in logical pixels.
    #[must_use]
    pub fn letter_spacing(mut self, spacing: f32) -> Font {
        self.letter_spacing = if spacing.is_finite() && spacing != 0.0 {
            spacing
        } else {
            0.0
        };
        self
    }

    pub(crate) fn parts(self) -> (FontKind, FontStyle, f32) {
        (
            self.kind,
            FontStyle {
                weight: self.weight,
                italic: self.italic,
                tabular: self.tabular_nums,
                spacing: self.letter_spacing,
            },
            self.size,
        )
    }
}

/// Weight, italic and figures.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct FontStyle {
    pub weight: FontWeight,
    pub italic: bool,
    pub tabular: bool,
    pub spacing: f32,
}

/// How heavy the strokes of text are, from 100 to 900.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FontWeight(pub u16);

impl FontWeight {
    /// 100.
    pub const THIN: FontWeight = FontWeight(100);
    /// 200.
    pub const EXTRA_LIGHT: FontWeight = FontWeight(200);
    /// 300.
    pub const LIGHT: FontWeight = FontWeight(300);
    /// 400, regular text.
    pub const NORMAL: FontWeight = FontWeight(400);
    /// 500.
    pub const MEDIUM: FontWeight = FontWeight(500);
    /// 600.
    pub const SEMIBOLD: FontWeight = FontWeight(600);
    /// 700.
    pub const BOLD: FontWeight = FontWeight(700);
    /// 800.
    pub const EXTRA_BOLD: FontWeight = FontWeight(800);
    /// 900.
    pub const BLACK: FontWeight = FontWeight(900);
}

impl Default for FontWeight {
    fn default() -> Self {
        FontWeight::NORMAL
    }
}

impl From<u16> for FontWeight {
    fn from(weight: u16) -> Self {
        FontWeight(weight)
    }
}

/// A kind of font.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum FontKind {
    /// The interface font.
    Ui,
    /// The monospaced font.
    Mono,
    /// The math font.
    Math,
    /// The stack at this index of [`FontSet::stacks`].
    Custom(u8),
}

/// The weights of text, from 100 to 900 with 400 regular.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct FontWeights {
    /// The weight of interface and math text.
    pub ui: FontWeight,
    /// The weight of monospaced text.
    pub mono: FontWeight,
}

impl FontWeights {
    /// Returns the same `weight` for all text.
    pub const fn uniform(weight: FontWeight) -> FontWeights {
        FontWeights {
            ui: weight,
            mono: weight,
        }
    }
}

impl Default for FontWeights {
    fn default() -> Self {
        FontWeights::uniform(FontWeight::NORMAL)
    }
}

/// Fonts of the app's own for one kind of text.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct FontStack {
    /// The fonts, each tried when the ones before lack a character.
    pub fonts: Vec<FontSpec>,
    /// The weight, from 100 to 900.
    pub weight: Option<FontWeight>,
    /// Whether text is laid out in cells.
    pub monospaced: bool,
}

impl FontStack {
    /// Returns a stack of `fonts` that continues with the interface fonts.
    pub fn proportional(fonts: Vec<FontSpec>) -> FontStack {
        FontStack {
            fonts,
            weight: None,
            monospaced: false,
        }
    }

    /// Returns a stack of `fonts` that continues with the monospaced fonts.
    pub fn monospaced(fonts: Vec<FontSpec>) -> FontStack {
        FontStack {
            fonts,
            weight: None,
            monospaced: true,
        }
    }

    /// Sets the weight, from 100 to 900.
    #[must_use]
    pub fn weight(mut self, weight: FontWeight) -> FontStack {
        self.weight = Some(weight);
        self
    }
}

/// The fonts of every kind, each list tried in order when a font lacks a
/// character.
#[derive(Debug, Clone, Default, PartialEq)]
#[non_exhaustive]
pub struct FontSet {
    /// The interface fonts, also for math text when the system has no math font.
    pub ui: Vec<FontSpec>,
    /// The monospaced fonts.
    pub mono: Vec<FontSpec>,
    /// The weights of interface and monospaced text.
    pub weights: FontWeights,
    /// The stacks of [`FontKind::Custom`].
    pub stacks: Vec<FontStack>,
    /// The language that picks the glyph forms of Han characters.
    pub cjk_language: Option<String>,
}

impl FontSet {
    /// The number of [`stacks`](Self::stacks) used.
    pub const MAX_STACKS: usize = 8;

    /// Adds `stack` and returns the kind that draws with it.
    pub fn add(&mut self, stack: FontStack) -> FontKind {
        self.stacks.push(stack);
        FontKind::Custom((self.stacks.len() - 1).min(usize::from(u8::MAX)) as u8)
    }
}

/// A font request: a name, a file, built-in bytes, or a generic family.
#[derive(Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum FontSpec {
    /// A font or family name.
    Name(String),
    /// The path of a font file.
    Path(PathBuf),
    /// The contents of a font file.
    Bytes(&'static [u8]),
    /// The system's font of a kind.
    Generic(GenericFamily),
}

impl std::fmt::Debug for FontSpec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FontSpec::Name(name) => f.debug_tuple("Name").field(name).finish(),
            FontSpec::Path(path) => f.debug_tuple("Path").field(path).finish(),
            FontSpec::Bytes(bytes) => write!(f, "Bytes({} bytes)", bytes.len()),
            FontSpec::Generic(family) => f.debug_tuple("Generic").field(family).finish(),
        }
    }
}

/// Why a font cannot be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum FontError {
    /// No font with that name is installed, or the path is not a file.
    NotFound,
    /// The font file was found, but it cannot be opened or is unsupported.
    Unsupported,
}

impl FontSpec {
    /// Checks that the font exists and can display text.
    pub fn check(&self) -> Result<(), FontError> {
        fonts_cpu::check_spec(self)
    }
}

/// A kind of font the system chooses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum GenericFamily {
    /// Strokes with serifs, such as Times.
    Serif,
    /// Strokes without serifs, such as Helvetica.
    SansSerif,
    /// Every character as wide as the next, such as Courier.
    Monospace,
    /// Joined, handwritten letters.
    Cursive,
    /// Decorative letters.
    Fantasy,
    /// The font of the system's own interface.
    SystemUi,
}

impl GenericFamily {
    /// Returns the family with this CSS name, ignoring case.
    pub fn from_name(name: &str) -> Option<GenericFamily> {
        const NAMES: [(&str, GenericFamily); 9] = [
            ("serif", GenericFamily::Serif),
            ("ui-serif", GenericFamily::Serif),
            ("sans-serif", GenericFamily::SansSerif),
            ("ui-sans-serif", GenericFamily::SansSerif),
            ("monospace", GenericFamily::Monospace),
            ("ui-monospace", GenericFamily::Monospace),
            ("cursive", GenericFamily::Cursive),
            ("fantasy", GenericFamily::Fantasy),
            ("system-ui", GenericFamily::SystemUi),
        ];
        let name = name.trim();
        NAMES
            .iter()
            .find(|(known, _)| name.eq_ignore_ascii_case(known))
            .map(|&(_, family)| family)
    }

    pub(crate) fn css_name(self) -> &'static str {
        match self {
            GenericFamily::Serif => "serif",
            GenericFamily::SansSerif => "sans-serif",
            GenericFamily::Monospace => "monospace",
            GenericFamily::Cursive => "cursive",
            GenericFamily::Fantasy => "fantasy",
            GenericFamily::SystemUi => "system-ui",
        }
    }
}

/// An installed font family.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct FontFamily {
    /// The family name, usable as [`FontSpec::Name`].
    pub name: String,
    /// The other names the family goes by.
    pub aliases: Vec<String>,
    /// Whether the family is monospaced.
    pub monospaced: bool,
}

/// Returns the installed font families, sorted by name ignoring case.
pub fn installed_fonts() -> &'static [FontFamily] {
    fonts_cpu::installed()
}

/// Reads the installed fonts again and returns the new list.
pub fn refresh_installed_fonts() -> &'static [FontFamily] {
    fonts_cpu::refresh_installed()
}

/// How text is antialiased.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TextAntialias {
    /// The system's settings for each font.
    #[default]
    System,
    /// Grayscale antialiasing.
    Grayscale,
    /// Subpixel antialiasing for stripes in this order.
    Subpixel(SubpixelOrder),
}

/// The order of the red, green and blue stripes in the pixels of a display.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SubpixelOrder {
    /// Red, green and blue from left to right.
    Rgb,
    /// Blue, green and red from left to right.
    Bgr,
    /// Red, green and blue from top to bottom.
    VerticalRgb,
    /// Blue, green and red from top to bottom.
    VerticalBgr,
}

/// The desktop's text settings.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DesktopTextSettings {
    /// How text is antialiased.
    pub antialias: Option<DesktopAntialias>,
    /// Whether glyphs are hinted.
    pub hinting: Option<bool>,
}

/// How the desktop antialiases text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesktopAntialias {
    /// Not antialiased.
    None,
    /// Grayscale antialiasing.
    Grayscale,
    /// Subpixel antialiasing for stripes in this order.
    Subpixel(SubpixelOrder),
}

/// Whether text runs left to right or right to left.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Direction {
    /// Left to right.
    #[default]
    Ltr,
    /// Right to left.
    Rtl,
}

impl Direction {
    /// The direction of the paragraph `text`: that of its first strong letter.
    pub fn of(text: &str) -> Direction {
        for c in text.chars() {
            let cp = c as u32;
            let rtl = matches!(
                cp,
                0x0590..=0x05FF
                    | 0x0600..=0x06FF
                    | 0x0700..=0x074F
                    | 0x0750..=0x077F
                    | 0x0780..=0x07BF
                    | 0x07C0..=0x08FF
                    | 0xFB1D..=0xFDFF
                    | 0xFE70..=0xFEFF
                    | 0x10800..=0x10FFF
                    | 0x1E800..=0x1EFFF
            );
            if rtl {
                return Direction::Rtl;
            }
            if c.is_alphabetic() {
                return Direction::Ltr;
            }
        }
        Direction::Ltr
    }

    /// Whether the direction is right to left.
    pub fn is_rtl(self) -> bool {
        self == Direction::Rtl
    }
}

/// A cluster of text on a line, in visual order.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct TextCluster {
    /// The bytes of the text it covers.
    pub range: Range<usize>,
    /// Its left edge from the left end of the line, in logical pixels.
    pub x: f32,
    /// Its width in logical pixels.
    pub width: f32,
    /// Whether it lies in a right-to-left run.
    pub rtl: bool,
}

/// Where a tab at `x` from the start of its line ends.
pub fn tab_stop(x: f32, digit: f32) -> f32 {
    const TAB_SIZE: f32 = 4.0;
    let tab = TAB_SIZE * digit;
    if tab > 0.0 {
        (((x + digit / 2.0) / tab).floor() + 1.0) * tab
    } else {
        x
    }
}

/// Whether `c` is punctuation that may be squeezed against its neighbour.
pub fn squeezable(c: char) -> bool {
    matches!(
        c as u32,
        0x2018..=0x201F | 0x3001..=0x303F | 0xFF01..=0xFF0F | 0xFF1A..=0xFF1F
            | 0xFF3B..=0xFF3D | 0xFF5B..=0xFF65
    )
}

/// The font of a text drawn as outlines.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct OutlineFont<'a> {
    /// The fonts, tried in order for each character.
    pub fonts: &'a [FontSpec],
    /// The weight, from 100 to 900.
    pub weight: FontWeight,
    /// Italic.
    pub italic: bool,
}

impl<'a> OutlineFont<'a> {
    /// Upright text of regular weight in `fonts`.
    pub const fn new(fonts: &'a [FontSpec]) -> OutlineFont<'a> {
        OutlineFont {
            fonts,
            weight: FontWeight::NORMAL,
            italic: false,
        }
    }

    /// The same font at `weight`.
    #[must_use]
    pub const fn weight(mut self, weight: FontWeight) -> OutlineFont<'a> {
        self.weight = weight;
        self
    }

    /// The same font at weight 700.
    #[must_use]
    pub const fn bold(self) -> OutlineFont<'a> {
        self.weight(FontWeight::BOLD)
    }

    /// The same font in italic.
    #[must_use]
    pub const fn italic(mut self) -> OutlineFont<'a> {
        self.italic = true;
        self
    }
}

/// A glyph outline and its advance.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct OutlineGlyph {
    /// Lines and quadratic and cubic curves, in em, y pointing down.
    pub outline: Arc<[zeno::Command]>,
    /// The horizontal distance to the next glyph, in em.
    pub advance: f32,
}

/// Vertical metrics of a font in em, all positive.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct OutlineMetrics {
    /// The height above the baseline.
    pub ascent: f32,
    /// The depth below the baseline.
    pub descent: f32,
    /// The height of the lowercase `x`.
    pub x_height: f32,
}

/// Fonts for glyph outlines, caching files and outlines.
pub struct OutlineFonts {
    _private: (),
}

impl Default for OutlineFonts {
    fn default() -> Self {
        Self::new()
    }
}

impl OutlineFonts {
    /// Creates an empty registry.
    pub fn new() -> OutlineFonts {
        OutlineFonts { _private: () }
    }

    /// Returns the outline of `c` in `font`, or `None` if no font has it.
    pub fn glyph(&self, font: OutlineFont<'_>, c: char) -> Option<OutlineGlyph> {
        let chain = fonts_cpu::resolve_chain(
            font.fonts,
            GenericFamily::SansSerif,
            font.weight.0,
            font.italic,
        );
        let (id, _) = chain.resolve_char(c)?;
        let outline = fonts_cpu::outline_em(id, c)?;
        let advance = fonts_cpu::advance_em(id, c).unwrap_or(0.0);
        Some(OutlineGlyph { outline, advance })
    }

    /// Returns the vertical metrics of the first font of `font` that opens.
    pub fn metrics(&self, font: OutlineFont<'_>) -> OutlineMetrics {
        let chain = fonts_cpu::resolve_chain(
            font.fonts,
            GenericFamily::SansSerif,
            font.weight.0,
            font.italic,
        );
        chain
            .ids
            .first()
            .and_then(|&id| fonts_cpu::em_metrics(id))
            .map(|m| OutlineMetrics {
                ascent: m.ascent,
                descent: m.descent,
                x_height: m.x_height.unwrap_or(0.5),
            })
            .unwrap_or(OutlineMetrics {
                ascent: 0.8,
                descent: 0.2,
                x_height: 0.5,
            })
    }
}

/// Normalizes a family name for matching: lower case without spaces, hyphens
/// or underscores.
pub(crate) fn normalize_name(name: &str) -> String {
    name.to_ascii_lowercase().replace([' ', '-', '_'], "")
}

#[cfg(not(target_os = "macos"))]
#[derive(Default)]
struct NshProbe;

/// Whether NSH's text engine measures on this thread. Linux/Windows have
/// NSH's text engine on the reactive runtime thread; macOS measures through
/// CoreText on whichever thread Winc's handler runs on.
#[cfg(target_os = "macos")]
pub(crate) fn nsh_available() -> bool {
    true
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn nsh_available() -> bool {
    nsh_core::element::try_global::<NshProbe>().is_some()
}

/// Measures through NSH's text engine. Only call when [`nsh_available`].
#[cfg(target_os = "macos")]
pub(crate) fn nsh_text_metrics(font_css: &str, text: &str) -> nsh_core::canvas::TextMetrics {
    thread_local! {
        static CORE_TEXT: std::cell::RefCell<Option<nsh_platform_macos::CoreTextEngine>> =
            const { std::cell::RefCell::new(None) };
    }
    CORE_TEXT.with(|slot| {
        let mut slot = slot.borrow_mut();
        let engine = slot.get_or_insert_with(nsh_platform_macos::CoreTextEngine::default);
        let font = nsh_core::canvas::CanvasFont::parse(font_css).unwrap_or_default();
        nsh_core::canvas::line_metrics(&*engine, &font, text)
    })
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn nsh_text_metrics(font_css: &str, text: &str) -> nsh_core::canvas::TextMetrics {
    nsh_core::element::text_metrics(font_css, text)
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct FontKey {
    kind: u16,
    size: u32,
    weight: u16,
    italic: bool,
    tabular: bool,
    spacing: u32,
}

fn font_key(font: Font) -> FontKey {
    FontKey {
        kind: match font.kind {
            FontKind::Ui => 0,
            FontKind::Mono => 1,
            FontKind::Math => 2,
            FontKind::Custom(i) => 16 + u16::from(i),
        },
        size: font.size.to_bits(),
        weight: font.weight.0,
        italic: font.italic,
        tabular: font.tabular_nums,
        spacing: font.letter_spacing.to_bits(),
    }
}

struct ResolvedKind {
    specs: Vec<FontSpec>,
    base_weight: FontWeight,
    generic: GenericFamily,
}

fn resolve_kind(set: &FontSet, kind: FontKind) -> ResolvedKind {
    match kind {
        FontKind::Ui => ResolvedKind {
            specs: set.ui.clone(),
            base_weight: set.weights.ui,
            generic: GenericFamily::SystemUi,
        },
        FontKind::Mono => ResolvedKind {
            specs: set.mono.clone(),
            base_weight: set.weights.mono,
            generic: GenericFamily::Monospace,
        },
        FontKind::Math => ResolvedKind {
            specs: set.ui.clone(),
            base_weight: set.weights.ui,
            generic: GenericFamily::Serif,
        },
        FontKind::Custom(index) => {
            if usize::from(index) < FontSet::MAX_STACKS {
                if let Some(stack) = set.stacks.get(usize::from(index)) {
                    return ResolvedKind {
                        specs: stack.fonts.clone(),
                        base_weight: stack.weight.unwrap_or(if stack.monospaced {
                            set.weights.mono
                        } else {
                            set.weights.ui
                        }),
                        generic: if stack.monospaced {
                            GenericFamily::Monospace
                        } else {
                            GenericFamily::SystemUi
                        },
                    };
                }
            }
            resolve_kind(set, FontKind::Ui)
        }
    }
}

fn effective_weight(resolved: &ResolvedKind, font: Font) -> u16 {
    let base = i32::from(resolved.base_weight.0.clamp(100, 900));
    let delta = i32::from(font.weight.0) - 400;
    (base + delta).clamp(100, 900) as u16
}

fn quote_family(name: &str) -> String {
    let escaped = name.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{escaped}\"")
}

fn family_list_css(resolved: &ResolvedKind, default_generic: GenericFamily) -> String {
    let mut families = Vec::new();
    for spec in &resolved.specs {
        let family = match spec {
            FontSpec::Name(name) => quote_family(name),
            FontSpec::Generic(generic) => generic.css_name().to_string(),
            FontSpec::Path(_) | FontSpec::Bytes(_) => {
                if let Some(name) = fonts_cpu::family_name_of_spec(spec) {
                    quote_family(&name)
                } else {
                    continue;
                }
            }
        };
        if !families.contains(&family) {
            families.push(family);
        }
    }
    let fallback = default_generic.css_name().to_string();
    if !families.iter().any(|f| f == &fallback) {
        families.push(fallback);
    }
    families.join(", ")
}

struct FontSystemInner {
    set: FontSet,
    revision: u64,
    desktop: DesktopTextSettings,
    css_cache: HashMap<(FontKey, u32), Arc<str>>,
    metrics_cache: HashMap<FontKey, Metrics>,
    measure_cache: HashMap<(FontKey, String), f32>,
    char_cache: HashMap<(FontKey, char), f32>,
    cpu_chains: HashMap<FontKey, CpuChain>,
}

impl FontSystemInner {
    fn clear_caches(&mut self) {
        self.css_cache.clear();
        self.metrics_cache.clear();
        self.measure_cache.clear();
        self.char_cache.clear();
        self.cpu_chains.clear();
    }

    fn resolved(&self, font: Font) -> (ResolvedKind, u16) {
        let resolved = resolve_kind(&self.set, font.kind);
        let weight = effective_weight(&resolved, font);
        (resolved, weight)
    }

    fn css(&mut self, font: Font, scale: f32) -> Arc<str> {
        let key = (font_key(font), scale.to_bits());
        if let Some(css) = self.css_cache.get(&key) {
            return Arc::clone(css);
        }
        let (resolved, weight) = self.resolved(font);
        let families = family_list_css(&resolved, resolved.generic);
        let size = (font.size * scale).max(0.01);
        let mut css = String::new();
        if font.italic {
            css.push_str("italic ");
        }
        if font.tabular_nums {
            css.push_str("tabular-nums ");
        }
        css.push_str(&format!("{weight} {size}px {families}"));
        let css: Arc<str> = css.into();
        if self.css_cache.len() > 1024 {
            self.css_cache.clear();
        }
        self.css_cache.insert(key, Arc::clone(&css));
        css
    }

    fn cpu_chain(&mut self, font: Font) -> CpuChain {
        let key = font_key(font);
        if let Some(chain) = self.cpu_chains.get(&key) {
            return chain.clone();
        }
        let (resolved, weight) = self.resolved(font);
        let chain = fonts_cpu::resolve_chain(
            &resolved.specs,
            resolved.generic,
            weight,
            font.italic,
        );
        if self.cpu_chains.len() > 256 {
            self.cpu_chains.clear();
        }
        self.cpu_chains.insert(key, chain.clone());
        chain
    }

    fn em_metrics(&mut self, font: Font) -> Option<fonts_cpu::EmMetrics> {
        let chain = self.cpu_chain(font);
        let &id = chain.ids.first()?;
        fonts_cpu::em_metrics(id)
    }

    fn nsh_measure(&self, css: &str, text: &str) -> Option<f32> {
        if nsh_available() {
            Some(nsh_text_metrics(css, text).width.0)
        } else {
            None
        }
    }

    fn cpu_measure(&mut self, font: Font, text: &str) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let chain = self.cpu_chain(font);
        let mut width = 0.0;
        let mut count = 0usize;
        for c in text.chars() {
            let advance = chain.advance_em(c).unwrap_or(0.0) * font.size;
            width += advance;
            count += 1;
        }
        if count > 1 && font.letter_spacing.is_finite() && font.letter_spacing != 0.0 {
            width += font.letter_spacing * (count - 1) as f32;
        }
        width
    }

    fn measure_inner(&mut self, font: Font, text: &str) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let key = (font_key(font), text.to_owned());
        if let Some(&width) = self.measure_cache.get(&key) {
            return width;
        }
        let css = self.css(font, 1.0);
        let width = match self.nsh_measure(&css, text) {
            Some(width) => {
                // NSH's line metrics can leave letter spacing to the caller.
                if font.letter_spacing.is_finite() && font.letter_spacing != 0.0 {
                    let count = text.chars().count();
                    if count > 1 {
                        width + font.letter_spacing * (count - 1) as f32
                    } else {
                        width
                    }
                } else {
                    width
                }
            }
            None => self.cpu_measure(font, text),
        };
        if self.measure_cache.len() > 16384 {
            self.measure_cache.clear();
        }
        self.measure_cache.insert(key, width);
        width
    }

    fn char_advance(&mut self, font: Font, c: char) -> f32 {
        let key = (font_key(font), c);
        if let Some(&width) = self.char_cache.get(&key) {
            return width;
        }
        let width = self.measure_inner(font, c.to_string().as_str());
        if self.char_cache.len() > 4096 {
            self.char_cache.clear();
        }
        self.char_cache.insert(key, width);
        width
    }

    fn metrics_inner(&mut self, font: Font) -> Metrics {
        let key = font_key(font);
        if let Some(&metrics) = self.metrics_cache.get(&key) {
            return metrics;
        }
        let css = self.css(font, 1.0);
        let cpu_em = self.em_metrics(font);
        let fallback_metrics = |inner: &mut Self| {
            let chain = inner.cpu_chain(font);
            let cell = chain
                .advance_em('0')
                .filter(|&a| a > 0.0)
                .map(|a| a * font.size)
                .unwrap_or(font.size * 0.6);
            let (ascent, descent) = cpu_em
                .map(|m| (m.ascent * font.size, m.descent * font.size))
                .unwrap_or((font.size * 0.8, font.size * 0.2));
            Metrics {
                ascent,
                descent,
                cell,
                x_height: cpu_em
                    .and_then(|m| m.x_height)
                    .map(|v| v * font.size)
                    .unwrap_or(font.size * 0.5),
                cap_height: cpu_em
                    .and_then(|m| m.cap_height)
                    .map(|v| v * font.size)
                    .unwrap_or(font.size * 0.7),
            }
        };
        let metrics = if nsh_available() {
            let m = nsh_text_metrics(&css, "0");
            let mut metrics = Metrics {
                ascent: m.ascent.0,
                descent: m.descent.0,
                cell: m.width.0,
                x_height: cpu_em
                    .and_then(|em| em.x_height)
                    .map(|v| v * font.size)
                    .unwrap_or(font.size * 0.5),
                cap_height: cpu_em
                    .and_then(|em| em.cap_height)
                    .map(|v| v * font.size)
                    .unwrap_or(font.size * 0.7),
            };
            if metrics.cell <= 0.0 {
                metrics.cell = self.cpu_measure(font, "0");
            }
            metrics
        } else {
            fallback_metrics(self)
        };
        self.metrics_cache.insert(key, metrics);
        metrics
    }
}

fn next_revision() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// The loaded fonts and their caches, shared by renderers on one thread.
#[derive(Clone)]
pub struct FontSystem(pub(crate) Rc<RefCell<FontSystemInner>>);

impl FontSystem {
    /// Loads the fonts and weights in `fonts`.
    pub fn new(fonts: &FontSet) -> Result<FontSystem, Error> {
        let resolved = resolve_kind(fonts, FontKind::Ui);
        let weight = effective_weight(&resolved, Font::ui(16.0));
        let chain = fonts_cpu::resolve_chain(&resolved.specs, resolved.generic, weight, false);
        if chain.ids.is_empty() && !nsh_available() {
            return Err(Error::NoFont {
                tried: tried_paths(fonts),
            });
        }
        Ok(FontSystem(Rc::new(RefCell::new(FontSystemInner {
            set: fonts.clone(),
            revision: next_revision(),
            desktop: DesktopTextSettings::default(),
            css_cache: HashMap::new(),
            metrics_cache: HashMap::new(),
            measure_cache: HashMap::new(),
            char_cache: HashMap::new(),
            cpu_chains: HashMap::new(),
        }))))
    }

    pub(crate) fn replace(&mut self, fonts: &FontSet) -> Result<(), Error> {
        let mut inner = self.0.borrow_mut();
        let resolved = resolve_kind(fonts, FontKind::Ui);
        let weight = effective_weight(&resolved, Font::ui(16.0));
        let chain = fonts_cpu::resolve_chain(&resolved.specs, resolved.generic, weight, false);
        if chain.ids.is_empty() && !nsh_available() {
            return Err(Error::NoFont {
                tried: tried_paths(fonts),
            });
        }
        inner.set = fonts.clone();
        inner.revision = next_revision();
        inner.clear_caches();
        Ok(())
    }

    /// Returns the metrics of `font`, in logical pixels.
    pub fn metrics(&self, font: Font) -> Metrics {
        self.0.borrow_mut().metrics_inner(font)
    }

    /// Returns a number that changes whenever the fonts change.
    pub fn revision(&self) -> u64 {
        self.0.borrow().revision
    }

    /// Sets the desktop's text settings.
    pub fn set_desktop_settings(&self, settings: DesktopTextSettings) -> bool {
        let mut inner = self.0.borrow_mut();
        if inner.desktop == settings {
            false
        } else {
            inner.desktop = settings;
            true
        }
    }

    pub(crate) fn desktop_settings(&self) -> DesktopTextSettings {
        self.0.borrow().desktop
    }

    /// Returns the width of `text` in logical pixels.
    pub fn measure(&self, font: Font, text: &str) -> f32 {
        self.0.borrow_mut().measure_inner(font, text)
    }

    /// Measures one line of a paragraph of direction `dir`.
    pub fn measure_line(&self, font: Font, text: &str, _dir: Direction) -> f32 {
        self.0.borrow_mut().measure_inner(font, text)
    }

    /// Returns the width of the byte `range` of `text`.
    pub fn measure_in(&self, font: Font, text: &str, range: Range<usize>) -> f32 {
        validate_range(text, &range);
        self.0.borrow_mut().measure_inner(font, &text[range])
    }

    /// Passes the clusters of `text` to `each`, left to right.
    pub fn clusters(&self, font: Font, text: &str, dir: Direction, mut each: impl FnMut(TextCluster)) {
        let mut inner = self.0.borrow_mut();
        let mut clusters: Vec<(Range<usize>, f32, f32)> = Vec::new();
        let mut cursor = 0usize;
        let mut previous = 0.0f32;
        while cursor < text.len() {
            let rest = &text[cursor..];
            let len = rest.graphemes(true).next().map_or(0, str::len);
            if len == 0 {
                break;
            }
            let range = cursor..cursor + len;
            cursor += len;
            let prefix = inner.measure_inner(font, &text[..cursor]);
            clusters.push((range, previous, prefix));
            previous = prefix;
        }
        drop(inner);
        let rtl = dir.is_rtl();
        if rtl {
            let total = previous;
            for (range, start, end) in clusters.into_iter().rev() {
                each(TextCluster {
                    range,
                    x: total - end,
                    width: end - start,
                    rtl,
                });
            }
        } else {
            for (range, start, end) in clusters {
                each(TextCluster {
                    range,
                    x: start,
                    width: end - start,
                    rtl: false,
                });
            }
        }
    }

    /// Returns the caret x before byte `index`, relative to the left end of a line.
    pub fn caret_x(&self, font: Font, text: &str, dir: Direction, index: usize) -> f32 {
        let mut index = index.min(text.len());
        while index > 0 && !text.is_char_boundary(index) {
            index -= 1;
        }
        let mut inner = self.0.borrow_mut();
        if dir.is_rtl() {
            inner.measure_inner(font, &text[index..])
        } else {
            inner.measure_inner(font, &text[..index])
        }
    }

    /// Measures the row `range` of the paragraph `text` in direction `dir`.
    pub fn measure_row(&self, font: Font, text: &str, range: Range<usize>, _dir: Direction) -> f32 {
        validate_range(text, &range);
        self.0.borrow_mut().measure_inner(font, &text[range])
    }

    /// Returns the caret x before byte `index` of the paragraph `text`, from
    /// the left edge of its row `range`.
    pub fn caret_x_row(
        &self,
        font: Font,
        text: &str,
        range: Range<usize>,
        dir: Direction,
        index: usize,
    ) -> f32 {
        validate_range(text, &range);
        let index = index.clamp(range.start, range.end);
        let row = &text[range.clone()];
        self.caret_x(font, row, dir, index - range.start)
    }

    /// Returns the byte of `text` whose caret is nearest `x` from the left
    /// edge of its row `range`.
    pub fn index_at_row(
        &self,
        font: Font,
        text: &str,
        range: Range<usize>,
        dir: Direction,
        x: f32,
    ) -> usize {
        validate_range(text, &range);
        range.start + self.index_at(font, &text[range.clone()], dir, x)
    }

    /// Returns the byte index whose caret is nearest `x`, relative to the left
    /// end of a line.
    pub fn index_at(&self, font: Font, text: &str, dir: Direction, x: f32) -> usize {
        let mut best = 0usize;
        let mut best_distance = f32::INFINITY;
        for (index, _) in text.char_indices().chain(std::iter::once((text.len(), ' '))) {
            let caret = self.caret_x(font, text, dir, index);
            let distance = (caret - x).abs();
            if distance < best_distance {
                best_distance = distance;
                best = index;
            }
        }
        best
    }

    /// Passes the left and right edge of each stretch of the selected bytes
    /// `range` to `span`.
    pub fn selection_spans(
        &self,
        font: Font,
        text: &str,
        dir: Direction,
        range: Range<usize>,
        mut span: impl FnMut(f32, f32),
    ) {
        let end = range.end.min(text.len());
        let start = range.start.min(end);
        let mut start = start;
        let mut end = end;
        while start < text.len() && !text.is_char_boundary(start) {
            start += 1;
        }
        while end > start && !text.is_char_boundary(end) {
            end -= 1;
        }
        if start >= end {
            return;
        }
        let a = self.caret_x(font, text, dir, start);
        let b = self.caret_x(font, text, dir, end);
        let (left, right) = if dir.is_rtl() { (b, a) } else { (a, b) };
        if (right - left).abs() > f32::EPSILON {
            span(left, right);
        }
    }

    /// Returns how far the ink of `c` reaches above and below the baseline.
    pub(crate) fn ink(&self, font: Font, c: char) -> Option<(f32, f32)> {
        if c.is_whitespace() || c.is_control() {
            return None;
        }
        let chain = self.cpu_chain_for(font);
        if let Some((id, _)) = chain.resolve_char(c) {
            if let Some(commands) = fonts_cpu::outline_em(id, c) {
                let mut min_y = f32::INFINITY;
                let mut max_y = f32::NEG_INFINITY;
                let mut any = false;
                for command in commands.iter() {
                    let mut take = |p: zeno::Point| {
                        any = true;
                        min_y = min_y.min(p.y);
                        max_y = max_y.max(p.y);
                    };
                    match *command {
                        zeno::Command::MoveTo(p) | zeno::Command::LineTo(p) => take(p),
                        zeno::Command::QuadTo(a, b) => {
                            take(a);
                            take(b);
                        }
                        zeno::Command::CurveTo(a, b, d) => {
                            take(a);
                            take(b);
                            take(d);
                        }
                        zeno::Command::Close => {}
                    }
                }
                if any {
                    return Some((-min_y * font.size, max_y * font.size));
                }
            }
        }
        let metrics = self.metrics(font);
        Some((metrics.ascent * 0.8, metrics.descent * 0.2))
    }

    pub(crate) fn css_font(&self, font: Font, scale: f32) -> Arc<str> {
        self.0.borrow_mut().css(font, scale)
    }

    pub(crate) fn cpu_chain_for(&self, font: Font) -> CpuChain {
        self.0.borrow_mut().cpu_chain(font)
    }

    pub(crate) fn set_inner(&self, fonts: &FontSet) {
        let mut inner = self.0.borrow_mut();
        inner.set = fonts.clone();
        inner.clear_caches();
    }

    pub(crate) fn set_fonts_inner(&self, fonts: &FontSet) {
        self.0.borrow_mut().set = fonts.clone();
    }
}

fn tried_paths(fonts: &FontSet) -> Vec<PathBuf> {
    let mut tried = Vec::new();
    for spec in fonts.ui.iter().chain(&fonts.mono) {
        if let FontSpec::Path(path) = spec {
            tried.push(path.clone());
        }
    }
    tried
}

#[track_caller]
pub(crate) fn validate_range(text: &str, range: &Range<usize>) {
    assert!(
        range.start <= range.end && range.end <= text.len(),
        "text range {range:?} is out of bounds or reversed for {} bytes",
        text.len()
    );
    assert!(
        text.is_char_boundary(range.start) && text.is_char_boundary(range.end),
        "text range {range:?} splits a character"
    );
}

/// Computes the em-unit advance width of a character in the font's first CPU face.
pub(crate) fn cpu_advance_em(font_system: &FontSystem, font: Font, c: char) -> Option<f32> {
    let chain = font_system.cpu_chain_for(font);
    chain.advance_em(c)
}

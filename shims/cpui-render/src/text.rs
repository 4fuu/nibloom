//! Text API of cpui-render 0.4: fonts, metrics, shaping helpers and outlines.
//!
//! Measurement and drawing on screen go through NSH's text engine when the
//! reactive runtime is entered (the NSH app's engine thread). Outside it
//! (offscreen images and Winc's plain unit tests), measurement falls back to
//! the same CPU font database the offscreen rasterizer uses.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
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

/// An OpenType feature recorded for API compatibility, such as `ss01`, `cv01`
/// or `zero`.
///
/// NSH's canvas does not execute custom OpenType features, so the shim stores
/// these values without changing glyph rendering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct FontFeature {
    /// The four-character OpenType tag, such as `*b"ss01"`.
    pub tag: [u8; 4],
    /// The value: 0 turns the feature off, 1 turns it on, and higher values choose alternates.
    pub value: u32,
}

impl FontFeature {
    /// Returns `tag` with `value`.
    pub const fn new(tag: [u8; 4], value: u32) -> FontFeature {
        FontFeature { tag, value }
    }

    /// Returns `tag` turned on, with value 1.
    pub const fn on(tag: [u8; 4]) -> FontFeature {
        FontFeature::new(tag, 1)
    }

    /// Returns `tag` turned off, with value 0.
    pub const fn off(tag: [u8; 4]) -> FontFeature {
        FontFeature::new(tag, 0)
    }
}

/// OpenType features recorded for each kind of text for API compatibility.
///
/// NSH's canvas does not execute custom OpenType features, so these values are
/// stored without changing glyph rendering.
#[derive(Debug, Clone, Default, PartialEq)]
#[non_exhaustive]
pub struct FontFeatures {
    /// Features recorded for interface and math text.
    pub ui: Vec<FontFeature>,
    /// Features recorded for monospaced text.
    pub mono: Vec<FontFeature>,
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
    /// OpenType features recorded for API compatibility; NSH does not execute
    /// custom OpenType features.
    pub features: Vec<FontFeature>,
}

impl FontStack {
    /// Returns a stack of `fonts` that continues with the interface fonts.
    pub fn proportional(fonts: Vec<FontSpec>) -> FontStack {
        FontStack {
            fonts,
            weight: None,
            monospaced: false,
            features: Vec::new(),
        }
    }

    /// Returns a stack of `fonts` that continues with the monospaced fonts.
    pub fn monospaced(fonts: Vec<FontSpec>) -> FontStack {
        FontStack {
            fonts,
            weight: None,
            monospaced: true,
            features: Vec::new(),
        }
    }

    /// Sets the weight, from 100 to 900.
    #[must_use]
    pub fn weight(mut self, weight: FontWeight) -> FontStack {
        self.weight = Some(weight);
        self
    }

    /// Records the OpenType features for this stack; NSH does not execute
    /// custom OpenType features.
    #[must_use]
    pub fn features(mut self, features: impl IntoIterator<Item = FontFeature>) -> FontStack {
        self.features = features.into_iter().collect();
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
    /// OpenType features recorded for API compatibility; NSH does not execute
    /// custom OpenType features.
    pub features: FontFeatures,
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
        let (face, _) = chain.resolve_glyph(c)?;
        let outline = fonts_cpu::outline_em(face.id, c, face.wght)?;
        let advance = fonts_cpu::advance_em(face.id, c, face.wght).unwrap_or(0.0);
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
            .first()
            .and_then(|face| fonts_cpu::em_metrics(face.id, face.wght))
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

#[derive(Default)]
struct NshProbe;

/// Whether this thread has entered NSH's reactive runtime, where ambient
/// calls such as `register_font` and `text_metrics` are available.
pub(crate) fn nsh_runtime_available() -> bool {
    nsh_core::element::try_global::<NshProbe>().is_some()
}

/// Whether NSH's text engine measures on this thread. Linux/Windows have
/// NSH's text engine on the reactive runtime thread; macOS measures through
/// CoreText on whichever thread Winc's handler runs on.
#[cfg(target_os = "macos")]
pub(crate) fn nsh_available() -> bool {
    true
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn nsh_available() -> bool {
    nsh_runtime_available()
}

#[cfg(target_os = "macos")]
thread_local! {
    static CORE_TEXT: RefCell<Option<nsh_platform_macos::CoreTextEngine>> =
        const { RefCell::new(None) };
}

/// Registers font data synchronously with the thread's CoreText engine,
/// which also clears its cached faces and bumps NSH's registration counter.
#[cfg(target_os = "macos")]
pub(crate) fn register_core_text_font(data: &[u8]) -> Result<(), String> {
    CORE_TEXT.with(|slot| {
        let mut slot = slot.borrow_mut();
        let engine = slot.get_or_insert_with(nsh_platform_macos::CoreTextEngine::default);
        <nsh_platform_macos::CoreTextEngine as nsh_core::TextEngine>::register_font(engine, data)
    })
}

#[cfg(target_os = "macos")]
pub(crate) fn register_bundled_core_text() {
    static INIT: std::sync::Once = std::sync::Once::new();
    INIT.call_once(|| {
        for (name, bytes) in crate::fonts_cpu::BUNDLED_FONTS {
            if let Err(error) = register_core_text_font(bytes) {
                eprintln!("cpui-render: cannot register bundled font {name} with CoreText: {error}");
            }
        }
    });
}

/// Measures through NSH's text engine. Only call when [`nsh_available`].
#[cfg(target_os = "macos")]
pub(crate) fn nsh_text_metrics(font_css: &str, text: &str) -> nsh_core::canvas::TextMetrics {
    register_bundled_core_text();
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

const DEFAULT_UI_FONTS: [&str; 2] = ["Inter Variable", "Noto Sans SC"];
const DEFAULT_EDITOR_FONT: &str = "Maple Mono CN";
const DEFAULT_TERMINAL_FONT: &str = "Maple Mono NF CN";
/// macOS CoreText reports fractional advances; scaling up would select a
/// different optical size (`opsz`) for variable fonts such as Inter.
#[cfg(target_os = "macos")]
const NSH_MEASURE_SCALE: f32 = 1.0;
#[cfg(not(target_os = "macos"))]
const NSH_MEASURE_SCALE: f32 = 16.0;

fn push_unique(specs: &mut Vec<FontSpec>, spec: FontSpec) {
    if !specs.contains(&spec) {
        specs.push(spec);
    }
}

fn append_defaults(specs: &mut Vec<FontSpec>, names: &[&str]) {
    for name in names {
        push_unique(specs, FontSpec::Name((*name).to_owned()));
    }
}

/// Winc's `preferred_mono` list for `home` on macOS; Winc appends this exact
/// trailing group after the configured editor fonts.
fn preferred_mono_paths(home: Option<&std::path::Path>) -> Vec<FontSpec> {
    let home = home.map(|home| home.join("Library/Fonts"));
    let dirs = home.into_iter().chain([PathBuf::from("/Library/Fonts")]);
    dirs.flat_map(|dir| {
        ["JetBrainsMono-Regular.ttf", "JetBrainsMono[wght].ttf"]
            .map(|file| FontSpec::Path(dir.join(file)))
    })
    .collect()
}

fn upstream_preferred_mono() -> Vec<FontSpec> {
    if !cfg!(target_os = "macos") {
        return Vec::new();
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    preferred_mono_paths(home.as_deref())
}

/// Splits off only Winc's exact trailing `preferred_mono` suffix; a
/// user-specified path that merely has the same file name stays a choice.
fn split_mono(set: &FontSet, preferred: &[FontSpec]) -> (Vec<FontSpec>, Vec<FontSpec>) {
    if !preferred.is_empty()
        && set.mono.len() >= preferred.len()
        && &set.mono[set.mono.len() - preferred.len()..] == preferred
    {
        (
            set.mono[..set.mono.len() - preferred.len()].to_vec(),
            preferred.to_vec(),
        )
    } else {
        (set.mono.clone(), Vec::new())
    }
}

fn ui_specs(set: &FontSet) -> Vec<FontSpec> {
    let mut specs = set.ui.clone();
    append_defaults(&mut specs, &DEFAULT_UI_FONTS);
    specs
}

fn editor_specs_with(set: &FontSet, preferred: &[FontSpec]) -> Vec<FontSpec> {
    let (user, stripped) = split_mono(set, preferred);
    let mut specs = user;
    append_defaults(&mut specs, &[DEFAULT_EDITOR_FONT]);
    for spec in stripped {
        push_unique(&mut specs, spec);
    }
    specs
}

fn editor_specs(set: &FontSet) -> Vec<FontSpec> {
    editor_specs_with(set, &upstream_preferred_mono())
}

fn custom_specs_with(set: &FontSet, stack: &FontStack, preferred: &[FontSpec]) -> Vec<FontSpec> {
    if stack.monospaced {
        if stack.fonts.is_empty() {
            let (user, _preferred) = split_mono(set, preferred);
            let mut specs = user;
            push_unique(
                &mut specs,
                FontSpec::Name(DEFAULT_TERMINAL_FONT.to_owned()),
            );
            specs
        } else {
            let mut specs = stack.fonts.clone();
            for spec in editor_specs_with(set, preferred) {
                push_unique(&mut specs, spec);
            }
            push_unique(
                &mut specs,
                FontSpec::Name(DEFAULT_TERMINAL_FONT.to_owned()),
            );
            specs
        }
    } else {
        let mut specs = stack.fonts.clone();
        for spec in ui_specs(set) {
            push_unique(&mut specs, spec);
        }
        specs
    }
}

fn custom_specs(set: &FontSet, stack: &FontStack) -> Vec<FontSpec> {
    custom_specs_with(set, stack, &upstream_preferred_mono())
}

struct ResolvedKind {
    specs: Vec<FontSpec>,
    base_weight: FontWeight,
    generic: GenericFamily,
}

impl ResolvedKind {
    fn nsh_ready(&self) -> bool {
        #[cfg(target_os = "linux")]
        let available = nsh_available() || crate::canvas_fonts::configured();
        #[cfg(not(target_os = "linux"))]
        let available = nsh_available();
        available && self.specs.iter().all(fonts_cpu::spec_is_nsh_visible)
    }
}

fn resolve_kind(set: &FontSet, kind: FontKind) -> ResolvedKind {
    match kind {
        FontKind::Ui => ResolvedKind {
            specs: ui_specs(set),
            base_weight: set.weights.ui,
            generic: GenericFamily::SystemUi,
        },
        FontKind::Mono => ResolvedKind {
            specs: editor_specs(set),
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
                        specs: custom_specs(set, stack),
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

fn family_list_css(
    resolved: &ResolvedKind,
    default_generic: GenericFamily,
    weight: u16,
    italic: bool,
) -> (String, u16, bool) {
    let mut families = Vec::new();
    let mut style = (weight, italic);
    for spec in &resolved.specs {
        let family = match spec {
            FontSpec::Name(name) => quote_family(name),
            FontSpec::Generic(generic) => generic.css_name().to_string(),
            FontSpec::Path(_) | FontSpec::Bytes(_) => {
                if let Some(name) = fonts_cpu::family_name_of_spec(spec) {
                    if families.is_empty() {
                        style = fonts_cpu::file_style(spec, weight, italic).unwrap_or(style);
                    }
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
    (families.join(", "), style.0, style.1)
}

const MEASURE_CACHE_LIMIT: usize = 16384;
const TEXT_ARC_CACHE_LIMIT: usize = 4096;
const TEXT_ARC_MAX_BYTES: usize = 64;

struct FontSystemInner {
    set: FontSet,
    revision: u64,
    nsh_generation: u64,
    desktop: DesktopTextSettings,
    css_cache: HashMap<(FontKey, u32), Arc<str>>,
    metrics_cache: HashMap<FontKey, Metrics>,
    measure_cache: HashMap<FontKey, HashMap<String, f32>>,
    measure_cache_len: usize,
    char_cache: HashMap<(FontKey, char), f32>,
    text_cache: HashSet<Arc<str>>,
    cpu_chains: HashMap<FontKey, CpuChain>,
}

impl FontSystemInner {
    fn clear_caches(&mut self) {
        self.css_cache.clear();
        self.metrics_cache.clear();
        self.measure_cache.clear();
        self.measure_cache_len = 0;
        self.char_cache.clear();
        self.text_cache.clear();
        self.cpu_chains.clear();
    }

    fn sync_generation(&mut self) {
        let generation = fonts_cpu::nsh_generation();
        if self.nsh_generation != generation {
            self.nsh_generation = generation;
            self.clear_caches();
        }
    }

    fn resolved(&self, font: Font) -> (ResolvedKind, u16) {
        let resolved = resolve_kind(&self.set, font.kind);
        fonts_cpu::ensure_specs_registered(&resolved.specs);
        let weight = effective_weight(&resolved, font);
        (resolved, weight)
    }

    fn nsh_ready_for(&self, font: Font) -> bool {
        resolve_kind(&self.set, font.kind).nsh_ready()
    }

    fn css(&mut self, font: Font, scale: f32) -> Arc<str> {
        self.sync_generation();
        let key = (font_key(font), scale.to_bits());
        if let Some(css) = self.css_cache.get(&key) {
            return Arc::clone(css);
        }
        let (resolved, weight) = self.resolved(font);
        let (families, css_weight, italic) =
            family_list_css(&resolved, resolved.generic, weight, font.italic);
        let size = (font.size * scale).max(0.01);
        let mut css = String::new();
        if italic {
            css.push_str("italic ");
        }
        if font.tabular_nums {
            css.push_str("tabular-nums ");
        }
        css.push_str(&format!("{css_weight} {size}px {families}"));
        let css: Arc<str> = css.into();
        if self.css_cache.len() > 1024 {
            self.css_cache.clear();
        }
        self.css_cache.insert(key, Arc::clone(&css));
        css
    }

    fn cpu_chain(&mut self, font: Font) -> CpuChain {
        self.sync_generation();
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
        let face = chain.first()?;
        fonts_cpu::em_metrics(face.id, face.wght)
    }

    fn nsh_measure(&mut self, font: Font, text: &str) -> Option<f32> {
        #[cfg(target_os = "linux")]
        if crate::canvas_fonts::configured() {
            let css = self.css(font, 1.0);
            if let Some(width) = crate::canvas_fonts::measure_text(&css, text) {
                return Some(width);
            }
        }
        if !nsh_available() {
            return None;
        }
        // NSH rounds line widths up to whole pixels; measure at a larger
        // size so advances stay fractional and match the font's grid.
        let scale = NSH_MEASURE_SCALE;
        let css = self.css(font, scale);
        Some(nsh_text_metrics(&css, text).width.0 / scale)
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
        self.sync_generation();
        let key = font_key(font);
        if let Some(&width) = self
            .measure_cache
            .get(&key)
            .and_then(|entries| entries.get(text))
        {
            return width;
        }
        let width = self.measure_uncached(font, text);
        if self.measure_cache_len >= MEASURE_CACHE_LIMIT {
            self.measure_cache.clear();
            self.measure_cache_len = 0;
        }
        let entries = self.measure_cache.entry(key).or_default();
        if entries.insert(text.to_owned(), width).is_none() {
            self.measure_cache_len += 1;
        }
        width
    }

    fn measure_uncached(&mut self, font: Font, text: &str) -> f32 {
        let nsh_width = if self.nsh_ready_for(font) {
            self.nsh_measure(font, text)
        } else {
            None
        };
        match nsh_width {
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
        }
    }

    fn char_advance(&mut self, font: Font, c: char) -> f32 {
        self.sync_generation();
        let key = (font_key(font), c);
        if let Some(&width) = self.char_cache.get(&key) {
            return width;
        }
        let mut buf = [0u8; 4];
        let width = self.measure_inner(font, c.encode_utf8(&mut buf));
        if self.char_cache.len() > 4096 {
            self.char_cache.clear();
        }
        self.char_cache.insert(key, width);
        width
    }

    fn text_arc(&mut self, text: &str) -> Arc<str> {
        self.sync_generation();
        if text.len() > TEXT_ARC_MAX_BYTES {
            return Arc::from(text);
        }
        if let Some(cached) = self.text_cache.get(text) {
            return Arc::clone(cached);
        }
        let text: Arc<str> = Arc::from(text);
        if self.text_cache.len() >= TEXT_ARC_CACHE_LIMIT {
            self.text_cache.clear();
        }
        self.text_cache.insert(Arc::clone(&text));
        text
    }

    fn metrics_inner(&mut self, font: Font) -> Metrics {
        self.sync_generation();
        let key = font_key(font);
        if let Some(&metrics) = self.metrics_cache.get(&key) {
            return metrics;
        }
        let css = self.css(font, 1.0);
        let nsh_ready = self.nsh_ready_for(font);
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
        let metrics = if nsh_ready {
            let (ascent, descent, measured) = if nsh_available() {
                let m = nsh_text_metrics(&css, "0");
                (m.ascent.0, m.descent.0, Some(m.width.0))
            } else {
                let (ascent, descent) = cpu_em
                    .map(|m| (m.ascent * font.size, m.descent * font.size))
                    .unwrap_or((font.size * 0.8, font.size * 0.2));
                (ascent, descent, None)
            };
            let cell = self.nsh_measure(font, "0").or(measured);
            Metrics {
                ascent,
                descent,
                cell: cell
                    .filter(|&cell| cell > 0.0)
                    .unwrap_or_else(|| self.cpu_measure(font, "0")),
                x_height: cpu_em
                    .and_then(|em| em.x_height)
                    .map(|v| v * font.size)
                    .unwrap_or(font.size * 0.5),
                cap_height: cpu_em
                    .and_then(|em| em.cap_height)
                    .map(|v| v * font.size)
                    .unwrap_or(font.size * 0.7),
            }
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

/// Fonts loaded on any thread ahead of a [`FontSystem`].
///
/// [`FontPreload::new`] discovers the fonts and opens configured files, which
/// can be slow; call it on a background thread during startup, then hand the
/// result to [`FontSystem::from_preload`] on the thread that draws. It is
/// [`Send`] and holds no glyph cache. NSH and CoreText font registration stays
/// in [`FontSystem::from_preload`] on the drawing thread.
pub struct FontPreload {
    set: FontSet,
}

impl FontPreload {
    /// Loads the fonts and weights in `fonts`; [`FontSet::default`] uses the platform's.
    ///
    /// # Errors
    ///
    /// When no usable font is found. Configured fonts that are missing are skipped, not an error.
    pub fn new(fonts: &FontSet) -> Result<FontPreload, Error> {
        fonts_cpu::preload(fonts);
        let resolved = resolve_kind(fonts, FontKind::Ui);
        let weight = effective_weight(&resolved, Font::ui(16.0));
        let chain = fonts_cpu::resolve_chain(&resolved.specs, resolved.generic, weight, false);
        if chain.is_empty() && !nsh_available() {
            return Err(Error::NoFont {
                tried: tried_paths(fonts),
            });
        }
        Ok(FontPreload { set: fonts.clone() })
    }
}

fn register_fonts_in(set: &FontSet) {
    fonts_cpu::ensure_specs_registered(&set.ui);
    fonts_cpu::ensure_specs_registered(&set.mono);
    for stack in &set.stacks {
        fonts_cpu::ensure_specs_registered(&stack.fonts);
    }
}

impl FontSystem {
    /// Loads the fonts and weights in `fonts`.
    pub fn new(fonts: &FontSet) -> Result<FontSystem, Error> {
        Ok(FontSystem::from_preload(FontPreload::new(fonts)?))
    }

    /// Creates a font system from fonts loaded ahead by [`FontPreload`].
    ///
    /// Unlike [`Self::new`], font discovery and file loading already ran on the
    /// preload thread; this runs the NSH/CoreText registration on the calling
    /// thread and creates the caches.
    pub fn from_preload(preload: FontPreload) -> FontSystem {
        let fonts = preload.set;
        fonts_cpu::initialize_fonts(&fonts);
        register_fonts_in(&fonts);
        FontSystem(Rc::new(RefCell::new(FontSystemInner {
            set: fonts,
            revision: next_revision(),
            nsh_generation: fonts_cpu::nsh_generation(),
            desktop: DesktopTextSettings::default(),
            css_cache: HashMap::new(),
            metrics_cache: HashMap::new(),
            measure_cache: HashMap::new(),
            measure_cache_len: 0,
            char_cache: HashMap::new(),
            text_cache: HashSet::new(),
            cpu_chains: HashMap::new(),
        })))
    }

    pub(crate) fn replace(&mut self, fonts: &FontSet) -> Result<(), Error> {
        register_fonts_in(fonts);
        let mut inner = self.0.borrow_mut();
        let resolved = resolve_kind(fonts, FontKind::Ui);
        let weight = effective_weight(&resolved, Font::ui(16.0));
        let chain = fonts_cpu::resolve_chain(&resolved.specs, resolved.generic, weight, false);
        if chain.is_empty() && !nsh_available() {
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

    fn for_each_advance(&self, font: Font, text: &str, emit: impl FnMut(Range<usize>, f32)) {
        #[cfg(target_os = "linux")]
        if text.contains(['\n', '\r', '\u{2028}', '\u{2029}'])
            && crate::canvas_fonts::configured()
            && self.0.borrow().nsh_ready_for(font)
        {
            // Pango reports the widest line. Canvas adds letter spacing to the whole run.
            let plain = font.letter_spacing(0.0);
            let mark = self.measure(plain, crate::canvas_fonts::SPACE_MARK);
            let mut widest = 0.0_f32;
            let mut previous = 0.0;
            let mut count = 0;
            let mut emit = emit;
            let mut advance = |range: Range<usize>, width: f32| {
                count += text[range.clone()].chars().count();
                let next = width + (count - 1) as f32 * font.letter_spacing;
                emit(range, next - previous);
                previous = next;
            };
            let mut start = 0;
            let breaks = text.grapheme_indices(true).filter(|(_, g)| {
                matches!(*g, "\n" | "\r" | "\r\n" | "\u{2028}" | "\u{2029}")
            });
            for (end, separator) in breaks.chain(std::iter::once((text.len(), ""))) {
                let line = &text[start..end];
                let mut x = 0.0;
                self.run_advances(plain, line, |range, width| {
                    x += width;
                    let floor = if crate::canvas_fonts::hangs(&line[range.clone()]) {
                        widest - mark
                    } else {
                        widest
                    };
                    advance(start + range.start..start + range.end, floor.max(x));
                });
                if !separator.is_empty() {
                    let after = end + separator.len();
                    let full = &text[start..after];
                    widest = widest.max(self.0.borrow_mut().measure_uncached(plain, full));
                    advance(end..after, widest);
                    start = after;
                }
            }
            return;
        }
        self.run_advances(font, text, emit);
    }

    fn run_advances(&self, font: Font, text: &str, mut emit: impl FnMut(Range<usize>, f32)) {
        // Keep shaping context across windows without measuring and caching every growing prefix.
        const WINDOW: usize = 128;
        let mut inner = self.0.borrow_mut();
        let mut base = 0;
        let mut overlap = 0;
        let mut previous = 0.0;
        let mut position = 0.0_f64;
        let mut multiline = false;
        for (start, grapheme) in text.grapheme_indices(true) {
            let end = start + grapheme.len();
            // Tab stops depend on the line origin; multiline metrics include earlier lines.
            multiline |= grapheme.contains(nsh_core::TextLineBreak::is_mandatory);
            if multiline || grapheme == "\t" {
                let prefix = inner.measure_uncached(font, &text[..end]);
                emit(start..end, prefix - position as f32);
                position = f64::from(prefix);
                base = end;
                overlap = end;
                previous = 0.0;
                continue;
            }
            if overlap == base && start - base >= WINDOW / 2 {
                overlap = start;
            }
            if end - base > WINDOW {
                if end - overlap > WINDOW {
                    overlap = start;
                }
                base = overlap;
                previous = inner.measure_inner(font, &text[base..start]);
            }
            let prefix = inner.measure_inner(font, &text[base..end]);
            let mut width = prefix - previous;
            if start == base && start != 0 && font.letter_spacing.is_finite() {
                width += font.letter_spacing;
            }
            let next = position + f64::from(width);
            emit(start..end, next as f32 - position as f32);
            position = next;
            previous = prefix;
        }
    }

    pub(crate) fn advances(&self, font: Font, text: &str) -> Vec<f32> {
        let mut widths = Vec::with_capacity(text.len());
        self.for_each_advance(font, text, |range, width| {
            widths.push(width);
            widths.extend(text[range].chars().skip(1).map(|_| 0.0));
        });
        widths
    }

    /// Passes the clusters of `text` to `each`, left to right.
    pub fn clusters(&self, font: Font, text: &str, dir: Direction, mut each: impl FnMut(TextCluster)) {
        let mut clusters = Vec::new();
        let mut previous = 0.0;
        self.for_each_advance(font, text, |range, width| {
            let end = previous + width;
            clusters.push((range, previous, end));
            previous = end;
        });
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
        if let Some((face, _)) = chain.resolve_glyph(c) {
            if let Some(commands) = fonts_cpu::outline_em(face.id, c, face.wght) {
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

    pub(crate) fn char_advance(&self, font: Font, c: char) -> f32 {
        self.0.borrow_mut().char_advance(font, c)
    }

    pub(crate) fn text_arc(&self, text: &str) -> Arc<str> {
        self.0.borrow_mut().text_arc(text)
    }

    pub(crate) fn cpu_chain_for(&self, font: Font) -> CpuChain {
        self.0.borrow_mut().cpu_chain(font)
    }

    pub(crate) fn set_inner(&self, fonts: &FontSet) {
        register_fonts_in(fonts);
        let mut inner = self.0.borrow_mut();
        inner.set = fonts.clone();
        inner.clear_caches();
    }

    pub(crate) fn set_fonts_inner(&self, fonts: &FontSet) {
        register_fonts_in(fonts);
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

#[cfg(test)]
mod tests {
    use super::*;

    // Registering a font invalidates caches in every FontSystem in the process.
    static FONT_REGISTRATION: std::sync::RwLock<()> = std::sync::RwLock::new(());

    fn spec_names(specs: &[FontSpec]) -> Vec<String> {
        specs
            .iter()
            .map(|spec| match spec {
                FontSpec::Name(name) => name.clone(),
                FontSpec::Path(path) => path.display().to_string(),
                FontSpec::Bytes(_) => "bytes".to_owned(),
                FontSpec::Generic(generic) => generic.css_name().to_owned(),
            })
            .collect()
    }

    fn names(set: &FontSet, kind: FontKind) -> Vec<String> {
        spec_names(&resolve_kind(set, kind).specs)
    }

    #[test]
    fn default_font_stacks_and_user_fallbacks() {
        let empty = FontSet::default();
        assert_eq!(
            names(&empty, FontKind::Ui),
            ["Inter Variable", "Noto Sans SC"]
        );
        assert_eq!(names(&empty, FontKind::Mono), ["Maple Mono CN"]);

        let mut terminal_set = FontSet::default();
        let terminal = terminal_set.add(FontStack::monospaced(Vec::new()));
        assert_eq!(names(&terminal_set, terminal), ["Maple Mono NF CN"]);

        let mut prose_set = FontSet::default();
        let prose = prose_set.add(FontStack::proportional(Vec::new()));
        assert_eq!(
            names(&prose_set, prose),
            ["Inter Variable", "Noto Sans SC"]
        );

        let mut user_ui = FontSet::default();
        user_ui.ui = vec![
            FontSpec::Name("User Sans".to_owned()),
            FontSpec::Name("Fallback Sans".to_owned()),
        ];
        assert_eq!(
            names(&user_ui, FontKind::Ui),
            [
                "User Sans",
                "Fallback Sans",
                "Inter Variable",
                "Noto Sans SC",
            ]
        );

        let mut user_editor = FontSet::default();
        user_editor.mono = vec![
            FontSpec::Name("Editor Mono".to_owned()),
            FontSpec::Name("Editor Fallback".to_owned()),
        ];
        assert_eq!(
            names(&user_editor, FontKind::Mono),
            ["Editor Mono", "Editor Fallback", "Maple Mono CN"]
        );
        let terminal = user_editor.add(FontStack::monospaced(Vec::new()));
        assert_eq!(
            names(&user_editor, terminal),
            ["Editor Mono", "Editor Fallback", "Maple Mono NF CN"]
        );

        let mut user_terminal = FontSet::default();
        let kind = user_terminal.add(FontStack::monospaced(vec![FontSpec::Name(
            "Terminal Choice".to_owned(),
        )]));
        assert_eq!(
            names(&user_terminal, kind),
            ["Terminal Choice", "Maple Mono CN", "Maple Mono NF CN"]
        );

        let mut explicit_terminal = FontSet::default();
        explicit_terminal.mono = vec![FontSpec::Name("Editor Mono".to_owned())];
        let kind = explicit_terminal.add(FontStack::monospaced(vec![FontSpec::Name(
            "Terminal Choice".to_owned(),
        )]));
        assert_eq!(
            names(&explicit_terminal, kind),
            [
                "Terminal Choice",
                "Editor Mono",
                "Maple Mono CN",
                "Maple Mono NF CN",
            ]
        );

        let mut repeated = FontSet::default();
        repeated.ui = vec![
            FontSpec::Name("Inter Variable".to_owned()),
            FontSpec::Name("Inter Variable".to_owned()),
        ];
        assert_eq!(
            names(&repeated, FontKind::Ui),
            ["Inter Variable", "Inter Variable", "Noto Sans SC"]
        );
    }

    #[test]
    fn preferred_mono_paths_only_strip_the_exact_upstream_suffix() {
        let preferred = preferred_mono_paths(Some(std::path::Path::new("/Users/test")));
        assert_eq!(
            spec_names(&preferred),
            [
                "/Users/test/Library/Fonts/JetBrainsMono-Regular.ttf",
                "/Users/test/Library/Fonts/JetBrainsMono[wght].ttf",
                "/Library/Fonts/JetBrainsMono-Regular.ttf",
                "/Library/Fonts/JetBrainsMono[wght].ttf",
            ]
        );

        let mut set = FontSet::default();
        set.mono = vec![FontSpec::Name("Editor Choice".to_owned())];
        set.mono.extend(preferred.clone());
        let (user, stripped) = split_mono(&set, &preferred);
        assert_eq!(spec_names(&user), ["Editor Choice"]);
        assert_eq!(stripped, preferred);
        let terminal = FontStack::monospaced(Vec::new());
        assert_eq!(
            spec_names(&custom_specs_with(&set, &terminal, &preferred)),
            ["Editor Choice", "Maple Mono NF CN"]
        );
        assert_eq!(
            spec_names(&editor_specs_with(&set, &preferred)),
            [
                "Editor Choice",
                "Maple Mono CN",
                "/Users/test/Library/Fonts/JetBrainsMono-Regular.ttf",
                "/Users/test/Library/Fonts/JetBrainsMono[wght].ttf",
                "/Library/Fonts/JetBrainsMono-Regular.ttf",
                "/Library/Fonts/JetBrainsMono[wght].ttf",
            ]
        );

        let path = FontSpec::Path(PathBuf::from(
            "/Library/Fonts/JetBrainsMono-Regular.ttf",
        ));
        let mut user = FontSet::default();
        user.mono = vec![path.clone()];
        let (kept, stripped) = split_mono(&user, &preferred);
        assert_eq!(kept, [path.clone()]);
        assert!(stripped.is_empty());
        assert_eq!(
            names(&user, FontKind::Mono),
            [
                "/Library/Fonts/JetBrainsMono-Regular.ttf",
                "Maple Mono CN",
            ]
        );
        let terminal = user.add(FontStack::monospaced(Vec::new()));
        assert_eq!(
            names(&user, terminal),
            [
                "/Library/Fonts/JetBrainsMono-Regular.ttf",
                "Maple Mono NF CN",
            ]
        );

        #[cfg(not(target_os = "macos"))]
        assert!(upstream_preferred_mono().is_empty());

        let user_pair = preferred_mono_paths(None);
        assert_eq!(
            spec_names(&user_pair),
            [
                "/Library/Fonts/JetBrainsMono-Regular.ttf",
                "/Library/Fonts/JetBrainsMono[wght].ttf",
            ]
        );
        let mut duplicate = FontSet::default();
        duplicate.mono = user_pair.clone();
        duplicate.mono.extend(user_pair.clone());
        let (kept, stripped) = split_mono(&duplicate, &user_pair);
        assert_eq!(kept, user_pair);
        assert_eq!(stripped.len(), 2);
    }

    #[test]
    fn css_font_names_the_resolved_stack() {
        let system = FontSystem::new(&FontSet::default()).unwrap();
        assert_eq!(
            system.css_font(Font::ui(13.0), 1.0).as_ref(),
            "400 13px \"Inter Variable\", \"Noto Sans SC\", system-ui"
        );
        assert_eq!(
            system.css_font(Font::ui(13.0).bold(), 1.0).as_ref(),
            "700 13px \"Inter Variable\", \"Noto Sans SC\", system-ui"
        );
        assert_eq!(
            system.css_font(Font::mono(12.0), 1.0).as_ref(),
            "400 12px \"Maple Mono CN\", monospace"
        );

        let mut terminal_set = FontSet::default();
        let terminal = terminal_set.add(FontStack::monospaced(Vec::new()));
        let terminal_system = FontSystem::new(&terminal_set).unwrap();
        assert_eq!(
            terminal_system
                .css_font(Font::new(terminal, 12.0), 1.0)
                .as_ref(),
            "400 12px \"Maple Mono NF CN\", monospace"
        );

        let mut user = FontSet::default();
        user.ui = vec![
            FontSpec::Name("User Sans".to_owned()),
            FontSpec::Name("Noto Sans SC".to_owned()),
        ];
        let user_system = FontSystem::new(&user).unwrap();
        assert_eq!(
            user_system.css_font(Font::ui(13.0), 1.0).as_ref(),
            "400 13px \"User Sans\", \"Noto Sans SC\", \"Inter Variable\", system-ui"
        );
    }

    #[test]
    fn missing_font_paths_are_skipped_not_blocking_nsh() {
        let path = PathBuf::from("/nonexistent/winc-missing-font.ttf");
        assert!(!path.exists());
        assert!(fonts_cpu::spec_is_nsh_visible(&FontSpec::Path(path)));
    }

    #[test]
    fn specified_static_font_path_keeps_its_face_weight_in_css() {
        let _registration = FONT_REGISTRATION.write().unwrap();
        let candidates = [
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/dejavu/DejaVuSans-Bold.ttf",
        ];
        let Some(path) = candidates.iter().map(PathBuf::from).find(|path| path.is_file())
        else {
            eprintln!("skipping static font path weight assertion: DejaVuSans-Bold.ttf is absent");
            return;
        };
        let mut set = FontSet::default();
        set.ui = vec![FontSpec::Path(path)];
        let system = FontSystem::new(&set).unwrap();
        let css = system.css_font(Font::ui(16.0), 1.0);
        assert!(css.starts_with("700 16px \"DejaVu Sans\""), "{css}");
    }

    #[test]
    fn font_path_css_uses_the_font_family() {
        let _registration = FONT_REGISTRATION.write().unwrap();
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join("assets")
            .join("fonts");
        let mut set = FontSet::default();
        set.mono = vec![FontSpec::Path(dir.join("MapleMono-CN-Regular.ttf"))];
        set.ui = vec![FontSpec::Path(dir.join("Inter.ttf"))];
        let system = FontSystem::new(&set).unwrap();
        assert!(system.css_font(Font::mono(13.0).bold(), 1.0).starts_with("700 13px \"Maple Mono CN\""));
        assert!(
            system
                .css_font(Font::ui(13.0), 1.0)
                .starts_with("400 13px \"Inter Variable\""),
            "{}",
            system.css_font(Font::ui(13.0), 1.0)
        );
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn multiline_prefixes_keep_the_widest_line_until_the_next_line_overtakes_it() {
        let _stable_fonts = FONT_REGISTRATION.read().unwrap();
        let system = FontSystem::new(&FontSet::default()).unwrap();
        let font = Font::ui(14.0).letter_spacing(0.25);
        let text = format!("WWWW\r\na b\u{2028}{}\u{2029}a\tZ", "a".repeat(160));
        let advances = system.advances(font, &text);
        let mut x = 0.0;
        let mut iter = advances.into_iter();
        for (start, cluster) in text.grapheme_indices(true) {
            x += iter.by_ref().take(cluster.chars().count()).sum::<f32>();
            let expected = system.measure(font, &text[..start + cluster.len()]);
            assert!((x - expected).abs() < 0.01, "byte {start}: {x} vs {expected}");
        }
    }

    #[test]
    fn long_advances_track_line_width_and_tab_stops() {
        let _stable_fonts = FONT_REGISTRATION.read().unwrap();
        let system = FontSystem::new(&FontSet::default()).unwrap();
        let font = Font::ui(14.0);
        for text in [
            format!("{}\u{2028}{}", "W".repeat(130), "a".repeat(120)),
            format!("{}\tZ", "W".repeat(130)),
            "a".repeat(30_000),
        ] {
            let advances = system.advances(font, &text);
            let width: f32 = advances.iter().sum();
            let expected = system.measure(font, &text);
            assert!((width - expected).abs() < 0.1, "{width} vs {expected}");
        }
    }

    #[test]
    fn long_runs_keep_graphemes_spacing_and_visual_order() {
        let _stable_fonts = FONT_REGISTRATION.read().unwrap();
        let system = FontSystem::new(&FontSet::default()).unwrap();
        let font = Font::ui(16.0).letter_spacing(1.25);
        let text = format!("{}AVe\u{301}中a{}Z", "x".repeat(127), "\u{301}".repeat(90));
        let advances = system.advances(font, &text);
        assert_eq!(advances.len(), text.chars().count());
        let mut ranges = Vec::new();
        let mut offset = 0;
        for (start, cluster) in text.grapheme_indices(true) {
            let end = start + cluster.len();
            let expected =
                system.measure(font, &text[..end]) - system.measure(font, &text[..start]);
            assert!((advances[offset] - expected).abs() < 0.01, "byte {start}");
            let next = offset + cluster.chars().count();
            assert!(advances[offset + 1..next].iter().all(|&w| w == 0.0));
            offset = next;
            ranges.push(start..end);
        }
        let mut x = 0.0;
        system.clusters(font, &text, Direction::Rtl, |cluster| {
            assert_eq!(Some(cluster.range), ranges.pop());
            assert!(cluster.rtl && (cluster.x - x).abs() < 0.01);
            x += cluster.width;
        });
        assert!(ranges.is_empty());
        assert!((x - system.measure(font, &text)).abs() < 0.01);
    }

    #[test]
    fn measure_cache_reuses_entries_for_mixed_text() {
        let _stable_fonts = FONT_REGISTRATION.read().unwrap();
        let system = FontSystem::new(&FontSet::default()).unwrap();
        let font = Font::ui(16.0);
        let samples = ["Hello", "中文", "Hello 中文", "0xFF"];
        for sample in samples {
            let first = system.measure(font, sample);
            let second = system.measure(font, sample);
            assert_eq!(first.to_bits(), second.to_bits(), "{sample}");
        }
        assert_eq!(system.0.borrow().measure_cache_len, samples.len());
        let before_mono = system.measure(Font::mono(12.0), "Hello");
        assert_eq!(system.0.borrow().measure_cache_len, samples.len() + 1);
        assert_eq!(
            before_mono.to_bits(),
            system.measure(Font::mono(12.0), "Hello").to_bits()
        );
    }

    #[test]
    fn measure_cache_enforces_strict_limit_at_boundary_hit_and_next_miss() {
        let _stable_fonts = FONT_REGISTRATION.read().unwrap();
        let system = FontSystem::new(&FontSet::default()).unwrap();
        let font = Font::ui(16.0);
        let key = font_key(font);
        {
            let mut inner = system.0.borrow_mut();
            let entries = inner.measure_cache.entry(key).or_default();
            entries.reserve(MEASURE_CACHE_LIMIT);
            entries.insert("cached".to_owned(), 123.5);
            for i in 0..MEASURE_CACHE_LIMIT - 2 {
                entries.insert(format!("k{i}"), i as f32);
            }
            inner.measure_cache_len = MEASURE_CACHE_LIMIT - 1;
        }

        let _ = system.measure(font, "fills to limit");
        {
            let inner = system.0.borrow();
            assert_eq!(inner.measure_cache_len, MEASURE_CACHE_LIMIT);
            assert_eq!(
                inner.measure_cache.get(&key).map(HashMap::len),
                Some(MEASURE_CACHE_LIMIT)
            );
        }

        assert_eq!(system.measure(font, "cached"), 123.5);
        {
            let inner = system.0.borrow();
            assert_eq!(inner.measure_cache_len, MEASURE_CACHE_LIMIT);
            assert_eq!(
                inner.measure_cache.get(&key).map(HashMap::len),
                Some(MEASURE_CACHE_LIMIT)
            );
        }

        let _ = system.measure(font, "next miss");
        {
            let inner = system.0.borrow();
            assert_eq!(inner.measure_cache_len, 1);
            let entries = inner.measure_cache.get(&key).unwrap();
            assert_eq!(entries.len(), 1);
            assert!(!entries.contains_key("cached"));
            assert!(inner.measure_cache_len <= MEASURE_CACHE_LIMIT);
        }
    }

    #[test]
    fn font_replacement_clears_measure_and_text_caches() {
        let _stable_fonts = FONT_REGISTRATION.read().unwrap();
        let mut system = FontSystem::new(&FontSet::default()).unwrap();
        let _ = system.measure(Font::ui(16.0), "iiii");
        let arc = system.text_arc("glyph");
        assert!(Arc::ptr_eq(&arc, &system.text_arc("glyph")));
        assert_eq!(system.0.borrow().measure_cache_len, 1);
        assert_eq!(system.0.borrow().text_cache.len(), 1);

        let mut set = FontSet::default();
        set.ui = vec![FontSpec::Name("Maple Mono CN".to_owned())];
        system.replace(&set).unwrap();
        assert_eq!(system.0.borrow().measure_cache_len, 0);
        assert!(system.0.borrow().text_cache.is_empty());

        let after = system.measure(Font::ui(16.0), "iiii");
        let fresh = FontSystem::new(&set).unwrap().measure(Font::ui(16.0), "iiii");
        assert_eq!(after.to_bits(), fresh.to_bits());
        assert!(!Arc::ptr_eq(&arc, &system.text_arc("glyph")));
    }

    #[test]
    fn text_arc_cache_is_bounded_and_bypasses_long_strings() {
        let _stable_fonts = FONT_REGISTRATION.read().unwrap();
        let system = FontSystem::new(&FontSet::default()).unwrap();
        let first = system.text_arc("中a");
        let second = system.text_arc("中a");
        assert!(Arc::ptr_eq(&first, &second));

        let long = "x".repeat(TEXT_ARC_MAX_BYTES + 1);
        let long_first = system.text_arc(&long);
        let long_second = system.text_arc(&long);
        assert!(!Arc::ptr_eq(&long_first, &long_second));

        for i in 0..=TEXT_ARC_CACHE_LIMIT {
            let _ = system.text_arc(&format!("t{i}"));
        }
        assert!(system.0.borrow().text_cache.len() <= TEXT_ARC_CACHE_LIMIT);
        assert!(Arc::ptr_eq(&system.text_arc("中a"), &system.text_arc("中a")));
    }
}

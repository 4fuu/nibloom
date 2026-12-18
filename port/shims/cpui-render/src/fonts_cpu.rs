//! CPU font fallback for offscreen rendering and for code running outside
//! NSH's engine thread.
//!
//! Text on screen is measured and drawn by NSH (`nsh_core::element`). A
//! synchronous `Snapshot` cannot wait for NSH's asynchronous `Painter::render`,
//! and Winc's own unit tests call text measurement without an engine, so the
//! offscreen path rasterizes through `fontdb` and `skrifa` into `tiny-skia`.
//! The fonts are the system's fonts, resolved by family, weight and style.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use fontdb::{Database, Family, ID, Query, Source, Stretch, Style, Weight};
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::raw::types::NameId;
use skrifa::{FontRef, MetadataProvider};

use crate::{FontError, FontFamily, FontSpec, GenericFamily};

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

static DB: LazyLock<Mutex<Database>> = LazyLock::new(|| {
    let mut db = Database::new();
    db.load_system_fonts();
    Mutex::new(db)
});

/// Font families matching the GNU/Linux fontconfig defaults cpui asks for, in
/// order, so generic families resolve like cpui's fontconfig queries.
fn generic_candidates(generic: GenericFamily) -> &'static [&'static str] {
    match generic {
        GenericFamily::Serif => &[
            "DejaVu Serif",
            "Noto Serif",
            "Noto Serif CJK SC",
            "FreeSerif",
        ],
        GenericFamily::SansSerif | GenericFamily::SystemUi => &[
            "DejaVu Sans",
            "Noto Sans",
            "Noto Sans CJK SC",
            "FreeSans",
        ],
        GenericFamily::Monospace => &[
            "DejaVu Sans Mono",
            "Noto Sans Mono",
            "Noto Sans Mono CJK SC",
            "FreeMono",
        ],
        GenericFamily::Cursive | GenericFamily::Fantasy => &["DejaVu Sans", "FreeSans"],
    }
}

static LOADED_PATHS: LazyLock<Mutex<HashMap<PathBuf, Vec<ID>>>> = LazyLock::new(Default::default);
static LOADED_BYTES: LazyLock<Mutex<HashMap<(usize, usize), Vec<ID>>>> = LazyLock::new(Default::default);
static EM_CACHE: LazyLock<Mutex<HashMap<ID, Option<EmMetrics>>>> = LazyLock::new(Default::default);
static ADVANCE_CACHE: LazyLock<Mutex<HashMap<(ID, char), Option<f32>>>> = LazyLock::new(Default::default);
static OUTLINE_CACHE: LazyLock<Mutex<HashMap<(ID, char), Option<Arc<[zeno::Command]>>>>>
    = LazyLock::new(Default::default);
static CHAR_FACE_CACHE: LazyLock<Mutex<HashMap<char, Option<(ID, u16)>>>> = LazyLock::new(Default::default);
static INSTALLED_CACHE: LazyLock<Mutex<Option<&'static [FontFamily]>>> = LazyLock::new(Default::default);

/// Metrics of a face in em units, y-down (descent positive).
#[derive(Debug, Clone, Copy)]
pub(crate) struct EmMetrics {
    pub ascent: f32,
    pub descent: f32,
    pub x_height: Option<f32>,
    pub cap_height: Option<f32>,
}

/// The CPU faces for one font: ordered candidates, the requested style, and
/// the synthetic weight/italic adjustments cpui applies when the font lacks a
/// face.
#[derive(Debug, Clone)]
pub(crate) struct CpuChain {
    pub ids: Vec<ID>,
    pub weight: u16,
    pub italic: bool,
    /// Stroke widening as a share of the em (cpui's `Face::embolden`).
    pub embolden_em: f32,
    /// Extra advance added to non-whitespace glyphs as a share of the em when
    /// the weight could not be reached by a sibling face.
    pub advance_extra_em: f32,
    /// Whether italic text slants the upright face.
    pub synthetic_italic: bool,
}

fn style_of(italic: bool) -> Style {
    if italic {
        Style::Italic
    } else {
        Style::Normal
    }
}

fn weight_of(weight: u16) -> Weight {
    Weight(weight.clamp(100, 900))
}

fn query_families(db: &Database, families: &[Family<'_>], weight: u16, italic: bool) -> Option<ID> {
    db.query(&Query {
        families,
        weight: weight_of(weight),
        stretch: Stretch::Normal,
        style: style_of(italic),
    })
}

fn query_family(db: &Database, family: Family<'_>, weight: u16, italic: bool) -> Option<ID> {
    query_families(db, &[family], weight, italic)
}

fn query_generic(db: &Database, generic: GenericFamily, weight: u16, italic: bool) -> Option<ID> {
    let names: Vec<Family<'_>> = generic_candidates(generic)
        .iter()
        .map(|name| Family::Name(name))
        .collect();
    query_families(db, &names, weight, italic)
}

/// Picks the face nearest `weight`/`italic` among loaded faces whose source file is `path`.
fn best_of(db: &Database, ids: &[ID], weight: u16, italic: bool) -> Option<ID> {
    let want_italic = italic;
    let want_weight = i32::from(weight.clamp(100, 900));
    ids.iter()
        .filter_map(|&id| db.face(id).map(|info| (id, info)))
        .min_by_key(|(_, info)| {
            let info_italic = info.style != Style::Normal;
            let weight = i32::from(info.weight.0);
            (
                (info_italic != want_italic) as u8,
                (weight - want_weight).unsigned_abs(),
                (info.style != style_of(italic)) as u8,
            )
        })
        .map(|(id, _)| id)
}

fn load_path_ids(db: &mut Database, path: &PathBuf) -> Vec<ID> {
    if !path.is_file() {
        return Vec::new();
    }
    if let Some(ids) = lock(&LOADED_PATHS).get(path) {
        return ids.clone();
    }
    let before: HashSet<ID> = db.faces().map(|f| f.id).collect();
    if db.load_font_file(path).is_err() {
        lock(&LOADED_PATHS).insert(path.clone(), Vec::new());
        return Vec::new();
    }
    let ids: Vec<ID> = db
        .faces()
        .filter(|f| !before.contains(&f.id))
        .map(|f| f.id)
        .collect();
    lock(&LOADED_PATHS).insert(path.clone(), ids.clone());
    ids
}

fn load_bytes_ids(db: &mut Database, bytes: &'static [u8]) -> Vec<ID> {
    let key = (bytes.as_ptr() as usize, bytes.len());
    if let Some(ids) = lock(&LOADED_BYTES).get(&key) {
        return ids.clone();
    }
    let before: HashSet<ID> = db.faces().map(|f| f.id).collect();
    db.load_font_data(bytes.to_vec());
    let ids: Vec<ID> = db
        .faces()
        .filter(|f| !before.contains(&f.id))
        .map(|f| f.id)
        .collect();
    lock(&LOADED_BYTES).insert(key, ids.clone());
    ids
}

/// cpui's bold ratio: widening of a full 300 weight step as a share of the em.
const BOLD_RATIO: f32 = 1.0 / 24.0;

/// cpui rounds weights to the nearest hundred on the regular-relative scale.
fn quantized_weight(weight: u16) -> f32 {
    let weight = u32::from(weight.clamp(100, 900));
    (((weight + 50) / 100) * 100).clamp(100, 900) as f32
}

#[derive(Debug, Clone, Copy)]
struct WeightedFace {
    id: ID,
    embolden_em: f32,
    advance_extra_em: f32,
    synthetic_italic: bool,
}

fn same_family(a: &fontdb::FaceInfo, b: &fontdb::FaceInfo) -> bool {
    let Some((a, _)) = a.families.first() else {
        return false;
    };
    b.families
        .first()
        .is_some_and(|(b, _)| a.eq_ignore_ascii_case(b))
}

/// Picks the face cpui's `Face::open_at` would open from `base`: the sibling
/// weight lying between the base face and the requested weight, without
/// overshooting, else the base face with synthetic widening for what it lacks.
fn select_weight(db: &Database, base: ID, weight: u16, italic: bool, pool: Option<&[ID]>) -> Option<WeightedFace> {
    let base_info = db.face(base)?;
    let own = f32::from(base_info.weight.0);
    let want = quantized_weight(weight);
    let base_italic = base_info.style != Style::Normal;
    let base_stretch = base_info.stretch;
    let mut chosen = base;
    let mut reached = 0.0f32;
    let consider = |info: &fontdb::FaceInfo| -> Option<(ID, f32)> {
        if info.id == base {
            return None;
        }
        if !same_family(base_info, info) || (info.style != Style::Normal) != base_italic {
            return None;
        }
        if info.stretch != base_stretch {
            return None;
        }
        let w = f32::from(info.weight.0);
        let between = if want > own {
            w > own && w <= want
        } else if want < own {
            w < own && w >= want
        } else {
            false
        };
        between.then_some((info.id, w - own))
    };
    let mut best_key = f32::INFINITY;
    let mut best: Option<(ID, f32)> = None;
    let mut inspect = |id: ID| {
        let Some(info) = db.face(id) else { return };
        if let Some((id, delta)) = consider(info) {
            let key = (want - (own + delta)).abs();
            if key < best_key {
                best_key = key;
                best = Some((id, delta));
            }
        }
    };
    match pool {
        Some(ids) => {
            for &id in ids {
                inspect(id);
            }
        }
        None => {
            for info in db.faces() {
                inspect(info.id);
            }
        }
    }
    if let Some((id, delta)) = best {
        chosen = id;
        reached = delta;
    }
    let missing = (want - (own + reached)).max(0.0);
    let embolden_em = missing / 300.0 * BOLD_RATIO;
    let advance_extra_em = if chosen == base && want > own {
        let step = ((want - 400.0) / 100.0).max(0.0);
        step * BOLD_RATIO / 3.0
    } else if chosen == base && want == own {
        0.0
    } else if chosen == base {
        0.0
    } else {
        0.0
    };
    let chosen_italic = db
        .face(chosen)
        .is_some_and(|info| info.style != Style::Normal);
    let synthetic_italic = italic && !chosen_italic;
    Some(WeightedFace {
        id: chosen,
        embolden_em,
        advance_extra_em,
        synthetic_italic,
    })
}

fn base_for_spec(
    db: &mut Database,
    spec: &FontSpec,
    italic: bool,
) -> Option<(ID, Option<Vec<ID>>)> {
    match spec {
        FontSpec::Name(name) => {
            let id = query_families(db, &[Family::Name(name.trim())], 400, italic)?;
            Some((id, None))
        }
        FontSpec::Generic(generic) => {
            let names: Vec<Family<'_>> = generic_candidates(*generic)
                .iter()
                .map(|name| Family::Name(name))
                .collect();
            let id = query_families(db, &names, 400, italic)?;
            Some((id, None))
        }
        FontSpec::Path(path) => {
            let loaded = load_path_ids(db, path);
            let id = best_of(db, &loaded, 400, italic)?;
            Some((id, Some(loaded)))
        }
        FontSpec::Bytes(bytes) => {
            let loaded = load_bytes_ids(db, bytes);
            let id = best_of(db, &loaded, 400, italic)?;
            Some((id, Some(loaded)))
        }
    }
}

fn resolve_face(
    db: &mut Database,
    spec: &FontSpec,
    weight: u16,
    italic: bool,
) -> Option<WeightedFace> {
    let (base, pool) = base_for_spec(db, spec, italic)?;
    select_weight(db, base, weight, italic, pool.as_deref())
}

/// Resolves the families of `specs` (or `default_generic` when empty) to CPU faces.
pub(crate) fn resolve_chain(
    specs: &[FontSpec],
    default_generic: GenericFamily,
    weight: u16,
    italic: bool,
) -> CpuChain {
    let mut ids = Vec::new();
    let mut embolden_em = 0.0f32;
    let mut advance_extra_em = 0.0f32;
    let mut synthetic_italic = italic;
    let mut db = lock(&DB);
    for spec in specs {
        if let Some(found) = resolve_face(&mut db, spec, weight, italic) {
            if ids.is_empty() {
                embolden_em = found.embolden_em;
                advance_extra_em = found.advance_extra_em;
                synthetic_italic = found.synthetic_italic;
            }
            if !ids.contains(&found.id) {
                ids.push(found.id);
            }
        }
    }
    if ids.is_empty() {
        if let Some(found) = resolve_face(&mut db, &FontSpec::Generic(default_generic), weight, italic) {
            embolden_em = found.embolden_em;
            advance_extra_em = found.advance_extra_em;
            synthetic_italic = found.synthetic_italic;
            ids.push(found.id);
        }
    }
    if ids.is_empty() {
        // Any font is better than none, as cpui falls back to platform fonts.
        if let Some(info) = db.faces().next() {
            ids.push(info.id);
            synthetic_italic = italic && info.style == Style::Normal;
        }
    }
    CpuChain {
        ids,
        weight,
        italic,
        embolden_em,
        advance_extra_em,
        synthetic_italic,
    }
}

pub(crate) fn with_face<R>(id: ID, f: impl FnOnce(FontRef<'_>, u32) -> Option<R>) -> Option<R> {
    let db = lock(&DB);
    db.with_face_data(id, |data, index| {
        let font = FontRef::from_index(data, index).ok()?;
        f(font, index)
    })
    .flatten()
}

pub(crate) fn em_metrics(id: ID) -> Option<EmMetrics> {
    if let Some(cached) = lock(&EM_CACHE).get(&id) {
        return *cached;
    }
    let computed = with_face(id, |font, _| {
        let m = font.metrics(Size::unscaled(), LocationRef::default());
        let upem = f32::from(m.units_per_em.max(1));
        (upem > 0.0).then(|| EmMetrics {
            ascent: m.ascent / upem,
            descent: (-m.descent / upem).max(0.0),
            x_height: m.x_height.map(|v| v / upem),
            cap_height: m.cap_height.map(|v| v / upem),
        })
    });
    lock(&EM_CACHE).insert(id, computed);
    computed
}

pub(crate) fn advance_em(id: ID, c: char) -> Option<f32> {
    let key = (id, c);
    if let Some(cached) = lock(&ADVANCE_CACHE).get(&key) {
        return *cached;
    }
    let computed = with_face(id, |font, _| {
        let gid = font.charmap().map(c)?;
        if gid.to_u32() == 0 {
            return None;
        }
        let m = font.metrics(Size::unscaled(), LocationRef::default());
        let upem = f32::from(m.units_per_em.max(1));
        let gm = font.glyph_metrics(Size::unscaled(), LocationRef::default());
        gm.advance_width(gid).map(|a| a / upem)
    });
    lock(&ADVANCE_CACHE).insert(key, computed);
    computed
}

pub(crate) fn glyph_id(id: ID, c: char) -> Option<u16> {
    with_face(id, |font, _| {
        font.charmap()
            .map(c)
            .map(|g| g.to_u32() as u16)
            .filter(|&g| g != 0)
    })
}

/// Returns the outline of `c` in em units, y pointing down, as zeno commands.
pub(crate) fn outline_em(id: ID, c: char) -> Option<Arc<[zeno::Command]>> {
    let key = (id, c);
    if let Some(cached) = lock(&OUTLINE_CACHE).get(&key) {
        return cached.clone();
    }
    let computed = with_face(id, |font, _| {
        let gid = font.charmap().map(c)?;
        if gid.to_u32() == 0 {
            return None;
        }
        let glyph = font.outline_glyphs().get(gid)?;
        let m = font.metrics(Size::unscaled(), LocationRef::default());
        let upem = f32::from(m.units_per_em.max(1));
        let mut pen = ZenoPen {
            commands: Vec::new(),
            upem,
        };
        glyph
            .draw(
                DrawSettings::unhinted(Size::unscaled(), LocationRef::default()),
                &mut pen,
            )
            .ok()?;
        Some(Arc::<[zeno::Command]>::from(pen.commands))
    });
    lock(&OUTLINE_CACHE).insert(key, computed.clone());
    computed
}

struct ZenoPen {
    commands: Vec<zeno::Command>,
    upem: f32,
}

impl ZenoPen {
    fn point(x: f32, y: f32, upem: f32) -> zeno::Point {
        zeno::Point::new(x / upem, -y / upem)
    }
}

impl OutlinePen for ZenoPen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.commands
            .push(zeno::Command::MoveTo(Self::point(x, y, self.upem)));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.commands
            .push(zeno::Command::LineTo(Self::point(x, y, self.upem)));
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.commands.push(zeno::Command::QuadTo(
            Self::point(cx0, cy0, self.upem),
            Self::point(x, y, self.upem),
        ));
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.commands.push(zeno::Command::CurveTo(
            Self::point(cx0, cy0, self.upem),
            Self::point(cx1, cy1, self.upem),
            Self::point(x, y, self.upem),
        ));
    }

    fn close(&mut self) {
        self.commands.push(zeno::Command::Close);
    }
}

impl CpuChain {
    /// Resolves `c` to the first candidate face that has a glyph for it, with a
    /// system-wide fallback scan for characters none of the listed faces carry.
    pub(crate) fn resolve_char(&self, c: char) -> Option<(ID, u16)> {
        for &id in &self.ids {
            if let Some(gid) = glyph_id(id, c) {
                return Some((id, gid));
            }
        }
        if let Some(cached) = lock(&CHAR_FACE_CACHE).get(&c) {
            return *cached;
        }
        let db = lock(&DB);
        let found = db.faces().find_map(|info| {
            db.with_face_data(info.id, |data, index| {
                let font = FontRef::from_index(data, index).ok()?;
                let gid = font.charmap().map(c)?;
                (gid.to_u32() != 0).then_some((info.id, gid.to_u32() as u16))
            })
            .flatten()
        });
        drop(db);
        lock(&CHAR_FACE_CACHE).insert(c, found);
        found
    }

    /// The advance of `c` in em units from the face used for it, including
    /// cpui's synthetic weight widening for non-whitespace characters.
    pub(crate) fn advance_em(&self, c: char) -> Option<f32> {
        let (id, _) = self.resolve_char(c)?;
        let mut advance = advance_em(id, c)?;
        if !c.is_whitespace() {
            advance += self.advance_extra_em;
        }
        Some(advance)
    }
}

pub(crate) fn check_spec(spec: &FontSpec) -> Result<(), FontError> {
    match spec {
        FontSpec::Path(path) => {
            if !path.is_file() {
                return Err(FontError::NotFound);
            }
            let mut db = lock(&DB);
            if let Some(ids) = lock(&LOADED_PATHS).get(path) {
                return if ids.is_empty() {
                    Err(FontError::Unsupported)
                } else {
                    Ok(())
                };
            }
            let before: HashSet<ID> = db.faces().map(|f| f.id).collect();
            if db.load_font_file(path).is_err() {
                return Err(FontError::Unsupported);
            }
            let ids: Vec<ID> = db
                .faces()
                .filter(|f| !before.contains(&f.id))
                .map(|f| f.id)
                .collect();
            lock(&LOADED_PATHS).insert(path.clone(), ids);
            Ok(())
        }
        FontSpec::Bytes(bytes) => {
            let ids = load_bytes_ids(&mut lock(&DB), bytes);
            if ids.is_empty() {
                Err(FontError::Unsupported)
            } else {
                Ok(())
            }
        }
        FontSpec::Name(name) => {
            let db = lock(&DB);
            if query_family(&db, Family::Name(name.trim()), 400, false).is_some() {
                Ok(())
            } else {
                Err(FontError::NotFound)
            }
        }
        FontSpec::Generic(generic) => {
            let db = lock(&DB);
            if query_generic(&db, *generic, 400, false).is_some() {
                Ok(())
            } else {
                Err(FontError::NotFound)
            }
        }
    }
}

pub(crate) fn installed() -> &'static [FontFamily] {
    if let Some(cached) = *lock(&INSTALLED_CACHE) {
        return cached;
    }
    refresh_installed()
}

pub(crate) fn refresh_installed() -> &'static [FontFamily] {
    let families = read_installed();
    let leaked: &'static [FontFamily] = Box::leak(families.into_boxed_slice());
    *lock(&INSTALLED_CACHE) = Some(leaked);
    leaked
}

fn read_installed() -> Vec<FontFamily> {
    let db = lock(&DB);
    let mut map: HashMap<String, FontFamily> = HashMap::new();
    for info in db.faces() {
        let Some((name, _lang)) = info.families.first() else {
            continue;
        };
        let name = name.trim().to_owned();
        if name.is_empty() || name.starts_with('.') {
            continue;
        }
        let key = crate::text::normalize_name(&name);
        let entry = map.entry(key).or_insert_with(|| FontFamily {
            name: name.clone(),
            aliases: Vec::new(),
            monospaced: info.monospaced,
        });
        entry.monospaced |= info.monospaced;
        for (family, _) in &info.families {
            if family != &name && !entry.aliases.contains(family) {
                entry.aliases.push(family.clone());
            }
        }
        if !info.post_script_name.is_empty() && !entry.aliases.contains(&info.post_script_name) {
            entry.aliases.push(info.post_script_name.clone());
        }
    }
    let mut list: Vec<FontFamily> = map.into_values().collect();
    list.sort_by_cached_key(|f| (f.name.to_lowercase(), f.name.clone()));
    list
}

/// Family aliases of a face, used by `installed_fonts` tests and introspection.
pub(crate) fn face_family_names(id: ID) -> Vec<String> {
    lock(&DB)
        .face(id)
        .map(|info| info.families.iter().map(|(n, _)| n.clone()).collect())
        .unwrap_or_default()
}

/// The PostScript name of a loaded face, helpful for diagnostics.
pub(crate) fn face_postscript(id: ID) -> Option<String> {
    let db = lock(&DB);
    db.with_face_data(id, |data, index| {
        let font = FontRef::from_index(data, index).ok()?;
        font.localized_strings(NameId::POSTSCRIPT_NAME)
            .next()
            .map(|s| s.to_string())
    })
    .flatten()
}

/// The source path of a loaded face, if it came from a file.
pub(crate) fn face_path(id: ID) -> Option<PathBuf> {
    match lock(&DB).face_source(id)?.0 {
        Source::File(path) | Source::SharedFile(path, _) => Some(path),
        Source::Binary(_) => None,
    }
}

/// The primary family name of a spec that names a font file or bytes, so the
/// NSH font CSS can refer to it by family.
pub(crate) fn family_name_of_spec(spec: &FontSpec) -> Option<String> {
    let chain = resolve_chain(std::slice::from_ref(spec), GenericFamily::SansSerif, 400, false);
    let id = *chain.ids.first()?;
    let db = lock(&DB);
    let info = db.face(id)?;
    info.families.first().map(|(name, _)| name.clone())
}

use std::path::PathBuf;

use cpui_render::{
    Color, Font, FontFeature, FontPreload, FontSet, FontSpec, FontStack, FontSystem, FontWeight,
    FontWeights, Renderer, installed_fonts,
};

fn assets_fonts() -> Option<PathBuf> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()?
        .parent()?
        .join("assets")
        .join("fonts");
    let files = [
        "Inter.ttf",
        "NotoSansSC.ttf",
        "MapleMono-CN-Regular.ttf",
        "MapleMono-NF-CN-Regular.ttf",
    ];
    files.iter().all(|file| dir.join(file).is_file()).then_some(dir)
}

fn render_ink(set: &FontSet, font: Font, text: &str) -> (Vec<u32>, usize) {
    let mut renderer =
        Renderer::offscreen_with(320.0, 120.0, 1.0, Color::hex(0xffffff), set).unwrap();
    renderer.draw(|frame| {
        let bounds = frame.bounds();
        frame.text(font, (12.0, 88.0), text, Color::hex(0x000000), bounds);
    });
    let snapshot = renderer.snapshot().unwrap();
    let ink = snapshot
        .pixels
        .iter()
        .filter(|&&pixel| pixel != 0xffff_ffff)
        .count();
    (snapshot.pixels.clone(), ink)
}

fn ui_set(specs: Vec<FontSpec>) -> FontSet {
    let mut set = FontSet::default();
    set.ui = specs;
    set
}

fn mono_set(specs: Vec<FontSpec>) -> FontSet {
    let mut set = FontSet::default();
    set.mono = specs;
    set
}

#[test]
fn bundled_fonts_are_listed_and_pass_check() {
    let families = installed_fonts();
    for name in [
        "Inter Variable",
        "Noto Sans SC",
        "Maple Mono CN",
        "Maple Mono NF CN",
    ] {
        let family = families
            .iter()
            .find(|family| family.name == name)
            .unwrap_or_else(|| panic!("missing {name} in installed fonts"));
        assert_eq!(FontSpec::Name(name.to_owned()).check(), Ok(()), "{name}");
        let expected_mono = name.starts_with("Maple Mono");
        assert_eq!(family.monospaced, expected_mono, "{name}");
    }
    if let Some(dir) = assets_fonts() {
        for file in [
            "Inter.ttf",
            "NotoSansSC.ttf",
            "MapleMono-CN-Regular.ttf",
            "MapleMono-NF-CN-Regular.ttf",
        ] {
            assert_eq!(
                FontSpec::Path(dir.join(file)).check(),
                Ok(()),
                "{file} path check"
            );
        }
    }
}

#[test]
fn variable_noto_renders_at_regular_weight_400() {
    let set = ui_set(vec![FontSpec::Name("Noto Sans SC".to_owned())]);
    let (_, regular) = render_ink(&set, Font::ui(64.0), "永");
    let (_, thin) = render_ink(
        &set,
        Font::ui(64.0).weight(FontWeight(100)),
        "永",
    );
    assert!(thin > 0, "thin instance should draw");
    assert!(
        regular > thin + thin / 4,
        "regular weight 400 should be much heavier than default thin 100: {regular} vs {thin}"
    );
}

#[test]
fn default_font_stacks_match_the_bundled_fonts() {
    let default = FontSystem::new(&FontSet::default()).unwrap();
    let explicit_ui = FontSystem::new(&ui_set(vec![
        FontSpec::Name("Inter Variable".to_owned()),
        FontSpec::Name("Noto Sans SC".to_owned()),
    ]))
    .unwrap();
    assert_eq!(
        default.measure(Font::ui(16.0), "Hello 中文").to_bits(),
        explicit_ui.measure(Font::ui(16.0), "Hello 中文").to_bits()
    );

    let explicit_mono = FontSystem::new(&mono_set(vec![FontSpec::Name(
        "Maple Mono CN".to_owned(),
    )]))
    .unwrap();
    assert_eq!(
        default.measure(Font::mono(13.0), "Hello 中文").to_bits(),
        explicit_mono.measure(Font::mono(13.0), "Hello 中文").to_bits()
    );

    let mut terminal = FontSet::default();
    let terminal_kind = terminal.add(FontStack::monospaced(Vec::new()));
    let terminal_fonts = FontSystem::new(&terminal).unwrap();
    let (default_terminal_pixels, default_terminal_ink) =
        render_ink(&terminal, Font::new(terminal_kind, 32.0), "\u{f120}");
    assert!(default_terminal_ink > 0, "terminal default should draw Nerd glyphs");

    let nf_ui = ui_set(vec![FontSpec::Name("Maple Mono NF CN".to_owned())]);
    let (nf_ui_pixels, _) = render_ink(&nf_ui, Font::ui(32.0), "\u{f120}");
    assert_eq!(default_terminal_pixels, nf_ui_pixels);
    assert_eq!(
        terminal_fonts
            .measure(Font::new(terminal_kind, 13.0), "Hello 中文")
            .to_bits(),
        FontSystem::new(&nf_ui)
            .unwrap()
            .measure(Font::ui(13.0), "Hello 中文")
            .to_bits()
    );
}

#[test]
fn terminal_follows_editor_then_uses_nf_fallback() {
    let mut set = FontSet::default();
    set.mono = vec![FontSpec::Name("Maple Mono CN".to_owned())];
    let terminal_kind = set.add(FontStack::monospaced(Vec::new()));
    let (_, nerd_ink) = render_ink(&set, Font::new(terminal_kind, 32.0), "\u{f120}");
    assert!(nerd_ink > 0, "follow-editor terminal should fall back to NF CN");

    let mut editor = FontSet::default();
    editor.mono = vec![FontSpec::Name("Maple Mono CN".to_owned())];
    let editor_system = FontSystem::new(&editor).unwrap();
    let terminal_system = FontSystem::new(&set).unwrap();
    assert_eq!(
        editor_system
            .measure(Font::mono(13.0), "Hello 中文")
            .to_bits(),
        terminal_system
            .measure(Font::new(terminal_kind, 13.0), "Hello 中文")
            .to_bits()
    );
}

#[test]
fn user_fonts_and_fallbacks_keep_priority() {
    let user = FontSystem::new(&ui_set(vec![
        FontSpec::Name("Maple Mono CN".to_owned()),
        FontSpec::Name("Noto Sans SC".to_owned()),
    ]))
    .unwrap();
    let explicit =
        FontSystem::new(&ui_set(vec![FontSpec::Name("Maple Mono CN".to_owned())])).unwrap();
    assert_eq!(
        user.measure(Font::ui(16.0), "Hello").to_bits(),
        explicit.measure(Font::ui(16.0), "Hello").to_bits()
    );
    let default = FontSystem::new(&FontSet::default()).unwrap();
    assert_ne!(
        user.measure(Font::ui(16.0), "Hello").to_bits(),
        default.measure(Font::ui(16.0), "Hello").to_bits()
    );

    if let Some(dir) = assets_fonts() {
        let inter_path = FontSpec::Path(dir.join("Inter.ttf"));
        assert_eq!(inter_path.check(), Ok(()));
        let path_system = FontSystem::new(&ui_set(vec![inter_path])).unwrap();
        let name_system = FontSystem::new(&ui_set(vec![FontSpec::Name(
            "Inter Variable".to_owned(),
        )]))
        .unwrap();
        assert_eq!(
            path_system.measure(Font::ui(16.0), "Hello").to_bits(),
            name_system.measure(Font::ui(16.0), "Hello").to_bits()
        );
    }
}

#[test]
fn explicit_terminal_and_ui_fallbacks_use_builtins() {
    let mut set = FontSet::default();
    let terminal = set.add(FontStack::monospaced(vec![FontSpec::Name(
        "DejaVu Sans".to_owned(),
    )]));
    let (_, nerd_ink) = render_ink(&set, Font::new(terminal, 32.0), "\u{f120}");
    assert!(
        nerd_ink > 0,
        "an explicit terminal font should fall back to NF CN symbols"
    );

    let (_, cjk_ink) = render_ink(
        &ui_set(vec![FontSpec::Name("DejaVu Sans".to_owned())]),
        Font::ui(32.0),
        "中文",
    );
    assert!(
        cjk_ink > 0,
        "a user UI font should fall back to embedded Noto Sans SC"
    );
}

#[test]
fn preloaded_fonts_match_direct_font_system() {
    let mut set = FontSet::default();
    set.mono = vec![FontSpec::Name("Maple Mono CN".to_owned())];
    set.weights = FontWeights::uniform(FontWeight(500));
    set.features.mono = vec![FontFeature::on(*b"zero")];
    let terminal =
        set.add(FontStack::monospaced(Vec::new()).features([FontFeature::off(*b"calt")]));
    let preload = std::thread::spawn({
        let set = set.clone();
        move || FontPreload::new(&set)
    })
    .join()
    .expect("preload thread panicked")
    .expect("preload failed");
    let from_preload = FontSystem::from_preload(preload);
    let direct = FontSystem::new(&set).unwrap();
    assert_eq!(
        from_preload
            .measure(Font::mono(13.0), "Hello 中文")
            .to_bits(),
        direct.measure(Font::mono(13.0), "Hello 中文").to_bits()
    );
    assert_eq!(
        from_preload
            .measure(Font::new(terminal, 13.0), "Hello")
            .to_bits(),
        direct.measure(Font::new(terminal, 13.0), "Hello").to_bits()
    );
    assert_eq!(
        from_preload.metrics(Font::ui(16.0)).cell.to_bits(),
        direct.metrics(Font::ui(16.0)).cell.to_bits()
    );
}

#[test]
fn font_features_keep_their_tags_and_values() {
    let alternate = FontFeature::new(*b"cv01", 2);
    assert_eq!((alternate.tag, alternate.value), (*b"cv01", 2));
    assert_eq!(FontFeature::on(*b"ss01").value, 1);
    assert_eq!(FontFeature::off(*b"calt").value, 0);
    let mut set = FontSet::default();
    set.features.ui = vec![FontFeature::on(*b"smcp")];
    let stack = FontStack::monospaced(Vec::new()).features([FontFeature::off(*b"liga")]);
    assert_eq!(set.features.ui, [FontFeature::on(*b"smcp")]);
    assert_eq!(stack.features, [FontFeature::off(*b"liga")]);
}

#[test]
fn set_fonts_changes_offscreen_rendering_immediately() {
    let mut renderer =
        Renderer::offscreen_with(320.0, 120.0, 1.0, Color::hex(0xffffff), &FontSet::default())
            .unwrap();
    let draw = |renderer: &mut Renderer| {
        renderer.draw(|frame| {
            let bounds = frame.bounds();
            frame.text(Font::ui(24.0), (12.0, 80.0), "Hello 中文", Color::hex(0x000000), bounds);
        });
        renderer
            .snapshot()
            .unwrap()
            .pixels
            .iter()
            .filter(|&&pixel| pixel != 0xffff_ffff)
            .count()
    };
    let before = draw(&mut renderer);
    renderer
        .set_fonts(&ui_set(vec![FontSpec::Name("Maple Mono NF CN".to_owned())]))
        .unwrap();
    let after = draw(&mut renderer);
    assert!(before > 0 && after > 0);
    assert_ne!(before, after);
}

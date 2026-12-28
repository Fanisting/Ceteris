//! Tests for the Ceteris theme catalog, the Legado live port and user theme files.
//!
//! Parity fixtures come from the TypeScript sources through
//! `gpui/tools/ceteris-themes/generate.mjs`, so a mismatch here means the Rust port drifted
//! from the Electron build.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::css_color::{Color, parse_hex};
use super::*;

fn hex3(value: &str) -> [u8; 3] {
    parse_hex(value).unwrap_or_else(|| panic!("{value} is not hex")).rgb8()
}

#[test]
fn catalog_has_every_electron_theme_in_menu_order() {
    let catalog = catalog();
    // 95 Electron themes less the 14 the GPUI build leaves out (generate.mjs GPUI choices),
    // plus Material Light and Material Dark.
    assert_eq!(catalog.themes.len(), 83);
    assert_eq!(catalog.default_theme, "ceteris-dark");
    assert_eq!(catalog.themes[0].id, "material-light");
    assert_eq!(catalog.themes[2].id, "ceteris-dark");
    let count = |group: &str| catalog.themes.iter().filter(|t| t.group == group).count();
    assert_eq!(
        [count("ceteris"), count("pearl"), count("beamer"), count("legado"), count("pili")],
        [14, 0, 6, 26, 37]
    );
    assert_eq!(catalog.themes.iter().filter(|t| t.live.is_some()).count(), 4);
    let light = catalog.theme("ceteris-light").unwrap();
    let lime = catalog.theme("pili-lime-dark").unwrap();
    assert_eq!(light.name, "Ceteris Light");
    assert_eq!(light.seed, lime.seed, "Ceteris Light has Pili Lime's colours");
    assert_eq!(catalog.theme("legado-md3-sora").unwrap().name_zh.as_deref(), Some("晴空"));
}

#[test]
fn every_builtin_theme_maps_with_exact_colours() {
    for theme in catalog().themes.iter().filter(|t| t.live.is_none()) {
        let definition = builtin_definition(theme).unwrap();
        let ui = theme.ui.as_ref().unwrap();
        let terminal = theme.terminal.as_ref().unwrap();
        assert_eq!(definition.name, theme.name);
        assert_eq!(definition.appearance.is_light(), !theme.dark, "{}", theme.id);
        assert_eq!(definition.ui.background, hex3(&ui["--color-bg-primary"]), "{}", theme.id);
        assert_eq!(definition.ui.shell, hex3(&ui["--color-bg-secondary"]), "{}", theme.id);
        assert_eq!(definition.ui.accent, hex3(&ui["--md-primary"]), "{}", theme.id);
        assert_eq!(definition.terminal.background, hex3(&terminal.background), "{}", theme.id);
        assert_eq!(definition.terminal.foreground, hex3(&terminal.foreground), "{}", theme.id);
        assert_eq!(definition.terminal.cursor, Some(hex3(&terminal.cursor)), "{}", theme.id);
        for (index, ansi) in terminal.ansi.iter().enumerate() {
            assert_eq!(definition.terminal.palette.colors[index], hex3(ansi), "{}", theme.id);
        }
        let grey = definition.terminal.palette.colors[255];
        assert_eq!(grey, if terminal.light_ramp { [100; 3] } else { [238; 3] }, "{}", theme.id);
        definition.validate().unwrap();
    }
}

#[test]
fn default_is_material_light() {
    let definition = resolve(DEFAULT_REFERENCE).unwrap();
    assert_eq!(definition.name, "Material Light");
    assert!(definition.appearance.is_light());
}

#[test]
fn ceteris_dark_matches_the_electron_default() {
    let definition = resolve("ceteris:ceteris-dark").unwrap();
    assert_eq!(definition.name, "Ceteris Dark");
    assert_eq!(definition.terminal.background, [0x0e, 0x15, 0x14]);
    assert_eq!(definition.terminal.foreground, [0xdd, 0xe4, 0xe3]);
    assert_eq!(definition.terminal.selection_background, Some([0x00, 0x4f, 0x4f]));
    assert_eq!(definition.ui.accent, [0x80, 0xd5, 0xd4]);
    assert_eq!(definition.ui.shell, [0x1a, 0x21, 0x21]);
    assert!(!definition.appearance.is_light());
}

#[test]
fn translucent_selection_is_composited_over_the_terminal() {
    let look = super::look::catalog_look(catalog().theme("ceteris-dark").unwrap()).unwrap();
    let mut look = look;
    look.terminal.selection = parse_hex("#ffffff4d").unwrap();
    let definition = look.definition("x").unwrap();
    // 255 * 0x4d / 255 + 0x0e * (1 - 0x4d / 255) = 86.8
    assert_eq!(definition.terminal.selection_background.unwrap()[0], 87);
}

#[test]
fn references_round_trip_and_reject_bad_values() {
    for value in [
        "ceteris:pili-pink-dark",
        "ceteris:legado-md3-seed-dark;seed=e91e63;style=vibrant;contrast=high",
        "custom:my-theme",
    ] {
        assert_eq!(Reference::parse(value).unwrap().format(), value);
    }
    let live = Reference::parse("ceteris:legado-md3-accent").unwrap();
    assert_eq!(
        live.format(),
        "ceteris:legado-md3-accent;seed=3b608f;style=tonalSpot;contrast=standard"
    );
    for bad in [
        "ceteris:nope",
        "ceteris:pearl-lapis;seed=ffffff",
        "ceteris:legado-md3-seed;seed=xyz",
        "ceteris:legado-md3-seed;style=loud",
        "ceteris:legado-md3-seed;contrast",
        "custom:Bad Name",
        "custom:",
        "pebrel:nord",
    ] {
        assert!(Reference::parse(bad).is_err(), "{bad}");
    }
    assert!(is_reference("ceteris:ceteris-light") && is_reference("custom:x"));
    assert!(!is_reference("my-library-theme"));
}

#[test]
fn retired_themes_open_as_ceteris_light_or_dark() {
    for (old, new) in [
        ("ceteris:light-pink", "ceteris:ceteris-light"),
        ("ceteris:tokyo-night-day", "ceteris:ceteris-light"),
        ("ceteris:pearl-lapis", "ceteris:ceteris-light"),
        ("ceteris:pili-lime", "ceteris:ceteris-light"),
        ("ceteris:fairyfloss", "ceteris:ceteris-dark"),
        ("ceteris:ubuntu", "ceteris:ceteris-dark"),
        ("ceteris:windows-terminal", "ceteris:ceteris-dark"),
        ("ceteris:tokyo-night", "ceteris:ceteris-dark"),
    ] {
        assert_eq!(Reference::parse(old).unwrap().format(), new, "{old}");
    }
    for (old, _) in RETIRED {
        assert!(catalog().theme(old).is_none(), "{old} is still listed");
    }
    assert!(catalog().themes.iter().all(|t| !t.id.starts_with("pearl-")));
}

#[test]
fn electron_theme_ids_become_references() {
    assert_eq!(reference_for_electron_theme("meizi", None, None, None).unwrap(), "ceteris:meizi");
    assert_eq!(
        reference_for_electron_theme("legado-md3-seed", Some("#5cb67b"), Some("content"), None)
            .unwrap(),
        "ceteris:legado-md3-seed;seed=5cb67b;style=content;contrast=standard"
    );
    assert_eq!(
        reference_for_electron_theme("custom:paper", None, None, None).unwrap(),
        "custom:paper"
    );
    assert!(reference_for_electron_theme("solarized", None, None, None).is_err());
}

#[test]
fn builtin_entries_cover_the_catalog_in_group_order() {
    let entries = builtin_entries(&LiveParams::default());
    assert_eq!(entries.len(), catalog().themes.len());
    let groups: Vec<Group> = entries.iter().map(|e| e.group).collect();
    let mut sorted = groups.clone();
    sorted.sort_by_key(|g| Group::ALL.iter().position(|x| x == g));
    assert_eq!(groups, sorted, "entries stay grouped in menu order");
    let sora = entries.iter().find(|e| e.reference.format() == "ceteris:legado-md3-sora").unwrap();
    assert_eq!(sora.caption(), "Clear Sky 晴空");
    assert_eq!(sora.full_caption(), "Legado MD3 Clear Sky 晴空");
}

// ── Legado live parity ───────────────────────────────────────────────────

#[derive(Deserialize)]
struct LiveCase {
    seed: String,
    style: String,
    contrast: String,
    dark: bool,
    md3: BTreeMap<String, String>,
    tokens: BTreeMap<String, String>,
    terminal: BTreeMap<String, String>,
}

const TERMINAL_KEYS: [&str; 21] = [
    "background",
    "foreground",
    "cursor",
    "cursorAccent",
    "selectionBackground",
    "black",
    "red",
    "green",
    "yellow",
    "blue",
    "magenta",
    "cyan",
    "white",
    "brightBlack",
    "brightRed",
    "brightGreen",
    "brightYellow",
    "brightBlue",
    "brightMagenta",
    "brightCyan",
    "brightWhite",
];

fn check_look(
    scheme: &legado_live::Md3,
    dark: bool,
    tokens: &BTreeMap<String, String>,
    terminal: &BTreeMap<String, String>,
    what: &str,
) {
    let ours = legado_live::tokens_for(scheme, dark);
    for (key, value) in tokens {
        match ours.colors.get(key.as_str()) {
            Some(color) => assert_eq!(rgb_hex(*color), *value, "{what} {key}"),
            None => assert_eq!(ours.weights.get(key.as_str()), Some(value), "{what} {key}"),
        }
    }
    assert_eq!(ours.colors.len() + ours.weights.len(), tokens.len(), "{what} token count");
    let bg = ours.colors["--color-bg-primary"];
    let muted = ours.colors["--color-text-muted"];
    let palette = legado_live::terminal_for(scheme, bg, muted, dark);
    for (slot, key) in TERMINAL_KEYS.iter().enumerate() {
        assert_eq!(rgb_hex(palette[slot]), terminal[*key], "{what} terminal {key}");
    }
}

fn md3_of(map: &BTreeMap<String, String>) -> legado_live::Md3 {
    let reference =
        legado_live::md3_scheme([0x3b, 0x60, 0x8f], "tonalSpot", "standard", false).unwrap();
    reference.keys().map(|role| (*role, hex3(&map[*role]))).collect()
}

#[test]
fn material_scheme_matches_material_color_utilities() {
    let cases: Vec<LiveCase> =
        serde_json::from_str(include_str!("fixtures/legado_live.json")).unwrap();
    assert_eq!(cases.len(), 162);
    for case in &cases {
        let what = format!("{} {} {} dark={}", case.seed, case.style, case.contrast, case.dark);
        let seed = legado_live::parse_seed(&case.seed).unwrap();
        let ours = legado_live::md3_scheme(seed, &case.style, &case.contrast, case.dark).unwrap();
        for (role, color) in &ours {
            assert_eq!(rgb_hex(*color), case.md3[*role], "{what} {role}");
        }
        check_look(&ours, case.dark, &case.tokens, &case.terminal, &what);
    }
}

#[test]
fn legado_palette_port_reproduces_the_fixed_legado_and_pili_themes() {
    // The catalog keeps each fixed theme's MD3 roles and the tokens the TypeScript derived.
    let mut checked = 0;
    for theme in catalog().themes.iter().filter(|t| t.md3.is_some()) {
        let scheme = md3_of(theme.md3.as_ref().unwrap());
        let look = legado_live::look_from_scheme(&scheme, theme.dark);
        let ui = theme.ui.as_ref().unwrap();
        for key in super::look::REQUIRED_UI {
            assert_eq!(rgb_hex(look.ui[key].rgb8()), ui[key], "{} {key}", theme.id);
        }
        let terminal = theme.terminal.as_ref().unwrap();
        assert_eq!(rgb_hex(look.terminal.background.rgb8()), terminal.background, "{}", theme.id);
        assert_eq!(rgb_hex(look.terminal.selection.rgb8()), terminal.selection, "{}", theme.id);
        for (index, ansi) in terminal.ansi.iter().enumerate() {
            assert_eq!(
                rgb_hex(look.terminal.ansi[index].rgb8()),
                *ansi,
                "{} ansi {index}",
                theme.id
            );
        }
        checked += 1;
    }
    assert_eq!(checked, 22 + 38);
}

#[test]
fn live_themes_resolve_from_seed_and_reject_unknown_styles() {
    let definition =
        resolve("ceteris:legado-md3-seed-dark;seed=e91e63;style=vibrant;contrast=medium").unwrap();
    assert!(!definition.appearance.is_light());
    assert_eq!(definition.name, "Legado MD3 Custom Dark");
    assert!(legado_live::look([0; 3], "loud", "standard", false).is_err());
    assert!(legado_live::md3_scheme([0; 3], "tonalSpot", "extreme", false).is_err());
}

// ── User theme files ─────────────────────────────────────────────────────

#[derive(Deserialize)]
struct CssCase {
    file: String,
    text: String,
    expected: Option<CssExpected>,
}

#[derive(Deserialize)]
struct CssExpected {
    id: String,
    name: String,
    dark: bool,
    terminal: BTreeMap<String, String>,
    warnings: usize,
}

#[test]
fn custom_css_parser_matches_the_typescript_parser() {
    let cases: Vec<CssCase> =
        serde_json::from_str(include_str!("fixtures/custom_css.json")).unwrap();
    for case in cases {
        let parsed = custom_css::parse(&case.file, &case.text);
        let Some(expected) = case.expected else {
            assert!(parsed.is_none(), "{} is not a theme file", case.file);
            continue;
        };
        let theme = parsed.unwrap_or_else(|| panic!("{} should parse", case.file));
        assert_eq!(theme.id, expected.id, "{}", case.file);
        assert_eq!(theme.name, expected.name, "{}", case.file);
        assert_eq!(theme.dark, expected.dark, "{}", case.file);
        assert_eq!(theme.warnings.len(), expected.warnings, "{}: {:?}", case.file, theme.warnings);
        let t = &theme.look.terminal;
        let mut ours: Vec<Color> =
            vec![t.background, t.foreground, t.cursor, t.cursor_text, t.selection];
        ours.extend(t.ansi);
        for (slot, key) in TERMINAL_KEYS.iter().enumerate() {
            let want = parse_hex(&expected.terminal[*key]).unwrap();
            assert_eq!(ours[slot].rgb8(), want.rgb8(), "{} {key}", case.file);
        }
    }
}

#[test]
fn custom_css_interface_falls_back_like_chromium() {
    let theme = custom_css::parse(
        "only-bg.css",
        ":root { color-scheme: light; --color-bg-primary: #fdf6e3; --color-text-primary: #073642; \
         --color-accent-special: #268bd2; }\n.tab { border-radius: 0; }",
    )
    .unwrap();
    let definition = theme.look.definition(&theme.name).unwrap();
    assert!(definition.appearance.is_light());
    assert_eq!(definition.ui.background, [0xfd, 0xf6, 0xe3]);
    // --md-primary is var(--color-accent-special) in material.css.
    assert_eq!(definition.ui.accent, [0x26, 0x8b, 0xd2]);
    // Missing tokens take the Electron :root value (Rose Pine), like the browser does.
    assert_eq!(definition.ui.shell, [0x1f, 0x1d, 0x2e]);
    // --md-outline-variant = color-mix(text 16%, bg) from the file's own colours.
    let ui = definition.ui.line;
    assert_eq!([ui[0], ui[1], ui[2]], [0xd6, 0xd7, 0xc9]);
}

#[test]
fn custom_css_folder_lists_theme_files_and_reports_missing_ids() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("b.css"),
        "/* @name Beta */ :root { --color-bg-primary: #111; }",
    )
    .unwrap();
    std::fs::write(dir.path().join("a.css"), ":root { --color-bg-primary: #eee; }").unwrap();
    std::fs::write(dir.path().join("_template.css"), ":root {}").unwrap();
    std::fs::write(dir.path().join("readme.txt"), "x").unwrap();
    let (themes, errors) = custom_css::list(dir.path());
    assert!(errors.is_empty(), "{errors:?}");
    let names: Vec<&str> = themes.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["Beta", "a"]);
    assert_eq!(custom_css::load(dir.path(), "custom:a").unwrap().name, "a");
    let missing = custom_css::load(dir.path(), "custom:gone").unwrap_err();
    assert!(missing.contains("custom:gone") && missing.contains("Pick the theme again"));
    let (none, errors) = custom_css::list(&dir.path().join("absent"));
    assert!(none.is_empty() && errors.is_empty());
}

// ── Theme file template ──────────────────────────────────────────────────

fn fixture_text(file: &str) -> String {
    let cases: Vec<CssCase> =
        serde_json::from_str(include_str!("fixtures/custom_css.json")).unwrap();
    cases.into_iter().find(|case| case.file == file).expect("fixture file").text
}

fn ceteris_dark_template(name: &str) -> template::TemplateValues {
    let look = super::look::catalog_look(catalog().theme("ceteris-dark").unwrap()).unwrap();
    template::TemplateValues::from_look(name, &look)
}

#[test]
fn template_text_matches_electron_build_theme_template() {
    assert_eq!(template::build(&ceteris_dark_template("My Theme")), fixture_text("_template.css"));
    // The generator's light sample: Ceteris Dark colours, light scheme, another paper.
    let mut light = ceteris_dark_template("Paper Mint");
    light.dark = false;
    light.tokens[0] = Some("#f7fbf9".to_owned());
    assert_eq!(template::build(&light), fixture_text("paper-mint.css"));
}

#[test]
fn theme_files_are_created_once_numbered_and_read_back() {
    let dir = tempfile::tempdir().unwrap();
    let reference = ceteris_dark_template("My Theme");
    template::ensure_folder(dir.path(), &reference).unwrap();
    let template_path = dir.path().join(template::TEMPLATE_FILE_NAME);
    std::fs::write(&template_path, "edited").unwrap();
    template::ensure_folder(dir.path(), &reference).unwrap();
    assert_eq!(std::fs::read_to_string(&template_path).unwrap(), "edited");

    let values = ceteris_dark_template("My Ceteris Dark");
    let first = template::create(dir.path(), &values).unwrap();
    let second = template::create(dir.path(), &values).unwrap();
    assert_eq!(first.file_name().unwrap(), "my-ceteris-dark.css");
    assert_eq!(second.file_name().unwrap(), "my-ceteris-dark-2.css");
    let (themes, errors) = custom_css::list(dir.path());
    assert!(errors.is_empty(), "{errors:?}");
    let names: Vec<&str> = themes.iter().map(|theme| theme.name.as_str()).collect();
    assert_eq!(names, ["My Ceteris Dark", "My Ceteris Dark 2"]);
    let original = builtin_definition(catalog().theme("ceteris-dark").unwrap()).unwrap();
    let copy = themes[0].look.definition("copy").unwrap();
    assert_eq!(copy.terminal, original.terminal);
    // Material roles are not in the file; Electron derives them again, so compare the
    // colours the file carries.
    assert_eq!(
        (copy.ui.background, copy.ui.shell, copy.ui.accent),
        (original.ui.background, original.ui.shell, original.ui.accent)
    );
    assert!(themes[0].warnings.is_empty(), "{:?}", themes[0].warnings);
}

#[test]
fn template_from_a_pebrel_definition_fills_what_pebrel_knows() {
    let definition =
        pebrel_settings::ThemeDefinition::from_builtin(pebrel_settings::ThemeName::Nord);
    let values = template::TemplateValues::from_definition("My Nord", &definition);
    assert!(values.dark);
    assert_eq!(values.tokens[0].as_deref(), Some(rgb_hex(definition.ui.background).as_str()));
    assert_eq!(values.tokens[2], None, "bg-elevated has no Pebrel colour");
    let theme = custom_css::parse("my-nord.css", &template::build(&values)).unwrap();
    assert_eq!(
        theme.look.definition("x").unwrap().terminal.background,
        definition.terminal.background
    );
}

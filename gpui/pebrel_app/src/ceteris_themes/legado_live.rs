//! Legado MD3 live themes (Electron ADR-030): a palette generated at runtime from a seed.
//!
//! Purpose: build a Material 3 scheme with `material-colors` (spec 2021, phone, the same
//! algorithm as `@material/material-color-utilities` in the Electron build) and turn it into
//! a [`Look`] with a line by line port of `src/shared/legado-palette.ts`. Rounding follows
//! JavaScript `Math.round` on non negative values, so results match the TypeScript bit for bit
//! (checked against `fixtures/legado_live.json`).
//!
//! Do not read settings or the Windows accent here; callers pass the seed in.

use std::collections::{BTreeMap, HashMap};

use material_colors::color::Rgb;
use material_colors::dynamic_color::{DynamicScheme, Platform, SpecVersion, Variant};
use material_colors::hct::Hct;

use super::css_color::{Color, parse_hex};
use super::look::{Look, TerminalLook};

/// Legado's nine palette styles, in its settings order (Electron LEGADO_PALETTE_STYLES).
pub(crate) const STYLES: [&str; 9] = [
    "tonalSpot",
    "neutral",
    "vibrant",
    "expressive",
    "rainbow",
    "fruitSalad",
    "monochrome",
    "fidelity",
    "content",
];

/// Contrast steps and their material-color-utilities contrast level.
pub(crate) const CONTRASTS: [(&str, f64); 3] = [("standard", 0.0), ("medium", 0.5), ("high", 1.0)];

fn variant(style: &str) -> Option<Variant> {
    Some(match style {
        "tonalSpot" => Variant::TonalSpot,
        "neutral" => Variant::Neutral,
        "vibrant" => Variant::Vibrant,
        "expressive" => Variant::Expressive,
        "rainbow" => Variant::Rainbow,
        "fruitSalad" => Variant::FruitSalad,
        "monochrome" => Variant::Monochrome,
        "fidelity" => Variant::Fidelity,
        "content" => Variant::Content,
        _ => return None,
    })
}

/// Material roles Ceteris reads, by their TypeScript names.
pub(crate) type Md3 = BTreeMap<&'static str, [u8; 3]>;

/// Generate the Material 3 roles for a seed, as `generateLegadoScheme` does.
pub(crate) fn md3_scheme(
    seed: [u8; 3],
    style: &str,
    contrast: &str,
    dark: bool,
) -> Result<Md3, String> {
    let variant = variant(style).ok_or_else(|| {
        format!("unknown Legado palette style `{style}`; expected one of {STYLES:?}")
    })?;
    let level =
        CONTRASTS.iter().find(|(name, _)| *name == contrast).map(|(_, l)| *l).ok_or_else(|| {
            format!("unknown Legado contrast `{contrast}`; expected standard, medium or high")
        })?;
    let source = Hct::new(Rgb::new(seed[0], seed[1], seed[2]));
    let s = DynamicScheme::from_spec(
        source,
        variant,
        dark,
        Some(level),
        Platform::Phone,
        SpecVersion::Spec2021,
    );
    let c = |rgb: Rgb| [rgb.red, rgb.green, rgb.blue];
    Ok(BTreeMap::from([
        ("primary", c(s.primary())),
        ("onPrimary", c(s.on_primary())),
        ("primaryContainer", c(s.primary_container())),
        ("onPrimaryContainer", c(s.on_primary_container())),
        ("secondary", c(s.secondary())),
        ("onSecondary", c(s.on_secondary())),
        ("secondaryContainer", c(s.secondary_container())),
        ("onSecondaryContainer", c(s.on_secondary_container())),
        ("tertiary", c(s.tertiary())),
        ("tertiaryContainer", c(s.tertiary_container())),
        ("error", c(s.error())),
        ("onError", c(s.on_error())),
        ("errorContainer", c(s.error_container())),
        ("background", c(s.background())),
        ("surface", c(s.surface())),
        ("onSurface", c(s.on_surface())),
        ("surfaceVariant", c(s.surface_variant())),
        ("onSurfaceVariant", c(s.on_surface_variant())),
        ("outline", c(s.outline())),
        ("outlineVariant", c(s.outline_variant())),
        ("inverseSurface", c(s.inverse_surface())),
        ("inverseOnSurface", c(s.inverse_on_surface())),
        ("inversePrimary", c(s.inverse_primary())),
        ("surfaceContainerLowest", c(s.surface_container_lowest())),
        ("surfaceContainerLow", c(s.surface_container_low())),
        ("surfaceContainer", c(s.surface_container())),
        ("surfaceContainerHigh", c(s.surface_container_high())),
        ("surfaceContainerHighest", c(s.surface_container_highest())),
    ]))
}

// ── legado-palette.ts port ───────────────────────────────────────────────

type C = [u8; 3];

fn round(v: f64) -> f64 {
    // JavaScript Math.round: halves go up. Inputs here are never negative.
    (v + 0.5).floor()
}

fn to_hex_channels(channels: [f64; 3]) -> C {
    channels.map(|v| round(v).clamp(0.0, 255.0) as u8)
}

fn luminance(c: C) -> f64 {
    let lin = |v: u8| {
        let c = f64::from(v) / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
}

pub(crate) fn contrast(a: C, b: C) -> f64 {
    let (x, y) = (luminance(a), luminance(b));
    let (hi, lo) = if x >= y { (x, y) } else { (y, x) };
    (hi + 0.05) / (lo + 0.05)
}

/// CSS color-mix(in srgb, a weight%, b), rounded per channel like the TypeScript.
fn mix(a: C, b: C, weight: f64) -> C {
    let mut out = [0.0; 3];
    for i in 0..3 {
        out[i] = round((f64::from(a[i]) * weight + f64::from(b[i]) * (100.0 - weight)) / 100.0);
    }
    to_hex_channels(out)
}

fn to_hsl(c: C) -> (f64, f64, f64) {
    let [r, g, b] = c.map(|v| f64::from(v) / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    if max == min {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let h = if max == r {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h / 6.0, s, l)
}

/// Hue in 0..1 like the TypeScript; not shared with css_color so float steps stay identical.
fn from_hsl(h: f64, s: f64, l: f64) -> C {
    if s == 0.0 {
        return to_hex_channels([l * 255.0; 3]);
    }
    let f = |p: f64, q: f64, mut t: f64| {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            return p + (q - p) * 6.0 * t;
        }
        if t < 1.0 / 2.0 {
            return q;
        }
        if t < 2.0 / 3.0 {
            return p + (q - p) * (2.0 / 3.0 - t) * 6.0;
        }
        p
    };
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    to_hex_channels([f(p, q, h + 1.0 / 3.0), f(p, q, h), f(p, q, h - 1.0 / 3.0)].map(|v| v * 255.0))
}

fn readable(base: C, bgs: &[C], dark: bool, target: f64) -> C {
    let (h, s, mut l) = to_hsl(base);
    for _ in 0..200 {
        let c = from_hsl(h, s, l);
        if bgs.iter().all(|bg| contrast(c, *bg) >= target) {
            return c;
        }
        l = if dark { (l + 0.005).min(1.0) } else { (l - 0.005).max(0.0) };
    }
    from_hsl(h, s, l)
}

fn shift(c: C, delta: f64) -> C {
    let (h, s, l) = to_hsl(c);
    from_hsl(h, s, (l + delta).clamp(0.0, 1.0))
}

struct Seeds {
    red: C,
    green: C,
    yellow: C,
    blue: C,
    magenta: C,
    cyan: C,
    warning: C,
    success: C,
    info: C,
}

const LIGHT_SEEDS: Seeds = Seeds {
    red: [0xba, 0x1a, 0x1a],
    green: [0x3a, 0x6a, 0x1f],
    yellow: [0x73, 0x5c, 0x00],
    blue: [0x3a, 0x5b, 0xa9],
    magenta: [0x8b, 0x3f, 0x88],
    cyan: [0x00, 0x68, 0x7a],
    warning: [0x7a, 0x59, 0x00],
    success: [0x1f, 0x6c, 0x35],
    info: [0x2a, 0x5d, 0xb0],
};

const DARK_SEEDS: Seeds = Seeds {
    red: [0xff, 0xb4, 0xab],
    green: [0x9f, 0xd6, 0x8b],
    yellow: [0xe2, 0xc5, 0x5c],
    blue: [0xad, 0xc6, 0xff],
    magenta: [0xf7, 0xad, 0xef],
    cyan: [0x82, 0xd2, 0xe6],
    warning: [0xe9, 0xc4, 0x6a],
    success: [0x8b, 0xd6, 0xa3],
    info: [0xa8, 0xc8, 0xff],
};

/// Dark terminals: normal ANSI colours near MD3 tone 70 (DARK_VIVID).
const DARK_VIVID: [C; 6] = [
    [0xff, 0x89, 0x7d],
    [0x7f, 0xc4, 0x6a],
    [0xd4, 0xaf, 0x2c],
    [0x7e, 0xa6, 0xf5],
    [0xe8, 0x8c, 0xe0],
    [0x4f, 0xbd, 0xd4],
];

fn role(s: &Md3, name: &str) -> C {
    *s.get(name).unwrap_or_else(|| panic!("Legado scheme lacks role {name}"))
}

/// Interface tokens as `tokensFor` writes them; weights stay strings like "80%".
pub(crate) struct Tokens {
    pub(crate) colors: BTreeMap<&'static str, C>,
    pub(crate) weights: BTreeMap<&'static str, String>,
}

pub(crate) fn tokens_for(s: &Md3, dark: bool) -> Tokens {
    let bg_primary = role(s, "surfaceContainerLow");
    let bg_secondary = role(s, "background");
    let menu = role(s, "surfaceContainer");
    let status_bgs = [bg_primary, bg_secondary, menu];
    let seeds = if dark { &DARK_SEEDS } else { &LIGHT_SEEDS };

    let mut muted = role(s, "outline");
    let mut w = 0.0;
    while w <= 100.0 && !status_bgs.iter().all(|bg| contrast(muted, *bg) >= 4.5) {
        muted = mix(role(s, "onSurfaceVariant"), role(s, "outline"), w);
        w += 5.0;
    }

    let text_bgs = [bg_primary, bg_secondary, menu, role(s, "surfaceContainerHigh")];
    let on_surface = role(s, "onSurface");
    let weight_for = |color: C| -> u32 {
        let mut w = 100i32;
        while w >= 0 {
            let text = mix(color, on_surface, f64::from(w));
            let ok = text_bgs
                .iter()
                .all(|bg| contrast(text, *bg) >= 4.5 && contrast(text, mix(text, *bg, 8.0)) >= 4.5);
            if ok {
                return w as u32;
            }
            w -= 10;
        }
        0
    };

    let mut selected = role(s, "secondaryContainer");
    let mut on_selected = role(s, "onSecondaryContainer");
    if contrast(on_selected, selected) < 4.5 || contrast(on_surface, selected) < 4.5 {
        selected = readable(selected, &[on_surface], !dark, 4.6);
        on_selected = on_surface;
    }

    let colors = BTreeMap::from([
        ("--color-bg-primary", bg_primary),
        ("--color-bg-secondary", bg_secondary),
        ("--color-bg-elevated", role(s, "surfaceContainerHigh")),
        ("--color-bg-hover", role(s, "surfaceContainerHigh")),
        ("--color-bg-active", role(s, "surfaceContainerHighest")),
        ("--color-bg-strong", role(s, "outlineVariant")),
        ("--color-text-primary", on_surface),
        ("--color-text-secondary", role(s, "onSurfaceVariant")),
        ("--color-text-muted", muted),
        ("--color-danger", role(s, "error")),
        ("--color-warning", readable(seeds.warning, &status_bgs, dark, 4.6)),
        ("--color-success", readable(seeds.success, &status_bgs, dark, 4.6)),
        ("--color-info", readable(seeds.info, &status_bgs, dark, 4.6)),
        ("--color-accent-secondary", role(s, "secondary")),
        ("--color-accent-special", role(s, "primary")),
        ("--md-primary", role(s, "primary")),
        ("--md-on-primary", role(s, "onPrimary")),
        ("--md-secondary-container", selected),
        ("--md-on-secondary-container", on_selected),
        ("--md-surface-container-high", menu),
        ("--md-surface-container-highest", role(s, "surfaceContainerHighest")),
        ("--md-outline", role(s, "outline")),
        ("--md-outline-variant", role(s, "outlineVariant")),
        ("--md-on-error", role(s, "onError")),
        ("--md-inverse-surface", role(s, "inverseSurface")),
        ("--md-inverse-on-surface", role(s, "inverseOnSurface")),
    ]);
    let mut weights = BTreeMap::new();
    let pw = weight_for(role(s, "primary"));
    let ew = weight_for(role(s, "error"));
    if pw < 100 {
        weights.insert("--md-primary-text-weight", format!("{pw}%"));
    }
    if ew < 100 {
        weights.insert("--md-error-text-weight", format!("{ew}%"));
    }
    Tokens { colors, weights }
}

/// Terminal palette as `terminalFor` writes it: [bg, fg, cursor, cursorText, selection,
/// then the 16 ANSI colours].
pub(crate) fn terminal_for(s: &Md3, bg: C, muted: C, dark: bool) -> [C; 21] {
    let r = |c: C| readable(c, &[bg], dark, 4.6);
    let normal = if dark {
        DARK_VIVID
    } else {
        let l = &LIGHT_SEEDS;
        [l.red, l.green, l.yellow, l.blue, l.magenta, l.cyan]
    };
    let dark_bright =
        [DARK_SEEDS.red, DARK_SEEDS.green, DARK_SEEDS.yellow, DARK_SEEDS.blue, DARK_SEEDS.magenta];
    let base = normal.map(r);
    let bright = |i: usize| {
        if dark {
            r(if i < 5 { dark_bright[i] } else { DARK_SEEDS.cyan })
        } else {
            r(shift(base[i], -0.08))
        }
    };
    let on_surface = role(s, "onSurface");
    let selection = [
        role(s, "primaryContainer"),
        role(s, "secondaryContainer"),
        role(s, "surfaceContainerHighest"),
        role(s, "outlineVariant"),
    ]
    .into_iter()
    .find(|c| contrast(on_surface, *c) >= 4.5 && contrast(*c, bg) >= 1.08)
    .unwrap_or(role(s, "secondaryContainer"));
    [
        bg,
        on_surface,
        role(s, "primary"),
        role(s, "onPrimary"),
        selection,
        if dark { role(s, "surfaceContainerHighest") } else { on_surface },
        base[0],
        base[1],
        base[2],
        base[3],
        base[4],
        base[5],
        if dark { role(s, "onSurfaceVariant") } else { r(role(s, "onSurfaceVariant")) },
        muted,
        bright(0),
        bright(1),
        bright(2),
        bright(3),
        bright(4),
        bright(5),
        on_surface,
    ]
}

/// The whole live theme: scheme from the seed, then the Legado role mapping.
pub(crate) fn look(seed: [u8; 3], style: &str, contrast: &str, dark: bool) -> Result<Look, String> {
    let scheme = md3_scheme(seed, style, contrast, dark)?;
    Ok(look_from_scheme(&scheme, dark))
}

pub(crate) fn look_from_scheme(scheme: &Md3, dark: bool) -> Look {
    let tokens = tokens_for(scheme, dark);
    let bg = tokens.colors["--color-bg-primary"];
    let muted = tokens.colors["--color-text-muted"];
    let t = terminal_for(scheme, bg, muted, dark);
    let ui: HashMap<String, Color> =
        tokens.colors.iter().map(|(k, v)| ((*k).to_owned(), Color::opaque(*v))).collect();
    let mut ansi = [Color::opaque([0; 3]); 16];
    for (slot, color) in ansi.iter_mut().zip(&t[5..]) {
        *slot = Color::opaque(*color);
    }
    Look {
        dark,
        ui,
        terminal: TerminalLook {
            background: Color::opaque(t[0]),
            foreground: Color::opaque(t[1]),
            cursor: Color::opaque(t[2]),
            cursor_text: Color::opaque(t[3]),
            selection: Color::opaque(t[4]),
            ansi,
            light_ramp: !dark,
        },
    }
}

/// `#rrggbb` or `rrggbb` to bytes; the reference format stores seeds without `#`.
pub(crate) fn parse_seed(text: &str) -> Option<[u8; 3]> {
    let text = text.trim();
    let hex = if text.starts_with('#') { text.to_owned() } else { format!("#{text}") };
    if hex.len() != 7 {
        return None;
    }
    parse_hex(&hex).map(Color::rgb8)
}

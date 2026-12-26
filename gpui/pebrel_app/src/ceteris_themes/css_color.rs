//! CSS colour values as the Electron build's theme files write them.
//!
//! Purpose: evaluate `#hex`, `rgb()`, `hsl()`, a few keywords, `var()` chains and
//! `color-mix(in srgb, ...)` against one theme's declarations, the way Chromium computes
//! the custom properties on `<html>`. Built-in themes are already resolved by the generator;
//! this runs for user theme files and for the Material roles they inherit from `:root`.
//!
//! Do not add layout or selector logic here. Anything that is not a colour is an error that
//! names the value, so a broken theme file says what to fix.

use std::collections::HashMap;
use std::fmt;

/// Straight (not premultiplied) sRGB colour with channels 0..=255 and alpha 0..=1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Color {
    pub(crate) rgb: [f64; 3],
    pub(crate) alpha: f64,
}

impl Color {
    pub(crate) fn opaque(rgb: [u8; 3]) -> Self {
        Self { rgb: rgb.map(f64::from), alpha: 1.0 }
    }

    /// Channels rounded to bytes. Alpha is dropped; callers that care composite first.
    pub(crate) fn rgb8(self) -> [u8; 3] {
        self.rgb.map(|c| c.round().clamp(0.0, 255.0) as u8)
    }

    pub(crate) fn alpha8(self) -> u8 {
        (self.alpha * 255.0).round().clamp(0.0, 255.0) as u8
    }

    /// Paint this colour over an opaque backdrop, as a translucent CSS fill shows.
    pub(crate) fn over(self, backdrop: [u8; 3]) -> [u8; 3] {
        let a = self.alpha.clamp(0.0, 1.0);
        let mut out = [0u8; 3];
        for i in 0..3 {
            out[i] = (self.rgb[i] * a + f64::from(backdrop[i]) * (1.0 - a))
                .round()
                .clamp(0.0, 255.0) as u8;
        }
        out
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ColorError(pub(crate) String);

impl fmt::Display for ColorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Parse `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa`.
pub(crate) fn parse_hex(value: &str) -> Option<Color> {
    let hex = value.trim().strip_prefix('#')?;
    if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let expanded: String = match hex.len() {
        3 | 4 => hex.chars().flat_map(|c| [c, c]).collect(),
        6 | 8 => hex.to_owned(),
        _ => return None,
    };
    let byte = |i: usize| u8::from_str_radix(&expanded[i..i + 2], 16).ok().map(f64::from);
    Some(Color {
        rgb: [byte(0)?, byte(2)?, byte(4)?],
        alpha: if expanded.len() == 8 { byte(6)? / 255.0 } else { 1.0 },
    })
}

/// Evaluate `value` with `decls` providing the custom properties `var()` may read.
pub(crate) fn evaluate(value: &str, decls: &HashMap<String, String>) -> Result<Color, ColorError> {
    eval(value, decls, 0)
}

fn eval(value: &str, decls: &HashMap<String, String>, depth: usize) -> Result<Color, ColorError> {
    if depth > 24 {
        return Err(ColorError(format!("var() chain is too deep or circular at `{value}`")));
    }
    let v = value.trim();
    if let Some(color) = parse_hex(v) {
        return Ok(color);
    }
    match v.to_ascii_lowercase().as_str() {
        "white" => return Ok(Color::opaque([255; 3])),
        "black" => return Ok(Color::opaque([0; 3])),
        "transparent" => return Ok(Color { rgb: [0.0; 3], alpha: 0.0 }),
        _ => {},
    }
    let (name, inner) = function(v).ok_or_else(|| {
        ColorError(format!(
            "`{v}` is not a colour; use #hex, rgb(), hsl(), var() or color-mix(in srgb, ...)"
        ))
    })?;
    match name.as_str() {
        "var" => {
            let parts = split_top(inner, ',');
            let reference = parts[0].trim();
            if let Some(target) = decls.get(reference) {
                return eval(target, decls, depth + 1);
            }
            if parts.len() > 1 {
                return eval(&parts[1..].join(","), decls, depth + 1);
            }
            Err(ColorError(format!("{reference} is not defined and `{v}` has no fallback")))
        },
        "rgb" | "rgba" => {
            let numbers = numbers(inner);
            if numbers.len() != 3 && numbers.len() != 4 {
                return Err(ColorError(format!("`{v}` needs 3 channels and an optional alpha")));
            }
            let channel = |n: &str| number(n, 255.0);
            Ok(Color {
                rgb: [channel(&numbers[0])?, channel(&numbers[1])?, channel(&numbers[2])?],
                alpha: numbers.get(3).map_or(Ok(1.0), |a| number(a, 1.0))?,
            })
        },
        "hsl" | "hsla" => {
            let numbers = numbers(inner);
            if numbers.len() != 3 && numbers.len() != 4 {
                return Err(ColorError(format!("`{v}` needs hue, saturation, lightness")));
            }
            let hue = numbers[0].trim_end_matches("deg").parse::<f64>().map_err(|_| bad(v))?;
            let saturation = number(&numbers[1], 100.0)? / 100.0;
            let lightness = number(&numbers[2], 100.0)? / 100.0;
            Ok(Color {
                rgb: hsl_to_rgb(hue, saturation, lightness),
                alpha: numbers.get(3).map_or(Ok(1.0), |a| number(a, 1.0))?,
            })
        },
        "color-mix" => {
            let parts = split_top(inner, ',');
            if parts.len() != 3 || parts[0].trim() != "in srgb" {
                return Err(ColorError(format!(
                    "`{v}`: only color-mix(in srgb, <colour> [p%], <colour> [p%]) is supported"
                )));
            }
            let (a, pa) = mix_part(&parts[1]);
            let (b, pb) = mix_part(&parts[2]);
            let (pa, pb) = match (pa, pb) {
                (None, None) => (50.0, 50.0),
                (Some(pa), None) => (pa, 100.0 - pa),
                (None, Some(pb)) => (100.0 - pb, pb),
                (Some(pa), Some(pb)) => (pa, pb),
            };
            if pa + pb <= 0.0 {
                return Err(ColorError(format!("`{v}`: percentages add up to zero")));
            }
            let x = eval(a, decls, depth + 1)?;
            let y = eval(b, decls, depth + 1)?;
            let (wa, wb) = (pa / (pa + pb), pb / (pa + pb));
            // Premultiplied interpolation, as CSS Color 5 and Chromium specify.
            let alpha = x.alpha * wa + y.alpha * wb;
            let mut rgb = [0.0; 3];
            for (i, channel) in rgb.iter_mut().enumerate() {
                if alpha > 0.0 {
                    *channel = (x.rgb[i] * x.alpha * wa + y.rgb[i] * y.alpha * wb) / alpha;
                }
            }
            Ok(Color { rgb, alpha: alpha * ((pa + pb) / 100.0).min(1.0) })
        },
        other => Err(ColorError(format!("`{v}`: the {other}() function is not supported"))),
    }
}

fn bad(value: &str) -> ColorError {
    ColorError(format!("`{value}` has a channel that is not a number"))
}

fn function(value: &str) -> Option<(String, &str)> {
    let open = value.find('(')?;
    let name = &value[..open];
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphabetic() || c == '-') {
        return None;
    }
    let inner = value[open + 1..].strip_suffix(')')?;
    Some((name.to_ascii_lowercase(), inner))
}

fn numbers(inner: &str) -> Vec<String> {
    inner.replace([',', '/'], " ").split_whitespace().map(str::to_owned).collect()
}

/// A plain number, or a percentage of `full`.
fn number(text: &str, full: f64) -> Result<f64, ColorError> {
    match text.strip_suffix('%') {
        Some(p) => p.parse::<f64>().map(|p| p * full / 100.0),
        None => text.parse::<f64>(),
    }
    .map_err(|_| bad(text))
}

fn mix_part(part: &str) -> (&str, Option<f64>) {
    let part = part.trim();
    if let Some((color, percent)) = part.rsplit_once(char::is_whitespace) {
        if let Some(p) = percent.strip_suffix('%').and_then(|p| p.parse::<f64>().ok()) {
            return (color.trim(), Some(p));
        }
    }
    (part, None)
}

/// Split on `separator` outside parentheses and brackets.
pub(crate) fn split_top(text: &str, separator: char) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut current = String::new();
    for c in text.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            _ => {},
        }
        if c == separator && depth == 0 {
            out.push(std::mem::take(&mut current));
        } else {
            current.push(c);
        }
    }
    out.push(current);
    out
}

pub(crate) fn hsl_to_rgb(hue: f64, saturation: f64, lightness: f64) -> [f64; 3] {
    let h = hue.rem_euclid(360.0) / 360.0;
    let (s, l) = (saturation.clamp(0.0, 1.0), lightness.clamp(0.0, 1.0));
    if s == 0.0 {
        return [l * 255.0; 3];
    }
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let f = |mut t: f64| {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    [f(h + 1.0 / 3.0) * 255.0, f(h) * 255.0, f(h - 1.0 / 3.0) * 255.0]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decls(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect()
    }

    #[test]
    fn hex_rgb_hsl_and_keywords() {
        let d = HashMap::new();
        assert_eq!(evaluate("#abc", &d).unwrap().rgb8(), [0xaa, 0xbb, 0xcc]);
        assert_eq!(evaluate("#ffffff4d", &d).unwrap().alpha8(), 0x4d);
        assert_eq!(evaluate("rgb(14 27 58 / 16%)", &d).unwrap().alpha8(), 41);
        assert_eq!(evaluate("rgb(255, 0, 0)", &d).unwrap().rgb8(), [255, 0, 0]);
        assert_eq!(evaluate("hsl(120deg 100% 25%)", &d).unwrap().rgb8(), [0, 128, 0]);
        assert_eq!(evaluate("white", &d).unwrap().rgb8(), [255; 3]);
        assert!(evaluate("currentcolor", &d).is_err());
        assert!(evaluate("#12345", &d).is_err());
    }

    #[test]
    fn var_chains_follow_fallbacks_and_reject_cycles() {
        let d = decls(&[("--a", "var(--b)"), ("--b", "#102030"), ("--loop", "var(--loop)")]);
        assert_eq!(evaluate("var(--a, #fff)", &d).unwrap().rgb8(), [0x10, 0x20, 0x30]);
        assert_eq!(evaluate("var(--missing, var(--b))", &d).unwrap().rgb8(), [0x10, 0x20, 0x30]);
        assert!(evaluate("var(--missing)", &d).unwrap_err().0.contains("--missing"));
        assert!(evaluate("var(--loop)", &d).unwrap_err().0.contains("deep"));
    }

    #[test]
    fn color_mix_matches_material_css_derivations() {
        // material.css: --md-outline-variant = color-mix(text 16%, bg). Rose Pine's value in
        // the generated catalog is #393745.
        let d = decls(&[("--t", "#e0def4"), ("--b", "#191724")]);
        let mixed = evaluate("color-mix(in srgb, var(--t, #f0f) 16%, var(--b, #f0f))", &d).unwrap();
        assert_eq!(mixed.rgb8(), [0x39, 0x37, 0x45]);
        let half = evaluate("color-mix(in srgb, #000, #fff)", &d).unwrap();
        assert_eq!(half.rgb8(), [128; 3]);
        assert!(evaluate("color-mix(in oklch, #000, #fff)", &d).is_err());
    }
}

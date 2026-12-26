//! Syntax colours for Stata do and ado files (ADR-040). No tree-sitter grammar
//! for Stata exists on crates.io, so this is a small line tokenizer ported
//! from the Electron `src/shared/stata-mode.ts`.
//!
//! Key design:
//! - Covers what makes a do-file readable: the three comment styles (`*` at
//!   line start, `//` and `///`, nestable block comments), strings including
//!   compound `"..."' quotes, local `macros' and $globals, numbers, and the
//!   common commands as keywords.
//! - Tokens carry the component library's highlight names (`comment`,
//!   `string`, `variable.special`, `number`, `keyword`, `operator`), so theme
//!   colours apply; the viewer paints them as editor decorations.
//! - Only block comments span lines.
//!
//! Do not add parsing or checks here: it only colours, it never judges code.

use std::ops::Range;

/// Common commands, prefixes and their usual abbreviations. Not exhaustive on
/// purpose (same list as the Electron build).
const KEYWORDS: &[&str] = &[
    "about",
    "append",
    "areg",
    "as",
    "assert",
    "by",
    "bys",
    "bysort",
    "cap",
    "capture",
    "cd",
    "clear",
    "collapse",
    "compress",
    "cond",
    "confirm",
    "continue",
    "count",
    "decode",
    "describe",
    "des",
    "destring",
    "di",
    "display",
    "do",
    "drop",
    "duplicates",
    "else",
    "encode",
    "end",
    "erase",
    "est",
    "estimates",
    "eststo",
    "esttab",
    "exit",
    "export",
    "foreach",
    "format",
    "forv",
    "forval",
    "forvalues",
    "fvset",
    "gen",
    "generate",
    "global",
    "graph",
    "if",
    "import",
    "in",
    "include",
    "inlist",
    "inrange",
    "ivreg2",
    "ivreghdfe",
    "ivregress",
    "keep",
    "label",
    "levelsof",
    "lincom",
    "local",
    "log",
    "logit",
    "mata",
    "margins",
    "matrix",
    "merge",
    "mi",
    "mkdir",
    "noi",
    "noisily",
    "nlcom",
    "of",
    "order",
    "outreg2",
    "predict",
    "preserve",
    "probit",
    "program",
    "pwd",
    "qui",
    "quietly",
    "recode",
    "reg",
    "regress",
    "reghdfe",
    "rename",
    "replace",
    "reshape",
    "restore",
    "return",
    "ereturn",
    "rreturn",
    "save",
    "scalar",
    "set",
    "sort",
    "sum",
    "summarize",
    "svy",
    "syntax",
    "tab",
    "tabulate",
    "tempfile",
    "tempname",
    "tempvar",
    "test",
    "tokenize",
    "tostring",
    "tsset",
    "twoway",
    "use",
    "using",
    "version",
    "while",
    "xi",
    "xtreg",
    "xtset",
];

/// One coloured span: byte range in the whole text and the highlight name.
pub type Token = (Range<usize>, &'static str);

fn is_word_start(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_'
}

fn is_word(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

/// Colour the whole text of a do or ado file.
pub fn tokens(text: &str) -> Vec<Token> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut line_start = 0;
    while line_start <= bytes.len() {
        let line_end = text[line_start..].find('\n').map_or(bytes.len(), |at| line_start + at);
        line(bytes, line_start, line_end, &mut depth, &mut out);
        if line_end == bytes.len() {
            break;
        }
        line_start = line_end + 1;
    }
    out
}

/// Scan a block comment from `i`, with `depth` already open. Returns the end.
fn block_comment(bytes: &[u8], mut i: usize, end: usize, depth: &mut usize) -> usize {
    while i < end {
        if bytes[i..end].starts_with(b"*/") {
            *depth -= 1;
            i += 2;
            if *depth == 0 {
                return i;
            }
        } else if bytes[i..end].starts_with(b"/*") {
            *depth += 1;
            i += 2;
        } else {
            i += 1;
        }
    }
    end
}

fn line(bytes: &[u8], start: usize, end: usize, depth: &mut usize, out: &mut Vec<Token>) {
    let mut i = start;
    if *depth > 0 {
        let stop = block_comment(bytes, i, end, depth);
        out.push((i..stop, "comment"));
        i = stop;
    } else {
        // `*` as the first thing on a line comments out the whole line.
        let first = (start..end).find(|at| !bytes[*at].is_ascii_whitespace());
        if let Some(at) = first
            && bytes[at] == b'*'
        {
            out.push((at..end, "comment"));
            return;
        }
    }
    while i < end {
        let c = bytes[i];
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        let rest = &bytes[i..end];
        let token_start = i;
        if rest.starts_with(b"/*") {
            *depth = 1;
            i = block_comment(bytes, i + 2, end, depth);
            out.push((token_start..i, "comment"));
        } else if rest.starts_with(b"//") {
            out.push((i..end, "comment"));
            return;
        } else if rest.starts_with(b"`\"") {
            // Compound quotes end at "' and may hold plain quotes inside.
            let close = rest[2..].windows(2).position(|pair| pair == b"\"'");
            i = close.map_or(end, |at| i + 2 + at + 2);
            out.push((token_start..i, "string"));
        } else if c == b'"' {
            let close = rest[1..].iter().position(|b| *b == b'"');
            i = close.map_or(end, |at| i + 1 + at + 1);
            out.push((token_start..i, "string"));
        } else if c == b'`' {
            // `local' macro: up to the closing quote, no spaces inside.
            let close = rest[1..].iter().position(|b| *b == b'\'' || b.is_ascii_whitespace());
            match close {
                Some(at) if rest[1 + at] == b'\'' => {
                    i += at + 2;
                    out.push((token_start..i, "variable.special"));
                },
                _ => i += 1,
            }
        } else if c == b'$' && rest.len() > 1 && (is_word_start(rest[1]) || rest[1] == b'{') {
            let mut j = 1;
            if rest[j] == b'{' {
                j += 1;
            }
            while j < rest.len() && is_word(rest[j]) {
                j += 1;
            }
            if j < rest.len() && rest[j] == b'}' {
                j += 1;
            }
            i += j;
            out.push((token_start..i, "variable.special"));
        } else if c.is_ascii_digit() || (c == b'.' && rest.get(1).is_some_and(u8::is_ascii_digit)) {
            let mut j = 0;
            while j < rest.len() && (rest[j].is_ascii_digit() || rest[j] == b'.') {
                j += 1;
            }
            if j < rest.len() && matches!(rest[j], b'e' | b'E') {
                let mut k = j + 1;
                if k < rest.len() && matches!(rest[k], b'+' | b'-') {
                    k += 1;
                }
                if k < rest.len() && rest[k].is_ascii_digit() {
                    j = k;
                    while j < rest.len() && rest[j].is_ascii_digit() {
                        j += 1;
                    }
                }
            }
            i += j;
            out.push((token_start..i, "number"));
        } else if is_word_start(c) {
            let mut j = 1;
            while j < rest.len() && is_word(rest[j]) {
                j += 1;
            }
            let word = std::str::from_utf8(&rest[..j]).expect("ASCII word");
            i += j;
            if KEYWORDS.contains(&word) {
                out.push((token_start..i, "keyword"));
            }
        } else {
            // One character, which may be a multi-byte UTF-8 letter.
            let width = match c {
                0x00..=0x7f => 1,
                0xc0..=0xdf => 2,
                0xe0..=0xef => 3,
                _ => 4,
            };
            if b"=<>!&|+-*/^~".contains(&c) {
                out.push((i..i + 1, "operator"));
            }
            i = (i + width).min(end);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(text: &str) -> Vec<(&str, &'static str)> {
        tokens(text).into_iter().map(|(range, name)| (&text[range], name)).collect()
    }

    #[test]
    fn comments_strings_macros_numbers_and_keywords() {
        let text = "* header\nuse \"data.dta\", clear // load\ngen y = `x' + $base * 2.5e-3\n";
        let found = named(text);
        assert!(found.contains(&("* header", "comment")));
        assert!(found.contains(&("use", "keyword")));
        assert!(found.contains(&("\"data.dta\"", "string")));
        assert!(found.contains(&("clear", "keyword")));
        assert!(found.contains(&("// load", "comment")));
        assert!(found.contains(&("`x'", "variable.special")));
        assert!(found.contains(&("$base", "variable.special")));
        assert!(found.contains(&("2.5e-3", "number")));
        assert!(found.contains(&("+", "operator")));
        assert!(!found.iter().any(|(text, _)| *text == "y"));
    }

    #[test]
    fn block_comments_nest_and_span_lines() {
        let text = "reg y x /* one /* two */ still\nstill */ sum y";
        let found = named(text);
        assert!(found.contains(&("/* one /* two */ still", "comment")));
        assert!(found.contains(&("still */", "comment")));
        assert!(found.contains(&("sum", "keyword")));
    }

    #[test]
    fn compound_quotes_hold_plain_quotes() {
        let found = named("di `\"say \"hi\" now\"' ${g}");
        assert!(found.contains(&("`\"say \"hi\" now\"'", "string")));
        assert!(found.contains(&("${g}", "variable.special")));
    }

    #[test]
    fn non_ascii_text_and_unclosed_strings_do_not_panic() {
        let found = named("di \"未完\nlabel var x \"收入\"");
        assert!(found.contains(&("\"未完", "string")));
        assert!(found.contains(&("\"收入\"", "string")));
    }
}

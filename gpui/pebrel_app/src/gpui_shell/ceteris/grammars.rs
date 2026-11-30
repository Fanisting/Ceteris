//! Syntax highlighting for analysis languages the component library lacks
//! (ADR-040, user approval 2026-11-29): R (`tree-sitter-r`), SAS
//! (`tree-sitter-sas`) and MATLAB / Dynare (`tree-sitter-matlab`). Stata has no
//! grammar crate; it is coloured by `ceteris::stata_highlight` instead.
//!
//! Key design:
//! - The highlight queries are vendored in `res/ceteris/grammars/` (MATLAB
//!   ships its query only in editor folders, so all three are kept the same
//!   way and pinned with the crate versions).
//! - The component library styles a capture only when its name is one of its
//!   own highlight names (`keyword`, `string`, ...). Grammar queries use
//!   editor names such as `keyword.control.repeat` or `constant.numeric`, so
//!   [`normalize_captures`] maps every capture to the nearest library name
//!   before registering.
//! - Registration runs once, the first time a code language is looked up.
//!
//! Do not register languages the library already has.

use std::sync::Once;

use gpui_component::highlighter::{LanguageConfig, LanguageRegistry};

/// Highlight names the component library styles (`HIGHLIGHT_NAMES` in its
/// `highlighter/registry.rs`, pinned rev 4b62121).
const LIBRARY_NAMES: [&str; 41] = [
    "attribute",
    "boolean",
    "comment",
    "comment.doc",
    "constant",
    "constructor",
    "embedded",
    "emphasis",
    "emphasis.strong",
    "enum",
    "function",
    "hint",
    "keyword",
    "label",
    "link_text",
    "link_uri",
    "number",
    "operator",
    "predictive",
    "preproc",
    "primary",
    "property",
    "punctuation",
    "punctuation.bracket",
    "punctuation.delimiter",
    "punctuation.list_marker",
    "punctuation.special",
    "string",
    "string.escape",
    "string.regex",
    "string.special",
    "string.special.symbol",
    "tag",
    "tag.doctype",
    "text.code.span",
    "text.literal",
    "title",
    "type",
    "variable",
    "variable.special",
    "variant",
];

pub(crate) const R_HIGHLIGHTS: &str = include_str!("../../../res/ceteris/grammars/r.scm");
pub(crate) const SAS_HIGHLIGHTS: &str = include_str!("../../../res/ceteris/grammars/sas.scm");
pub(crate) const MATLAB_HIGHLIGHTS: &str = include_str!("../../../res/ceteris/grammars/matlab.scm");

/// The library name for a grammar capture name.
pub(crate) fn library_name(capture: &str) -> &str {
    let alias = match capture {
        "conditional" | "repeat" | "exception" | "include" => Some("keyword"),
        "constant.builtin" => Some("constant"),
        "constant.character.escape" => Some("string.escape"),
        "namespace" => Some("type"),
        "variable.parameter" => Some("variable"),
        "variable.other.member" => Some("property"),
        "type.enum.variant" => Some("variant"),
        "function.macro" => Some("preproc"),
        _ if capture.starts_with("constant.numeric") => Some("number"),
        _ => None,
    };
    if let Some(alias) = alias {
        return alias;
    }
    // Longest dotted prefix the library knows: keyword.control.repeat -> keyword.
    let mut name = capture;
    loop {
        if let Some(known) = LIBRARY_NAMES.iter().find(|known| **known == name) {
            return known;
        }
        match name.rsplit_once('.') {
            Some((head, _)) => name = head,
            None => return capture,
        }
    }
}

/// Rewrite every `@capture` in a query to its library name. Predicates that
/// reference a capture are rewritten the same way, so they stay consistent.
pub(crate) fn normalize_captures(query: &str) -> String {
    let mut out = String::with_capacity(query.len());
    let mut rest = query;
    while let Some(at) = rest.find('@') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let end = after
            .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')))
            .unwrap_or(after.len());
        let capture = &after[..end];
        // A comment line keeps its text (licence lines can hold e-mail @).
        let line_start = out.rfind('\n').map_or(0, |at| at + 1);
        if capture.is_empty() || out[line_start..].trim_start().starts_with(';') {
            out.push('@');
            out.push_str(capture);
        } else {
            out.push('@');
            out.push_str(library_name(capture));
        }
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

/// One grammar: library language name, tree-sitter language, query.
pub(crate) fn grammars() -> [(&'static str, tree_sitter::Language, &'static str); 3] {
    [
        ("r", tree_sitter::Language::new(tree_sitter_r::LANGUAGE), R_HIGHLIGHTS),
        ("sas", tree_sitter::Language::new(tree_sitter_sas::LANGUAGE), SAS_HIGHLIGHTS),
        ("matlab", tree_sitter::Language::new(tree_sitter_matlab::LANGUAGE), MATLAB_HIGHLIGHTS),
    ]
}

/// Register the grammars with the component library, once per process.
pub(crate) fn ensure_registered() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let registry = LanguageRegistry::singleton();
        for (name, language, highlights) in grammars() {
            let highlights = normalize_captures(highlights);
            registry.register(
                name,
                &LanguageConfig::new(name, language, Vec::new(), &highlights, "", ""),
            );
        }
        log::info!("ceteris grammars registered: r, sas, matlab");
    });
}

#[cfg(test)]
#[path = "grammars_tests.rs"]
mod tests;

use std::collections::BTreeSet;

use tree_sitter::{Parser, Query, QueryCursor, StreamingIterator as _};

use super::*;

/// Parse `source` with grammar `name` and return (captured text, capture name)
/// pairs, using the normalized query exactly as it is registered.
fn captures(name: &str, source: &str) -> BTreeSet<(String, String)> {
    let (_, language, highlights) =
        grammars().into_iter().find(|(grammar, ..)| *grammar == name).unwrap();
    let query = Query::new(&language, &normalize_captures(highlights))
        .unwrap_or_else(|error| panic!("{name} query does not compile: {error}"));
    let mut parser = Parser::new();
    parser.set_language(&language).unwrap();
    let tree = parser.parse(source, None).unwrap();
    let mut cursor = QueryCursor::new();
    let mut matches = cursor.matches(&query, tree.root_node(), source.as_bytes());
    let mut out = BTreeSet::new();
    while let Some(found) = matches.next() {
        for capture in found.captures {
            let text = capture.node.utf8_text(source.as_bytes()).unwrap().to_owned();
            out.insert((text, query.capture_names()[capture.index as usize].to_owned()));
        }
    }
    out
}

fn has(set: &BTreeSet<(String, String)>, text: &str, capture: &str) -> bool {
    set.contains(&(text.to_owned(), capture.to_owned()))
}

#[test]
fn capture_names_map_to_library_names() {
    assert_eq!(library_name("keyword.control.repeat"), "keyword");
    assert_eq!(library_name("constant.numeric.float"), "number");
    assert_eq!(library_name("string.escape"), "string.escape");
    assert_eq!(library_name("comment.line"), "comment");
    assert_eq!(library_name("variable.other.member"), "property");
    assert_eq!(library_name("error"), "error");
    let query = "; mail me@example.com\n(x) @keyword.control (#eq? @keyword.control \"if\")";
    assert_eq!(
        normalize_captures(query),
        "; mail me@example.com\n(x) @keyword (#eq? @keyword \"if\")"
    );
}

#[test]
fn every_capture_of_every_query_is_a_library_name_or_unstyled() {
    for (name, language, highlights) in grammars() {
        let query = Query::new(&language, &normalize_captures(highlights)).unwrap();
        for capture in query.capture_names() {
            assert!(
                LIBRARY_NAMES.contains(capture) || capture.starts_with('_') || *capture == "error",
                "{name}: capture @{capture} has no library style"
            );
        }
    }
}

#[test]
fn r_highlights_keywords_strings_and_comments() {
    let found = captures("r", "f <- function(x) {\n  if (x > 1) \"big\" # note\n}\n");
    assert!(has(&found, "function", "keyword"), "{found:?}");
    assert!(has(&found, "if", "keyword"), "{found:?}");
    assert!(has(&found, "\"big\"", "string"), "{found:?}");
    assert!(has(&found, "# note", "comment"), "{found:?}");
}

#[test]
fn sas_highlights_steps_and_comments() {
    let found = captures("sas", "data work.a;\n  set work.b;\nrun;\n/* done */\n");
    assert!(found.iter().any(|(_, capture)| capture == "keyword"), "{found:?}");
    assert!(
        found.iter().any(|(text, capture)| capture == "comment" && text.contains("done")),
        "{found:?}"
    );
}

#[test]
fn matlab_highlights_functions_and_comments() {
    let found = captures("matlab", "function y = f(x)\n  % square it\n  y = x.^2;\nend\n");
    assert!(has(&found, "function", "keyword"), "{found:?}");
    assert!(has(&found, "f", "function"), "{found:?}");
    assert!(
        found.iter().any(|(text, capture)| capture == "comment" && text.contains("square")),
        "{found:?}"
    );
}

#[test]
fn registration_makes_the_languages_known() {
    ensure_registered();
    let known = gpui_component::highlighter::LanguageRegistry::singleton().languages();
    for name in ["r", "sas", "matlab"] {
        assert!(known.iter().any(|language| language.as_ref() == name), "{name} missing");
    }
}

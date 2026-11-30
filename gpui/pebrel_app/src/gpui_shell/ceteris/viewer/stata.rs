//! Stata colours in the viewer's editor: `ceteris::stata_highlight` tokens
//! painted as editor decorations, refreshed when the text changes. The
//! component library has no Stata grammar, so the editor itself shows plain
//! text underneath.
//!
//! Do not tokenize here; the rules live in `ceteris::stata_highlight`.

use gpui::{App, Context};
use gpui_component::input::{TextDecoration, TextDecorationCollection};

use super::FileViewer;
use crate::gpui_shell::prelude::*;

/// Decorations of the shown Stata file and the text revision they match.
#[derive(Default)]
pub(super) struct StataColours {
    collection: Option<TextDecorationCollection>,
    painted: Option<gpui::SharedString>,
}

pub(super) fn is_stata(path: &std::path::Path) -> bool {
    path.extension().and_then(|extension| extension.to_str()).is_some_and(|extension| {
        extension.eq_ignore_ascii_case("do") || extension.eq_ignore_ascii_case("ado")
    })
}

fn decorations(text: &str, cx: &App) -> Vec<TextDecoration> {
    let theme = cx.theme().highlight_theme.clone();
    crate::ceteris::stata_highlight::tokens(text)
        .into_iter()
        .filter_map(|(range, name)| {
            theme.style(name).map(|style| TextDecoration::new(range, style))
        })
        .collect()
}

impl FileViewer {
    /// Repaint Stata colours when the shown file is a do or ado file and its
    /// text changed since the last paint.
    pub(super) fn refresh_stata(&mut self, cx: &mut Context<Self>) {
        if !is_stata(self.list.shown()) {
            return;
        }
        let Some(editor) = self.body.file_editor(cx) else { return };
        let input = editor.read(cx).editor_input().clone();
        let text = input.read(cx).value();
        if self.stata.painted.as_ref() == Some(&text) {
            return;
        }
        let decorations = decorations(&text, cx);
        match &self.stata.collection {
            Some(collection) => collection.set(decorations, cx),
            None => {
                let collection = input
                    .update(cx, |input, cx| input.create_decorations_collection(decorations, cx));
                self.stata.collection = Some(collection);
            },
        }
        self.stata.painted = Some(text);
    }

    pub(super) fn clear_stata(&mut self) {
        self.stata = StataColours::default();
    }
}

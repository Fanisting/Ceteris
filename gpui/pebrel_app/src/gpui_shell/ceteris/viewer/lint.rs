//! Lint after save in the file viewer (ADR-040): when a code file with a
//! linter finishes saving, run the linter in the background, underline the
//! problems in the editor (hover shows the message) and list them in a panel
//! under the editor. A click on a problem moves the cursor there; Hide folds
//! the panel. A missing tool shows its install command; nothing is installed.
//!
//! Rules and tool handling live in `ceteris::code_lint`.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use gpui_component::highlighter::{Diagnostic, DiagnosticSeverity};

use super::FileViewer;
use crate::ceteris::code_lint::{self, LintOutcome, Problem, Severity};
use crate::gpui_shell::prelude::*;
use crate::i18n::Message;

/// Lint state of the file on screen.
#[derive(Default)]
pub(super) struct LintState {
    outcome: Option<LintOutcome>,
    hidden: bool,
    /// The editor was saving at the last look; the end of a save starts lint.
    was_saving: bool,
    task: Option<gpui::Task<()>>,
}

impl LintState {
    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }
}

fn severity(severity: Severity) -> DiagnosticSeverity {
    match severity {
        Severity::Error => DiagnosticSeverity::Error,
        Severity::Warning => DiagnosticSeverity::Warning,
        Severity::Info => DiagnosticSeverity::Info,
    }
}

fn diagnostic(problem: &Problem) -> Diagnostic {
    let start = (problem.line - 1, problem.column - 1);
    // A problem with no width still gets one character to underline.
    let end = if (problem.end_line, problem.end_column) > (problem.line, problem.column) {
        (problem.end_line - 1, problem.end_column - 1)
    } else {
        (start.0, start.1 + 1)
    };
    let position =
        |(line, character): (u32, u32)| gpui_component::input::Position { line, character };
    let mut diagnostic = Diagnostic::new(position(start)..position(end), problem.message.clone())
        .with_severity(severity(problem.severity));
    if !problem.code.is_empty() {
        diagnostic = diagnostic.with_code(problem.code.clone());
    }
    diagnostic
}

impl FileViewer {
    /// Called whenever the editor notifies: a finished save starts lint.
    pub(super) fn editor_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.body.file_editor(cx) else { return };
        editor.update(cx, |editor, cx| editor.ceteris_sync_draft(window, cx));
        self.refresh_stata(cx);
        let (saving, dirty) = {
            let editor = editor.read(cx);
            (editor.is_saving(), editor.is_dirty())
        };
        let finished = self.lint.was_saving && !saving && !dirty;
        self.lint.was_saving = saving;
        if finished {
            self.saved();
            self.start_lint(window, cx);
        }
    }

    fn start_lint(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.list.shown().to_path_buf();
        if code_lint::linter_for(&path).is_none() {
            return;
        }
        let run = cx.background_executor().spawn(async move { code_lint::lint(&path) });
        self.lint.task = Some(cx.spawn_in(window, async move |this, cx| {
            let outcome = run.await;
            let _ = this.update_in(cx, |this, _, cx| {
                this.lint.outcome = outcome;
                this.apply_diagnostics(cx);
                cx.notify();
            });
        }));
    }

    fn apply_diagnostics(&self, cx: &mut App) {
        let Some(editor) = self.body.file_editor(cx) else { return };
        let input = editor.read(cx).editor_input().clone();
        let problems = match &self.lint.outcome {
            Some(LintOutcome::Problems(problems)) => problems.clone(),
            _ => Vec::new(),
        };
        input.update(cx, |input, cx| {
            let text = input.text().clone();
            if let Some(set) = input.diagnostics_mut() {
                set.reset(&text);
                set.extend(problems.iter().map(diagnostic));
            }
            cx.notify();
        });
    }

    fn jump_to(&self, problem: &Problem, window: &mut Window, cx: &mut App) {
        let Some(editor) = self.body.file_editor(cx) else { return };
        let input = editor.read(cx).editor_input().clone();
        let position = gpui_component::input::Position {
            line: problem.line - 1,
            character: problem.column - 1,
        };
        input.update(cx, |input, cx| input.set_cursor_position(position, window, cx));
    }

    /// The problem panel under the editor, or nothing before the first lint.
    pub(super) fn render_lint(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let outcome = self.lint.outcome.as_ref()?;
        let language = crate::gpui_shell::config::ui_language(cx);
        let theme = cx.theme();
        let tool = code_lint::linter_for(self.list.shown())?;
        let (summary, rows): (String, Vec<Problem>) = match outcome {
            LintOutcome::Problems(problems) => (
                language.format(
                    Message::CeterisFilesLintSummary,
                    &[("tool", tool.name()), ("count", &problems.len().to_string())],
                ),
                problems.clone(),
            ),
            LintOutcome::NotInstalled(linter) => (
                language.format(
                    Message::CeterisFilesLintMissing,
                    &[("tool", linter.name()), ("command", linter.install_hint())],
                ),
                Vec::new(),
            ),
            LintOutcome::Failed(detail) => (
                language.format(
                    Message::CeterisFilesLintFailed,
                    &[("tool", tool.name()), ("error", detail)],
                ),
                Vec::new(),
            ),
        };
        let hidden = self.lint.hidden;
        let has_rows = !rows.is_empty();
        let mut list = v_flex().id("ceteris-viewer-lint-rows").max_h(px(140.0)).overflow_y_scroll();
        for (index, problem) in rows.into_iter().enumerate() {
            let color = match problem.severity {
                Severity::Error => theme.danger,
                Severity::Warning => theme.warning,
                Severity::Info => theme.muted_foreground,
            };
            let label = format!("{}:{}", problem.line, problem.column);
            let text = if problem.code.is_empty() {
                problem.message.clone()
            } else {
                format!("{}  {}", problem.code, problem.message)
            };
            list = list.child(
                h_flex()
                    .id(SharedString::from(format!("ceteris-lint-{index}")))
                    .px_3()
                    .h(px(22.0))
                    .gap_2()
                    .items_center()
                    .cursor_pointer()
                    .hover(|row| row.bg(theme.list_hover))
                    .child(div().w(px(6.0)).h(px(6.0)).rounded_full().bg(color))
                    .child(div().flex_shrink_0().text_color(theme.muted_foreground).child(label))
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(text),
                    )
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.jump_to(&problem, window, cx)),
                    ),
            );
        }
        Some(
            v_flex()
                .debug_selector(|| "ceteris-viewer-lint".to_owned())
                .flex_shrink_0()
                .border_t_1()
                .border_color(theme.border)
                .text_size(px(12.0))
                .child(
                    h_flex()
                        .h(px(26.0))
                        .px_3()
                        .gap_2()
                        .items_center()
                        .text_color(theme.muted_foreground)
                        .child(div().flex_1().min_w_0().child(summary))
                        .when(has_rows, |bar| {
                            bar.child(
                                Button::new("ceteris-viewer-lint-hide")
                                    .ghost()
                                    .xsmall()
                                    .label(language.text(if hidden {
                                        Message::CeterisFilesLintShow
                                    } else {
                                        Message::CeterisFilesLintHide
                                    }))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.lint.hidden = !this.lint.hidden;
                                        cx.notify();
                                    })),
                            )
                        }),
                )
                .when(has_rows && !hidden, |panel| panel.child(list))
                .into_any_element(),
        )
    }
}

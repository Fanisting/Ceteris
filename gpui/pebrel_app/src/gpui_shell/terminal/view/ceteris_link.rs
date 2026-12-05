//! Ceteris Link panes in the terminal view: type ahead (ADR-047) and local
//! selection (item 11).
//!
//! - Keys on a remote agent pane go through `crate::ceteris::link::type_ahead`
//!   while the agent waits at its input box; held text is drawn over the
//!   cursor, wrapped to the pane and growing upward (item 12), and sent in one
//!   message on Enter, with Enter itself 150 ms later.
//! - A plain drag selects locally even when the program tracks the mouse;
//!   Alt passes clicks to the program (`pointer.rs` asks
//!   [`TerminalView::ceteris_link_mouse_to_program`]).
//!
//! Held text lives in a per pane global so it survives a reconnect (the view
//! stays; only the connection is replaced). Local panes never enter here.

use std::collections::HashMap;
use std::time::Duration;

use gpui::{AnyElement, Context, Global, IntoElement as _, ParentElement as _, Styled as _, div, px};
use gpui_component::ActiveTheme as _;
use pebrel_terminal::grid::Dimensions as _;
use pebrel_terminal::index::{Column, Line, Point};
use pebrel_terminal::term::TermMode;

use super::TerminalView;
use crate::ceteris::link::connections;
use crate::ceteris::link::type_ahead::{self, SUBMIT_DELAY_MS, TypeAhead, Write};

const PASTE_START: &str = "\x1b[200~";
const PASTE_END: &str = "\x1b[201~";

#[derive(Default)]
struct HeldInput(HashMap<u64, TypeAhead>);
impl Global for HeldInput {}

/// How long the long paste pill waits for the agent at most.
const PILL_LIMIT: Duration = Duration::from_secs(20);

/// A long paste on its way (2026-11-22, option D). The pill stays until the
/// agent draws a new paste marker, not merely until the bytes left: over a
/// slow link the send finishes long before the agent shows anything
/// (Electron fix/paste-loader-visible).
struct PastePill {
    lines: usize,
    since: std::time::Instant,
    /// Paste markers on screen when the paste left.
    markers: usize,
}

#[derive(Default)]
struct PastePills(HashMap<u64, PastePill>);
impl Global for PastePills {}

/// Claude Code folds a long paste into `[Pasted text #1 +N lines]`, Codex
/// into `[Pasted Content N chars]`.
pub(super) fn paste_markers(screen: &str) -> usize {
    screen.matches("[Pasted text").count() + screen.matches("[Pasted Content").count()
}

/// What the screen says about typing into this pane right now.
struct Screen {
    ready: bool,
    bracketed: bool,
    markers: usize,
}

impl TerminalView {
    pub(super) fn ceteris_link_pane(&self) -> bool {
        connections::is_remote(self.pane_id)
    }

    /// On a Link pane, clicks reach the program only with Alt held; a plain
    /// drag selects here (the selection is local, the screen is local).
    pub(super) fn ceteris_link_mouse_to_program(&self, mods: &gpui::Modifiers) -> Option<bool> {
        self.ceteris_link_pane().then(|| mods.alt && self.term_mode().intersects(TermMode::MOUSE_MODE))
    }

    fn ceteris_link_screen(&self) -> Screen {
        let Some(session) = &self.session else { return Screen { ready: false, bracketed: false, markers: 0 } };
        let term = session.term.lock();
        let lines = term.screen_lines();
        let columns = term.columns();
        if lines == 0 || columns == 0 {
            return Screen { ready: false, bracketed: false, markers: 0 };
        }
        let rows: Vec<String> = (0..lines as i32)
            .map(|line| {
                let start = Point::new(Line(line), Column(0));
                let end = Point::new(Line(line), Column(columns - 1));
                term.bounds_to_string(start, end).trim_end().to_owned()
            })
            .collect();
        let cursor = term.grid().cursor.point.line.0.max(0) as usize;
        let mode = *term.mode();
        Screen {
            ready: type_ahead::agent_prompt_ready(&rows, cursor, mode.contains(TermMode::ALT_SCREEN)),
            bracketed: mode.contains(TermMode::BRACKETED_PASTE),
            markers: rows.iter().map(|row| paste_markers(row)).sum(),
        }
    }

    /// Takes bytes on their way to a Link pane and returns what to send now.
    pub(super) fn ceteris_link_filter(&mut self, bytes: Vec<u8>, cx: &mut Context<Self>) -> Vec<u8> {
        let Ok(data) = String::from_utf8(bytes.clone()) else { return bytes };
        let screen = self.ceteris_link_screen();
        let names = crate::gpui_shell::config::ceteris(cx)
            .filter(|c| c.name_commands.enabled)
            .map(|c| c.name_commands.commands.clone())
            .unwrap_or_default();
        let pane = self.pane_id;
        if cx.try_global::<HeldInput>().is_none() {
            cx.set_global(HeldInput::default());
        }
        let held = cx.global_mut::<HeldInput>().0.entry(pane).or_default();
        if !screen.ready && !held.is_live() {
            // An approval prompt or a shell: keys go at once, held text waits.
            return bytes;
        }
        let pasted = data.strip_prefix(PASTE_START).and_then(|d| d.strip_suffix(PASTE_END));
        let writes = match pasted {
            Some(text) if type_ahead::is_long_paste(text) && !held.is_live() => {
                let mut writes = held.before_immediate_paste();
                writes.push(Write::Key(data.clone()));
                let pill = PastePill {
                    lines: type_ahead::pasted_line_count(text),
                    since: std::time::Instant::now(),
                    markers: screen.markers,
                };
                if cx.try_global::<PastePills>().is_none() {
                    cx.set_global(PastePills::default());
                }
                cx.global_mut::<PastePills>().0.insert(pane, pill);
                // Redraw once the limit passes, so a pill never outstays it.
                cx.spawn(async move |view, cx| {
                    cx.background_executor().timer(PILL_LIMIT).await;
                    let _ = view.update(cx, |_, cx| cx.notify());
                })
                .detach();
                writes
            },
            _ => held.feed(&data, &names),
        };
        let mut out = Vec::new();
        let mut submit = false;
        for write in writes {
            match write {
                Write::Key(key) => out.extend_from_slice(key.as_bytes()),
                Write::Text(text) => out.extend(typed(&text, screen.bracketed)),
                Write::Submit(text) => {
                    out.extend(typed(&text, screen.bracketed));
                    submit = true;
                },
            }
        }
        if submit {
            cx.spawn(async move |view, cx| {
                cx.background_executor().timer(Duration::from_millis(SUBMIT_DELAY_MS)).await;
                let _ = view.update(cx, |view, _| view.write_bytes(b"\r".to_vec()));
            })
            .detach();
        }
        cx.notify();
        out
    }

    /// The held text over the cursor: wrapped to the pane from the cursor
    /// column, growing upward when there is no room below (item 12).
    /// Everything Link draws over a remote pane.
    pub(super) fn ceteris_link_overlay(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if !self.ceteris_link_pane() {
            return Vec::new();
        }
        self.ceteris_link_held_text(cx).into_iter().chain(self.ceteris_link_paste_pill(cx)).collect()
    }

    /// "Sending N lines" until the agent draws the paste or the limit passes.
    fn ceteris_link_paste_pill(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let pill = cx.try_global::<PastePills>()?.0.get(&self.pane_id)?;
        let (lines, since, before) = (pill.lines, pill.since, pill.markers);
        if since.elapsed() >= PILL_LIMIT || self.ceteris_link_screen().markers > before {
            cx.global_mut::<PastePills>().0.remove(&self.pane_id);
            return None;
        }
        let language = crate::gpui_shell::config::ui_language(cx);
        let text = language.format(
            crate::i18n::Message::CeterisLinkSendingLines,
            &[("lines", &lines.to_string())],
        );
        let theme = cx.theme();
        Some(
            div()
                .absolute()
                .left(px(16.0))
                .bottom(px(12.0))
                .px(px(12.0))
                .py(px(6.0))
                .rounded(px(8.0))
                .bg(theme.secondary)
                .text_color(theme.secondary_foreground)
                .text_sm()
                .shadow_md()
                .child(text)
                .into_any_element(),
        )
    }

    fn ceteris_link_held_text(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let text = cx.try_global::<HeldInput>()?.0.get(&self.pane_id)?.text().to_owned();
        if text.is_empty() || !self.ceteris_link_screen().ready {
            return None;
        }
        let cell = f32::from(self.cell_width).max(1.0);
        let line_height = self.line_height;
        let anchor = self.ime_bounds;
        let left = anchor.origin.x - self.origin.x;
        let cursor_top = anchor.origin.y - self.origin.y;
        let cols_left = ((self.cols as f32) - f32::from(left) / cell).max(8.0) as usize;
        let lines = wrap_cells(&text, cols_left);
        let height = line_height * lines.len() as f32;
        let rows_below = (self.rows as f32 - f32::from(cursor_top) / f32::from(line_height)).max(1.0);
        // Grow upward when the text would run past the bottom of the pane.
        let top = if lines.len() as f32 > rows_below { cursor_top + line_height - height } else { cursor_top };
        let theme = cx.theme();
        let (bg, fg, caret) = (theme.background, theme.foreground, theme.primary);
        let last = lines.len().saturating_sub(1);
        Some(
            div()
                .absolute()
                .left(left)
                .top(top)
                .bg(bg)
                .text_color(fg)
                .font_family(theme.mono_font_family.clone())
                .children(lines.into_iter().enumerate().map(|(ix, line)| {
                    div()
                        .h(line_height)
                        .flex()
                        .items_center()
                        .child(line)
                        .when_some_caret(ix == last, caret, line_height)
                }))
                .into_any_element(),
        )
    }
}

/// Text to type: lines go as one bracketed paste when the program asked for
/// bracketed paste, so the agent keeps them in one message.
fn typed(text: &str, bracketed: bool) -> Vec<u8> {
    if text.contains('\n') && bracketed {
        format!("{PASTE_START}{text}{PASTE_END}").into_bytes()
    } else {
        text.replace('\n', "\r").into_bytes()
    }
}

/// Splits `text` into rows of at most `width` cells; wide (CJK) characters
/// take two cells and never split.
pub(super) fn wrap_cells(text: &str, width: usize) -> Vec<String> {
    let width = width.max(2);
    let mut rows = Vec::new();
    for line in text.split('\n') {
        let mut row = String::new();
        let mut used = 0;
        for ch in line.chars() {
            let w = unicode_width::UnicodeWidthChar::width(ch).unwrap_or(0);
            if used + w > width {
                rows.push(std::mem::take(&mut row));
                used = 0;
            }
            row.push(ch);
            used += w;
        }
        rows.push(row);
    }
    rows
}

trait Caret {
    fn when_some_caret(self, show: bool, color: gpui::Hsla, height: gpui::Pixels) -> Self;
}

impl Caret for gpui::Div {
    fn when_some_caret(self, show: bool, color: gpui::Hsla, height: gpui::Pixels) -> Self {
        if show { self.child(div().w(px(2.0)).h(height * 0.8).bg(color)) } else { self }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn wrapping_counts_cells_and_keeps_wide_characters_whole() {
        assert_eq!(super::wrap_cells("abcdef", 4), ["abcd", "ef"]);
        assert_eq!(super::wrap_cells("中文字", 4), ["中文", "字"]);
        assert_eq!(super::wrap_cells("a\nb", 10), ["a", "b"]);
        assert_eq!(super::typed("a\nb", true), b"\x1b[200~a\nb\x1b[201~");
        assert_eq!(super::typed("a\nb", false), b"a\rb");
    }

    #[test]
    fn paste_markers_of_claude_and_codex_are_counted() {
        assert_eq!(super::paste_markers("> [Pasted text #1 +12 lines] and [Pasted text #2 +4 lines]"), 2);
        assert_eq!(super::paste_markers("[Pasted Content 1024 chars]"), 1);
        assert_eq!(super::paste_markers("pasted text"), 0);
    }
}

//! Visible-block-scoped language picker and code clipboard actions.
use super::*;
use gpui::{ClipboardItem, FocusHandle, Hsla, Window};
use gpui_component::text::{MarkdownExtensions, MarkdownNode, TextView, TextViewStyle};

use super::super::ceteris::language_picker::{LanguageChosen, LanguagePicker};
use super::super::copy_feedback::CopyFeedback;

#[derive(Clone)]
pub(super) struct CodeSpec {
    pub source: SharedString,
    pub language: Option<SharedString>,
    pub span: Option<(usize, usize)>,
}

struct CodeLanguage {
    picker: Entity<LanguagePicker>,
    controls_focus: FocusHandle,
    plain: SharedString,
    copy_feedback: Entity<CopyFeedback>,
    _copy_feedback_subscription: Subscription,
    span: Option<(usize, usize)>,
    _subscriptions: [Subscription; 2],
    content: Entity<TextViewState>,
    markdown: String,
}

/// Colors used by the approved code-block prototype. The light
/// values are the Paper prototype's actual roles; the dark values are its
/// Nord companion roles. Keeping these roles together prevents the code block
/// from falling back to a generic component card when the surrounding theme
/// changes.
#[derive(Clone, Copy)]
struct CodeUiColors {
    ink: Hsla,
    code: Hsla,
    hover: Hsla,
}

fn code_ui_colors(cx: &App) -> CodeUiColors {
    let theme = cx.theme();
    CodeUiColors {
        ink: super::super::theme::code_block_foreground(cx),
        code: super::super::theme::code_block_background(cx),
        hover: theme.list_hover,
    }
}

fn standalone_markdown(code: &CodeSpec) -> String {
    let longest = code.source.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat(3.max(longest + 1));
    format!("{fence}{}\n{}\n{fence}", code.language.as_deref().unwrap_or(""), code.source)
}

/// Construct once per visible root block, not once per frame: extension revisions
/// participate in the Markdown parse cache's identity.
pub(super) fn extensions(
    base: MarkdownExtensions,
    owner: gpui::WeakEntity<TextFileView>,
    block: usize,
) -> MarkdownExtensions {
    base.block_parser(|node, parse| {
        let markdown::mdast::Node::Code(code) = node else { return None };
        // Keep scientific fenced-block ownership with the existing renderer.
        if matches!(code.lang.as_deref(), Some("math" | "latex" | "tex")) {
            return None;
        }
        let position = node.position()?;
        let spec = CodeSpec {
            source: code.value.clone().into(),
            language: code.lang.clone().map(Into::into),
            span: Some((
                position.start.offset + parse.offset(),
                position.end.offset + parse.offset(),
            )),
        };
        Some(
            MarkdownNode::new("pebrel-code-block", spec)
                .text(code.value.clone())
                .markdown(parse.node_source(node).unwrap_or_default().to_owned()),
        )
    })
    .block_renderer("pebrel-code-block", move |node, window, cx| {
        let spec = node.data::<CodeSpec>().expect("registered code block data").clone();
        let hover_group = format!("code-{block}-{}", spec.span.map_or(0, |span| span.0)).into();
        render(owner.clone(), block, spec, hover_group, window, cx)
    })
}

pub(super) fn render(
    owner: gpui::WeakEntity<TextFileView>,
    block: usize,
    mut code: CodeSpec,
    hover_group: SharedString,
    window: &mut Window,
    cx: &mut App,
) -> gpui::AnyElement {
    if let Some((start, _)) = code.span
        && let Some(language) = owner
            .upgrade()
            .and_then(|view| view.read(cx).preview_code_languages.get(&(block, start)).cloned())
    {
        code.language = Some(language);
    }
    render_with_input(owner, block, code, hover_group, None, window, cx)
}

pub(super) fn render_with_input(
    owner: gpui::WeakEntity<TextFileView>,
    block: usize,
    code: CodeSpec,
    hover_group: SharedString,
    input: Option<gpui::AnyElement>,
    window: &mut Window,
    cx: &mut App,
) -> gpui::AnyElement {
    let language = super::super::config::ui_language(cx);
    let markdown = standalone_markdown(&code);
    let plain = SharedString::from(language.text(Message::MarkdownPlainText));
    let current = code
        .language
        .clone()
        .filter(|value| !matches!(value.as_ref(), "" | "text" | "plaintext"))
        .unwrap_or_else(|| plain.clone());
    let span = code.span;
    let state = window.use_keyed_state(
        ("code-language-picker", span.map_or(0, |span| span.0)),
        cx,
        |window, cx| {
            let picker = cx.new(|cx| {
                LanguagePicker::new(plain.clone(), current.clone(), px(32.0), window, cx)
            });
            let subscription = cx.subscribe_in(
                &picker,
                window,
                move |state: &mut CodeLanguage, _, LanguageChosen(choice), window, cx| {
                    let Some((start, end)) = state.span else { return };
                    let plain = *choice == state.plain
                        || matches!(choice.as_ref(), "text" | "plaintext");
                    let choice = if plain { "" } else { choice.as_ref() };
                    let _ = owner.update(cx, |view, cx| {
                        view.set_preview_language(block, start, end, choice, window, cx)
                    });
                },
            );
            let picker_subscription = cx.observe(&picker, |_, _, cx| cx.notify());
            let content = cx.new(|cx| TextViewState::markdown(&markdown, cx));
            let copy_feedback = cx.new(|_| CopyFeedback::new());
            let copy_feedback_subscription =
                cx.observe_in(&copy_feedback, window, |_, _, _, cx| cx.notify());
            CodeLanguage {
                picker,
                controls_focus: cx.focus_handle(),
                plain,
                copy_feedback,
                _copy_feedback_subscription: copy_feedback_subscription,
                span,
                _subscriptions: [subscription, picker_subscription],
                content,
                markdown: markdown.clone(),
            }
        },
    );
    // Spans can move after changing a fence; callbacks use the current frame's span.
    state.update(cx, |state, cx| {
        state.span = span;
        state.picker.update(cx, |picker, cx| picker.set_current(current, cx));
        if state.markdown != markdown {
            state.content.update(cx, |content, cx| content.set_text(&markdown, cx));
            state.markdown = markdown;
        }
    });
    let content = state.read(cx).content.clone();
    let picker = state.read(cx).picker.clone();
    let picker_open = picker.read(cx).is_open();
    let controls_focus = state.read(cx).controls_focus.clone();
    let keyboard_active =
        controls_focus.contains_focused(window, cx) && window.last_input_was_keyboard();
    let copy_feedback = state.read(cx).copy_feedback.clone();
    let copied = copy_feedback.read(cx).is_copied();
    let source = code.source;
    let colors = code_ui_colors(cx);
    let mut surface = div()
        .id("code-surface")
        .px(px(crate::display::ui::tokens::space::M))
        .pt(px(40.0))
        .pb(px(16.0))
        .rounded(px(reader_presentation::CODE_RADIUS))
        .bg(colors.code)
        .text_color(colors.ink)
        .text_size(px(13.0))
        .line_height(gpui::relative(1.8))
        .whitespace_nowrap()
        .overflow_x_scroll();
    let style = TextViewStyle {
        code_block: surface.style().clone(),
        highlight_theme: cx.theme().highlight_theme.clone(),
        is_dark: cx.theme().is_dark(),
        ..Default::default()
    };
    v_flex()
        .relative()
        .group(hover_group.clone())
        .track_focus(&controls_focus)
        .w_full()
        .min_w_0()
        .debug_selector(|| "pebrel-code-block".to_owned())
        .child(div().w_full().min_w_0().debug_selector(|| "pebrel-code-text".to_owned()).child(
            if let Some(input) = input {
                div()
                    .w_full()
                    .min_w_0()
                    .px(px(crate::display::ui::tokens::space::M))
                    .pt(px(40.0))
                    .pb(px(16.0))
                    .rounded(px(reader_presentation::CODE_RADIUS))
                    .bg(colors.code)
                    .text_color(colors.ink)
                    .child(input)
                    .into_any_element()
            } else {
                TextView::new(&content)
                    .w_full()
                    .min_w_0()
                    .max_w_full()
                    .selectable(true)
                    .scrollable(false)
                    .style(style)
                    .into_any_element()
            },
        ))
        .child(
            h_flex()
                .debug_selector(|| "markdown-code-toolbar".to_owned())
                .absolute()
                // 4 from the block's top, left and right edges, so the language label (12 in
                // the trigger) starts at 16 like the code below it.
                .top(px(crate::display::ui::tokens::space::INSET))
                .left(px(crate::display::ui::tokens::space::INSET))
                .right(px(crate::display::ui::tokens::space::INSET))
                .justify_between()
                .opacity(if picker_open || copied || keyboard_active { 1.0 } else { 0.0 })
                .group_hover(hover_group, |bar| bar.opacity(1.0))
                .child(picker)
                .child(div().debug_selector(|| "markdown-copy-code".to_owned()).child({
                    let feedback = copy_feedback.clone();
                    let button = Button::new("copy-code")
                        .custom(
                            gpui_component::button::ButtonCustomVariant::new(cx)
                                .hover(colors.hover)
                                .active(colors.hover),
                        )
                        .size(px(32.0))
                        .rounded(px(crate::display::ui::tokens::radius::CHIP))
                        .icon(if copied { IconName::Check } else { IconName::Copy })
                        .aria_label(language.text(Message::EditorCopyCode))
                        .tooltip(language.text(Message::EditorCopyCode))
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            cx.write_to_clipboard(ClipboardItem::new_string(source.to_string()));
                            feedback.update(cx, |feedback, cx| feedback.mark_copied(cx));
                        });
                    div()
                        .when(copied, |control| {
                            control.debug_selector(|| "markdown-copy-code-success".to_owned())
                        })
                        .child(button)
                })),
        )
        .into_any_element()
}

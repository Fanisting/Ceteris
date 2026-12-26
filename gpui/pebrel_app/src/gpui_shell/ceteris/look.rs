//! Ceteris shape language on Pebrel's widgets: option B "concentric soft"
//! (user pick 2026-12-13). Cards 16, menus 12, controls 10, menu rows 8; card
//! padding 20 on every side. Numbers live in `display::ui::tokens`; this file
//! names them for Ceteris widgets. Spec: `docs/gpui-port/shape-spacing.md`.
//!
//! Hook: `theme.rs` calls [`apply_shape`] once after it sets Pebrel's own
//! radii, so gpui-component buttons, inputs, selects and switches take the
//! Ceteris block radius without any Pebrel widget being rewritten. Ceteris
//! widgets read [`BLOCK_RADIUS`] instead of writing their own numbers.
//!
//! Pebrel's terminal card radius (`pane_card_radius`) and its title bar are not
//! touched: they are layout geometry Pebrel already tunes per theme.
//!
//! Do not set colours here; the themes port owns colour tables.

use gpui::{Pixels, px};

/// Control radius (option B, `tokens::radius::CONTROL`): buttons, fields,
/// chips, pebbles, tabs, sidebar rows, the split view button.
pub(crate) const BLOCK_RADIUS: f32 = crate::display::ui::tokens::radius::CONTROL;
/// Menus, popovers and dropdowns (Pebrel's `radius_lg`).
pub(crate) const MENU_RADIUS: f32 = crate::display::ui::tokens::radius::OVERLAY;
/// Cards: notices, the name card, dialogs, settings groups, new tab cards.
pub(crate) const CARD_RADIUS: f32 = crate::display::ui::tokens::radius::SURFACE;
/// Rows inside a menu or popover, and tooltips.
pub(crate) const ITEM_RADIUS: f32 = crate::display::ui::tokens::radius::ITEM;
/// How far a smooth corner reaches along its edges, in radii (`SMOOTH_REACH`
/// in `third_party/gpui_windows/src/shaders.hlsl`; keep both equal). Anything
/// that fills the space behind a corner, or starts below one, uses this.
#[cfg(windows)]
pub(crate) const CORNER_REACH: f32 = 1.5;
#[cfg(not(windows))]
pub(crate) const CORNER_REACH: f32 = 1.0;
/// Padding of a card on all four sides.
pub(crate) const CARD_PAD: f32 = crate::display::ui::tokens::space::CARD;
/// Gap between a card's title row and what follows it.
pub(crate) const TITLE_GAP: f32 = crate::display::ui::tokens::space::S;
/// Gap between blocks inside a card (field, text, action row).
pub(crate) const BLOCK_GAP: f32 = crate::display::ui::tokens::space::M;
/// Text size of block labels and titles (13 px in the Electron build).
pub(crate) const BLOCK_TEXT: f32 = 13.0;
/// An icon beside a label in a row or chip: chevrons, folders, back, warnings
/// (user, 2026-12-25: 12 and 14 px read as too small next to the text).
pub(crate) const ROW_ICON: f32 = 16.0;
/// The glyph of a button that is only an icon, as in the title bar.
pub(crate) const BUTTON_ICON: f32 = 18.0;
/// Height of the small controls in the sidebar: filter chips, the back
/// button, the `CC [model] [effort]` buttons and the header's icon buttons.
pub(crate) const CHIP: f32 = 28.0;

/// The bottom button row of a terminal tab: split layout buttons on the
/// right (`workspace/ceteris_layout.rs`), the agent's model, effort and bell on
/// the left (`terminal/view/ceteris_model.rs`). Same height, same baseline.
pub(crate) const BAR_BUTTON: f32 = 30.0;
/// Height of what is seen in that row: the split drawings and the outlines of
/// the model, effort and bell buttons, centred in the [`BAR_BUTTON`] row
/// (user, 2026-12-26: the outlines must not be taller than the drawings).
pub(crate) const BAR_MARK: f32 = 20.0;
/// Gap between the row and the pane's side edges.
pub(crate) const BAR_INSET_X: f32 = 8.0;
/// Gap between the row and the pane's bottom edge.
pub(crate) const BAR_INSET_BOTTOM: f32 = 6.0;
/// Space kept free under the terminal text, so the row covers no line of it.
pub(crate) const BAR_STRIP: f32 = BAR_INSET_BOTTOM + BAR_BUTTON + 2.0;
/// Bottom offset of anything that floats over the lower part of a pane
/// (next prompt chip, Link pill, notice stack): the button row plus 8, so it
/// never covers the row (shape-spacing.md, spacing rule 5).
pub(crate) const ABOVE_BAR: f32 = BAR_INSET_BOTTOM + BAR_BUTTON + 8.0;

/// An icon that stands beside a label: [`ROW_ICON`] big. `items_center` on the
/// row is all it needs: the renderer centres text on its capitals
/// (`third_party/gpui_windows`), so never nudge an icon or a label by hand.
pub(crate) fn row_icon(icon: gpui_component::IconName) -> gpui_component::Icon {
    use gpui_component::Sizable as _;
    gpui_component::Icon::new(icon).with_size(px(ROW_ICON))
}

/// The block radius as GPUI pixels, for `.rounded(...)`.
pub(crate) fn block_radius() -> Pixels {
    px(BLOCK_RADIUS)
}

/// The card radius as GPUI pixels.
pub(crate) fn card_radius() -> Pixels {
    px(CARD_RADIUS)
}

/// Corner of a block under 28 px high, or of one set 4 px inside a control
/// (option B, `tokens::radius::CHIP`). At [`BLOCK_RADIUS`] such a block turns
/// into a pill beside neighbours that are not.
pub(crate) fn small_radius() -> Pixels {
    px(crate::display::ui::tokens::radius::CHIP)
}

/// The menu row radius as GPUI pixels.
pub(crate) fn item_radius() -> Pixels {
    px(ITEM_RADIUS)
}

/// A context menu arriving (Silk, 240 ms): it fades in while drifting down
/// 6 px into place. Only a move, never a scale: a scale would change the size
/// the anchored menu measures for edge snapping. The animated element is new
/// each time a menu opens, so every opening plays. Reduced motion shows the
/// menu at once.
pub(crate) fn menu_enter(
    id: &'static str,
    menu: impl gpui::IntoElement + 'static,
    cx: &gpui::App,
) -> gpui::AnyElement {
    use gpui::{AnimationExt as _, IntoElement as _, ParentElement as _, Styled as _};
    let body = gpui::div().child(menu);
    if cx.reduce_motion() {
        return body.into_any_element();
    }
    let drift = crate::gpui_shell::motion::DRIFT;
    body.relative()
        .with_animation(
            id,
            gpui::Animation::new(MENU_IN).with_easing(crate::gpui_shell::motion::silk),
            move |body, t| body.opacity(t).top(px(-drift * (1.0 - t))),
        )
        .into_any_element()
}

/// The layer of a context menu anchored at a point, above the window
/// (`deferred` at `priority`). While `open` is set the menu shows through
/// [`menu_enter`], wrapped by `wrap` (ids, debug selectors). Once `open` goes
/// back to `None` the last menu stays for [`crate::gpui_shell::motion::EXIT`],
/// fading out, unwrapped and covered so it takes no clicks; then the layer is
/// gone. `window_id` and `id` name the menu, so windows never share one.
pub(crate) fn menu_layer(
    window_id: u64,
    id: &'static str,
    open: Option<(gpui::Point<Pixels>, gpui::AnyView)>,
    priority: usize,
    wrap: impl FnOnce(gpui::AnyElement) -> gpui::AnyElement,
    cx: &gpui::App,
) -> Option<gpui::AnyElement> {
    use gpui::{
        AnimationExt as _, InteractiveElement as _, IntoElement as _, ParentElement as _,
        Styled as _,
    };
    let now = std::time::Instant::now();
    let shown = SHOWN_MENUS.with_borrow_mut(|shown| {
        let key = (window_id, id);
        match &open {
            Some((position, menu)) => {
                shown.insert(key, ShownMenu { position: *position, menu: menu.clone(), closed: None });
                None
            },
            None => {
                let last = shown.get_mut(&key)?;
                let closed = *last.closed.get_or_insert(now);
                if cx.reduce_motion()
                    || now.saturating_duration_since(closed) >= crate::gpui_shell::motion::EXIT
                {
                    shown.remove(&key);
                    return None;
                }
                Some((last.position, last.menu.clone(), closed))
            },
        }
    });
    let layer = |body: gpui::AnyElement, position| {
        gpui::deferred(
            gpui::anchored()
                .position(position)
                .snap_to_window_with_margin(px(8.0))
                .anchor(gpui::Anchor::TopLeft)
                .child(body),
        )
        .with_priority(priority)
        .into_any_element()
    };
    if let Some((position, menu)) = open {
        return Some(layer(wrap(menu_enter(id, menu, cx)), position));
    }
    let (position, menu, closed) = shown?;
    let leaving = gpui::div()
        .relative()
        .child(menu)
        // Covers the fading menu: a click there must not run a dismissed item.
        .child(gpui::div().absolute().inset_0().occlude())
        // One more frame after the fade, so the layer is dropped (and its cover
        // with it) without waiting for some other redraw.
        .child(
            gpui::canvas(|_, window, _| window.request_animation_frame(), |_, _, _, _| {})
                .absolute()
                .size_0(),
        )
        .with_animation(
            gpui::ElementId::NamedInteger(
                format!("{id}-leaving").into(),
                closed.duration_since(MENU_EPOCH.with(|epoch| *epoch)).as_millis() as u64,
            ),
            gpui::Animation::new(crate::gpui_shell::motion::EXIT)
                .with_easing(crate::gpui_shell::motion::silk_exit),
            |body, t| body.opacity(1.0 - t),
        )
        .into_any_element();
    Some(layer(leaving, position))
}

struct ShownMenu {
    position: gpui::Point<Pixels>,
    menu: gpui::AnyView,
    /// When `open` first came back `None`.
    closed: Option<std::time::Instant>,
}

thread_local! {
    /// The last menu each `menu_layer` showed, kept for its fade out.
    static SHOWN_MENUS: std::cell::RefCell<
        std::collections::HashMap<(u64, &'static str), ShownMenu>,
    > = std::cell::RefCell::new(std::collections::HashMap::new());
    /// Zero point for the fade's element id, so each close gets a new one.
    static MENU_EPOCH: std::time::Instant = std::time::Instant::now();
}

/// The settings page column arriving when the page changes (Silk, 240 ms):
/// a fade only. No drift: rows must stay where the pointer and the layout
/// tests measure them. `id` carries the page, so a new page starts a new
/// one. Animates the column itself, not a wrapper: a wrapping block div would
/// stretch to full width and undo the column's `items_center`, which pushed
/// centered pages to the left. Never used on the terminal: its focus and
/// output must not wait for motion.
pub(crate) fn page_enter(
    id: impl Into<gpui::ElementId>,
    body: gpui::Div,
    cx: &gpui::App,
) -> gpui::AnyElement {
    use gpui::{AnimationExt as _, IntoElement as _, Styled as _};
    if cx.reduce_motion() {
        return body.into_any_element();
    }
    body.with_animation(
        id,
        gpui::Animation::new(PAGE_IN).with_easing(crate::gpui_shell::motion::silk),
        |body, t| body.opacity(t),
    )
    .into_any_element()
}

/// Silk arrival times of menus and settings pages (a little under the 280 ms
/// of larger things, since both are small and frequent).
const MENU_IN: std::time::Duration = std::time::Duration::from_millis(240);
const PAGE_IN: std::time::Duration = std::time::Duration::from_millis(240);

/// Ceteris notice card shape on Pebrel's toast layer: the card radius and
/// the same padding on all four sides (option B). Called by
/// `toast.rs::push_with_duration`, the single path every notice takes, so
/// update, decision and agent notices all match.
///
/// Notices must not use the component's own title, message or type icon: it
/// pins the icon at 18 px from the top and indents the text 24 px, which only
/// lines up with its own 14 px padding. Build the inside with
/// [`notice_body`] and [`notice_actions`] instead.
pub(crate) fn notice_shape(
    note: gpui_component::notification::Notification,
) -> gpui_component::notification::Notification {
    use gpui::Styled as _;
    note.rounded(card_radius()).p(px(CARD_PAD)).text_size(px(BLOCK_TEXT))
}

/// One text line of a notice: 20 px, so a 16 px icon centres on it.
const NOTICE_LINE: f32 = 20.0;

/// The inside of a notice card: a header row (kind icon, then `title`
/// beside it, wrapping under itself), followed by whatever the caller adds
/// with `.child(...)`. Children after the header sit [`TITLE_GAP`] below it
/// and span the card's full width. End with [`notice_actions`].
pub(crate) fn notice_body(
    kind: gpui_component::notification::NotificationType,
    title: impl Into<gpui::SharedString>,
    cx: &gpui::App,
) -> gpui::Div {
    use gpui::{ParentElement as _, Styled as _};
    use gpui_component::notification::NotificationType;
    use gpui_component::{ActiveTheme as _, Icon, IconName, h_flex, v_flex};
    let (name, color) = match kind {
        NotificationType::Info => (IconName::Info, cx.theme().info),
        NotificationType::Success => (IconName::CircleCheck, cx.theme().success),
        NotificationType::Warning => (IconName::TriangleAlert, cx.theme().warning),
        NotificationType::Error => (IconName::CircleX, cx.theme().danger),
    };
    let header = h_flex()
        .items_start()
        .gap(px(10.0))
        .child(
            h_flex()
                .flex_none()
                .h(px(NOTICE_LINE))
                .items_center()
                .child(Icon::new(name).size(px(16.0)).text_color(color)),
        )
        .child(
            gpui::div()
                .flex_1()
                .min_w_0()
                .line_height(px(NOTICE_LINE))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(title.into()),
        );
    v_flex().w_full().gap(px(TITLE_GAP)).child(header)
}

/// Plain text under a notice header, in the muted text colour.
pub(crate) fn notice_text(text: impl Into<gpui::SharedString>, cx: &gpui::App) -> gpui::Div {
    use gpui::{ParentElement as _, Styled as _};
    use gpui_component::ActiveTheme as _;
    gpui::div()
        .line_height(px(NOTICE_LINE))
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

/// The button row at the bottom of a notice: right aligned, 8 px apart,
/// [`BLOCK_GAP`] below the block above it (the body's own gap is
/// [`TITLE_GAP`], so the row adds the difference). Use default size buttons
/// (32 px), never `.small()`, so every notice has the same row height.
pub(crate) fn notice_actions() -> gpui::Div {
    use gpui::Styled as _;
    gpui_component::h_flex()
        .w_full()
        .justify_end()
        .gap(px(8.0))
        .mt(px(BLOCK_GAP - TITLE_GAP))
}

/// Window frame colour (title bar, sidebar, tab strip) of a theme that names
/// its own: the `shell` anchor of a custom theme definition with explicit UI
/// colours. Ceteris themes map `--color-bg-secondary` there, so Pearl Lapis
/// gets its tinted frame (#bccfed) instead of the panel colour (#f3f8ff).
///
/// Why a hook: Pebrel composes the frame as `panel` over `shell_bg`, and a
/// custom theme's panel is opaque, so `shell` never showed. `None` (built-in
/// Pebrel themes, derived custom themes) keeps Pebrel's composition. Called by
/// `theme.rs::apply_shell_opacity`; the caller applies the opacity.
pub(crate) fn frame_color(chrome: &crate::gpui_shell::theme::ResolvedTheme) -> Option<gpui::Hsla> {
    let definition = chrome.definition()?;
    if definition.ui.derive {
        return None;
    }
    let [r, g, b] = definition.ui.shell;
    Some(
        gpui::Rgba {
            r: f32::from(r) / 255.0,
            g: f32::from(g) / 255.0,
            b: f32::from(b) / 255.0,
            a: 1.0,
        }
        .into(),
    )
}

/// Puts the Ceteris radii on the component theme. Called from `theme.rs` after
/// Pebrel's defaults so it wins; the same values on every theme.
pub(crate) fn apply_shape(theme: &mut gpui_component::Theme) {
    theme.radius = px(BLOCK_RADIUS);
    theme.radius_lg = px(MENU_RADIUS);
}

/// The line height open terminals use now (setting, else theme), from the
/// in-memory settings: render must not read the disk.
fn shown_line_height(cx: &gpui::App) -> Option<f32> {
    cx.try_global::<crate::gpui_shell::config::Settings>()
        .and_then(|settings| settings.theme_line_height)
}

/// Line height chosen in one step of the stepper.
const LINE_HEIGHT_STEP: f32 = 0.1;

/// Next line height from the stepper: `current` (the theme's own when unset,
/// 1.0 for the font's natural height) moved one step, rounded to a tenth and
/// kept in range.
fn stepped_line_height(current: Option<f32>, up: bool) -> f32 {
    use pebrel_settings::ceteris::look::LINE_HEIGHT_RANGE;
    let (low, high) = LINE_HEIGHT_RANGE;
    let base = current.unwrap_or(1.0);
    let next = if up { base + LINE_HEIGHT_STEP } else { base - LINE_HEIGHT_STEP };
    ((next * 10.0).round() / 10.0).clamp(low, high)
}

/// Settings rows on the Ceteris page: the terminal line height stepper.
/// Font family and sizes stay on Pebrel's Appearance page.
pub(crate) fn rows(
    pane: &mut crate::gpui_shell::settings_pane::SettingsPane,
    _window: &mut gpui::Window,
    cx: &mut gpui::Context<crate::gpui_shell::settings_pane::SettingsPane>,
) -> Vec<gpui::AnyElement> {
    use gpui::{IntoElement as _, ParentElement as _, Styled as _};
    use gpui_component::button::{Button, ButtonVariants as _};
    use gpui_component::{Disableable as _, IconName, h_flex};
    use pebrel_settings::ceteris::look::{LINE_HEIGHT_RANGE, LookSettings};

    use crate::i18n::Message;

    let language = crate::gpui_shell::config::ui_language(cx);
    let chosen = pane.runtime.ceteris.look.terminal_line_height;
    let shown = shown_line_height(cx);
    let value = match shown {
        Some(height) => format!("{height:.1}"),
        None => language.text(Message::CeterisLookLineHeightNatural).to_owned(),
    };
    let step = |up: bool| {
        move |pane: &mut crate::gpui_shell::settings_pane::SettingsPane,
              _: &gpui::ClickEvent,
              _: &mut gpui::Window,
              cx: &mut gpui::Context<crate::gpui_shell::settings_pane::SettingsPane>| {
            let shown = shown_line_height(cx);
            let next = stepped_line_height(shown, up);
            pane.persist(&[(LookSettings::LINE_HEIGHT_KEY, format!("{next:.1}"))], cx);
        }
    };
    let (low, high) = LINE_HEIGHT_RANGE;
    let current = shown.unwrap_or(1.0);
    let stepper = h_flex()
        .items_center()
        .gap(px(4.0))
        .child(
            Button::new("ceteris-line-height-smaller")
                .icon(IconName::Minus)
                .ghost()
                .disabled(current <= low)
                .on_click(cx.listener(step(false))),
        )
        .child(gpui::div().w(px(64.0)).text_center().child(value))
        .child(
            Button::new("ceteris-line-height-larger")
                .icon(IconName::Plus)
                .ghost()
                .disabled(current >= high)
                .on_click(cx.listener(step(true))),
        );
    let row = pane
        .row_with_reset(
            language.text(Message::CeterisLookLineHeightLabel),
            language.text(Message::CeterisLookLineHeightDescription),
            chosen.is_some(),
            |pane, _, cx| pane.persist(&[(LookSettings::LINE_HEIGHT_KEY, String::new())], cx),
            stepper,
            cx,
        )
        .into_any_element();
    vec![pane.group(language.text(Message::CeterisLookRowsTitle), cx).child(row).into_any_element()]
}

#[cfg(test)]
mod tests {
    #[test]
    fn explicit_shell_of_a_custom_theme_is_the_frame_and_derived_themes_keep_pebrels() {
        use crate::gpui_shell::theme::ResolvedTheme;
        use pebrel_settings::{ThemeDefinition, ThemeName};
        let mut definition = ThemeDefinition::from_builtin(ThemeName::SilverLight);
        definition.ui.derive = false;
        definition.ui.shell = [0xbc, 0xcf, 0xed];
        definition.ui.background = [0xf3, 0xf8, 0xff];
        let frame = super::frame_color(&ResolvedTheme::custom(definition.clone(), None, None))
            .expect("explicit custom theme has a frame colour");
        let (got, want) = (gpui::Rgba::from(frame), gpui::rgb(0xbccfed));
        for (a, b) in [(got.r, want.r), (got.g, want.g), (got.b, want.b)] {
            assert!((a - b).abs() < 1.0 / 255.0, "{got:?} vs {want:?}");
        }
        definition.ui.derive = true;
        assert!(super::frame_color(&ResolvedTheme::custom(definition, None, None)).is_none());
        assert!(super::frame_color(&ResolvedTheme::builtin(ThemeName::Nord, None)).is_none());
    }

    #[test]
    fn line_height_steps_by_a_tenth_from_the_shown_value_and_stays_in_range() {
        use super::stepped_line_height;
        assert_eq!(stepped_line_height(None, true), 1.1);
        assert_eq!(stepped_line_height(Some(1.25), true), 1.4);
        assert_eq!(stepped_line_height(Some(1.2), false), 1.1);
        assert_eq!(stepped_line_height(Some(1.0), false), 1.0);
        assert_eq!(stepped_line_height(Some(2.0), true), 2.0);
    }

    #[test]
    fn component_theme_takes_the_block_and_menu_radius() {
        let mut theme = gpui_component::Theme::default();
        super::apply_shape(&mut theme);
        assert_eq!(theme.radius, gpui::px(10.0));
        assert_eq!(theme.radius_lg, gpui::px(12.0));
    }
}

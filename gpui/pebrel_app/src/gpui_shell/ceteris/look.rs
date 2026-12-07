//! Ceteris shape language on Pebrel's widgets (md3-look): one radius for every
//! filled or outlined block, the Material 3 menu and dialog corners, and the
//! label size of block titles.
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

/// `--block-radius` in the Electron build: every filled or outlined block
/// (buttons, chips, rows, cards, fields, the split view button).
pub(crate) const BLOCK_RADIUS: f32 = 8.0;
/// `--md-shape-md`: menus, popovers and dropdowns (Pebrel's `radius_lg`).
pub(crate) const MENU_RADIUS: f32 = 12.0;
/// Text size of block labels and titles (13 px in the Electron build).
pub(crate) const BLOCK_TEXT: f32 = 13.0;

/// The bottom button row of a terminal tab: split layout buttons on the
/// right (`workspace/ceteris_layout.rs`), the agent's model and effort on the
/// left (`terminal/view/ceteris_model.rs`). Same height, same baseline.
pub(crate) const BAR_BUTTON: f32 = 30.0;
/// Gap between the row and the pane's side edges.
pub(crate) const BAR_INSET_X: f32 = 8.0;
/// Gap between the row and the pane's bottom edge.
pub(crate) const BAR_INSET_BOTTOM: f32 = 6.0;

/// The block radius as GPUI pixels, for `.rounded(...)`.
pub(crate) fn block_radius() -> Pixels {
    px(BLOCK_RADIUS)
}

/// MD3 emphasized decelerate, `cubic-bezier(0.05, 0.7, 0.1, 1)`: things that
/// enter the screen (menus, a new settings page).
fn decelerate(t: f32) -> f32 {
    crate::motion::cubic_bezier(0.05, 0.7, 0.1, 1.0, t)
}

/// A context menu growing in (`md-menu-in`, 200 ms, fade only: a scale would
/// change the size the anchored menu measures for edge snapping). The fade
/// element is new each time a menu opens, so every opening fades.
/// Reduced motion shows the menu at once.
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
    body.with_animation(
        id,
        gpui::Animation::new(std::time::Duration::from_millis(MENU_FADE_MS))
            .with_easing(decelerate),
        |body, t| body.opacity(t),
    )
    .into_any_element()
}

/// The settings page column fading in when the page changes (150 ms). `id`
/// carries the page, so a new page starts a new fade. Animates the column
/// itself, not a wrapper: a wrapping block div would stretch to full width and
/// undo the column's `items_center`, which pushed centered pages to the left.
/// Never used on the terminal: its focus and output must not wait for motion.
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
        gpui::Animation::new(std::time::Duration::from_millis(PAGE_FADE_MS))
            .with_easing(decelerate),
        |body, t| body.opacity(t),
    )
    .into_any_element()
}

/// `--md-duration-medium` for menus, `--md-duration-short3` for page content.
const MENU_FADE_MS: u64 = 200;
const PAGE_FADE_MS: u64 = 150;

/// Ceteris notice card shape on Pebrel's toast layer (`toasts`): the block
/// radius instead of the menu radius, and 13 px text. Called by
/// `toast.rs::push_with_duration`, the single path every notice takes, so
/// update, decision and agent notices all match. Colours, placement, the
/// three card stack and Pebrel's slide motion stay Pebrel's.
pub(crate) fn notice_shape(
    note: gpui_component::notification::Notification,
) -> gpui_component::notification::Notification {
    use gpui::Styled as _;
    note.rounded(px(BLOCK_RADIUS)).text_size(px(BLOCK_TEXT))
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
        assert_eq!(theme.radius, gpui::px(8.0));
        assert_eq!(theme.radius_lg, gpui::px(12.0));
    }
}

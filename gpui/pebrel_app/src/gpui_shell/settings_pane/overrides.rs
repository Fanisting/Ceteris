//! Reset markers: which settings differ from their factory value, and the
//! value the reset button writes back. Moved out of `settings_pane.rs`, which
//! sits at its line budget; new keys add one arm to `setting_override`.

use super::*;

impl SettingsPane {
    /// 出厂默认值。
    ///
    /// 不手抄一张常量表：空配置文本解析出来的就是默认值本身，和真实加载走
    /// 同一段代码。以后谁调整某个键的默认值，这里自动跟上，不会失配。
    pub(super) fn factory_defaults() -> &'static RuntimeSettings {
        static DEFAULTS: std::sync::OnceLock<RuntimeSettings> = std::sync::OnceLock::new();
        DEFAULTS
            .get_or_init(|| RuntimeSettings::from_raw(&pebrel_settings::RawSettings::from_text("")))
    }

    /// 这一项在这台机器上是否被改过，以及它的出厂值（供 ↶ 还原写回）。
    ///
    /// `None` = 该键不参与脏值标记。自由文本（代理地址、快捷键、字体名）不
    /// 进来：它们没有"默认长什么样"的直觉，标一条线只会让人以为出了错。
    pub(super) fn setting_override(&self, key: &str) -> Option<(bool, String)> {
        let (cur, def) = (&self.runtime, Self::factory_defaults());
        // 布尔键写回 "1"/"0"，与 `persist_keys` 的读侧一致。
        macro_rules! flag {
            ($field:ident) => {
                Some((cur.$field != def.$field, String::from(if def.$field { "1" } else { "0" })))
            };
        }
        // 枚举键写回各自的 `settings_value()`，即配置文件里的记号。
        macro_rules! pick {
            ($field:ident) => {
                Some((cur.$field != def.$field, def.$field.settings_value().to_owned()))
            };
        }
        match key {
            "follow_system_theme" => flag!(follow_system_theme),
            "copy_on_select" => flag!(copy_on_select),
            "focus_follows_mouse" => Some((cur.focus_follows_mouse.is_some(), String::new())),
            "dim_inactive_panes" => flag!(dim_inactive_panes),
            "multiline_paste_confirm" => flag!(multiline_paste_confirm),
            "tab_close_visible" => flag!(tab_close_visible),
            "static_tab_titles" => flag!(static_tab_titles),
            "terminal_proxy" => flag!(terminal_proxy),
            "refresh_environment" => flag!(refresh_environment),
            "powerline" => flag!(powerline),
            "ghost" => flag!(ghost),
            "ai_toasts" => flag!(ai_toasts),
            "ctrl_wheel_font_zoom" => flag!(ctrl_wheel_font_zoom),
            "keep_desktop_size" => flag!(keep_desktop_size),
            "automatic_command_views" => flag!(automatic_command_views),
            "notification_duration" => pick!(notification_duration),
            "cursor_motion" => pick!(cursor_motion),
            "cjk_bold_regular" => flag!(cjk_bold_regular),
            "fetch" => flag!(fetch),
            "keep_session" => flag!(keep_session),
            "restore_session" => flag!(restore_session),
            "resume_ai" => flag!(resume_ai),
            "tray" => flag!(tray),
            "panel_resize" => flag!(panel_resize),
            "background_image_cover_chrome" => flag!(background_image_cover_chrome),
            "background_media_kind" => pick!(background_media_kind),
            "terminal_effect_animation" => Some((
                cur.terminal_effects.animation != def.terminal_effects.animation,
                def.terminal_effects.animation.settings_value().to_owned(),
            )),
            "background_shader_preset" => {
                Some((cur.background_effects.preset() != "off", "off".to_owned()))
            },
            "language" => pick!(language),
            "accept" => pick!(accept),
            "completion_style" => pick!(completion_style),
            "tabs_position" => pick!(tabs_position),
            "tab_reveal" => pick!(tab_reveal),
            "density" => pick!(density),
            "new_tab_position" => pick!(new_tab_position),
            "windowing_behavior" => pick!(windowing_behavior),
            "cell_width_mode" => pick!(cell_width_mode),
            "ligatures" => pick!(ligatures),
            "scrollbar_visibility" => pick!(scrollbar_visibility),
            "scrollback_lines" => Some((
                cur.scrollback_lines != def.scrollback_lines,
                def.scrollback_lines.to_string(),
            )),
            "vcs_display" => pick!(vcs_display),
            "bell" => pick!(bell),
            "blur" => pick!(blur),
            "ssh_proxy_mode" => pick!(ssh_proxy_mode),
            // 光标两项是 Option：形状未写时沿用 Term 默认；闪烁未写时按产品默认 true。
            // 还原写空串即回到各自的缺省语义，而不是写一个"看起来一样"的显式值。
            "cursor_shape" => Some((cur.cursor_shape != def.cursor_shape, String::new())),
            "cursor_blink" => Some((
                effective_cursor_blink(cur.cursor_blink)
                    != effective_cursor_blink(def.cursor_blink),
                String::new(),
            )),
            _ => crate::gpui_shell::ceteris::settings::setting_override(key, cur, def),
        }
    }
}

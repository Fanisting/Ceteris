//! The bell right of the model and effort buttons of an agent pane (ADR-048,
//! Electron `AgentModelControls.tsx`): it turns "notify when done" on or
//! off for this tab. Lit (ringing) when on, crossed out when off. Hidden
//! while the master switch in Settings is off, as Electron does.
//!
//! The bell state lives on the pane (`ceteris_done.bell`, restored with the
//! tab); the tab menu item toggles the same flag. Do not decide here whether
//! a finish notifies: `ceteris::done_notify` and the workspace do.

use gpui::{
    AnyElement, Context, IntoElement as _, ParentElement as _, SharedString, Styled as _, div, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::{ActiveTheme as _, Icon, Sizable as _};

use super::TerminalView;
use crate::gpui_shell::assets::nav;
use crate::gpui_shell::ceteris::look;
use crate::i18n::Message;

/// The bell inside its outline.
const BELL_ICON: f32 = 14.0;

impl TerminalView {
    /// The pane runs an agent Ceteris can notify about.
    fn ceteris_bell_agent(&self) -> Option<crate::ai_agents::AgentKind> {
        if self.exited.is_some() {
            return None;
        }
        self.running_program.as_deref().and_then(crate::ai_agents::AgentKind::parse)
    }

    /// The bell button, or `None` when the pane runs no agent or done
    /// notifications are off in Settings.
    pub(super) fn ceteris_bell_button(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let agent = self.ceteris_bell_agent()?;
        let enabled = crate::gpui_shell::config::ceteris(cx)
            .is_some_and(|ceteris| ceteris.agent_notices.notify_enabled);
        if !enabled {
            return None;
        }
        let language = crate::gpui_shell::config::ui_language(cx);
        let bell = self.ceteris_done.bell;
        let (icon, tip) = if bell {
            (nav::BELL_RING, Message::CeterisNoticesBellOnTip)
        } else {
            (nav::BELL_OFF, Message::CeterisNoticesBellOffTip)
        };
        let theme = cx.theme();
        let id = SharedString::from(format!("ceteris-tab-bell-{}", self.pane_id));
        let button = Button::new(id)
            .outline()
            .h(px(look::BAR_MARK))
            .w(px(look::BAR_MARK + 6.0))
            .px_0()
            .rounded(look::small_radius())
            // The same outline on or off, like its neighbours: the colour marks it on.
            .child(crate::gpui_shell::ceteris::switch_motion::arrive(
                icon,
                div().child(
                    Icon::default()
                        .path(icon)
                        .with_size(px(BELL_ICON))
                        .text_color(if bell { theme.primary } else { theme.muted_foreground }),
                ),
                0.0,
                2.0,
                cx,
            ))
            .tooltip(language.text(tip))
            .on_click(cx.listener(move |view, _, window, cx| {
                view.set_ceteris_bell(!bell, cx);
                log::info!("ceteris bell: pane={} on={}", view.pane_id, !bell);
                if !bell {
                    crate::gpui_shell::toast::toast(
                        window,
                        cx,
                        crate::gpui_shell::toast::ToastKind::Success,
                        language.format(
                            Message::CeterisNoticesBellOnToast,
                            &[("agent", agent.display_name())],
                        ),
                    );
                }
            }));
        Some(button.into_any_element())
    }
}

//! Ceteris tmux policy of one SSH host in the host editor (Electron profile
//! fields `tmuxMode` and `tmuxOnMissing`, `features/ssh-tmux.md`). With tmux
//! on, a tab opened in one of the host's remote folders attaches to the
//! folder's tmux session or creates it (`ceteris::remote_launch`).
//!
//! Do not build shell text here; this only edits the draft.

use super::editor::editor_hint;
use super::*;
use crate::ceteris::remote_profile::{TmuxMode, TmuxOnMissing};

impl SettingsPane {
    pub(super) fn ceteris_tmux_section(&self, cx: &mut Context<Self>) -> gpui::Div {
        let language = crate::gpui_shell::config::ui_language(cx);
        let editor = self.ssh_editor.as_ref().expect("open SSH editor");
        let theme = cx.theme();
        let on = editor.ceteris.tmux_mode == TmuxMode::AttachOrCreate;
        let fail = editor.ceteris.tmux_on_missing == TmuxOnMissing::Fail;
        v_flex()
            .mt_5()
            .pt_5()
            .gap_2()
            .border_t_1()
            .border_color(theme.border)
            .child(
                div().text_xs().font_medium().child(language.text(Message::CeterisRemoteTmuxTitle)),
            )
            .child(
                Checkbox::new("ceteris-ssh-tmux")
                    .small()
                    .checked(on)
                    .label(language.text(Message::CeterisRemoteTmuxAttach))
                    .on_click(cx.listener(|this, value: &bool, _, cx| {
                        if let Some(editor) = this.ssh_editor.as_mut() {
                            editor.ceteris.tmux_mode =
                                if *value { TmuxMode::AttachOrCreate } else { TmuxMode::Disabled };
                        }
                        this.touch_ssh_editor(cx);
                    })),
            )
            .when(on, |section| {
                section.child(
                    Checkbox::new("ceteris-ssh-tmux-fail")
                        .small()
                        .checked(fail)
                        .label(language.text(Message::CeterisRemoteTmuxFail))
                        .on_click(cx.listener(|this, value: &bool, _, cx| {
                            if let Some(editor) = this.ssh_editor.as_mut() {
                                editor.ceteris.tmux_on_missing = if *value {
                                    TmuxOnMissing::Fail
                                } else {
                                    TmuxOnMissing::FallbackShell
                                };
                            }
                            this.touch_ssh_editor(cx);
                        })),
                )
            })
            .child(editor_hint(language.text(Message::CeterisRemoteTmuxHint), cx))
    }
}

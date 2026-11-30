//! Read accessors the Ceteris file viewer (`gpui_shell/ceteris/viewer.rs`)
//! needs from the editor. Keep behaviour out of this file; it only exposes
//! state the editor already owns.

use super::TextFileView;

impl TextFileView {
    /// Whether the loaded text is only the first part of a file too large to
    /// edit. Copying it would copy a fragment, so the viewer refuses.
    pub(in crate::gpui_shell) fn is_truncated(&self) -> bool {
        self.document.as_ref().is_some_and(|document| document.truncated)
    }

    /// Whether the text is still loading (nothing to copy yet).
    pub(in crate::gpui_shell) fn is_loading(&self) -> bool {
        self.loading
    }
}

impl TextFileView {
    /// The editor buffer, for lint diagnostics and jumping to a problem.
    pub(in crate::gpui_shell) fn editor_input(&self) -> &gpui::Entity<super::InputState> {
        &self.input
    }
}

impl TextFileView {
    /// Start without the outline panel: beside a terminal the viewer has half
    /// a pane, and the outline button still opens it on request.
    pub(in crate::gpui_shell) fn without_outline(mut self) -> Self {
        self.show_details = false;
        self
    }
}

/// What draft syncing last saw of each editor: content revision and whether
/// it had unsaved edits. Kept in a global so `TextFileView` gains no field.
#[derive(Default)]
struct DraftSync {
    seen: std::collections::HashMap<gpui::EntityId, (u64, bool)>,
    pending: std::collections::HashMap<gpui::EntityId, gpui::Task<()>>,
}

impl gpui::Global for DraftSync {}

/// Draft writes wait this long after the last keystroke.
const DRAFT_DEBOUNCE: std::time::Duration = std::time::Duration::from_millis(400);

impl TextFileView {
    /// Keep unsaved edits on disk and bring them back on open
    /// (`ceteris::text_drafts`). Cheap when nothing changed, so hosts call it
    /// on every editor notification or render. Remote files are skipped.
    pub(in crate::gpui_shell) fn ceteris_sync_draft(
        &mut self,
        window: &mut gpui::Window,
        cx: &mut gpui::Context<Self>,
    ) {
        if self.source.is_remote() || self.loading || self.document.is_none() {
            return;
        }
        let id = cx.entity_id();
        let now = (self.content_revision, self.dirty);
        let before = cx.default_global::<DraftSync>().seen.insert(id, now);
        match before {
            None => self.restore_draft(window, cx),
            Some(before) if before == now => {},
            Some(_) if self.dirty => self.schedule_draft(cx),
            Some(_) if !self.saving => {
                cx.default_global::<DraftSync>().pending.remove(&id);
                let path = self.path.clone();
                cx.background_executor()
                    .spawn(async move {
                        if let Err(error) =
                            crate::ceteris::text_drafts::DraftStore::in_data_dir().remove(&path)
                        {
                            log::warn!("ceteris drafts: {error}");
                        }
                    })
                    .detach();
            },
            Some(_) => {},
        }
    }

    /// Write the draft now, for close paths that cannot wait for the debounce.
    pub(in crate::gpui_shell) fn ceteris_flush_draft(&mut self, cx: &mut gpui::Context<Self>) {
        if self.source.is_remote() || !self.dirty {
            return;
        }
        let id = cx.entity_id();
        cx.default_global::<DraftSync>().pending.remove(&id);
        let text = self.input.read(cx).value();
        if let Err(error) =
            crate::ceteris::text_drafts::DraftStore::in_data_dir().save(&self.path, &text)
        {
            log::error!("ceteris drafts: {error}");
        }
    }

    fn schedule_draft(&mut self, cx: &mut gpui::Context<Self>) {
        let path = self.path.clone();
        let text = self.input.read(cx).value();
        let task = cx.spawn(async move |_, cx| {
            cx.background_executor().timer(DRAFT_DEBOUNCE).await;
            let saved = cx
                .background_executor()
                .spawn(async move {
                    crate::ceteris::text_drafts::DraftStore::in_data_dir().save(&path, &text)
                })
                .await;
            if let Err(error) = saved {
                log::error!("ceteris drafts: {error}");
            }
        });
        let id = cx.entity_id();
        cx.default_global::<DraftSync>().pending.insert(id, task);
    }

    fn restore_draft(&mut self, window: &mut gpui::Window, cx: &mut gpui::Context<Self>) {
        let draft = match crate::ceteris::text_drafts::DraftStore::in_data_dir().load(&self.path) {
            Ok(Some(draft)) => draft,
            Ok(None) => return,
            Err(error) => {
                log::warn!("ceteris drafts: {error}");
                return;
            },
        };
        let current = self.input.read(cx).value();
        if draft.as_str() == current.as_ref() {
            return;
        }
        log::info!("ceteris drafts: restored unsaved edits of {}", self.path.display());
        // replace_all keeps undo, so the file's own text is one undo away.
        self.input.update(cx, |input, cx| input.replace_all(draft, window, cx));
        self.notice = Some((crate::i18n::Message::CeterisFilesDraftRestored, None));
        cx.notify();
    }
}

impl TextFileView {
    /// Show the file read only: no typing, no block or object edits, no save.
    /// Used for local copies of remote files, which are never written back.
    pub(in crate::gpui_shell) fn set_ceteris_read_only(
        &mut self,
        read_only: bool,
        cx: &mut gpui::Context<Self>,
    ) {
        if self.ceteris_read_only != read_only {
            self.ceteris_read_only = read_only;
            cx.notify();
        }
    }

    pub(in crate::gpui_shell) fn is_ceteris_read_only(&self) -> bool {
        self.ceteris_read_only
    }
}

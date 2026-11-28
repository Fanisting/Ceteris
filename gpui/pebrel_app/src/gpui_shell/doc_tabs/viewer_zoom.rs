//! Zoom buttons of the Ceteris file viewer header for a picture
//! (`gpui_shell/ceteris/viewer/header.rs`). The geometry stays in
//! `display::image_viewer::ImageView`; this only drives it from buttons.

use gpui::Context;

use super::ImageTabView;

impl ImageTabView {
    /// Zoom by `steps` wheel notches around the centre of the picture area.
    pub(crate) fn zoom_step(&mut self, steps: f32, cx: &mut Context<Self>) {
        let area = self.area_tuple();
        let centre = (area.0 + area.2 * 0.5, area.1 + area.3 * 0.5);
        if self.geometry.zoom_by(steps, centre, area) {
            cx.notify();
        }
    }

    /// Show the whole picture fitted in the pane again.
    pub(crate) fn fit(&mut self, cx: &mut Context<Self>) {
        if self.geometry.fit() {
            cx.notify();
        }
    }
}

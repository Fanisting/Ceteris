//! Keeps the desktop grid while a remote desktop app shrinks the display.
//!
//! Claude Code in its default mode reprints what is on screen after every size
//! change, and the rows already in scrollback stay, so text shows twice
//! (anthropics/claude-code#84247). Measured 2026-12-26: both a narrower and a
//! taller grid cause it, so columns and rows are held together.
//!
//! ```text
//! following --(no display covers the desktop one)--> held
//! held --(desktop display is back and the grid fits)--> following
//! held --(back, but the window stays small for RETURN_GRACE)--> following
//! ```
//!
//! Dragging the window or splitting a pane does not change the display, so
//! those still resize the agent. The `keep_desktop_size` setting turns it off.

use super::*;
use gpui::{Entity, Hsla, SharedString, TextRun};

/// Below this many device pixels per cell the text cannot be read even when the
/// phone zooms in, so the terminal resizes as usual.
const MIN_DEVICE_CELL_WIDTH: f32 = 4.0;
/// Time a window gets to grow back after the desktop display returns.
const RETURN_GRACE: std::time::Duration = std::time::Duration::from_secs(2);
const FIT_ATTEMPTS: usize = 16;

#[derive(Clone, Copy)]
struct DesktopGrid {
    display: Size<Pixels>,
    cols: u16,
    rows: u16,
}

#[derive(Default)]
pub(super) struct DisplayHold {
    desktop: Option<DesktopGrid>,
    held: bool,
    /// Runs while the display is back and the window is still small.
    returning: Option<gpui::Task<()>>,
    grace_over: bool,
}

/// What the element knows about the screen in this frame.
pub(super) struct HoldInput<'a> {
    pub content: Size<Pixels>,
    pub displays: &'a [Size<Pixels>],
    /// The font size from the settings, before any fitting.
    pub font_size: Pixels,
    pub scale: f32,
}

fn covers(display: &Size<Pixels>, wanted: &Size<Pixels>) -> bool {
    display.width + px(1.0) >= wanted.width && display.height + px(1.0) >= wanted.height
}

/// Measures the font, holds the desktop grid when needed, and reports the
/// layout to the view. Returns the cell width and line height to paint with.
pub(in crate::gpui_shell::terminal) fn layout_terminal(
    view: &Entity<TerminalView>,
    bounds: Bounds<Pixels>,
    window: &Window,
    cx: &mut App,
) -> (Pixels, Pixels) {
    let scale = window.scale_factor();
    let font = view.read(cx).font.clone();
    let text_system = window.text_system().clone();
    let measure = |font_size: Pixels| {
        let run = TextRun {
            len: 1,
            font: font.clone(),
            color: Hsla::default(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let sample = text_system.shape_line(SharedString::new_static("M"), font_size, &[run], None);
        (sample.width.as_f32(), sample.ascent.as_f32() + sample.descent.as_f32())
    };
    let configured = crate::gpui_shell::config::terminal_font_size(cx);
    // Displays are only read while the setting is on.
    let displays: Option<Vec<_>> = crate::gpui_shell::config::keep_desktop_size(cx)
        .then(|| cx.displays().iter().map(|display| display.bounds().size).collect());
    let display = displays.as_ref().and(window.display(cx)).map(|display| display.bounds().size);
    view.update(cx, |view, cx| {
        let font_size = configured.unwrap_or(view.font_size);
        let content = if let Some(displays) = &displays {
            view.remember_desktop_grid(display, displays);
            let input = HoldInput { content: bounds.size, displays, font_size, scale };
            view.hold_desktop_grid(input, &measure, cx)
        } else {
            view.forget_desktop_grid(font_size);
            bounds.size
        };
        let (advance, natural_height) = measure(view.font_size);
        let cell_width = view.cell_width_for_advance(advance, scale);
        let line_height = view.line_height_for_metrics(natural_height, scale);
        view.set_layout(bounds.origin, cell_width, line_height, content, scale, cx);
        (cell_width, line_height)
    })
}

impl TerminalView {
    /// Picks this frame's font size and returns the content size for
    /// [`Self::set_layout`]: the real one, or exactly the desktop grid.
    /// `measure` gives the advance and natural line height of a font size.
    pub(super) fn hold_desktop_grid(
        &mut self,
        input: HoldInput<'_>,
        measure: impl Fn(Pixels) -> (f32, f32),
        cx: &mut Context<Self>,
    ) -> Size<Pixels> {
        let Some(desktop) = self.display_hold.desktop else {
            self.font_size = input.font_size;
            return input.content;
        };
        let away = !input.displays.is_empty()
            && !input.displays.iter().any(|display| covers(display, &desktop.display));
        if away {
            self.display_hold.returning = None;
            self.display_hold.grace_over = false;
        } else if !self.display_hold.held || self.display_hold.grace_over {
            self.release_desktop_grid(input.font_size);
            return input.content;
        }

        let fitted = self.fit_desktop_grid(desktop, &input, measure);
        let back = !away && (fitted.is_none() || self.font_size == input.font_size);
        match fitted {
            Some(content) if !back => {
                self.display_hold.held = true;
                if !away && self.display_hold.returning.is_none() {
                    self.display_hold.returning = Some(cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(RETURN_GRACE).await;
                        let _ = this.update(cx, |view, cx| {
                            view.display_hold.grace_over = true;
                            cx.notify();
                        });
                    }));
                }
                content
            },
            _ => {
                self.release_desktop_grid(input.font_size);
                input.content
            },
        }
    }

    fn release_desktop_grid(&mut self, font_size: Pixels) {
        self.font_size = font_size;
        self.display_hold.held = false;
        self.display_hold.returning = None;
        self.display_hold.grace_over = false;
    }

    /// Turns the setting off: forget the desktop grid and use the real size.
    pub(super) fn forget_desktop_grid(&mut self, font_size: Pixels) {
        if self.display_hold.desktop.is_some() {
            self.display_hold = DisplayHold::default();
            self.font_size = font_size;
        }
    }

    /// Remembers the grid of the largest display. Called after each layout.
    pub(super) fn remember_desktop_grid(
        &mut self,
        display: Option<Size<Pixels>>,
        displays: &[Size<Pixels>],
    ) {
        let Some(display) = display else { return };
        if self.display_hold.held || !self.grid_synced {
            return;
        }
        // Too small to hold on this display: keep the desktop grid for later.
        if self.display_hold.desktop.is_some_and(|desktop| {
            !displays.iter().any(|display| covers(display, &desktop.display))
        }) {
            return;
        }
        self.display_hold.desktop =
            Some(DesktopGrid { display, cols: self.cols as u16, rows: self.rows as u16 });
    }

    /// Largest font up to the configured one at which the desktop grid fits.
    fn fit_desktop_grid(
        &mut self,
        desktop: DesktopGrid,
        input: &HoldInput<'_>,
        measure: impl Fn(Pixels) -> (f32, f32),
    ) -> Option<Size<Pixels>> {
        let (cols, rows) = (f32::from(desktop.cols), f32::from(desktop.rows));
        let mut size = input.font_size.as_f32();
        for _ in 0..FIT_ATTEMPTS {
            if size < 1.0 {
                return None;
            }
            self.font_size = px(size);
            let (advance, natural_height) = measure(self.font_size);
            let cell = self.cell_width_for_advance(advance, input.scale).as_f32();
            let line = self.line_height_for_metrics(natural_height, input.scale).as_f32();
            if cell * input.scale < MIN_DEVICE_CELL_WIDTH {
                return None;
            }
            let ratio = (input.content.width.as_f32() / (cols * cell))
                .min(input.content.height.as_f32() / (rows * line));
            if ratio >= 1.0 {
                // Half a cell of slack keeps the floor division on this grid.
                return Some(gpui::size(px((cols + 0.5) * cell), px((rows + 0.5) * line)));
            }
            // Cells snap to device pixels, so step down at least a little.
            size = (size * ratio).min(size - 0.25);
        }
        None
    }
}

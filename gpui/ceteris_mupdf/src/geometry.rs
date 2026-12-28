//! Page geometry types and bitmap limits shared by both engines (`document.rs` for MuPDF,
//! `document_hayro.rs` for hayro), so a viewer sees the same API whichever one is built.
//!
//! Do not: put engine calls here.

/// Largest bitmap [`crate::Document::render_bgra`] makes, in pixels (64 MB of BGRA).
pub const MAX_PIXELS: u64 = 16_000_000;
/// Largest bitmap side [`crate::Document::render_bgra`] makes, in pixels.
pub const MAX_SIDE: u32 = 65_535;

/// A page size in display points (crop box and /Rotate applied).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

/// An affine map `(x, y) -> (a x + c y + e, b x + d y + f)`, PDF's matrix order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

impl Transform {
    pub fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        (self.a * x + self.c * y + self.e, self.b * x + self.d * y + self.f)
    }
}

/// A page's size and its PDF user space to display points map.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageGeometry {
    pub size: Size,
    pub user_to_display: Transform,
}

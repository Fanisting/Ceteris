//! Raw declarations of `native/shim.c`. Only `document.rs` calls these.
//!
//! Do not: call MuPDF's own `fz_*` functions from Rust. They report errors with longjmp,
//! which must never cross Rust frames; the shim catches every one of them.

use std::ffi::c_char;

/// Return codes of the shim (the CM_* enum in shim.c). Only the codes Rust branches on are
/// named; every other non zero code is reported with its number and the shim's message.
pub(crate) const OK: i32 = 0;
pub(crate) const ERR_PARSE: i32 = 2;
pub(crate) const ERR_ENCRYPTED: i32 = 3;

/// Opaque document handle (cm_doc: one fz_context and one fz_document).
#[repr(C)]
pub(crate) struct CmDoc {
    _private: [u8; 0],
}

/// The message MuPDF gave for a failed call (cm_err), NUL terminated.
#[repr(C)]
pub(crate) struct CmErr {
    pub msg: [c_char; 256],
}

impl CmErr {
    pub(crate) fn new() -> Self {
        Self { msg: [0; 256] }
    }

    pub(crate) fn message(&self) -> String {
        let bytes: Vec<u8> = self.msg.iter().take_while(|c| **c != 0).map(|c| *c as u8).collect();
        String::from_utf8_lossy(&bytes).into_owned()
    }
}

/// One character in display points (cm_char).
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct RawChar {
    pub cp: u32,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// 0 right, 1 down, 2 left, 3 up.
    pub dir: u32,
}

/// One link in display points (cm_link). `page` is the 0 based target of an internal link,
/// -1 for an external one; `uri` is NUL terminated.
#[repr(C)]
pub(crate) struct RawLink {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub page: i32,
    pub uri: [c_char; 1024],
}

unsafe extern "C" {
    pub(crate) fn cm_open(
        data: *const u8,
        len: usize,
        out: *mut *mut CmDoc,
        err: *mut CmErr,
    ) -> i32;
    pub(crate) fn cm_close(doc: *mut CmDoc);
    pub(crate) fn cm_page_count(doc: *mut CmDoc, count: *mut i32, err: *mut CmErr) -> i32;
    pub(crate) fn cm_page_geometry(
        doc: *mut CmDoc,
        index: i32,
        w: *mut f64,
        h: *mut f64,
        m: *mut f64,
        err: *mut CmErr,
    ) -> i32;
    pub(crate) fn cm_render(
        doc: *mut CmDoc,
        index: i32,
        width: i32,
        height: i32,
        out: *mut u8,
        out_len: usize,
        err: *mut CmErr,
    ) -> i32;
    pub(crate) fn cm_chars(
        doc: *mut CmDoc,
        index: i32,
        out: *mut *mut RawChar,
        count: *mut usize,
        err: *mut CmErr,
    ) -> i32;
    pub(crate) fn cm_free_chars(chars: *mut RawChar);
    pub(crate) fn cm_links(
        doc: *mut CmDoc,
        index: i32,
        out: *mut *mut RawLink,
        count: *mut usize,
        err: *mut CmErr,
    ) -> i32;
    pub(crate) fn cm_free_links(links: *mut RawLink);
}

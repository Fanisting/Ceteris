# MuPDF PDF viewer threading and refresh

## Status

Accepted for the Ceteris GPUI port on 2026-11-27.

## Context

Ceteris shows PDFs beside the terminal, refreshes them while LaTeX rebuilds, and has a
Slides mode with a thumbnail strip (feature ids pdf-viewer, pdf-slides). Pebrel had no PDF
viewer; `platform/file_preview.rs` only renders first page thumbnails through WinRT. The
engine is the workspace crate `ceteris_mupdf` (MuPDF 1.28.6 from source, AGPL like
Ceteris). Its `PdfDoc` is `Send` but not `Sync`, and one render of a dense page takes tens
of milliseconds.

## Evidence

- The Reactor build (C#, `PdfView.cs`) shipped the same model: lazy rendering near the
  viewport, pixel cap with scale up, a generation counter to drop stale renders, bitmaps
  dropped far away, find on the thread pool with highlights only for visible pages.
- The Electron build (`pdf-view-store.ts`) polls size and mtime and reloads after two
  equal stamps; latexmk writes PDFs in several steps, so a single changed stamp often
  points at a half written file.
- GPUI's Direct3D atlas caps a texture side at 16384 and keeps uploaded images until
  `drop_image`.

## Decision

- One `PdfDoc` per view behind `Arc<Mutex<_>>`; open, render, text, search and copy run
  on `cx.background_executor()` and take the lock one page at a time.
- Page text is copied to the UI side after the first render of a page, so hit testing and
  highlight rectangles never take the lock on the UI thread.
- A shared `AtomicU64` generation is bumped on every layout change; a queued render checks
  it before locking. Bitmaps two pages away from the view are dropped from the atlas.
- Bitmaps are capped at 8 M pixels and 16384 per side and drawn scaled up past the cap.
- Live refresh polls every 1.5 s on the background executor; the pure rule lives in
  `src/ceteris/pdf/refresh.rs`. A failed parse keeps the old document on screen.
- Pure math (layout, selection, slides wheel gate, refresh rule) lives in
  `src/ceteris/pdf/` without GPUI types and is unit tested.

## Rejected alternatives

- A second `Document` per view for thumbnails: doubles memory for little gain while
  renders already interleave per page.
- File system notifications instead of polling: unreliable on network drives and WSL
  paths, and the rule still needs a settle check.
- Rendering only the visible tiles of a page: lower memory at high zoom, but much more
  code; the pixel cap keeps memory bounded first.

## Consequences

- Up to about five page bitmaps per view live in the atlas (visible pages plus one each
  side), each at most 32 MB.
- A page whose text is not loaded yet cannot be selected on the first press; the press
  starts loading it.

## Validation

`cargo test -p pebrel --bin ceteris ceteris::pdf`, screenshots in `docs/gpui-port/progress/pdf.md`.

## Supersedes

Nothing.

## Revisit when

Pages at high zoom on 4K screens feel slow (tile rendering), or the viewer shell needs one
document shared by several views.

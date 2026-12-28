# ceteris_mupdf

Two engines sit behind one `Document` API, chosen when the crate is built: MuPDF on Windows,
and hayro (`src/document_hayro.rs`, pure Rust, no C toolchain) on every other system. The
`hayro` feature (`hayro-pdf` on the app) picks hayro on Windows too, to compare them. The
rest of this page is about MuPDF.

The PDF engine of the Ceteris GPUI build: MuPDF 1.28.6 built from source and linked
statically, a safe Rust API over it, and the viewer's text logic (selection, hit testing,
word and line ranges, search). No UI lives here.

Licence: MuPDF is AGPL-3.0, so this crate is AGPL-3.0-or-later. Never link the
MuPDF.NativeAssets NuGet binaries instead; they are under a non commercial licence.

## API

All coordinates are display points: the page as rendered (crop box and /Rotate applied),
origin top left, y down.

| Item | What it does |
|---|---|
| `Document::open(&[u8]) -> Result<Document>` | Opens a PDF from memory (MuPDF copies the bytes). |
| `Document::page_count()` | Number of pages, read once at open. |
| `Document::page_size(i) -> Result<Size>` | Page size in display points. |
| `Document::user_to_display(i) -> Result<Transform>` | PDF user space (y up) to display points. |
| `Document::page_geometry(i)` | Both of the above in one engine call. |
| `Document::render_bgra(i, w, h) -> Result<Vec<u8>>` | Premultiplied BGRA on white, stride `w * 4`, page stretched to `w x h`. Refuses more than `MAX_PIXELS` (16 M) or `MAX_SIDE` (65535). |
| `Document::chars(i) -> Result<Vec<Char>>` | Characters in MuPDF's reading order: `Char { ch, rect, dir }`. |
| `text::layout(&[Char]) -> PageText` | Infers lines and spaces (pure, no engine). |
| `PageText` | `chars`, `text`, `text_of(range)`, `char_at(x, y, tol)`, `rects(range)`, `word_at`, `line_at`, `find(query, match_case)`, `rect(i)`, `line(i)`. |
| `PdfDoc::open(&[u8])` | What a viewer holds: geometry of every page read at open, an LRU of `PAGE_CACHE_SIZE` (24) pages of text, `find` over the document. |

Threading: `Document` and `PdfDoc` are `Send` but not `Sync`. Each document has its own
MuPDF context, so different documents render on different threads at the same time; a
document shared between threads goes behind a `Mutex`. For long searches, loop over pages
with `PdfDoc::text(p)?.find(..)` and release the lock between pages.

Errors: every failure is an `Error` with a `kind()` (`Damaged`, `Encrypted`, `Page`,
`Engine`, `InvalidArgument`, `TooLarge`), the operation name, MuPDF's own message and a next
step in its `Display` text. A broken page does not fail `PdfDoc::open`; its `page_size` and
`text` return the error and the viewer decides how to show it.

Index space: one index per Unicode scalar. Inferred line breaks are `"\r\n"` (two indices
without a box) and inferred spaces carry the gap as their box, the same as the C# viewer
of the Reactor build (`CharBoxPdfDoc.cs`), so its index arithmetic ports unchanged.

## Build

* Needs Windows x64, the MSVC Rust toolchain and Visual Studio 2022 (or later) with the
  "Desktop development with C++" workload. `build.rs` finds MSBuild with vswhere and
  maps the Visual Studio major version to its toolset (17 to v143, 18 to v145).
* Sources: the git submodule `gpui/third_party/mupdf` at tag 1.28.6 plus twelve of
  MuPDF's own submodules. From the repository root:

  ```
  git submodule update --init --depth 1 gpui/third_party/mupdf
  git -C gpui/third_party/mupdf submodule update --init --depth 1 thirdparty/brotli thirdparty/cmark-gfm thirdparty/extract thirdparty/freetype thirdparty/gumbo-parser thirdparty/harfbuzz thirdparty/jbig2dec thirdparty/lcms2 thirdparty/libjpeg thirdparty/mujs thirdparty/openjpeg thirdparty/zlib
  ```

  tesseract, leptonica, curl, freeglut, zxing-cpp and zint are not needed;
  `git submodule update --init --recursive` also works but downloads them too.
* `build.rs` runs MSBuild on `platform/win32/libmupdf.vcxproj` (Release, x64) with
  `native/mupdf-overrides.props` injected through `ForceImportBeforeCppTargets`. MuPDF's
  project files stay untouched and nothing is written into the source tree.
* Cache: MuPDF builds once into `<cargo target>/ceteris-mupdf/mupdf-<version>-x64-<toolset>-<hash>/`
  (the hash covers the overrides and defines), shared by debug and release builds. A
  `built.stamp` file marks a finished build; delete the folder to force a rebuild. Set
  `CETERIS_MUPDF_CACHE_DIR` to share one build between several target folders or worktrees.
* The C shim `native/shim.c` is compiled by the `cc` crate. `libmupdf.lib` (about 85 MB,
  with every font object) is linked with `-bundle`, so it is not copied into the rlib;
  the linker only pulls the objects that are used.

## What is compiled in

Only the PDF handler is enabled. Off: XPS, SVG, CBZ, images, HTML, EPUB, MOBI, FB2, Office,
TXT, Markdown, JavaScript, OCR, barcodes, hyphenation, DOCX and ODT output. Fonts kept for
PDFs that do not embed theirs: the base 14 (URW) and DroidSansFallback for CJK. Dropped:
the Noto fonts for other scripts (`TOFU`), CJK extension A and the language specific Source
Han fonts (`TOFU_CJK_EXT`), Charis SIL (`TOFU_SIL`). Change `DEFINES` in `build.rs` to
change this; the cache key changes with it.

## Tests

`cargo test -p ceteris_mupdf`: unit tests of the text logic on hand made characters
(`src/text_tests.rs`) and integration tests against the real MuPDF on PDFs the tests write
(`tests/pdf_doc.rs`).

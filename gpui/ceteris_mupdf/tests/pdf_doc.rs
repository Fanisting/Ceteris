//! ceteris_mupdf against the real MuPDF it builds, on small PDFs written by the test. Ported
//! from PdfDocTests in the Reactor build's NativeViewerTests.cs (the MuPDF data rows); the
//! C# Disposed_Throws case has no Rust counterpart, ownership makes use after close impossible.

use ceteris_mupdf::{Document, ErrorKind, Match, PAGE_CACHE_SIZE, PdfDoc, Size};

/// A PDF with one Helvetica text line per page and computed xref offsets.
fn pdf(pages: &[&[&str]]) -> Vec<u8> {
    pdf_with_box("0 0 612 792", 0, pages)
}

/// Same, with a MediaBox and a /Rotate for every page; text starts at the box's left + 9,
/// bottom + 20 for short boxes, else at most 40 points below the top.
fn pdf_with_box(media_box: &str, rotate: i32, pages: &[&[&str]]) -> Vec<u8> {
    let b: Vec<f64> = media_box.split(' ').map(|v| v.parse().unwrap()).collect();
    let tall = b[3] - b[1] > 200.0;
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        String::new(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
    ];
    let mut kids = Vec::new();
    for lines in pages {
        let start_y = if tall { (b[3] - 40.0).min(720.0) } else { b[1] + 20.0 };
        let start_x = if b[0] == 0.0 { 72.0 } else { b[0] + 9.0 };
        let size = if tall { 18 } else { 8 };
        let mut content = format!("BT /F1 {size} Tf {start_x} {start_y} Td 22 TL ");
        for line in *lines {
            content += &format!("({}) Tj T* ", line.replace('(', "\\(").replace(')', "\\)"));
        }
        content += "ET";
        objects.push(format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()));
        let content_id = objects.len();
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [{media_box}] /Rotate {rotate} \
             /Resources << /Font << /F1 3 0 R >> >> /Contents {content_id} 0 R >>"
        ));
        kids.push(objects.len());
    }
    let kid_refs: Vec<String> = kids.iter().map(|k| format!("{k} 0 R")).collect();
    objects[1] = format!("<< /Type /Pages /Kids [{}] /Count {} >>", kid_refs.join(" "), kids.len());
    let mut out = String::from("%PDF-1.4\n");
    let mut offsets = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out += &format!("{} 0 obj\n{object}\nendobj\n", i + 1);
    }
    let xref = out.len();
    out += &format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for offset in offsets {
        out += &format!("{offset:010} 00000 n \n");
    }
    out += &format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        objects.len() + 1
    );
    out.into_bytes()
}

fn char_text(doc: &mut PdfDoc, page: usize, index: usize) -> String {
    doc.text(page).unwrap().text_of(index..index + 1)
}

#[test]
fn open_gives_pages_and_sizes() {
    let doc = PdfDoc::open(&pdf(&[&["Hello"], &["World"]])).unwrap();
    assert_eq!(doc.page_count(), 2);
    assert_eq!(doc.page_size(1).unwrap(), Size { width: 612.0, height: 792.0 });
}

#[test]
fn not_a_pdf_fails_as_damaged_with_reason() {
    let e = PdfDoc::open(b"this is not a pdf").err().expect("garbage must not open");
    assert_eq!(e.kind(), ErrorKind::Damaged);
    assert_eq!(e.op(), "Document::open");
    assert!(e.to_string().contains("damaged"), "{e}");
}

#[test]
fn page_text_has_the_lines_with_line_breaks() {
    let mut doc = PdfDoc::open(&pdf(&[&["Hello World", "second line"]])).unwrap();
    let text = doc.text(0).unwrap().text();
    assert!(text.contains("Hello World"), "{text:?}");
    assert!(text.contains("second line"), "{text:?}");
    assert!(text.contains('\n'), "{text:?}");
}

#[test]
fn render_paints_ink_on_white_paper() {
    let doc = PdfDoc::open(&pdf(&[&["Ink"]])).unwrap();
    let px = doc.render_bgra(0, 306, 396).unwrap();
    assert_eq!(px.len(), 306 * 396 * 4);
    assert_eq!(&px[0..4], &[255, 255, 255, 255], "corner is opaque white");
    assert!(px.chunks_exact(4).any(|p| p[0] < 128), "the text left dark pixels");
}

#[test]
fn char_at_hits_the_glyph_misses_empty_paper() {
    let mut doc = PdfDoc::open(&pdf(&[&["Hello"]])).unwrap();
    // Display points: origin top left, so the baseline y 720 is 792 - 720 = 72 from the top.
    let i = doc.text(0).unwrap().char_at(76.0, 66.0, 4.0).expect("a glyph under (76, 66)");
    assert_eq!(char_text(&mut doc, 0, i), "H");
    assert_eq!(doc.text(0).unwrap().char_at(500.0, 100.0, 4.0), None);
}

#[test]
fn rects_cover_the_range_in_points() {
    let mut doc = PdfDoc::open(&pdf(&[&["Hello"]])).unwrap();
    let rects = doc.text(0).unwrap().rects(0..5);
    assert_eq!(rects.len(), 1, "{rects:?}");
    let r = rects[0];
    assert!(
        r.x >= 70.0 && r.x < 80.0 && r.width > 30.0 && r.y > 50.0 && r.bottom() < 80.0,
        "{r:?}"
    );
}

#[test]
fn offset_media_box_pdfcrop_style_selects_and_highlights_on_the_page() {
    // pdfcrop output: the MediaBox does not start at 0,0. Text is at (81, 520) in user space.
    let mut doc = PdfDoc::open(&pdf_with_box("72 500 272 600", 0, &[&["Crop"]])).unwrap();
    assert_eq!(doc.page_size(0).unwrap(), Size { width: 200.0, height: 100.0 });
    let rects = doc.text(0).unwrap().rects(0..4);
    assert_eq!(rects.len(), 1, "{rects:?}");
    let r = rects[0];
    assert!(
        r.x >= 5.0 && r.x < 15.0 && r.y > 60.0 && r.bottom() <= 100.0,
        "inside the 200x100 page: {r:?}"
    );
    let i = doc.text(0).unwrap().char_at(r.x + 1.0, r.y + r.height / 2.0, 4.0).unwrap();
    assert_eq!(char_text(&mut doc, 0, i), "C");
    let (x, y) = doc.to_display(0, 81.0, 520.0).unwrap();
    assert!((x - 9.0).abs() < 1e-6 && (y - 80.0).abs() < 1e-6, "({x}, {y})");
}

#[test]
fn rotated_page_hits_where_the_text_is_drawn() {
    let mut doc = PdfDoc::open(&pdf_with_box("0 0 300 700", 90, &[&["Turn"]])).unwrap();
    assert_eq!(doc.page_size(0).unwrap(), Size { width: 700.0, height: 300.0 });
    let rects = doc.text(0).unwrap().rects(0..4);
    assert_eq!(rects.len(), 1, "{rects:?}");
    let r = rects[0];
    assert!(r.height > r.width, "rotated 90 degrees, the word runs down the page: {r:?}");
    let i = doc.text(0).unwrap().char_at(r.x + r.width / 2.0, r.y + 1.0, 4.0).unwrap();
    assert_eq!(char_text(&mut doc, 0, i), "T");
}

#[test]
fn user_space_maps_to_display_points() {
    let doc = PdfDoc::open(&pdf(&[&["x"]])).unwrap();
    assert_eq!(doc.to_display(0, 72.0, 720.0).unwrap(), (72.0, 72.0));
    let t = doc.document().user_to_display(0).unwrap();
    assert_eq!(t.apply(0.0, 0.0), (0.0, 792.0));
}

#[test]
fn render_refuses_huge_bitmaps_and_bad_arguments() {
    let doc = Document::open(&pdf(&[&["x"]])).unwrap();
    assert_eq!(doc.render_bgra(0, 20000, 20000).unwrap_err().kind(), ErrorKind::TooLarge);
    assert_eq!(doc.render_bgra(0, 70000, 10).unwrap_err().kind(), ErrorKind::TooLarge);
    assert_eq!(doc.render_bgra(0, 0, 10).unwrap_err().kind(), ErrorKind::InvalidArgument);
    assert_eq!(doc.render_bgra(1, 10, 10).unwrap_err().kind(), ErrorKind::InvalidArgument);
    assert_eq!(doc.chars(7).unwrap_err().kind(), ErrorKind::InvalidArgument);
}

#[test]
fn many_pages_more_than_the_cache_still_read_every_page() {
    let names: Vec<String> = (0..PAGE_CACHE_SIZE + 6).map(|i| format!("page{i}")).collect();
    let lines: Vec<[&str; 1]> = names.iter().map(|n| [n.as_str()]).collect();
    let pages: Vec<&[&str]> = lines.iter().map(|l| &l[..]).collect();
    let mut doc = PdfDoc::open(&pdf(&pages)).unwrap();
    assert_eq!(doc.find("page", false, 5000).unwrap().len(), pages.len());
    assert!(doc.text(0).unwrap().text_of(0..10).contains("page0"));
    assert_eq!(doc.find("page", false, 3).unwrap().len(), 3, "limit");
}

#[test]
fn find_all_pages_case_rules() {
    let mut doc = PdfDoc::open(&pdf(&[&["cat Cat"], &["a cat"]])).unwrap();
    assert_eq!(doc.find("cat", false, 5000).unwrap().len(), 3);
    assert_eq!(doc.find("Cat", true, 5000).unwrap(), vec![Match { page: 0, range: 4..7 }]);
    assert!(doc.find("", false, 5000).unwrap().is_empty());
}

#[test]
fn word_and_line_around_a_character() {
    let mut doc = PdfDoc::open(&pdf(&[&["alpha beta", "gamma"]])).unwrap();
    let page = doc.text(0).unwrap();
    let chars = page.chars();
    let b = (0..chars.len())
        .find(|i| chars[*i..].starts_with(&['b', 'e', 't', 'a']))
        .expect("beta in the text");
    assert_eq!(page.word_at(b + 1), b..b + 4);
    assert_eq!(page.text_of(page.line_at(b)), "alpha beta");
}

#[test]
fn page_without_text_is_empty_not_an_error() {
    let mut doc = PdfDoc::open(&pdf(&[&[]])).unwrap();
    assert!(doc.text(0).unwrap().is_empty());
}

#[test]
fn documents_render_in_parallel_on_their_own_threads() {
    let bytes = pdf(&[&["Hello parallel world"]]);
    let docs: Vec<PdfDoc> = (0..4).map(|_| PdfDoc::open(&bytes).unwrap()).collect();
    let handles: Vec<_> = docs
        .into_iter()
        .map(|mut doc| {
            std::thread::spawn(move || {
                for _ in 0..5 {
                    let px = doc.render_bgra(0, 612, 792).unwrap();
                    assert!(px.chunks_exact(4).any(|p| p[0] < 128));
                    assert!(doc.text(0).unwrap().text().contains("parallel"));
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
}

/// Two pages; page 1 has a URI link and two links to page 2, one direct and one by name.
fn pdf_with_links() -> Vec<u8> {
    let content = "BT /F1 18 Tf 72 704 Td (Website) Tj 0 -100 Td (Next page) Tj ET";
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R /Names << /Dests 10 0 R >> >>".to_string(),
        "<< /Type /Pages /Kids [5 0 R 6 0 R] /Count 2 >>".to_string(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> \
         /Contents 4 0 R /Annots [7 0 R 8 0 R 9 0 R] >>"
            .to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] >>".to_string(),
        "<< /Type /Annot /Subtype /Link /Rect [72 700 200 720] /Border [0 0 0] \
         /A << /S /URI /URI (https://example.com/paper) >> >>"
            .to_string(),
        "<< /Type /Annot /Subtype /Link /Rect [72 600 200 620] /Border [0 0 0] /Dest [6 0 R /Fit] >>"
            .to_string(),
        // What LaTeX's hyperref writes for a citation: a named destination in a name tree.
        "<< /Type /Annot /Subtype /Link /Rect [72 500 200 520] /Border [0 0 0] \
         /A << /S /GoTo /D (cite.b) >> >>"
            .to_string(),
        "<< /Kids [11 0 R 12 0 R] >>".to_string(),
        "<< /Limits [(a) (b)] /Names [(a) [5 0 R /Fit]] >>".to_string(),
        "<< /Limits [(cite.a) (cite.b)] /Names [(cite.a) [5 0 R /Fit] \
         (cite.b) << /D [6 0 R /XYZ 72 700 null] >>] >>"
            .to_string(),
    ];
    let mut out = String::from("%PDF-1.4\n");
    let mut offsets = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out += &format!("{} 0 obj\n{object}\nendobj\n", i + 1);
    }
    let xref = out.len();
    out += &format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for offset in offsets {
        out += &format!("{offset:010} 00000 n \n");
    }
    out += &format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        objects.len() + 1
    );
    out.into_bytes()
}

#[test]
fn links_give_uri_or_page_and_hit_in_display_points() {
    use ceteris_mupdf::LinkTarget;
    let mut doc = PdfDoc::open(&pdf_with_links()).unwrap();
    let text = doc.text(0).unwrap();
    assert_eq!(text.links().len(), 3);
    let web = text.link_at(100.0, 80.0).expect("URI link at display y 72..92");
    assert_eq!(web.target, LinkTarget::Uri("https://example.com/paper".into()));
    let next = text.link_at(100.0, 180.0).expect("page link at display y 172..192");
    assert_eq!(next.target, LinkTarget::Page(1));
    let cite = text.link_at(100.0, 280.0).expect("named link at display y 272..292");
    assert_eq!(cite.target, LinkTarget::Page(1));
    assert!(text.link_at(400.0, 400.0).is_none());
    assert!(doc.text(1).unwrap().links().is_empty());
}

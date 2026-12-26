//! SVG pictures in the image viewer (Ceteris image-viewer: the Electron build
//! showed .svg). Rasterized with resvg, which the app already links for agent
//! logos, at a resolution that stays sharp when the viewer zooms in a little.
//!
//! Do not run scripts or load external resources: usvg only reads the SVG
//! data itself.

use resvg::{tiny_skia, usvg};

/// Longest side of the rasterized picture, in pixels.
const RASTER_SIDE: f32 = 2048.0;

/// Whether `bytes` look like an SVG document (not gzip'ed SVGZ).
pub(super) fn is_svg(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(1024)];
    let text = String::from_utf8_lossy(head);
    let text = text.trim_start_matches('\u{feff}').trim_start();
    text.starts_with('<') && text.contains("<svg")
}

/// Rasterize an SVG document to straight (not premultiplied) RGBA pixels.
///
/// # Errors
/// When the SVG cannot be parsed or has no size; the message says why.
pub(super) fn rasterize(bytes: &[u8]) -> Result<image::RgbaImage, String> {
    let tree = usvg::Tree::from_data(bytes, &usvg::Options::default())
        .map_err(|error| format!("parse SVG: {error}"))?;
    let size = tree.size();
    let longest = size.width().max(size.height());
    if !(longest > 0.0) {
        return Err("the SVG has no size".to_owned());
    }
    let scale = RASTER_SIDE / longest;
    let width = (size.width() * scale).round().max(1.0) as u32;
    let height = (size.height() * scale).round().max(1.0) as u32;
    let mut pixmap = tiny_skia::Pixmap::new(width, height)
        .ok_or_else(|| format!("allocate a {width}x{height} SVG raster"))?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    let mut pixels = pixmap.take();
    // tiny-skia keeps premultiplied alpha; textures expect straight RGBA.
    for pixel in pixels.chunks_exact_mut(4) {
        let alpha = u32::from(pixel[3]);
        if alpha > 0 && alpha < 255 {
            for channel in &mut pixel[..3] {
                *channel = ((u32::from(*channel) * 255 + alpha / 2) / alpha).min(255) as u8;
            }
        }
    }
    image::RgbaImage::from_raw(width, height, pixels)
        .ok_or_else(|| "SVG raster has the wrong length".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SQUARE: &[u8] = br##"<?xml version="1.0"?>
<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10"><rect width="10" height="10" fill="#ff0000"/></svg>"##;

    #[test]
    fn detects_svg_and_not_png() {
        assert!(is_svg(SQUARE));
        assert!(is_svg(b"\xef\xbb\xbf  <svg xmlns='http://www.w3.org/2000/svg'/>"));
        assert!(!is_svg(b"\x89PNG\r\n"));
    }

    #[test]
    fn rasterizes_at_the_aspect_with_colour() {
        let image = rasterize(SQUARE).unwrap();
        assert_eq!(image.dimensions(), (2048, 1024));
        assert_eq!(image.get_pixel(10, 10).0, [255, 0, 0, 255]);
        assert_eq!(image.get_pixel(2000, 10).0[3], 0);
        assert!(rasterize(b"<svg").is_err());
    }
}

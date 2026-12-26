//! Where and how a screenshot pasted into an SSH tab lands on the server
//! (Electron ADR-062, `features/image-paste-remote.md`): under
//! `~/.cache/ceteris/paste/<tab>/`, folders 0700, files 0600 created
//! exclusively, at most 5 MB per image (a larger PNG goes as JPEG quality 90).
//!
//! Pebrel's pane image paste (`terminal/view/image_paste.rs`) owns the rest:
//! the 128 MiB budget per tab, the "uploading" state, typing the path and the
//! cleanup when the tab closes or the turn that used the image ends.
//!
//! Do not write anywhere else on the server; this is the only SFTP write
//! Ceteris makes (ch. 14.6).

use russh_sftp::client::SftpSession;

/// Largest image sent to a server.
pub(crate) const MAX_IMAGE_BYTES: usize = 5 * 1024 * 1024;
const JPEG_QUALITY: u8 = 90;

/// An image ready for upload.
#[derive(Debug)]
pub(crate) struct PasteImage {
    pub bytes: Vec<u8>,
    pub extension: &'static str,
    /// Pane id of the tab, the folder name under `paste/`.
    pub tab: u64,
}

/// Fits a pasted PNG under [`MAX_IMAGE_BYTES`], re-encoding it as JPEG when
/// the PNG is larger.
///
/// # Errors
/// When the PNG cannot be decoded or the JPEG is still too large.
pub(crate) fn fit(png: Vec<u8>, tab: u64) -> Result<PasteImage, String> {
    fit_within(png, tab, MAX_IMAGE_BYTES)
}

fn fit_within(png: Vec<u8>, tab: u64, max: usize) -> Result<PasteImage, String> {
    if png.len() <= max {
        return Ok(PasteImage { bytes: png, extension: "png", tab });
    }
    let image = image::load_from_memory_with_format(&png, image::ImageFormat::Png)
        .map_err(|error| format!("cannot read the pasted image to shrink it: {error}"))?;
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, JPEG_QUALITY)
        .encode_image(&image.to_rgb8())
        .map_err(|error| format!("cannot convert the pasted image to JPEG: {error}"))?;
    if jpeg.len() > max {
        return Err(format!(
            "the image is {} KB even as JPEG; images up to {} KB can be pasted into SSH tabs",
            jpeg.len().div_ceil(1024),
            max / 1024
        ));
    }
    Ok(PasteImage { bytes: jpeg, extension: "jpg", tab })
}

/// Folders from the home folder down to the tab's paste folder.
pub(crate) fn folder_chain(home: &str, tab: u64) -> Vec<String> {
    let home = home.trim_end_matches('/');
    [".cache", ".cache/ceteris", ".cache/ceteris/paste"]
        .iter()
        .map(|part| format!("{home}/{part}"))
        .chain(std::iter::once(format!("{home}/.cache/ceteris/paste/{tab}")))
        .collect()
}

/// Creates the tab's paste folder when missing and returns it. Folders this
/// call creates under `ceteris/` get mode 0700; an existing `~/.cache` is
/// left as it is.
pub(crate) async fn ensure_folder(
    sftp: &SftpSession,
    tab: u64,
) -> Result<String, russh_sftp::client::error::Error> {
    let home = sftp.canonicalize(".").await?;
    let chain = folder_chain(&home, tab);
    for (index, dir) in chain.iter().enumerate() {
        if sftp.try_exists(dir.clone()).await? {
            continue;
        }
        sftp.create_dir(dir.clone()).await?;
        if index > 0 {
            let private = russh_sftp::protocol::FileAttributes {
                permissions: Some(0o700),
                ..russh_sftp::protocol::FileAttributes::empty()
            };
            sftp.set_metadata(dir.clone(), private).await?;
        }
    }
    Ok(chain.last().expect("chain ends at the tab folder").clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_images_stay_png_and_large_ones_become_jpeg() {
        let small = {
            let mut bytes = Vec::new();
            image::RgbImage::new(4, 4)
                .write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png)
                .unwrap();
            bytes
        };
        let fitted = fit(small.clone(), 3).unwrap();
        assert_eq!((fitted.extension, fitted.bytes, fitted.tab), ("png", small, 3));

        // A photo like gradient with slight noise: PNG keeps the noise, JPEG drops it.
        let mut seed = 12345u32;
        let photo = image::RgbImage::from_fn(256, 256, |x, y| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            let noise = (seed >> 16) as u8 % 5;
            image::Rgb([x as u8 / 2 + noise, y as u8 / 2 + noise, 100 + noise])
        });
        let mut png = Vec::new();
        photo.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let max = png.len() - 1;
        let fitted = fit_within(png, 3, max).unwrap();
        assert_eq!(fitted.extension, "jpg");
        assert!(fitted.bytes.len() <= max);
        assert!(fit_within(vec![0x89, b'P', b'N', b'G'], 3, 2).is_err());
    }

    #[test]
    fn the_paste_folder_sits_under_the_home_cache() {
        assert_eq!(
            folder_chain("/home/me/", 42),
            [
                "/home/me/.cache",
                "/home/me/.cache/ceteris",
                "/home/me/.cache/ceteris/paste",
                "/home/me/.cache/ceteris/paste/42"
            ]
        );
    }
}

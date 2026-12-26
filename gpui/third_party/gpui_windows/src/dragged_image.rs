//! Ceteris addition: a dragged picture that is not a file on disk.
//!
//! The window system passes drops on as file paths. A screenshot preview or
//! another app often offers only the picture itself, so it was refused. Here
//! such a drag gets a path up front (the drag needs one on entry), and the
//! picture is written there only when it is dropped on the window.

use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};
use windows::Win32::{
    Foundation::S_OK,
    System::{
        Com::{
            DVASPECT_CONTENT, FORMATETC, IDataObject, STGMEDIUM, STREAM_SEEK_SET, TYMED_HGLOBAL,
            TYMED_ISTREAM,
        },
        Memory::{GlobalLock, GlobalSize, GlobalUnlock},
        Ole::{CF_DIB, CF_UNICODETEXT, ReleaseStgMedium},
        SystemInformation::GetLocalTime,
    },
    UI::Shell::FILEGROUPDESCRIPTORW,
};

use crate::clipboard::{dib_to_png, drag_format};

/// Refuse anything larger, so a drop cannot fill the disk or the memory.
const MAX_BYTES: usize = 128 * 1024 * 1024;
const EXTENSIONS: [&str; 6] = ["png", "jpg", "jpeg", "gif", "webp", "bmp"];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Source {
    /// `FileContents` of the first `FileGroupDescriptorW` entry.
    VirtualFile,
    Png,
    Dib,
}

/// A picture on offer and the path it gets when dropped.
pub(crate) struct DraggedImage {
    pub(crate) path: PathBuf,
    source: Source,
}

fn format(format: u16, lindex: i32) -> FORMATETC {
    FORMATETC {
        cfFormat: format,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex,
        tymed: (TYMED_HGLOBAL.0 | TYMED_ISTREAM.0) as u32,
    }
}

fn offers(data: &IDataObject, id: u16) -> bool {
    // Not `is_ok`: "not on offer" may come back as `S_FALSE`, a success code.
    let answer = unsafe { data.QueryGetData(&format(id, -1)) };
    answer == S_OK
}

/// Reads one offered format, from global memory or a stream.
fn read(data: &IDataObject, id: u16, lindex: i32) -> Result<Vec<u8>> {
    unsafe {
        let mut medium = data.GetData(&format(id, lindex))?;
        let bytes = read_medium(&medium);
        ReleaseStgMedium(&mut medium);
        bytes
    }
}

unsafe fn read_medium(medium: &STGMEDIUM) -> Result<Vec<u8>> {
    unsafe {
        if medium.tymed == TYMED_HGLOBAL.0 as u32 {
            let global = medium.u.hGlobal;
            let size = GlobalSize(global);
            anyhow::ensure!(size <= MAX_BYTES, "dragged picture is too large");
            let ptr = GlobalLock(global) as *const u8;
            anyhow::ensure!(!ptr.is_null(), "dragged picture has no data");
            let bytes = std::slice::from_raw_parts(ptr, size).to_vec();
            GlobalUnlock(global).ok();
            return Ok(bytes);
        }
        anyhow::ensure!(medium.tymed == TYMED_ISTREAM.0 as u32, "unknown storage of the picture");
        let stream = medium.u.pstm.as_ref().context("dragged picture has no stream")?;
        // Sources may hand over a stream that stands at its end.
        stream.Seek(0, STREAM_SEEK_SET, None).ok();
        let (mut bytes, mut chunk) = (Vec::new(), vec![0u8; 64 * 1024]);
        loop {
            let mut got = 0u32;
            stream.Read(chunk.as_mut_ptr() as _, chunk.len() as u32, Some(&mut got)).ok()?;
            if got == 0 {
                return Ok(bytes);
            }
            bytes.extend_from_slice(&chunk[..got as usize]);
            anyhow::ensure!(bytes.len() <= MAX_BYTES, "dragged picture is too large");
        }
    }
}

/// Extension of the first virtual file, if it is a picture.
fn virtual_picture(data: &IDataObject) -> Option<&'static str> {
    let bytes = read(data, drag_format::descriptor(), -1).ok()?;
    if bytes.len() < std::mem::size_of::<FILEGROUPDESCRIPTORW>() {
        return None;
    }
    let group =
        unsafe { std::ptr::read_unaligned(bytes.as_ptr() as *const FILEGROUPDESCRIPTORW) };
    if group.cItems == 0 {
        return None;
    }
    let file = group.fgd[0];
    let name = file.cFileName;
    let end = name.iter().position(|c| *c == 0).unwrap_or(name.len());
    let name = String::from_utf16_lossy(&name[..end]);
    let extension = Path::new(&name).extension()?.to_str()?.to_ascii_lowercase();
    EXTENSIONS.into_iter().find(|known| *known == extension)
}

/// `%TEMP%\Ceteris\dropped\screenshot-20261225-101530-123.png`: no spaces, so
/// the path reads well in a prompt.
fn new_path(extension: &str) -> PathBuf {
    let t = unsafe { GetLocalTime() };
    std::env::temp_dir().join("Ceteris").join("dropped").join(format!(
        "screenshot-{:04}{:02}{:02}-{:02}{:02}{:02}-{:03}.{extension}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds
    ))
}

impl DraggedImage {
    /// The picture this drag offers. Ask only when it offers no real file.
    pub(crate) fn offered(data: &IDataObject) -> Option<Self> {
        if offers(data, drag_format::descriptor())
            && let Some(extension) = virtual_picture(data)
        {
            return Some(Self { path: new_path(extension), source: Source::VirtualFile });
        }
        // Selected text or cells come with a rendered picture of themselves;
        // that is not a screenshot.
        if offers(data, CF_UNICODETEXT.0) {
            return None;
        }
        let source = if offers(data, drag_format::png()) {
            Source::Png
        } else if offers(data, CF_DIB.0) {
            Source::Dib
        } else {
            return None;
        };
        Some(Self { path: new_path("png"), source })
    }

    /// Writes the picture to [`Self::path`].
    pub(crate) fn save(&self, data: &IDataObject) -> Result<()> {
        let bytes = match self.source {
            Source::VirtualFile => read(data, drag_format::contents(), 0)?,
            Source::Png => read(data, drag_format::png(), -1)?,
            Source::Dib => dib_to_png(&read(data, CF_DIB.0, -1)?)
                .context("dragged bitmap could not be converted to PNG")?,
        };
        anyhow::ensure!(!bytes.is_empty(), "dragged picture is empty");
        std::fs::create_dir_all(self.path.parent().context("no folder for the picture")?)?;
        std::fs::write(&self.path, bytes)
            .with_context(|| format!("writing the dragged picture to {}", self.path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::{
        Com::STGMEDIUM_0,
        Memory::{GMEM_MOVEABLE, GlobalAlloc},
        Ole::{OleInitialize, OleUninitialize},
    };
    use windows::Win32::UI::Shell::SHCreateDataObject;

    /// The shell's own data object, holding `formats`.
    fn drag(formats: &[(u16, i32, &[u8])]) -> IDataObject {
        unsafe {
            let data: IDataObject = SHCreateDataObject(None, None, None).unwrap();
            for (id, lindex, bytes) in formats {
                let global = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).unwrap();
                let ptr = GlobalLock(global) as *mut u8;
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
                GlobalUnlock(global).ok();
                let mut etc = format(*id, *lindex);
                etc.tymed = TYMED_HGLOBAL.0 as u32;
                let medium = STGMEDIUM {
                    tymed: TYMED_HGLOBAL.0 as u32,
                    u: STGMEDIUM_0 { hGlobal: global },
                    pUnkForRelease: std::mem::ManuallyDrop::new(None),
                };
                data.SetData(&etc, &medium, true).unwrap();
            }
            data
        }
    }

    /// A 1 x 1 red 32 bit bitmap.
    fn dib() -> Vec<u8> {
        let mut dib = vec![0u8; 40];
        dib[0] = 40;
        dib[4] = 1;
        dib[8] = 1;
        dib[12] = 1;
        dib[14] = 32;
        dib.extend([0, 0, 255, 0]);
        dib
    }

    #[test]
    fn a_picture_without_a_file_is_saved_as_png_only_on_drop() {
        unsafe { OleInitialize(None).unwrap() };
        {
            let data = drag(&[(CF_DIB.0, -1, &dib())]);
            let picture = DraggedImage::offered(&data).unwrap();
            assert!(!picture.path.exists(), "nothing is written while dragging");
            picture.save(&data).unwrap();
            let png = std::fs::read(&picture.path).unwrap();
            std::fs::remove_file(&picture.path).unwrap();
            assert!(png.starts_with(b"\x89PNG"));

            let data = drag(&[(drag_format::png(), -1, &png)]);
            let picture = DraggedImage::offered(&data).unwrap();
            picture.save(&data).unwrap();
            let saved = std::fs::read(&picture.path).unwrap();
            std::fs::remove_file(&picture.path).unwrap();
            assert!(saved.starts_with(&png));
        }
        unsafe { OleUninitialize() };
    }

    #[test]
    fn dragged_text_with_a_rendered_picture_is_not_a_screenshot() {
        unsafe { OleInitialize(None).unwrap() };
        {
            let data = drag(&[(CF_UNICODETEXT.0, -1, &[65, 0, 0, 0]), (CF_DIB.0, -1, &dib())]);
            assert!(DraggedImage::offered(&data).is_none());
            assert!(DraggedImage::offered(&drag(&[])).is_none());
        }
        unsafe { OleUninitialize() };
    }

    #[test]
    fn a_virtual_file_counts_only_when_it_is_a_picture() {
        let named = |name: &str| {
            let mut group = FILEGROUPDESCRIPTORW { cItems: 1, ..Default::default() };
            let mut file = group.fgd[0];
            let mut buffer = file.cFileName;
            for (slot, c) in buffer.iter_mut().zip(name.encode_utf16()) {
                *slot = c;
            }
            file.cFileName = buffer;
            group.fgd[0] = file;
            unsafe {
                std::slice::from_raw_parts(
                    &group as *const _ as *const u8,
                    std::mem::size_of::<FILEGROUPDESCRIPTORW>(),
                )
            }
            .to_vec()
        };
        unsafe { OleInitialize(None).unwrap() };
        {
            let data = drag(&[(drag_format::descriptor(), -1, &named("Shot 1.JPG"))]);
            let picture = DraggedImage::offered(&data).unwrap();
            assert_eq!(picture.source, Source::VirtualFile);
            assert_eq!(picture.path.extension().unwrap(), "jpg");
            let data = drag(&[(drag_format::descriptor(), -1, &named("mail.eml"))]);
            assert!(DraggedImage::offered(&data).is_none());
        }
        unsafe { OleUninitialize() };
    }
}

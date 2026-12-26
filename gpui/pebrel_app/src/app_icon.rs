use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use image::{ImageEncoder as _, RgbaImage};
use pebrel_settings::AppIconName;

pub const FRAME_SIZES: [u32; 14] = [16, 20, 24, 28, 32, 40, 48, 56, 64, 80, 96, 112, 128, 256];
const ATLAS_WIDTH: u32 = 512;
/// The Ceteris mark (copied from the Electron build icon). Every palette
/// variant renders it unchanged: Ceteris ships one icon.
const CETERIS_PNG: &[u8] = include_bytes!("../../extra/logo/ceteris-256.png");
const CACHE_LIMIT: usize = 128;

fn selection() -> &'static AtomicU8 {
    static SELECTION: OnceLock<AtomicU8> = OnceLock::new();
    SELECTION.get_or_init(|| AtomicU8::new(pebrel_settings::RuntimeSettings::load().app_icon as u8))
}

pub fn selected() -> AppIconName {
    AppIconName::ALL[selection().load(Ordering::Relaxed) as usize]
}

pub fn set_selected(variant: AppIconName) -> bool {
    selection().swap(variant as u8, Ordering::Relaxed) != variant as u8
}

pub fn frame_size(requested: u32) -> u32 {
    FRAME_SIZES
        .into_iter()
        .chain([ATLAS_WIDTH])
        .find(|size| *size >= requested)
        .unwrap_or(ATLAS_WIDTH)
}

fn source() -> Option<&'static RgbaImage> {
    static SOURCE: OnceLock<Option<RgbaImage>> = OnceLock::new();
    SOURCE
        .get_or_init(|| image::load_from_memory(CETERIS_PNG).ok().map(|image| image.to_rgba8()))
        .as_ref()
}

/// The app icon at `requested` pixels. `variant` is kept for the settings
/// picker and the per variant handle caches; the pixels are the same.
pub fn rgba(_variant: AppIconName, requested: u32) -> Option<RgbaImage> {
    let size = requested.clamp(16, ATLAS_WIDTH);
    let source = source()?;
    Some(if source.width() == size {
        source.clone()
    } else {
        image::imageops::resize(source, size, size, image::imageops::FilterType::Lanczos3)
    })
}

pub fn png(variant: AppIconName, requested: u32) -> Option<Arc<[u8]>> {
    static PNGS: OnceLock<Mutex<HashMap<(AppIconName, u32), Arc<[u8]>>>> = OnceLock::new();
    let size = requested.clamp(16, ATLAS_WIDTH);
    let mut cache =
        PNGS.get_or_init(Default::default).lock().unwrap_or_else(|error| error.into_inner());
    if let Some(bytes) = cache.get(&(variant, size)) {
        return Some(bytes.clone());
    }
    let pixels = rgba(variant, size)?;
    let mut bytes = Vec::new();
    image::codecs::png::PngEncoder::new_with_quality(
        &mut bytes,
        image::codecs::png::CompressionType::Best,
        image::codecs::png::FilterType::Adaptive,
    )
    .write_image(pixels.as_raw(), size, size, image::ExtendedColorType::Rgba8)
    .ok()?;
    let bytes: Arc<[u8]> = bytes.into();
    if cache.len() >= CACHE_LIMIT {
        cache.clear();
    }
    cache.insert((variant, size), bytes.clone());
    Some(bytes)
}

#[cfg(feature = "gpui-shell")]
pub fn preview(variant: AppIconName, requested: u32) -> Option<Arc<gpui::Image>> {
    static IMAGES: OnceLock<Mutex<HashMap<(AppIconName, u32), Arc<gpui::Image>>>> = OnceLock::new();
    let size = requested.clamp(16, ATLAS_WIDTH);
    let mut cache =
        IMAGES.get_or_init(Default::default).lock().unwrap_or_else(|error| error.into_inner());
    if let Some(image) = cache.get(&(variant, size)) {
        return Some(image.clone());
    }
    let bytes = png(variant, size)?;
    let image = Arc::new(gpui::Image::from_bytes(gpui::ImageFormat::Png, bytes.to_vec()));
    if cache.len() >= CACHE_LIMIT {
        cache.clear();
    }
    cache.insert((variant, size), image.clone());
    Some(image)
}

#[cfg(windows)]
pub mod windows {
    pub(super) mod taskbar;
    pub(crate) use taskbar::refresh_pinned;

    use std::cell::RefCell;
    use std::collections::HashMap;

    use pebrel_settings::AppIconName;
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateIconFromResourceEx, DestroyIcon, HICON, ICON_BIG, ICON_SMALL, SM_CXICON, SM_CXSMICON,
        SendMessageW, WM_SETICON,
    };

    struct NativeIcon(HICON);

    impl Drop for NativeIcon {
        fn drop(&mut self) {
            unsafe { DestroyIcon(self.0) };
        }
    }

    thread_local! {
        static ICONS: RefCell<HashMap<(AppIconName, u32), NativeIcon>> = RefCell::new(HashMap::new());
    }

    pub fn set_window(hwnd: HWND, variant: AppIconName) {
        taskbar::set_window(hwnd, variant);
        let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
        ICONS.with(|cache| {
            let mut cache = cache.borrow_mut();
            for (slot, metric) in [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)] {
                let size = unsafe { GetSystemMetricsForDpi(metric, dpi) }.clamp(16, 256) as u32;
                let icon = cache.entry((variant, size)).or_insert_with(|| {
                    let handle =
                        super::png(variant, size).map_or(std::ptr::null_mut(), |bytes| unsafe {
                            CreateIconFromResourceEx(
                                bytes.as_ptr(),
                                bytes.len() as u32,
                                1,
                                0x00030000,
                                size as i32,
                                size as i32,
                                0,
                            )
                        });
                    NativeIcon(handle)
                });
                if !icon.0.is_null() {
                    unsafe { SendMessageW(hwnd, WM_SETICON, slot as usize, icon.0 as isize) };
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn ico_png(bytes: &[u8], size: u32) -> &[u8] {
        let count = u16::from_le_bytes(bytes[4..6].try_into().unwrap()) as usize;
        for index in 0..count {
            let entry = &bytes[6 + index * 16..22 + index * 16];
            let width = if entry[0] == 0 { 256 } else { u32::from(entry[0]) };
            if width == size {
                let length = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
                let offset = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
                return &bytes[offset..offset + length];
            }
        }
        panic!("missing frame {size}");
    }

    #[test]
    fn every_variant_renders_the_ceteris_icon_at_every_size() {
        let reference = image::load_from_memory(CETERIS_PNG).unwrap().to_rgba8();
        assert_eq!(reference.dimensions(), (256, 256));
        for size in FRAME_SIZES.into_iter().chain([18, 25, 35, 50, 72, 144]) {
            let expected = rgba(AppIconName::default(), size).unwrap();
            assert_eq!(expected.dimensions(), (size, size));
            assert!(expected.pixels().any(|pixel| pixel[3] > 0));
            for variant in AppIconName::ALL {
                assert_eq!(rgba(variant, size).unwrap(), expected);
            }
        }
        assert_eq!(rgba(AppIconName::default(), 256).unwrap(), reference);
    }

    #[test]
    fn encoded_png_is_lossless_and_cached() {
        for variant in AppIconName::ALL {
            let first = png(variant, 32).unwrap();
            assert!(Arc::ptr_eq(&first, &png(variant, 32).unwrap()));
            assert_eq!(
                image::load_from_memory(&first).unwrap().to_rgba8(),
                rgba(variant, 32).unwrap()
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn native_switch_reuses_handles_and_preserves_two_icon_sizes() {
        use windows_sys::Win32::Graphics::Gdi::{BITMAP, DeleteObject, GetObjectW};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, GetIconInfo, ICON_BIG, ICON_SMALL, ICONINFO,
            SendMessageW, WM_GETICON,
        };
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                class.as_ptr(),
                0,
                0,
                0,
                100,
                100,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            )
        };
        assert!(!hwnd.is_null());
        let mut cached = Vec::new();
        for iteration in 0..10 {
            for (variant_index, variant) in AppIconName::ALL.into_iter().enumerate() {
                windows::set_window(hwnd, variant);
                let resource =
                    windows::taskbar::icon_location(hwnd).expect("taskbar shell property");
                assert!(resource.contains(variant.settings_value()));
                assert!(resource.ends_with(".ico,0"));
                let handles = [ICON_SMALL, ICON_BIG]
                    .map(|slot| unsafe { SendMessageW(hwnd, WM_GETICON, slot as usize, 0) });
                assert!(handles.iter().all(|handle| *handle != 0));
                assert_ne!(handles[0], handles[1]);
                if iteration == 0 {
                    assert!(!cached.contains(&handles));
                    cached.push(handles);
                    let sizes = handles.map(|handle| unsafe {
                        let mut info: ICONINFO = std::mem::zeroed();
                        assert_ne!(GetIconInfo(handle as _, &mut info), 0);
                        let mut bitmap: BITMAP = std::mem::zeroed();
                        assert_ne!(
                            GetObjectW(
                                info.hbmColor,
                                std::mem::size_of::<BITMAP>() as i32,
                                &mut bitmap as *mut BITMAP as _
                            ),
                            0
                        );
                        DeleteObject(info.hbmColor);
                        DeleteObject(info.hbmMask);
                        assert_eq!(bitmap.bmWidth, bitmap.bmHeight);
                        bitmap.bmWidth
                    });
                    assert!(sizes[0] < sizes[1]);
                } else {
                    assert_eq!(handles, cached[variant_index]);
                }
            }
        }
        unsafe { DestroyWindow(hwnd) };
    }
}

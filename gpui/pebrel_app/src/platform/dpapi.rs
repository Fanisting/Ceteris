//! Windows DPAPI for the current user. Used only to read secrets the Electron
//! build protected with Chromium `os_crypt` (see `crate::ceteris::electron_secrets`).
//! New secrets go to the credential store (`platform::credentials`), not here.

use std::io;

use windows_sys::Win32::Foundation::{HLOCAL, LocalFree};
use windows_sys::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};

/// Decrypt `data` that was protected by the same Windows user.
///
/// # Errors
/// When Windows refuses: another user's or another PC's data, or corrupt
/// input. The error names the Win32 code.
pub(crate) fn unprotect(data: &[u8]) -> io::Result<Vec<u8>> {
    call(data, false)
}

/// Protect `data` for the current user. Tests build Electron-style fixtures
/// with it; the app never stores DPAPI blobs itself.
#[cfg(test)]
pub(crate) fn protect(data: &[u8]) -> io::Result<Vec<u8>> {
    call(data, true)
}

fn call(data: &[u8], protect: bool) -> io::Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(data.len()).map_err(io::Error::other)?,
        pbData: data.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    // SAFETY: `input` points at `data` for the duration of the call; Windows
    // allocates `output` with LocalAlloc, copied and freed below.
    let ok = unsafe {
        if protect {
            CryptProtectData(
                &input,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        }
    };
    if ok == 0 {
        let error = io::Error::last_os_error();
        return Err(io::Error::new(
            error.kind(),
            format!(
                "DPAPI {} failed: {error}. The data belongs to another Windows user or PC, \
                 or is damaged.",
                if protect { "protect" } else { "unprotect" }
            ),
        ));
    }
    // SAFETY: on success `output` holds `cbData` bytes allocated by Windows.
    let bytes =
        unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) }.to_vec();
    // SAFETY: the buffer came from LocalAlloc inside DPAPI and is freed once.
    unsafe { LocalFree(output.pbData as HLOCAL) };
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    #[test]
    fn protect_and_unprotect_round_trip_for_this_user() {
        let blob = super::protect(b"secret").unwrap();
        assert_ne!(blob, b"secret");
        assert_eq!(super::unprotect(&blob).unwrap(), b"secret");
        assert!(super::unprotect(b"not a dpapi blob").is_err());
    }
}

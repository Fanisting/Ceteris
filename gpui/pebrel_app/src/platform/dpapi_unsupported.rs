//! DPAPI exists only on Windows; Electron secrets from other systems cannot
//! be read and must be entered again.

pub(crate) fn unprotect(_data: &[u8]) -> std::io::Result<Vec<u8>> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "DPAPI is Windows only; enter the secret again on this system",
    ))
}

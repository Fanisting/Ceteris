//! The system accent colour, the seed of the Legado "Windows Accent" live themes.
//!
//! Windows: `HKCU\Software\Microsoft\Windows\DWM\ColorizationColor` (0xAARRGGBB), the value
//! `DwmGetColorizationColor` returns and Electron's `systemPreferences.getAccentColor()` reads.
//! Other platforms report no accent; callers fall back to the Legado default seed.
//!
//! Read only. Never write the registry here.

/// `Ok(None)` when the platform has no accent colour or the value is not set.
pub(crate) fn system_accent() -> Result<Option<[u8; 3]>, String> {
    imp::system_accent()
}

#[cfg(windows)]
mod imp {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};

    const KEY: &str = r"Software\Microsoft\Windows\DWM";

    pub(super) fn system_accent() -> Result<Option<[u8; 3]>, String> {
        let key = match RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(KEY, KEY_READ) {
            Ok(key) => key,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(format!("open HKCU\\{KEY}: {error}")),
        };
        match key.get_value::<u32, _>("ColorizationColor") {
            Ok(argb) => Ok(Some(super::rgb_of_argb(argb))),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(format!("read HKCU\\{KEY}\\ColorizationColor: {error}")),
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub(super) fn system_accent() -> Result<Option<[u8; 3]>, String> {
        Ok(None)
    }
}

fn rgb_of_argb(argb: u32) -> [u8; 3] {
    [(argb >> 16) as u8, (argb >> 8) as u8, argb as u8]
}

#[cfg(test)]
mod tests {
    #[test]
    fn colorization_value_is_argb() {
        assert_eq!(super::rgb_of_argb(0xc40078d4), [0x00, 0x78, 0xd4]);
    }
}

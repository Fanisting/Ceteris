//! The classic Explorer context menu "Open in Ceteris" on folders and folder
//! backgrounds (explorer-menu): its live status and turning it on or off.
//!
//! Windows: two HKCU keys, the same the installer writes
//! (`scripts/installer.iss`): `Software\Classes\Directory\shell\<key>`
//! and `Software\Classes\Directory\Background\shell\<key>`, where `<key>`
//! is the channel's `registry_key` (`CeterisNext` on stable), each with a
//! `MUIVerb` label, an `Icon` and a `command` subkey running
//! `"<exe>" --gpui --working-directory "<folder>"`.
//!
//! Key design:
//! - The status is the registry's state, read when asked, never cached as a
//!   setting: the installer, an uninstall or another copy may change it.
//! - Development builds (debug assertions on) never write: their exe lives
//!   in a cargo target folder that moves and gets cleaned, and a menu entry
//!   pointing there would break Explorer for the real user.
//! - Only this channel's keys are touched, so beta and dev never take over
//!   the stable menu; the Electron build's `Ceteris` keys
//!   belong to that app.
//!
//! Do not call [`set`] from tests: it writes the user's real registry.

use std::path::Path;

/// What Explorer shows for folders right now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ExplorerMenu {
    Off,
    /// Registered; `ours` is true when the command runs this exe.
    On {
        ours: bool,
    },
}

/// The menu cannot be changed from this build.
pub(crate) fn writable() -> bool {
    cfg!(windows) && !cfg!(debug_assertions)
}

/// The command line Explorer runs; `%1` for a folder, `%V` for a background.
pub(crate) fn command_line(exe: &Path, placeholder: &str) -> String {
    format!("\"{}\" --gpui --working-directory \"{placeholder}\"", exe.display())
}

/// Whether a registered command line starts this exe (case-insensitive, as
/// Windows paths are).
pub(crate) fn runs_exe(command: &str, exe: &Path) -> bool {
    let quoted = format!("\"{}\"", exe.display()).to_lowercase();
    command.trim().to_lowercase().starts_with(&quoted)
}

/// Live status.
///
/// # Errors
/// The registry could not be read (permissions, corrupt hive); the message
/// names the key.
pub(crate) fn status(exe: &Path) -> Result<ExplorerMenu, String> {
    imp::status(exe)
}

/// Registers (`true`) or removes (`false`) the menu for `exe`, with `label`
/// as the menu text.
///
/// # Errors
/// A development build, a non-Windows platform, or a registry write that
/// failed; the message names the key and the next step.
pub(crate) fn set(enabled: bool, exe: &Path, label: &str) -> Result<(), String> {
    if !writable() {
        return Err("explorer menu: this build cannot change the Explorer menu (development build); use an installed build".to_owned());
    }
    imp::set(enabled, exe, label)
}

#[cfg(windows)]
mod imp {
    use std::path::Path;

    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};

    use super::ExplorerMenu;

    fn keys() -> [(String, &'static str); 2] {
        let name = pebrel_settings::channel::CHANNEL.registry_key();
        [
            (format!(r"Software\Classes\Directory\shell\{name}"), "%1"),
            (format!(r"Software\Classes\Directory\Background\shell\{name}"), "%V"),
        ]
    }

    fn command(key: &str) -> Result<Option<String>, String> {
        let path = format!(r"{key}\command");
        match RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(&path, KEY_READ) {
            Ok(command) => command
                .get_value::<String, _>("")
                .map(Some)
                .map_err(|error| format!("read HKCU\\{path}: {error}")),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(format!("open HKCU\\{path}: {error}")),
        }
    }

    pub(super) fn status(exe: &Path) -> Result<ExplorerMenu, String> {
        let mut found = Vec::new();
        for (key, _) in keys() {
            found.extend(command(&key)?);
        }
        if found.is_empty() {
            return Ok(ExplorerMenu::Off);
        }
        Ok(ExplorerMenu::On { ours: found.iter().all(|command| super::runs_exe(command, exe)) })
    }

    pub(super) fn set(enabled: bool, exe: &Path, label: &str) -> Result<(), String> {
        let root = RegKey::predef(HKEY_CURRENT_USER);
        for (key, placeholder) in keys() {
            if !enabled {
                match root.delete_subkey_all(&key) {
                    Ok(()) => log::info!("explorer menu: removed HKCU\\{key}"),
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {},
                    Err(error) => {
                        return Err(format!(
                            "explorer menu: remove HKCU\\{key}: {error}; close Explorer windows and try again"
                        ));
                    },
                }
                continue;
            }
            let write = || -> std::io::Result<()> {
                let (entry, _) = root.create_subkey(&key)?;
                entry.set_value("MUIVerb", &label)?;
                entry.set_value("Icon", &format!("{},0", exe.display()))?;
                let (command, _) = entry.create_subkey("command")?;
                command.set_value("", &super::command_line(exe, placeholder))
            };
            write().map_err(|error| {
                format!(
                    "explorer menu: write HKCU\\{key}: {error}; check that the registry is writable"
                )
            })?;
            log::info!("explorer menu: registered HKCU\\{key} for {}", exe.display());
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod imp {
    use std::path::Path;

    use super::ExplorerMenu;

    pub(super) fn status(_exe: &Path) -> Result<ExplorerMenu, String> {
        Ok(ExplorerMenu::Off)
    }

    pub(super) fn set(_enabled: bool, _exe: &Path, _label: &str) -> Result<(), String> {
        Err("explorer menu: only Windows has an Explorer menu".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    #[test]
    fn command_line_matches_the_installer_and_is_recognised_as_ours() {
        let exe = Path::new(r"C:\Users\me\AppData\Local\Programs\CeterisNext\ceteris.exe");
        let folder = super::command_line(exe, "%1");
        assert_eq!(
            folder,
            r#""C:\Users\me\AppData\Local\Programs\CeterisNext\ceteris.exe" --gpui --working-directory "%1""#
        );
        assert!(super::runs_exe(&folder.to_uppercase(), exe));
        assert!(!super::runs_exe(&folder, Path::new(r"D:\other\ceteris.exe")));
    }

    #[test]
    fn development_builds_never_write() {
        assert_eq!(super::writable(), cfg!(windows) && !cfg!(debug_assertions));
    }
}

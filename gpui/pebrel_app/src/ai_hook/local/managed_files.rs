//! Ownership of whole files Ceteris writes into agent configuration
//! directories (opencode plugin, Pi and Oh My Pi extensions, hook JSON).
//!
//! A file is ours only when its bytes equal the payload we would write or its
//! `.ceteris-managed` marker records its fingerprint. Do not add name-based
//! migrations here: files of the same agent written by Pebrel or Nebula belong
//! to those apps and must stay untouched.

use std::fmt::Write as _;
use std::io;
use std::path::{Path, PathBuf};

use sha2::{Digest as _, Sha256};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Install {
    Installed,
    Current,
    Conflict,
}

fn fingerprint(content: &[u8]) -> String {
    let mut fingerprint = String::with_capacity(64);
    for byte in Sha256::digest(content).iter() {
        let _ = write!(&mut fingerprint, "{byte:02x}");
    }
    fingerprint
}

fn marker_path(path: &Path) -> PathBuf {
    path.with_extension(format!(
        "{}.ceteris-managed",
        path.extension().and_then(|value| value.to_str()).unwrap_or_default()
    ))
}

fn read_if_present(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(content) => Ok(Some(content)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn is_owned(path: &Path, content: &[u8], expected: &[u8]) -> bool {
    content == expected
        || std::fs::read_to_string(marker_path(path))
            .is_ok_and(|marker| marker.trim() == fingerprint(content))
}

/// 复用安装/卸载的归属判断；设置页不能把同名的用户文件显示成已接入。
pub(super) fn installed(path: &Path, content: &str) -> io::Result<bool> {
    let Some(bytes) = read_if_present(path)? else { return Ok(false) };
    if !is_owned(path, &bytes, content.as_bytes()) {
        return Err(io::Error::other(format!(
            "Preserving edited or unmanaged integration: {}",
            path.display()
        )));
    }
    Ok(true)
}

/// Write the payload and its ownership marker unless a file we do not own
/// already sits at `path`.
pub(super) fn install(path: &Path, content: &str) -> io::Result<Install> {
    let current = read_if_present(path)?;
    if current.as_ref().is_some_and(|bytes| !is_owned(path, bytes, content.as_bytes())) {
        return Ok(Install::Conflict);
    }
    let expected = fingerprint(content.as_bytes());
    let marker = marker_path(path);
    if current.as_deref() == Some(content.as_bytes())
        && std::fs::read_to_string(&marker).is_ok_and(|value| value.trim() == expected)
    {
        return Ok(Install::Current);
    }
    crate::atomic_file::write(path, content.as_bytes())?;
    crate::atomic_file::write(&marker, format!("{expected}\n").as_bytes())?;
    Ok(Install::Installed)
}

/// Remove the file and its marker. Errors when the file is not ours.
pub(super) fn remove(path: &Path, content: &str) -> io::Result<bool> {
    let Some(bytes) = read_if_present(path)? else { return Ok(false) };
    if !is_owned(path, &bytes, content.as_bytes()) {
        return Err(io::Error::other(format!(
            "Preserving edited or unmanaged integration: {}",
            path.display()
        )));
    }
    std::fs::remove_file(path)?;
    let marker = marker_path(path);
    if marker.is_file() {
        std::fs::remove_file(marker)?;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::{Install, install, installed, remove};

    #[test]
    fn bridge_installs_once_and_removes_cleanly() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("ceteris.js");
        assert_eq!(install(&path, "bridge").unwrap(), Install::Installed);
        assert_eq!(install(&path, "bridge").unwrap(), Install::Current);
        assert!(installed(&path, "bridge").unwrap());
        assert!(remove(&path, "bridge").unwrap());
        assert!(!path.exists());
        assert!(!remove(&path, "bridge").unwrap());
    }

    #[test]
    fn an_edited_bridge_survives_update_and_remove() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("ceteris.js");
        install(&path, "version one").unwrap();
        std::fs::write(&path, "version one with user changes").unwrap();
        assert_eq!(install(&path, "version two").unwrap(), Install::Conflict);
        assert!(remove(&path, "version two").is_err());
        assert_eq!(std::fs::read_to_string(path).unwrap(), "version one with user changes");
    }

    #[test]
    fn pebrel_and_nebula_bridges_are_never_touched() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("ceteris.js");
        for foreign in ["pebrel.js", "nebula.js"] {
            std::fs::write(directory.path().join(foreign), "their bridge").unwrap();
        }
        assert_eq!(install(&path, "bridge").unwrap(), Install::Installed);
        assert!(remove(&path, "bridge").unwrap());
        for foreign in ["pebrel.js", "nebula.js"] {
            let kept = std::fs::read_to_string(directory.path().join(foreign)).unwrap();
            assert_eq!(kept, "their bridge");
        }
    }
}

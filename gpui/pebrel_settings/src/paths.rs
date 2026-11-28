use std::ffi::OsString;
use std::path::PathBuf;

#[path = "paths/migration.rs"]
mod migration;

pub use migration::{canonical_data_file_name, is_migration_artifact, legacy_data_file_name};

fn first_override(mut variable: impl FnMut(&str) -> Option<OsString>) -> Option<PathBuf> {
    variable("CETERIS_CONFIG_DIR").filter(|value| !value.is_empty()).map(PathBuf::from)
}

fn override_dir() -> Option<PathBuf> {
    first_override(|name| std::env::var_os(name))
}

fn default_dir(name: &str) -> PathBuf {
    #[cfg(windows)]
    let root = std::env::var_os("APPDATA")
        .filter(|value| !value.is_empty())
        .or_else(|| std::env::var_os("USERPROFILE").filter(|value| !value.is_empty()))
        .map(PathBuf::from);
    #[cfg(target_os = "macos")]
    let root = std::env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(|home| PathBuf::from(home).join("Library/Application Support"));
    #[cfg(all(unix, not(target_os = "macos")))]
    let root = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|value| !value.is_empty())
                .map(|home| PathBuf::from(home).join(".config"))
        });
    let name = if cfg!(all(unix, not(target_os = "macos"))) {
        name.to_lowercase()
    } else {
        name.to_owned()
    };
    root.unwrap_or_else(std::env::temp_dir).join(name)
}

/// Ceteris data directory. `CeterisNext`, not `Ceteris`: the Electron build
/// owns `%APPDATA%\Ceteris` and the two must never share files. The only
/// override is `CETERIS_CONFIG_DIR`; Pebrel and Nebula names are not read.
///
/// Test builds (this crate's own tests, or a dependent crate's tests through the
/// `isolated-data-dir` feature) fall back to a per-process temp folder instead,
/// so unit tests never touch the user's data even without the override.
pub fn settings_dir() -> PathBuf {
    override_dir().unwrap_or_else(|| {
        if cfg!(any(test, feature = "isolated-data-dir")) {
            std::env::temp_dir().join(format!("ceteris-test-data-{}", std::process::id()))
        } else {
            default_settings_dir()
        }
    })
}

/// Where a product build keeps its data when no override is set; one folder
/// per release channel (`crate::channel`).
pub fn default_settings_dir() -> PathBuf {
    default_dir(crate::channel::CHANNEL.data_dir_name())
}

pub fn settings_path() -> PathBuf {
    settings_dir().join("pebrel_settings.txt")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_ceteris_config_dir_overrides_and_empty_is_ignored() {
        assert_eq!(
            first_override(|name| Some(OsString::from(name))),
            Some(PathBuf::from("CETERIS_CONFIG_DIR"))
        );
        for legacy in ["PEBREL", "NEBULA"].map(|brand| format!("{brand}_CONFIG_DIR")) {
            assert_eq!(first_override(|name| (name == legacy).then(|| "old".into())), None);
        }
        assert_eq!(first_override(|_| Some(OsString::new())), None);
        assert_eq!(first_override(|_| None), None);
    }

    #[test]
    fn default_directory_is_ceteris_next_not_the_electron_ceteris() {
        let leaf = default_settings_dir();
        let name = leaf.file_name().and_then(|name| name.to_str()).unwrap();
        assert!(name.eq_ignore_ascii_case(crate::channel::CHANNEL.data_dir_name()), "{leaf:?}");
        assert!(!name.eq_ignore_ascii_case("ceteris"), "{leaf:?}");
    }

    #[test]
    fn tests_never_resolve_to_the_real_data_dir() {
        if override_dir().is_none() {
            assert_ne!(settings_dir(), default_settings_dir());
            assert!(settings_dir().starts_with(std::env::temp_dir()));
        }
    }
}

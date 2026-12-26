//! Has a tab's shell left the tab's folder? (ADR-008, `shell-hooks-cwd`.)
//!
//! A tab belongs to the folder it opened in for life (`tab_folders.rs`); a `cd`
//! inside it does not move the tab. The sidebar instead marks the row with a
//! warning icon whose tooltip shows the real cwd, as Electron's
//! `session-cwd-drift` did when `currentCwd` differed from `originalCwd`.
//!
//! Key design:
//! - Pure string work: it runs for every row on every sidebar render, so it
//!   must not touch the disk (no `is_dir`, no canonicalize).
//! - Only a local Windows path can be judged. SSH folders (`ssh:` ids), WSL
//!   POSIX paths and an empty cwd (no OSC 7 report yet) never warn.
//! - Paths compare like Electron's `samePath`: case does not matter on
//!   Windows, and both sides go through the folder id normalization.
//!
//! Do not change folder membership here.

/// The live cwd to show when `cwd` is outside `folder`, else `None`.
pub(crate) fn drift(folder: &str, cwd: &str) -> Option<String> {
    let cwd = cwd.trim();
    if cwd.is_empty() || folder.starts_with("ssh:") || !std::path::Path::new(cwd).is_absolute() {
        return None;
    }
    let live = match super::folders::normalize_local(cwd) {
        Ok(live) => live,
        Err(error) => {
            log::warn!("ceteris cwd drift: cwd {cwd:?} of folder {folder:?}: {error}");
            return None;
        },
    };
    (!live.eq_ignore_ascii_case(folder)).then_some(live)
}

#[cfg(test)]
mod tests {
    use super::drift;

    #[test]
    fn the_folder_itself_is_not_drift_in_any_case_or_spelling() {
        assert_eq!(drift(r"C:\work\app", r"C:\work\app"), None);
        assert_eq!(drift(r"C:\work\app", r"c:\WORK\app\"), None);
        assert_eq!(drift(r"C:\work\app", "C:/work/app"), None);
        assert_eq!(drift(r"C:\", r"c:\"), None);
    }

    #[test]
    fn another_folder_is_drift_and_shows_the_live_path() {
        assert_eq!(drift(r"C:\work\app", r"C:\work\app\src"), Some(r"C:\work\app\src".into()));
        assert_eq!(drift(r"C:\work\app", r"d:\other"), Some(r"D:\other".into()));
    }

    #[test]
    fn unknown_or_remote_locations_never_warn() {
        assert_eq!(drift(r"C:\work\app", ""), None);
        assert_eq!(drift(r"C:\work\app", "   "), None);
        // WSL and remote shells report POSIX paths.
        assert_eq!(drift(r"C:\work\app", "/home/me/app"), None);
        assert_eq!(drift("ssh:box:%2Fsrv", "/srv/other"), None);
        assert_eq!(drift("ssh:box:%2Fsrv", r"C:\work"), None);
    }
}

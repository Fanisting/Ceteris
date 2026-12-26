//! File tree operations Ceteris adds to Pebrel's tree: create an empty file
//! (features/file-tree-new-file.md) and where it goes.
//!
//! Key design:
//! - Names follow the Windows rules for every platform (Electron
//!   `isValidEntryName`): no path separators, so a name can never move the
//!   file elsewhere, and no reserved device names.
//! - Creating never truncates: an existing name is refused
//!   (`create_new`), the user's file stays untouched.
//!
//! Do not delete or rename here; deleting goes to the Recycle Bin through
//! `display::file_operations::send_to_recycle_bin`.

use std::path::{Path, PathBuf};

/// Why a new file was not made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CreateFileError {
    InvalidName,
    Exists,
    /// The OS refused; the text is its error.
    Io(String),
}

const RESERVED: [&str; 22] = [
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// Whether `name` is a valid file name on Windows (stricter elsewhere only).
pub fn is_valid_entry_name(name: &str) -> bool {
    if name.is_empty() || name.chars().count() > 255 || name == "." || name == ".." {
        return false;
    }
    if name.chars().any(|c| {
        matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || (c as u32) < 0x20
    }) {
        return false;
    }
    if name.ends_with('.') || name.ends_with(' ') || name != name.trim_start() {
        return false;
    }
    let stem = name.split('.').next().unwrap_or(name).to_ascii_lowercase();
    !RESERVED.contains(&stem.as_str())
}

/// Where a new file goes for a right click on `target`: inside a folder,
/// beside a file. `None` (empty space, the + button) means the tree root.
pub fn new_file_folder(target: Option<(&Path, bool)>, root: &Path) -> PathBuf {
    match target {
        Some((path, true)) => path.to_path_buf(),
        Some((path, false)) => path.parent().unwrap_or(root).to_path_buf(),
        None => root.to_path_buf(),
    }
}

/// Create an empty file `name` in `folder`.
///
/// # Errors
/// [`CreateFileError::InvalidName`] for a bad name, [`CreateFileError::Exists`]
/// when anything already has that name, `Io` for other OS failures.
pub fn create_empty_file(folder: &Path, name: &str) -> Result<PathBuf, CreateFileError> {
    let name = name.trim_end();
    if !is_valid_entry_name(name) {
        return Err(CreateFileError::InvalidName);
    }
    let path = folder.join(name);
    match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
        Ok(_) => Ok(path),
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            Err(CreateFileError::Exists)
        },
        Err(error) => Err(CreateFileError::Io(format!("create {}: {error}", path.display()))),
    }
}

/// Rename `path` to `new_name` in the same folder. A name taken by another
/// entry is refused; a change of letter case only is allowed.
///
/// # Errors
/// As [`create_empty_file`]: invalid name, taken name, or the OS refusal.
pub fn rename_entry(path: &Path, new_name: &str) -> Result<PathBuf, CreateFileError> {
    let new_name = new_name.trim_end();
    if !is_valid_entry_name(new_name) {
        return Err(CreateFileError::InvalidName);
    }
    let folder = path.parent().ok_or(CreateFileError::InvalidName)?;
    let target = folder.join(new_name);
    if target == path {
        return Ok(target);
    }
    let case_only = target.to_string_lossy().eq_ignore_ascii_case(&path.to_string_lossy());
    if !case_only && std::fs::symlink_metadata(&target).is_ok() {
        return Err(CreateFileError::Exists);
    }
    std::fs::rename(path, &target).map_err(|error| {
        CreateFileError::Io(format!("rename {} to {new_name}: {error}", path.display()))
    })?;
    Ok(target)
}

/// New text files open at once so the user can start typing (Electron opens
/// .txt, .json and .md).
pub fn opens_after_create(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|extension| extension.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref(),
        Some("txt" | "json" | "md")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_windows_rules() {
        for good in ["a.txt", "notes", ".gitignore", "a b.md", "con2.txt"] {
            assert!(is_valid_entry_name(good), "{good}");
        }
        for bad in [
            "",
            ".",
            "..",
            "a/b",
            "a\\b",
            "x:y",
            "a?",
            "a.",
            "a ",
            " a",
            "CON",
            "nul.txt",
            "com1.md",
            "tab\there",
        ] {
            assert!(!is_valid_entry_name(bad), "{bad:?}");
        }
    }

    #[test]
    fn folder_for_folder_file_and_empty_space() {
        let root = Path::new("r");
        assert_eq!(new_file_folder(Some((Path::new("r/d"), true)), root), PathBuf::from("r/d"));
        assert_eq!(
            new_file_folder(Some((Path::new("r/d/f.txt"), false)), root),
            PathBuf::from("r/d")
        );
        assert_eq!(new_file_folder(None, root), PathBuf::from("r"));
    }

    #[test]
    fn create_refuses_existing_and_never_truncates() {
        let dir = tempfile::tempdir().unwrap();
        let made = create_empty_file(dir.path(), "a.md").unwrap();
        assert_eq!(std::fs::read(&made).unwrap(), b"");
        std::fs::write(&made, "keep").unwrap();
        assert_eq!(create_empty_file(dir.path(), "a.md"), Err(CreateFileError::Exists));
        assert_eq!(std::fs::read_to_string(&made).unwrap(), "keep");
        assert_eq!(create_empty_file(dir.path(), "../x"), Err(CreateFileError::InvalidName));
    }

    #[test]
    fn rename_refuses_taken_names_and_allows_case_changes() {
        let dir = tempfile::tempdir().unwrap();
        let a = create_empty_file(dir.path(), "a.md").unwrap();
        create_empty_file(dir.path(), "b.md").unwrap();
        assert_eq!(rename_entry(&a, "b.md"), Err(CreateFileError::Exists));
        assert_eq!(rename_entry(&a, "x/y"), Err(CreateFileError::InvalidName));
        let upper = rename_entry(&a, "A.md").unwrap();
        let moved = rename_entry(&upper, "c.md").unwrap();
        assert!(moved.is_file());
        assert_eq!(rename_entry(&moved, "c.md").unwrap(), moved);
    }

    #[test]
    fn text_files_open_after_create() {
        assert!(opens_after_create(Path::new("a.MD")));
        assert!(!opens_after_create(Path::new("a.py")));
    }
}

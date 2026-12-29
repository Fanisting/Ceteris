//! SFTP file work of Ceteris remote folders: list a folder for the picker,
//! stat and read files for the viewer, and keep a local copy of a shown
//! remote file in step with the server. Read only, except the image paste
//! upload under `~/.cache/ceteris/paste` (ADR-062).
//!
//! Key design:
//! - Every request passes `sftp_policy::FailureCache` first, so background
//!   checks never retry a sign in only the user can fix, and runs under a
//!   prompt origin: user actions may show login dialogs in their window,
//!   background checks fail with "Sign-in needed" instead
//!   (`ssh_prompt::PromptOrigin`).
//! - One SFTP channel per server, dropped after 5 idle minutes
//!   (`sftp_policy::IdleClock`); the authenticated SSH connection stays in
//!   Pebrel's pool, so a reopened channel never prompts again.
//! - Remote files shown in the viewer are copied to a private temp folder
//!   under their own name; the viewer then works on a local file and its
//!   own live refresh picks up each new copy.
//!
//! Do not add write operations here beyond the paste folder; the remote tree
//! is read only (red line, ch. 14.6).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use russh_sftp::client::SftpSession;

use super::sftp_policy::{Asker, FailureCache, IdleClock};
use crate::ssh_prompt::PromptOrigin;

/// Largest remote file the viewer copies.
pub(crate) const MAX_VIEW_BYTES: u64 = 256 * 1024 * 1024;

#[derive(Default)]
struct State {
    failures: FailureCache,
    idle: IdleClock,
    sessions: HashMap<String, Arc<SftpSession>>,
    reaper: bool,
}

fn state() -> &'static Mutex<State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    STATE.get_or_init(Default::default)
}

fn lock() -> std::sync::MutexGuard<'static, State> {
    state().lock().expect("remote access state poisoned")
}

/// The SFTP channel of `server` for file work, opening it when needed.
///
/// # Errors
/// The cached failure (without contacting the server) or the connection error.
pub(crate) async fn sftp(
    server: &str,
    asker: Asker,
    origin: PromptOrigin,
) -> Result<Arc<SftpSession>, String> {
    let now = Instant::now();
    {
        let mut state = lock();
        state.failures.admit(server, asker, now).map_err(|blocked| blocked.error)?;
        state.idle.touch(server, now);
        if let Some(session) = state.sessions.get(server) {
            return Ok(session.clone());
        }
    }
    let origin = if asker == Asker::Background { PromptOrigin::BACKGROUND } else { origin };
    let opened =
        crate::ssh_prompt::with_origin(origin, crate::ssh_session::open_sftp(server)).await;
    let mut state = lock();
    match opened {
        Ok(session) => {
            state.failures.succeeded(server);
            let session = Arc::new(session);
            state.sessions.insert(server.to_owned(), session.clone());
            if !state.reaper {
                state.reaper = true;
                spawn_reaper();
            }
            Ok(session)
        },
        Err(error) => {
            let text = format!("SFTP to {server}: {error}");
            let kind = state.failures.record(server, &text, Instant::now());
            log::warn!("ceteris remote access: {text} ({kind:?})");
            Err(text)
        },
    }
}

/// Forgets a broken channel so the next request opens a new one.
pub(crate) fn drop_channel(server: &str) {
    lock().sessions.remove(server);
}

fn spawn_reaper() {
    let runtime = crate::ssh_session::runtime().expect("SSH runtime runs before any SFTP work");
    runtime.spawn(async {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(30)).await;
            let mut state = lock();
            for server in state.idle.expired(Instant::now()) {
                if state.sessions.remove(&server).is_some() {
                    log::info!("ceteris remote access: closed idle SFTP channel to {server}");
                }
            }
        }
    });
}

/// Size and modification time of a remote file, the refresh baseline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RemoteStamp {
    pub size: u64,
    pub mtime: u32,
}

/// One folder entry for the picker and the tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RemoteEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
}

/// Resolves `path` (`~`, `~/x` or absolute) on the server.
pub(crate) async fn resolve(session: &SftpSession, path: &str) -> Result<String, String> {
    let relative = match path.trim() {
        "" | "~" => ".".to_owned(),
        other => other.strip_prefix("~/").map_or_else(|| other.to_owned(), str::to_owned),
    };
    session
        .canonicalize(relative.clone())
        .await
        .map_err(|error| format!("cannot resolve {path:?} on the server: {error}"))
}

/// Subfolders of `path` for the folder picker, sorted by name. Bad names are
/// skipped (untrusted server).
pub(crate) async fn list_folders(
    server: &str,
    path: &str,
    origin: PromptOrigin,
) -> Result<(String, Vec<RemoteEntry>), String> {
    let session = sftp(server, Asker::User, origin).await?;
    let resolved = resolve(&session, path).await?;
    let entries = tokio::time::timeout(
        std::time::Duration::from_secs(20),
        session.read_dir(resolved.clone()),
    )
    .await
    .map_err(|_| format!("reading {resolved} on {server} took longer than 20 s"))?
    .map_err(|error| {
        drop_channel(server);
        format!("cannot read {resolved} on {server}: {error}")
    })?;
    let mut folders: Vec<RemoteEntry> = entries
        .filter(|entry| entry.file_type().is_dir() && valid_name(&entry.file_name()))
        .map(|entry| RemoteEntry {
            path: join(&resolved, &entry.file_name()),
            name: entry.file_name(),
            is_dir: true,
        })
        .collect();
    folders.sort_by_key(|entry| entry.name.to_lowercase());
    Ok((resolved, folders))
}

pub(crate) fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && name.len() <= 1024
        && !name.contains('/')
        && !name.chars().any(char::is_control)
}

pub(crate) fn join(dir: &str, name: &str) -> String {
    if dir.ends_with('/') { format!("{dir}{name}") } else { format!("{dir}/{name}") }
}

/// Stat of a remote file; background polls pass `Asker::Background`.
pub(crate) async fn stat(
    server: &str,
    path: &str,
    asker: Asker,
    origin: PromptOrigin,
) -> Result<RemoteStamp, String> {
    let session = sftp(server, asker, origin).await?;
    let metadata = session.metadata(path.to_owned()).await.map_err(|error| {
        drop_channel(server);
        format!("cannot stat {path} on {server}: {error}")
    })?;
    if metadata.is_dir() {
        return Err(format!("{path} on {server} is a folder, not a file"));
    }
    Ok(RemoteStamp { size: metadata.size.unwrap_or(0), mtime: metadata.mtime.unwrap_or(0) })
}

fn known_kind(path: &str) -> bool {
    super::file_viewer::file_kind(Path::new(path)).is_some()
}

/// How much of a file with an unknown extension is read to tell text from
/// binary before the rest is copied.
const SNIFF_BYTES: u64 = 8 * 1024;

/// Where the local copy of `path` on `server` lives: a private folder per
/// server and remote folder, the file under its own name.
pub(crate) fn mirror_path(server: &str, path: &str) -> PathBuf {
    use sha2::{Digest as _, Sha256};
    let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
    let digest = Sha256::digest(format!("{server}\n{dir}").as_bytes());
    let hex: String = digest.iter().take(8).map(|byte| format!("{byte:02x}")).collect();
    // The viewer picks its view by extension. Job output, scripts and READMEs
    // often have none it knows, so their copy is read as text.
    let name = if known_kind(path) { name.to_owned() } else { format!("{name}.txt") };
    std::env::temp_dir().join("ceteris-next-remote").join(hex).join(name)
}

/// Copies a remote file to its mirror path (write to a temp name, then
/// rename, so the viewer never reads half a file). Returns the stamp read.
pub(crate) async fn mirror(
    server: &str,
    path: &str,
    asker: Asker,
    origin: PromptOrigin,
) -> Result<(PathBuf, RemoteStamp), String> {
    use tokio::io::AsyncReadExt as _;
    let stamp = stat(server, path, asker, origin).await?;
    if stamp.size > MAX_VIEW_BYTES {
        return Err(format!(
            "{path} on {server} is {} MiB; the viewer opens remote files up to {} MiB",
            stamp.size / (1024 * 1024),
            MAX_VIEW_BYTES / (1024 * 1024)
        ));
    }
    let session = sftp(server, asker, origin).await?;
    let mut file = session.open(path.to_owned()).await.map_err(|error| {
        drop_channel(server);
        format!("cannot open {path} on {server}: {error}")
    })?;
    let mut bytes = Vec::with_capacity(stamp.size as usize);
    if !known_kind(path) {
        (&mut file)
            .take(SNIFF_BYTES)
            .read_to_end(&mut bytes)
            .await
            .map_err(|error| format!("reading {path} on {server} failed: {error}"))?;
        if bytes.contains(&0) {
            return Err(format!("{path} is not a text file, so the viewer cannot show it"));
        }
    }
    file.take(MAX_VIEW_BYTES + 1)
        .read_to_end(&mut bytes)
        .await
        .map_err(|error| format!("reading {path} on {server} failed: {error}"))?;
    if bytes.len() as u64 > MAX_VIEW_BYTES {
        return Err(format!("{path} on {server} grew past the viewer limit while reading"));
    }
    let target = mirror_path(server, path);
    let written = tokio::task::spawn_blocking({
        let target = target.clone();
        move || write_atomic(&target, &bytes)
    })
    .await
    .map_err(|error| format!("copy task for {path} failed: {error}"))?;
    written.map_err(|error| {
        format!("cannot save the copy of {path} to {}: {error}", target.display())
    })?;
    Ok((target, stamp))
}

/// Saves a fetched copy where the user chose, replacing a file there whole.
pub(crate) async fn save_copy(copy: PathBuf, target: PathBuf) -> Result<PathBuf, String> {
    let shown = target.display().to_string();
    tokio::task::spawn_blocking(move || {
        let bytes = std::fs::read(&copy)?;
        crate::atomic_file::write(&target, &bytes).map(|()| target)
    })
    .await
    .map_err(|error| format!("saving {shown} failed: {error}"))?
    .map_err(|error| format!("cannot save {shown}: {error}"))
}

fn write_atomic(target: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let dir = target.parent().expect("mirror paths have a parent");
    std::fs::create_dir_all(dir)?;
    let temp = dir.join(format!(
        ".{}.part",
        target.file_name().expect("mirror paths name a file").to_string_lossy()
    ));
    std::fs::write(&temp, bytes)?;
    std::fs::rename(&temp, target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_from_the_server_are_checked() {
        assert!(valid_name("notes.md"));
        for bad in ["", ".", "..", "a/b", "a\nb"] {
            assert!(!valid_name(bad), "{bad:?}");
        }
        assert_eq!(join("/", "etc"), "/etc");
        assert_eq!(join("/srv", "app"), "/srv/app");
    }

    #[test]
    fn mirrors_keep_the_name_and_split_by_server_and_folder() {
        let a = mirror_path("me@box", "/srv/app/paper.pdf");
        assert_eq!(a.file_name().unwrap(), "paper.pdf");
        assert_ne!(a, mirror_path("me@other", "/srv/app/paper.pdf"));
        assert_ne!(a, mirror_path("me@box", "/srv/old/paper.pdf"));
        assert_eq!(a.parent(), mirror_path("me@box", "/srv/app/notes.md").parent());
        for (name, copy) in [("job.out", "job.out.txt"), ("README", "README.txt")] {
            let path = mirror_path("me@box", &format!("/srv/app/{name}"));
            assert_eq!(path.file_name().unwrap(), copy);
        }
    }

    #[tokio::test]
    async fn a_download_replaces_the_chosen_file_or_says_why_not() {
        let dir = tempfile::tempdir().unwrap();
        let (copy, target) = (dir.path().join("job.out.txt"), dir.path().join("job.out"));
        std::fs::write(&copy, b"new").unwrap();
        std::fs::write(&target, b"older and longer").unwrap();
        assert_eq!(save_copy(copy.clone(), target.clone()).await.unwrap(), target);
        assert_eq!(std::fs::read(&target).unwrap(), b"new");
        let missing = dir.path().join("gone").join("a");
        assert!(
            save_copy(dir.path().join("none"), missing).await.unwrap_err().contains("cannot save")
        );
    }

    #[test]
    fn copies_replace_the_file_whole() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("x").join("a.txt");
        write_atomic(&target, b"one").unwrap();
        write_atomic(&target, b"two").unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"two");
        assert_eq!(std::fs::read_dir(target.parent().unwrap()).unwrap().count(), 1);
    }
}

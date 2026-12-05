//! Files the viewer shows from a remote (SSH) folder (features/remote-file-tree.md,
//! ch. 14.9): the viewer shows a local copy (`remote_access::mirror`), so it must
//! know which entries are copies, keep them read only, and say when following
//! the server stopped.
//!
//! Key design:
//! - A remote entry is keyed by the local copy's path, the path the viewer lists.
//! - A failed background refresh never prompts. A refused login becomes
//!   [`RemoteState::SignInNeeded`]; any other failure [`RemoteState::CannotRefresh`]
//!   with its reason. Both are cleared by the next successful poll or a retry
//!   the user clicks (which may prompt).
//!
//! Do not hold GPUI types or do network work here.

/// Where a local copy came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteOrigin {
    /// The SSH destination (`user@host` or a host alias).
    pub server: String,
    /// The file's path on the server.
    pub path: String,
}

impl RemoteOrigin {
    /// `server:path`, as shown in the viewer header's tooltip.
    pub fn label(&self) -> String {
        format!("{}:{}", self.server, self.path)
    }
}

/// Whether the copy still follows the server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RemoteState {
    Following,
    /// The last background check failed; the text says why.
    CannotRefresh(String),
    /// The server wants a login answer, which background checks never give.
    SignInNeeded,
}

impl RemoteState {
    /// The state after a background check or copy failed with `error`.
    pub fn after_error(error: &str) -> Self {
        if crate::ssh_prompt::is_login_required(error) {
            Self::SignInNeeded
        } else {
            Self::CannotRefresh(error.to_owned())
        }
    }

    pub fn needs_attention(&self) -> bool {
        !matches!(self, Self::Following)
    }
}

/// A remote entry in a viewer's file list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteEntry {
    pub origin: RemoteOrigin,
    pub state: RemoteState,
}

/// The path of `raw` on the server, for a pane whose shell is in `cwd`
/// (POSIX paths: `/` separators, `.` and `..` folded, never above `/`).
/// A path starting with `~/` stays relative to the home folder, which the
/// server resolves.
pub fn resolve_remote_path(cwd: &str, raw: &str) -> String {
    if raw == "~" || raw.starts_with("~/") {
        return raw.to_owned();
    }
    let joined = if raw.starts_with('/') { raw.to_owned() } else { format!("{cwd}/{raw}") };
    let absolute = joined.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for part in joined.split('/') {
        match part {
            "" | "." => {},
            ".." => {
                parts.pop();
            },
            other => parts.push(other),
        }
    }
    let body = parts.join("/");
    if absolute { format!("/{body}") } else { body }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refused_logins_ask_for_sign_in_others_say_why() {
        let login = format!("open failed: {}", crate::ssh_prompt::LOGIN_REQUIRED);
        assert_eq!(RemoteState::after_error(&login), RemoteState::SignInNeeded);
        assert_eq!(
            RemoteState::after_error("cannot stat /a on box: no such file"),
            RemoteState::CannotRefresh("cannot stat /a on box: no such file".into())
        );
        assert!(!RemoteState::Following.needs_attention());
        assert!(RemoteState::SignInNeeded.needs_attention());
    }

    #[test]
    fn remote_paths_resolve_against_the_shell_folder() {
        assert_eq!(resolve_remote_path("/srv/app", "notes.md"), "/srv/app/notes.md");
        assert_eq!(resolve_remote_path("/srv/app", "./out/../paper.pdf"), "/srv/app/paper.pdf");
        assert_eq!(resolve_remote_path("/srv/app", "/etc/hosts"), "/etc/hosts");
        assert_eq!(resolve_remote_path("/", "../../x"), "/x");
        assert_eq!(resolve_remote_path("/srv", "~/a.md"), "~/a.md");
        assert_eq!(
            RemoteOrigin { server: "me@box".into(), path: "/a.md".into() }.label(),
            "me@box:/a.md"
        );
    }
}

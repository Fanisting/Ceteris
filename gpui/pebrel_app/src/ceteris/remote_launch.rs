//! Shell text that starts a Ceteris tab in a remote folder: `cd` into the
//! folder, then optionally attach to or create the folder's tmux session.
//! Port of `buildRemoteLoginCommand`, `defaultTmuxSessionName` and
//! `SMART_TMUX_SCRIPT` in the Electron `src/main/session-manager.ts`.
//!
//! Key design:
//! - The result is a prelude. Pebrel's SSH startup runs it inside its own
//!   `sh -c` script, after the PTY marker and before it execs the login
//!   shell (with the agent hook bootstrap when the host has one), so leaving
//!   tmux lands in the remote shell instead of closing the tab, and the
//!   remote hook integration stays in charge of the final shell.
//! - tmux runs under `"${SHELL:-/bin/sh}" -lc`: some hosts only have tmux on
//!   PATH, or a working locale, after the login profile ran.
//! - The tmux script travels base64 encoded and runs as `sh -c "$(decode)"`.
//!   Nested quoting through two shells broke on `'#S'`, a heredoc would take
//!   the tty away from tmux, and `eval` would let its `exit` end the shell.
//! - Every build talks to its own tmux server (`tmux -L <socket>`), so a
//!   session of the Electron build is never attached by this one.
//! - Agent template commands are not part of the prelude: the tab types them
//!   into the remote shell once its prompt is ready, as local tabs do.
//!
//! Do not run anything here; this module only builds text and is unit tested.

use base64::Engine as _;

use super::remote_profile::{CeterisProfile, TmuxMode, TmuxOnMissing};

/// tmux server name of this build on remote hosts (`tmux -L`).
pub(crate) const TMUX_SOCKET: &str = "ceteris-next";

const SMART_TMUX_SCRIPT: &str = r#"
base=$CETERIS_TMUX_BASE
force=$CETERIS_TMUX_FORCE_CHOICE
socket=$CETERIS_TMUX_SOCKET
sessions=$(tmux -L "$socket" list-sessions -F '#S' 2>/dev/null | while IFS= read -r s; do
  if [ "$s" = "$base" ]; then
    printf '%s\n' "$s"
    continue
  fi
  prefix=$base-
  suffix=${s#$prefix}
  if [ "$suffix" != "$s" ] && printf '%s\n' "$suffix" | grep -Eq '^[0-9]+$'; then
    printf '%s\n' "$s"
  fi
done)
count=$(printf '%s\n' "$sessions" | sed '/^$/d' | wc -l | tr -d ' ')
new_session() {
  i=1
  while tmux -L "$socket" has-session -t "$base-$i" 2>/dev/null; do i=$((i + 1)); done
  tmux -L "$socket" new-session -s "$base-$i"
  exit $?
}
if [ "$count" = "0" ]; then
  tmux -L "$socket" new-session -s "$base"
  exit $?
fi
if [ "$count" = "1" ] && [ "$force" != "1" ]; then
  tmux -L "$socket" attach-session -t "$sessions"
  exit $?
fi
printf '\nCeteris found tmux sessions for %s:\n' "$base"
n=1
printf '%s\n' "$sessions" | sed '/^$/d' | while IFS= read -r s; do printf '  %s) attach %s\n' "$n" "$s"; n=$((n + 1)); done
printf '  n) create new session\nSelect: '
read ans
if [ "$ans" = "n" ] || [ "$ans" = "N" ] || [ -z "$ans" ]; then
  new_session
fi
if ! printf '%s\n' "$ans" | grep -Eq '^[0-9]+$'; then
  new_session
fi
if [ "$ans" -lt 1 ] 2>/dev/null; then
  new_session
fi
target=$(printf '%s\n' "$sessions" | sed '/^$/d' | sed -n "$ans"p)
if [ -n "$target" ]; then
  tmux -L "$socket" attach-session -t "$target"
  exit $?
fi
new_session
"#;

/// POSIX single quoting.
pub(crate) fn sh_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', r"'\''"))
}

/// `cd` into a remote folder. `~` and `~/x` expand on the server; a plain
/// `cd '~'` would look for a directory named `~`.
pub(crate) fn cd_command(remote_cwd: &str) -> String {
    let cwd = remote_cwd.trim();
    if cwd.is_empty() || cwd == "~" {
        return "cd".into();
    }
    if let Some(rest) = cwd.strip_prefix("~/") {
        return format!("cd \"$HOME\"/{}", sh_quote(rest));
    }
    format!("cd {}", sh_quote(cwd))
}

/// The tmux session family of a folder: `ceteris-<leaf>`, or a short hash
/// when the leaf has no usable characters.
pub(crate) fn tmux_session_name(remote_cwd: &str) -> String {
    let trimmed = remote_cwd.trim_end_matches('/');
    let normalized = if trimmed.is_empty() { "~" } else { trimmed };
    let leaf = if normalized == "~" {
        "home"
    } else {
        normalized.split('/').rfind(|part| !part.is_empty()).unwrap_or("root")
    };
    let mut safe = String::new();
    let mut dash = false;
    for ch in leaf.trim().to_lowercase().chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.' | '-') {
            safe.push(ch);
            dash = false;
        } else if !dash {
            safe.push('-');
            dash = true;
        }
    }
    let safe: String = safe.trim_matches('-').chars().take(48).collect();
    if !safe.is_empty() {
        return format!("ceteris-{safe}");
    }
    use sha2::{Digest as _, Sha256};
    let digest = Sha256::digest(remote_cwd.as_bytes());
    let hex: String = digest.iter().take(4).map(|byte| format!("{byte:02x}")).collect();
    format!("ceteris-{hex}")
}

fn smart_tmux_command(base: &str, force_choice: bool) -> String {
    let script = base64::engine::general_purpose::STANDARD.encode(SMART_TMUX_SCRIPT);
    format!(
        "CETERIS_TMUX_BASE={} CETERIS_TMUX_FORCE_CHOICE={} CETERIS_TMUX_SOCKET={} \
         sh -c \"$(printf %s {} | base64 -d)\"",
        sh_quote(base),
        if force_choice { '1' } else { '0' },
        sh_quote(TMUX_SOCKET),
        sh_quote(&script),
    )
}

/// The prelude for a new tab in `remote_cwd`. `others_open` is whether this
/// window or another already has a tab of the same folder; then the tmux
/// script lists the existing sessions instead of attaching to the only one.
pub(crate) fn prelude(remote_cwd: &str, profile: &CeterisProfile, others_open: bool) -> String {
    let cwd = if remote_cwd.trim().is_empty() { "~" } else { remote_cwd.trim() };
    let cd = format!(
        "{} || printf 'Ceteris: cannot open %s on this server; staying in the home folder.\\n' {} >&2",
        cd_command(cwd),
        sh_quote(cwd)
    );
    if profile.tmux_mode == TmuxMode::Disabled {
        return format!("{cd}; ");
    }
    let tmux = smart_tmux_command(&tmux_session_name(cwd), others_open);
    let inner = format!(
        "if command -v tmux >/dev/null 2>&1; then if {tmux}\nthen exit 0; else \
         printf %s\\\\n 'Ceteris: tmux attach or create failed on the remote host.' >&2; exit 127; fi; \
         else printf %s\\\\n 'Ceteris: tmux is not installed on the remote host.' >&2; exit 127; fi"
    );
    let login = format!("\"${{SHELL:-/bin/sh}}\" -lc {}", sh_quote(&inner));
    match profile.tmux_on_missing {
        TmuxOnMissing::FallbackShell => format!("{cd}; {login}; "),
        TmuxOnMissing::Fail => format!("{cd}; {login} || exit 127; "),
    }
}

/// The line typed into a remote shell to start an agent template: POSIX
/// quoted, with the template's environment through `env`.
pub(crate) fn remote_command_line(
    command: &str,
    args: &[String],
    env: &std::collections::BTreeMap<String, String>,
) -> String {
    let plain = |arg: &str| {
        !arg.is_empty()
            && arg.chars().all(|c| c.is_ascii_alphanumeric() || "-_./:=@%+,".contains(c))
    };
    let word = |arg: &str| if plain(arg) { arg.to_owned() } else { sh_quote(arg) };
    let mut parts = Vec::new();
    let env: Vec<_> = env.iter().filter(|(key, _)| !key.is_empty()).collect();
    if !env.is_empty() {
        parts.push("env".to_owned());
        parts.extend(env.iter().map(|(key, value)| word(&format!("{key}={value}"))));
    }
    parts.push(word(command.trim()));
    parts.extend(args.iter().map(|arg| word(arg)));
    parts.join(" ")
}

/// Splits an OpenSSH `ProxyJump` value (`a,b,c`) into the hop nearest the
/// target (`c`) and the chain that reaches that hop (`a,b`). OpenSSH connects
/// to `a` first, so the last entry is the one that talks to the target.
pub(crate) fn split_jump_chain(spec: &str) -> Option<(String, Option<String>)> {
    let hops: Vec<&str> = spec.split(',').map(str::trim).filter(|hop| !hop.is_empty()).collect();
    let (last, rest) = hops.split_last()?;
    Some(((*last).to_owned(), (!rest.is_empty()).then(|| rest.join(","))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmux(on_missing: TmuxOnMissing) -> CeterisProfile {
        CeterisProfile {
            tmux_mode: TmuxMode::AttachOrCreate,
            tmux_on_missing: on_missing,
            ..CeterisProfile::default()
        }
    }

    #[test]
    fn cd_expands_home_on_the_server_and_quotes_the_rest() {
        assert_eq!(cd_command("~"), "cd");
        assert_eq!(cd_command(""), "cd");
        assert_eq!(cd_command("~/my repo"), "cd \"$HOME\"/'my repo'");
        assert_eq!(cd_command("/srv/it's"), r"cd '/srv/it'\''s'");
    }

    #[test]
    fn session_names_follow_the_folder_leaf() {
        assert_eq!(tmux_session_name("~"), "ceteris-home");
        assert_eq!(tmux_session_name("/srv/My Repo/"), "ceteris-my-repo");
        assert_eq!(tmux_session_name("/"), "ceteris-home");
        assert_eq!(tmux_session_name("/a/b.c_d-e"), "ceteris-b.c_d-e");
        let long = format!("/x/{}", "a".repeat(80));
        assert_eq!(tmux_session_name(&long), format!("ceteris-{}", "a".repeat(48)));
        let hashed = tmux_session_name("/srv/日本");
        assert!(hashed.starts_with("ceteris-") && hashed.len() == "ceteris-".len() + 8);
    }

    #[test]
    fn disabled_tmux_only_changes_folder() {
        let text = prelude("~/repo", &CeterisProfile::default(), false);
        assert!(text.starts_with("cd \"$HOME\"/'repo' || printf"));
        assert!(!text.contains("tmux"));
    }

    #[test]
    fn tmux_uses_this_builds_server_and_the_folder_session() {
        let text = prelude("/srv/app", &tmux(TmuxOnMissing::FallbackShell), false);
        let encoded = base64::engine::general_purpose::STANDARD.encode(SMART_TMUX_SCRIPT);
        assert!(text.contains("-lc "));
        // The inner command is quoted once more for the login shell.
        assert!(text.contains("CETERIS_TMUX_BASE='\\''ceteris-app'\\''"));
        assert!(text.contains("CETERIS_TMUX_SOCKET='\\''ceteris-next'\\''"));
        assert!(text.contains("CETERIS_TMUX_FORCE_CHOICE=0"));
        assert!(text.contains(&encoded));
        assert!(!text.contains("|| exit 127"));
        assert!(prelude("/srv/app", &tmux(TmuxOnMissing::Fail), true).contains("|| exit 127; "));
        assert!(prelude("/srv/app", &tmux(TmuxOnMissing::Fail), true).contains("FORCE_CHOICE=1"));
    }

    #[test]
    fn the_smart_script_survives_base64_unchanged() {
        let encoded = base64::engine::general_purpose::STANDARD.encode(SMART_TMUX_SCRIPT);
        let decoded = base64::engine::general_purpose::STANDARD.decode(encoded).unwrap();
        assert_eq!(decoded, SMART_TMUX_SCRIPT.as_bytes());
        assert!(SMART_TMUX_SCRIPT.contains("tmux -L \"$socket\" new-session -s \"$base\""));
    }

    #[test]
    fn remote_template_lines_use_posix_quoting() {
        let env = std::collections::BTreeMap::from([("A".to_owned(), "x y".to_owned())]);
        let args = vec!["--model".to_owned(), "it's".to_owned()];
        assert_eq!(
            remote_command_line("claude", &args, &env),
            r"env 'A=x y' claude --model 'it'\''s'"
        );
        assert_eq!(remote_command_line("codex", &[], &Default::default()), "codex");
    }

    #[test]
    fn jump_chains_split_at_the_hop_next_to_the_target() {
        assert_eq!(split_jump_chain("a"), Some(("a".into(), None)));
        assert_eq!(split_jump_chain("a, b ,c"), Some(("c".into(), Some("a,b".into()))));
        assert_eq!(split_jump_chain(" , "), None);
    }
}

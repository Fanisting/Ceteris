//! A launch template's environment variables (Electron `Template.env`) on
//! the shell its tab starts.
//!
//! Key design:
//! - Templates run shell first, so the variables belong on the shell's
//!   process, not on the typed command line: typing `$env:KEY=...` would
//!   print API keys in the terminal and its scrollback.
//! - Pebrel already carries explicit variables on profile launches
//!   (`LaunchSession::Profile`, never written to the session file), so the
//!   configured shell is turned into a profile launch with the template's
//!   variables over the profile's own.
//!
//! Do not spawn here; the workspace opens the tab with the returned launch.

use std::collections::BTreeMap;

use crate::profile_environment::ProfileEnvironment;
use crate::session::LaunchSession;

/// `launch` (the configured shell for a folder) with `env` added on top.
///
/// # Errors
/// Variables Pebrel refuses (invalid or Ceteris owned names, NUL), or a
/// launch that is not a local shell.
pub(crate) fn with_env(
    launch: LaunchSession,
    env: &BTreeMap<String, String>,
) -> Result<LaunchSession, String> {
    let fix = "fix it in Settings, Ceteris, Launch templates";
    let template = ProfileEnvironment::from_pairs(env.clone())
        .map_err(|error| format!("template environment: {error}; {fix}"))?;
    let mut profile = match &launch {
        LaunchSession::Profile { .. } => {
            crate::profile_launch::resolve(&launch).expect("a profile launch resolves")
        },
        LaunchSession::Shell { name, program, args } => {
            plain_profile(name.clone(), program.clone(), args.clone())
        },
        LaunchSession::Default => {
            let shell = crate::platform::shell::snapshot_shell(None).ok_or_else(|| {
                format!(
                    "template environment: this platform has no default shell to carry it;                      pick a shell in Settings, Terminal ({fix})"
                )
            })?;
            let name = std::path::Path::new(shell.program())
                .file_stem()
                .map_or_else(|| shell.program().to_owned(), |s| s.to_string_lossy().into_owned());
            plain_profile(name, shell.program().to_owned(), shell.args().to_vec())
        },
        LaunchSession::Command { .. }
        | LaunchSession::Ssh { .. }
        | LaunchSession::Serial { .. } => {
            return Err(format!(
                "template environment needs a local shell, but the default shell setting \
                 resolves to {launch:?}; pick a local shell as the default, or remove the \
                 variables ({fix})"
            ));
        },
    };
    let insensitive = crate::platform::environment::names_case_insensitive();
    let mut merged = profile.env.0.clone();
    for (key, value) in template.0 {
        merged.retain(
            |known, _| {
                if insensitive { !known.eq_ignore_ascii_case(&key) } else { known != &key }
            },
        );
        merged.insert(key, value);
    }
    profile.env = ProfileEnvironment::from_pairs(merged)
        .map_err(|error| format!("template environment over the shell profile: {error}; {fix}"))?;
    Ok(crate::profile_launch::snapshot(profile))
}

/// The launch that runs `program` itself as the tab's process (a template's
/// "Run command directly"), with `env` when it has variables.
///
/// # Errors
/// Variables Pebrel refuses (invalid or Ceteris owned names, NUL).
pub(crate) fn direct(
    name: &str,
    program: &std::path::Path,
    args: &[String],
    env: &BTreeMap<String, String>,
) -> Result<LaunchSession, String> {
    let program = program.to_string_lossy().into_owned();
    if env.is_empty() {
        return Ok(LaunchSession::Command { name: name.to_owned(), program, args: args.to_vec() });
    }
    let env = ProfileEnvironment::from_pairs(env.clone()).map_err(|error| {
        format!("template environment: {error}; fix it in Settings, Ceteris, Launch templates")
    })?;
    Ok(crate::profile_launch::snapshot(crate::config::ui_config::Profile {
        env,
        ..plain_profile(name.to_owned(), program, args.to_vec())
    }))
}

fn plain_profile(
    name: String,
    command: String,
    args: Vec<String>,
) -> crate::config::ui_config::Profile {
    crate::config::ui_config::Profile {
        name,
        command,
        args,
        cwd: None,
        shell_id: None,
        terminal_profile_id: None,
        env: ProfileEnvironment::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect()
    }

    #[test]
    fn a_detected_shell_becomes_a_profile_carrying_the_variables() {
        let shell = LaunchSession::Shell {
            name: "PowerShell 7".into(),
            program: "pwsh.exe".into(),
            args: vec!["-NoLogo".into()],
        };
        let LaunchSession::Profile { name, command, args, env_snapshot, .. } =
            with_env(shell, &env(&[("API_KEY", "sk-1")])).unwrap()
        else {
            panic!("expected a profile launch");
        };
        assert_eq!((name.as_str(), command.as_str()), ("PowerShell 7", "pwsh.exe"));
        assert_eq!(args, ["-NoLogo"]);
        assert_eq!(env_snapshot.unwrap().0, env(&[("API_KEY", "sk-1")]));
    }

    #[test]
    fn template_variables_win_over_the_profile_ones() {
        let base = crate::profile_launch::snapshot(crate::config::ui_config::Profile {
            env: ProfileEnvironment::from_pairs(env(&[("A", "profile"), ("B", "keep")])).unwrap(),
            ..plain_profile("p".into(), "cmd.exe".into(), Vec::new())
        });
        let LaunchSession::Profile { env_snapshot, .. } =
            with_env(base, &env(&[("A", "template")])).unwrap()
        else {
            panic!("expected a profile launch");
        };
        assert_eq!(env_snapshot.unwrap().0, env(&[("A", "template"), ("B", "keep")]));
    }

    #[test]
    fn direct_runs_the_program_and_carries_variables_only_when_set() {
        let program = std::path::Path::new("C:/tools/tool.cmd");
        let plain = direct("Tool", program, &["-x".into()], &BTreeMap::new()).unwrap();
        let LaunchSession::Command { program: run, args, .. } = plain else {
            panic!("no variables: a plain command launch");
        };
        assert!(run.ends_with("tool.cmd"));
        assert_eq!(args, ["-x"]);
        let LaunchSession::Profile { command, env_snapshot, .. } =
            direct("Tool", program, &[], &env(&[("K", "v")])).unwrap()
        else {
            panic!("variables need a profile launch");
        };
        assert!(command.ends_with("tool.cmd"));
        assert_eq!(env_snapshot.unwrap().0, env(&[("K", "v")]));
    }

    #[test]
    fn ssh_launches_and_bad_names_are_refused() {
        let ssh = LaunchSession::Ssh { host: "box".into() };
        assert!(with_env(ssh, &env(&[("A", "1")])).unwrap_err().contains("local shell"));
        let bad = with_env(LaunchSession::Default, &env(&[("A=B", "1")])).unwrap_err();
        assert!(bad.contains("template environment"), "{bad}");
    }
}

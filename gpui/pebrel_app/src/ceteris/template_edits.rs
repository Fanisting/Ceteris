//! Changes the Settings template editor makes to the launch templates, and
//! saving `templates.json`. Port of the add / update / delete / set default
//! parts of the Electron `src/main/templates-manager.ts`.
//!
//! Key design:
//! - Built-ins can be edited and hidden but never deleted; the default
//!   template cannot be hidden, and choosing a hidden one as the default
//!   shows it again (Electron rules).
//! - Environment variables are `KEY=VALUE` lines, checked with the same
//!   rules as Pebrel's profile variables (names Ceteris owns are refused).
//! - The file keeps the Electron v1 shape so an Electron import still reads.
//!
//! Do not touch the UI here (`gpui_shell/ceteris/template_editor.rs` draws)
//! and do not start processes.

use std::collections::BTreeMap;
use std::path::Path;

use super::templates::{FILE_NAME, SHELL_ID, Template, Templates};

/// Why an edit was refused. The editor turns each into a localized line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum EditError {
    EmptyName,
    /// An env line without `=` or with an empty name.
    EnvLine(String),
    /// A name or value Pebrel's environment rules refuse, with the reason.
    EnvInvalid(String),
    NotFound(String),
    BuiltinDelete(String),
    HiddenDefault(String),
}

impl std::fmt::Display for EditError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyName => write!(f, "the template needs a name"),
            Self::EnvLine(line) => write!(f, "env line {line:?} is not KEY=VALUE"),
            Self::EnvInvalid(reason) => write!(f, "{reason}"),
            Self::NotFound(id) => write!(f, "template {id:?} does not exist"),
            Self::BuiltinDelete(id) => write!(f, "built-in template {id:?} cannot be deleted"),
            Self::HiddenDefault(name) => {
                write!(f, "{name:?} is the default template and cannot be hidden")
            },
        }
    }
}

/// The editor's text fields for one template.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Draft {
    pub name: String,
    pub icon: String,
    pub command: String,
    pub args: String,
    pub env: String,
    /// Shell first (type the command) or run the command directly.
    pub shell_first: bool,
    /// `keep_shell`, `close_session` or `hold` (`template_launch`).
    pub post_exit_action: String,
}

impl Draft {
    pub(crate) fn from_template(template: &Template) -> Self {
        Self {
            name: template.name.clone(),
            icon: template.icon.clone(),
            command: template.command.clone(),
            args: args_text(&template.args),
            env: env_text(&template.env),
            shell_first: template.shell_first,
            post_exit_action: template.post_exit_action.clone(),
        }
    }

    /// A blank custom template, as the Electron "New custom template" opens.
    pub(crate) fn new_custom() -> Self {
        Self {
            icon: "🔧".into(),
            shell_first: true,
            post_exit_action: super::template_launch::KEEP_SHELL.into(),
            ..Self::default()
        }
    }

    /// `base` with this draft's fields; keeps id, built-in flag and hidden
    /// flag.
    ///
    /// # Errors
    /// An empty name or an env line that is not a valid `KEY=VALUE`.
    pub(crate) fn apply(&self, base: Template) -> Result<Template, EditError> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err(EditError::EmptyName);
        }
        Ok(Template {
            name: name.to_owned(),
            icon: self.icon.trim().to_owned(),
            command: self.command.trim().to_owned(),
            args: parse_args(&self.args),
            env: parse_env(&self.env)?,
            shell_first: self.shell_first,
            post_exit_action: self.post_exit_action.clone(),
            ..base
        })
    }
}

/// Splits on whitespace; double quotes keep spaces inside one argument.
pub(crate) fn parse_args(text: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let (mut quoted, mut started) = (false, false);
    for c in text.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                started = true;
            },
            c if c.is_whitespace() && !quoted => {
                if started {
                    args.push(std::mem::take(&mut current));
                    started = false;
                }
            },
            c => {
                current.push(c);
                started = true;
            },
        }
    }
    if started {
        args.push(current);
    }
    args
}

/// The inverse of [`parse_args`] for display: arguments with spaces are
/// double quoted.
pub(crate) fn args_text(args: &[String]) -> String {
    args.iter()
        .map(|arg| {
            if arg.is_empty() || arg.chars().any(char::is_whitespace) {
                format!("\"{arg}\"")
            } else {
                arg.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Parses `KEY=VALUE` lines; blank lines are skipped, values keep their
/// spaces (an API key never has leading spaces by accident).
///
/// # Errors
/// A line without `=`, an empty name, or a name Pebrel's environment rules
/// refuse (invalid characters, NUL, a name Ceteris sets itself, duplicates).
pub(crate) fn parse_env(text: &str) -> Result<BTreeMap<String, String>, EditError> {
    let mut pairs = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Some((key, value)) = trimmed.split_once('=') else {
            return Err(EditError::EnvLine(line.to_owned()));
        };
        let key = key.trim();
        if key.is_empty() {
            return Err(EditError::EnvLine(line.to_owned()));
        }
        pairs.push((key.to_owned(), value.to_owned()));
    }
    crate::profile_environment::ProfileEnvironment::from_pairs(pairs)
        .map(|env| env.0)
        .map_err(|error| EditError::EnvInvalid(error.to_string()))
}

pub(crate) fn env_text(env: &BTreeMap<String, String>) -> String {
    env.iter().map(|(key, value)| format!("{key}={value}")).collect::<Vec<_>>().join("\n")
}

impl Templates {
    fn position(&self, id: &str) -> Result<usize, EditError> {
        self.templates.iter().position(|t| t.id == id).ok_or_else(|| EditError::NotFound(id.into()))
    }

    /// Adds a custom template built from `draft` and returns its new id.
    ///
    /// # Errors
    /// See [`Draft::apply`].
    pub(crate) fn add_custom(&mut self, draft: &Draft) -> Result<String, EditError> {
        let base = Template {
            id: super::folders::new_uuid(),
            name: String::new(),
            icon: String::new(),
            is_builtin: false,
            command: String::new(),
            args: Vec::new(),
            env: BTreeMap::new(),
            shell_first: true,
            post_exit_action: "keep_shell".into(),
            hidden: false,
        };
        let template = draft.apply(base)?;
        let id = template.id.clone();
        self.templates.push(template);
        Ok(id)
    }

    /// Replaces the fields of template `id` with `draft`.
    ///
    /// # Errors
    /// An unknown id, or see [`Draft::apply`].
    pub(crate) fn edit(&mut self, id: &str, draft: &Draft) -> Result<(), EditError> {
        let at = self.position(id)?;
        self.templates[at] = draft.apply(self.templates[at].clone())?;
        Ok(())
    }

    /// Deletes a custom template; the default falls back to the Shell.
    ///
    /// # Errors
    /// An unknown id or a built-in template.
    pub(crate) fn delete(&mut self, id: &str) -> Result<(), EditError> {
        let at = self.position(id)?;
        if self.templates[at].is_builtin {
            return Err(EditError::BuiltinDelete(id.into()));
        }
        self.templates.remove(at);
        if self.default_template_id == id {
            self.default_template_id = SHELL_ID.into();
        }
        Ok(())
    }

    /// Makes `id` the default; a hidden template is shown again, since the
    /// default is what opens with one click.
    ///
    /// # Errors
    /// An unknown id.
    pub(crate) fn set_default(&mut self, id: &str) -> Result<(), EditError> {
        let at = self.position(id)?;
        self.templates[at].hidden = false;
        self.default_template_id = id.into();
        Ok(())
    }

    /// Hides or shows `id` on the new tab page.
    ///
    /// # Errors
    /// An unknown id, or hiding the default template.
    pub(crate) fn set_hidden(&mut self, id: &str, hidden: bool) -> Result<(), EditError> {
        let at = self.position(id)?;
        if hidden && self.default_template_id == id {
            return Err(EditError::HiddenDefault(self.templates[at].name.clone()));
        }
        self.templates[at].hidden = hidden;
        Ok(())
    }

    pub(crate) fn to_json(&self) -> String {
        let file = serde_json::json!({
            "version": 1,
            "defaultTemplateId": self.default_template_id,
            "templates": self.templates,
        });
        serde_json::to_string_pretty(&file).expect("templates serialize to JSON")
    }

    /// Writes `dir/templates.json` atomically, keeping the previous file as
    /// `templates.json.bak`.
    ///
    /// # Errors
    /// The file cannot be written, with its path and what to check.
    pub(crate) fn save(&self, dir: &Path) -> Result<(), String> {
        let main = dir.join(FILE_NAME);
        if main.exists()
            && let Err(error) = std::fs::copy(&main, main.with_extension("json.bak"))
        {
            log::warn!("ceteris templates: cannot keep backup of {}: {error}", main.display());
        }
        crate::atomic_file::write(&main, self.to_json().as_bytes()).map_err(|error| {
            format!(
                "cannot save the launch templates to {}: {error}; check that the data folder \
                 is writable and the disk is not full",
                main.display()
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn args_split_on_spaces_and_quotes_keep_one_argument() {
        assert_eq!(parse_args("  --foo bar  \"a b\" \"\" "), ["--foo", "bar", "a b", ""]);
        assert!(parse_args("   ").is_empty());
        let args = parse_args("--x \"two words\"");
        assert_eq!(parse_args(&args_text(&args)), args);
    }

    #[test]
    fn env_lines_parse_and_bad_lines_are_refused() {
        let env = parse_env("API_KEY=sk-1=2\n\n  MODE = fast \n").unwrap();
        assert_eq!(env.get("API_KEY").map(String::as_str), Some("sk-1=2"));
        assert_eq!(env.get("MODE").map(String::as_str), Some(" fast"));
        assert_eq!(parse_env("JUSTKEY"), Err(EditError::EnvLine("JUSTKEY".into())));
        assert_eq!(parse_env("=v"), Err(EditError::EnvLine("=v".into())));
        assert!(matches!(parse_env("A=1\nA=2"), Err(EditError::EnvInvalid(_))));
        assert_eq!(parse_env(&env_text(&env)).unwrap(), env);
    }

    #[test]
    fn edit_keeps_identity_and_refuses_an_empty_name() {
        let mut templates = Templates::default();
        let mut draft = Draft::from_template(templates.get("codex").unwrap());
        draft.args = "--full-auto".into();
        draft.env = "OPENAI_BASE_URL=http://localhost".into();
        draft.shell_first = false;
        draft.post_exit_action = "hold".into();
        templates.edit("codex", &draft).unwrap();
        let codex = templates.get("codex").unwrap();
        assert!(codex.is_builtin);
        assert_eq!(codex.command_line().as_deref(), Some("codex --full-auto"));
        assert_eq!(codex.env.len(), 1);
        assert!(!codex.shell_first);
        assert_eq!(codex.post_exit_action, "hold");
        draft.name = "  ".into();
        assert_eq!(templates.edit("codex", &draft), Err(EditError::EmptyName));
        assert_eq!(templates.edit("gone", &draft), Err(EditError::NotFound("gone".into())));
    }

    #[test]
    fn custom_templates_add_and_delete_but_builtins_stay() {
        let mut templates = Templates::default();
        let draft = Draft { name: "Mine".into(), command: "my-tool".into(), ..Draft::new_custom() };
        let id = templates.add_custom(&draft).unwrap();
        assert!(!templates.get(&id).unwrap().is_builtin);
        templates.set_default(&id).unwrap();
        templates.delete(&id).unwrap();
        assert_eq!(templates.default_template_id, SHELL_ID, "default falls back to the Shell");
        assert_eq!(templates.delete("codex"), Err(EditError::BuiltinDelete("codex".into())));
    }

    #[test]
    fn default_cannot_hide_and_choosing_a_hidden_default_shows_it() {
        let mut templates = Templates::default();
        templates.set_hidden("codex", true).unwrap();
        templates.set_default("codex").unwrap();
        assert!(!templates.get("codex").unwrap().hidden);
        assert_eq!(
            templates.set_hidden("codex", true),
            Err(EditError::HiddenDefault("Codex".into()))
        );
    }

    #[test]
    fn save_round_trips_through_the_electron_shape() {
        let dir = tempfile::tempdir().unwrap();
        let mut templates = Templates::default();
        let draft = Draft {
            name: "Mine".into(),
            command: "my-tool".into(),
            env: "K=v".into(),
            ..Draft::new_custom()
        };
        let id = templates.add_custom(&draft).unwrap();
        templates.set_default(&id).unwrap();
        templates.save(dir.path()).unwrap();
        templates.save(dir.path()).unwrap();
        assert!(dir.path().join("templates.json.bak").is_file());
        assert_eq!(Templates::load(dir.path()).unwrap(), templates);
    }
}

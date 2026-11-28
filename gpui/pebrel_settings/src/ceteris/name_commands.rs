//! Settings of `name-commands` (ADR-020): `name:` at the start of a word in an
//! agent tab becomes its command. Off by default.
//!
//! The list is one line of the settings file: entries `name=command` joined by
//! `;`. Inside a command `%` and `;` are written `%25` and `%3B`. Names follow
//! the Electron rule (letters, digits, `_ . -`, starting with a letter or
//! digit, at most 32); commands are one non-empty line of at most 200 chars.
//! A missing key means the four default commands; `-` means an empty list
//! (the settings file drops empty values).

use crate::{RawSettings, UiValueKind};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NameCommand {
    pub name: String,
    /// The text typed instead of `name:`.
    pub command: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NameCommandSettings {
    pub enabled: bool,
    pub commands: Vec<NameCommand>,
}

impl Default for NameCommandSettings {
    fn default() -> Self {
        Self { enabled: false, commands: default_commands() }
    }
}

pub const MAX_COMMANDS: usize = 50;
const EMPTY_LIST: &str = "-";
pub const MAX_NAME_CHARS: usize = 32;
pub const MAX_COMMAND_CHARS: usize = 200;

pub fn default_commands() -> Vec<NameCommand> {
    ["compact", "model", "init", "status"]
        .iter()
        .map(|name| NameCommand { name: (*name).to_owned(), command: format!("/{name}") })
        .collect()
}

pub fn valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphanumeric())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
        && name.len() <= MAX_NAME_CHARS
}

pub fn valid_command(command: &str) -> bool {
    !command.trim().is_empty()
        && command.chars().count() <= MAX_COMMAND_CHARS
        && !command.chars().any(|c| c.is_control())
}

/// Parses the stored list. Invalid entries, duplicates (case-insensitive) and
/// entries past [`MAX_COMMANDS`] are dropped, so a hand edited file cannot
/// inject control text into a terminal.
pub fn parse_commands(value: &str) -> Vec<NameCommand> {
    let mut commands: Vec<NameCommand> = Vec::new();
    for entry in value.split(';').filter(|entry| !entry.trim().is_empty()) {
        let Some((name, command)) = entry.split_once('=') else { continue };
        let name = name.trim();
        let command = command.replace("%3B", ";").replace("%25", "%");
        if !valid_name(name)
            || !valid_command(&command)
            || commands.iter().any(|c| c.name.eq_ignore_ascii_case(name))
            || commands.len() == MAX_COMMANDS
        {
            continue;
        }
        commands.push(NameCommand { name: name.to_owned(), command });
    }
    commands
}

/// The stored form of `commands`.
///
/// # Errors
/// Names the first invalid or duplicate entry, so the editor can show it.
pub fn format_commands(commands: &[NameCommand]) -> Result<String, String> {
    if commands.len() > MAX_COMMANDS {
        return Err(format!("at most {MAX_COMMANDS} commands"));
    }
    let mut parts = Vec::with_capacity(commands.len());
    for (index, command) in commands.iter().enumerate() {
        if !valid_name(&command.name) {
            return Err(format!("name {:?} is not valid", command.name));
        }
        if commands[..index].iter().any(|c| c.name.eq_ignore_ascii_case(&command.name)) {
            return Err(format!("name {:?} is used twice", command.name));
        }
        if !valid_command(&command.command) {
            return Err(format!("command of {:?} is not valid", command.name));
        }
        let escaped = command.command.replace('%', "%25").replace(';', "%3B");
        parts.push(format!("{}={escaped}", command.name));
    }
    Ok(if parts.is_empty() { EMPTY_LIST.to_owned() } else { parts.join(";") })
}

impl NameCommandSettings {
    pub const ENABLED_KEY: &'static str = "ceteris_name_commands_enabled";
    pub const COMMANDS_KEY: &'static str = "ceteris_name_commands";
    #[cfg(test)]
    pub(crate) const KEYS: &'static [&'static str] = &[Self::ENABLED_KEY, Self::COMMANDS_KEY];

    pub(crate) fn from_raw(raw: &RawSettings) -> Self {
        Self {
            enabled: raw.bool_on(Self::ENABLED_KEY).unwrap_or(false),
            commands: raw.value(Self::COMMANDS_KEY).map_or_else(default_commands, parse_commands),
        }
    }

    pub(crate) fn kind(key: &str) -> Option<UiValueKind> {
        match key {
            Self::ENABLED_KEY => Some(UiValueKind::Boolean),
            Self::COMMANDS_KEY => Some(UiValueKind::String),
            _ => None,
        }
    }
}

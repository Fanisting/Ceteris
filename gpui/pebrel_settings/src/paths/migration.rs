//! Legacy file names inside backup archives made by older Pebrel and Nebula
//! builds. Ceteris never copies data from their directories; it only maps
//! names when a user imports such an archive by hand.

const LOCK_FILE: &str = ".pebrel-migration.lock";
const COMPLETE_FILE: &str = ".pebrel-migration-v1";

const DATA_FILES: &[(&str, &str)] = &[
    ("nebula_settings.txt", "pebrel_settings.txt"),
    ("nebula_assistant.txt", "pebrel_assistant.txt"),
    ("nebula_providers.json", "pebrel_providers.json"),
    ("nebula_backup.txt", "pebrel_backup.txt"),
    ("nebula_sync.txt", "pebrel_sync.txt"),
    ("nebula_theme.txt", "pebrel_theme.txt"),
    ("nebula_history.jsonl", "pebrel_history.jsonl"),
    ("nebula_history_wsl.jsonl", "pebrel_history_wsl.jsonl"),
    ("nebula_history_ssh.jsonl", "pebrel_history_ssh.jsonl"),
    ("nebula_debug.log", "pebrel_debug.log"),
    ("nebula-panic.log", "pebrel-panic.log"),
    ("nebula.luau", "pebrel.luau"),
    ("nebula.lua", "pebrel.lua"),
    ("nebula.toml", "pebrel.toml"),
    ("nebula.yml", "pebrel.yml"),
    ("nebula.yaml", "pebrel.yaml"),
];

/// Map persisted legacy names at migration and archive-import boundaries.
pub fn canonical_data_file_name(name: &str) -> &str {
    DATA_FILES.iter().find_map(|(old, new)| (*old == name).then_some(*new)).unwrap_or(name)
}

pub fn legacy_data_file_name(name: &str) -> Option<&'static str> {
    DATA_FILES.iter().find_map(|(old, new)| (*new == name).then_some(*old))
}

pub fn is_migration_artifact(name: &str) -> bool {
    name == LOCK_FILE
        || name == COMPLETE_FILE
        || name
            .rsplit_once(".pebrel-migrate-")
            .and_then(|(_, suffix)| suffix.strip_suffix(".tmp"))
            .is_some_and(|suffix| {
                let parts: Vec<_> = suffix.split('-').collect();
                parts.len() == 3
                    && parts.iter().all(|part| {
                        !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit())
                    })
            })
}

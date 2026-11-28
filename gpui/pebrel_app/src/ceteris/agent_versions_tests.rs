use std::collections::HashMap;

use super::*;

#[derive(Default)]
struct FakeProbe {
    files: HashMap<PathBuf, String>,
}

impl Probe for FakeProbe {
    fn exists(&self, path: &Path) -> bool {
        self.files.keys().any(|known| normalize(known) == normalize(path))
    }
    fn read_text(&self, path: &Path) -> Option<String> {
        self.files
            .iter()
            .find(|(known, _)| normalize(known) == normalize(path))
            .map(|(_, t)| t.clone())
    }
}

fn normalize(path: &Path) -> String {
    let mut parts: Vec<String> = Vec::new();
    for part in path.to_string_lossy().replace('\\', "/").split('/') {
        match part {
            ".." => {
                parts.pop();
            },
            "" | "." => {},
            other => parts.push(other.to_lowercase()),
        }
    }
    parts.join("/")
}

fn upgrade(id: &str, exe: &str, real: &str, probe: &FakeProbe) -> Option<String> {
    plan_upgrade(find_spec(id).unwrap(), Path::new(exe), Path::new(real), probe).map(|p| p.line())
}

#[test]
fn the_installer_follows_where_the_running_copy_lives() {
    let none = FakeProbe::default();
    assert_eq!(
        upgrade(
            "codex",
            "C:/x/codex.exe",
            "C:/Users/u/AppData/Local/Microsoft/WinGet/Packages/OpenAI.Codex_abc/codex.exe",
            &none
        )
        .as_deref(),
        Some("winget upgrade --id OpenAI.Codex --exact")
    );
    assert_eq!(
        upgrade("codex", "C:/x/codex.exe", "C:/Users/u/scoop/apps/codex/current/codex.exe", &none)
            .as_deref(),
        Some("scoop update codex")
    );
    assert_eq!(
        upgrade("gemini-cli", "C:/u/.bun/bin/gemini.exe", "C:/u/.bun/bin/gemini.exe", &none)
            .as_deref(),
        Some("bun add -g @google/gemini-cli@latest")
    );
    assert_eq!(
        upgrade(
            "aider",
            "/home/u/.local/bin/aider",
            "/home/u/.local/pipx/venvs/aider-chat/bin/aider",
            &none
        )
        .as_deref(),
        Some("pipx upgrade aider-chat")
    );
    assert_eq!(
        upgrade(
            "claude-code",
            "/opt/homebrew/bin/claude",
            "/opt/homebrew/Caskroom/claude-code/2.1/claude",
            &none
        )
        .as_deref(),
        Some("brew upgrade --cask claude-code")
    );
}

#[test]
fn npm_is_recognised_by_its_package_folder_else_the_self_update_is_used() {
    let mut probe = FakeProbe::default();
    probe.files.insert(
        PathBuf::from(
            "C:/Users/u/AppData/Roaming/npm/node_modules/@anthropic-ai/claude-code/package.json",
        ),
        "{}".into(),
    );
    let exe = "C:/Users/u/AppData/Roaming/npm/claude.cmd";
    assert_eq!(
        upgrade("claude-code", exe, exe, &probe).as_deref(),
        Some("npm install -g @anthropic-ai/claude-code@latest")
    );
    let other = "C:/tools/claude.exe";
    assert_eq!(
        upgrade("claude-code", other, other, &FakeProbe::default()).as_deref(),
        Some("claude update")
    );
    assert_eq!(upgrade("codex", other, other, &FakeProbe::default()), None);
}

#[test]
fn scoop_shims_name_their_app_in_the_shim_file() {
    let mut probe = FakeProbe::default();
    probe.files.insert(
        PathBuf::from("C:/Users/u/scoop/shims/codex.shim"),
        "path = \"C:\\Users\\u\\scoop\\apps\\codex-cli\\current\\codex.exe\"".into(),
    );
    let exe = "C:/Users/u/scoop/shims/codex.exe";
    assert_eq!(upgrade("codex", exe, exe, &probe).as_deref(), Some("scoop update codex-cli"));
}

#[test]
fn versions_parse_compare_and_give_a_status() {
    assert_eq!(parse_version("2.1.3 (Claude Code)").as_deref(), Some("2.1.3"));
    assert_eq!(parse_version("codex-cli 0.46.0").as_deref(), Some("0.46.0"));
    assert_eq!(parse_version("v12.4").as_deref(), Some("12.4"));
    assert_eq!(parse_version("no version"), None);
    assert!(compare_versions("0.9.10", "0.10.0").is_lt());
    assert!(compare_versions("1.2", "1.2.0").is_eq());
    assert_eq!(status(false, None, None), Status::Missing);
    assert_eq!(status(true, Some("1.0"), None), Status::Installed);
    assert_eq!(status(true, Some("1.0.0"), Some("1.0.1")), Status::Outdated);
    assert_eq!(status(true, Some("1.0.1"), Some("1.0.1")), Status::Current);
}

#[test]
fn registry_replies_are_read_per_kind() {
    let npm = serde_json::json!({"version": "2.1.5"});
    let pypi = serde_json::json!({"info": {"version": "0.86.1"}});
    assert_eq!(read_registry_version(Registry::Npm("x"), &npm).as_deref(), Some("2.1.5"));
    assert_eq!(read_registry_version(Registry::Pypi("x"), &pypi).as_deref(), Some("0.86.1"));
    assert_eq!(read_registry_version(Registry::Npm("x"), &pypi), None);
    assert_eq!(registry_url(Registry::Pypi("kimi-cli")), "https://pypi.org/pypi/kimi-cli/json");
}

#[test]
fn path_scan_takes_one_hit_per_folder_with_pathext() {
    let root = std::env::temp_dir().join(format!("ceteris-agent-path-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (a, b) = (root.join("a"), root.join("b"));
    std::fs::create_dir_all(&a).unwrap();
    std::fs::create_dir_all(&b).unwrap();
    std::fs::write(a.join("codex"), "sh").unwrap();
    std::fs::write(a.join("codex.cmd"), "@echo").unwrap();
    std::fs::write(b.join("codex.exe"), "").unwrap();
    let path = std::env::join_paths([&a, &b, &a]).unwrap();
    let hits = find_on_path("codex", &path.to_string_lossy(), Some(".EXE;.CMD"));
    assert_eq!(hits, [a.join("codex.cmd"), b.join("codex.exe")]);
    std::fs::remove_dir_all(&root).unwrap();
}

use super::*;

fn temp_dir(name: &str) -> std::path::PathBuf {
    let dir =
        std::env::temp_dir().join(format!("ceteris-model-options-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn claude_own_reads_model_and_effort_or_the_per_model_entry() {
    let dir = temp_dir("claude");
    assert_eq!(claude_own(&dir).unwrap(), ModelEffort::default());
    std::fs::write(dir.join("settings.json"), r#"{"model":"opus","effortLevel":"high"}"#).unwrap();
    assert_eq!(
        claude_own(&dir).unwrap(),
        ModelEffort { model: "opus".into(), effort: "high".into() }
    );
    std::fs::write(
        dir.join("settings.json"),
        r#"{"model":"opus","modelSettings":{"claude-opus-5-5":{"effortLevel":"xhigh"}}}"#,
    )
    .unwrap();
    assert_eq!(claude_own(&dir).unwrap().effort, "xhigh");
    std::fs::write(dir.join("settings.json"), "{ not json").unwrap();
    assert!(claude_own(&dir).is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn codex_own_reads_top_level_keys_only() {
    let dir = temp_dir("codex-own");
    std::fs::write(
        dir.join("config.toml"),
        "model = \"gpt-6.1-sol\"\nmodel_reasoning_effort = 'high'\nother = 1\n[profiles.x]\nmodel = \"no\"\n",
    )
    .unwrap();
    assert_eq!(
        codex_own(&dir).unwrap(),
        ModelEffort { model: "gpt-6.1-sol".into(), effort: "high".into() }
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn codex_models_skip_hidden_and_fall_back_to_default_efforts() {
    let dir = temp_dir("codex-models");
    assert!(codex_models(&dir).unwrap().is_empty());
    std::fs::write(
        dir.join("models_cache.json"),
        r#"{"models":[
            {"slug":"a","display_name":"A","supported_reasoning_levels":[{"effort":"low"},"high"]},
            {"slug":"b","visibility":"hide"},
            {"slug":"c"}
        ]}"#,
    )
    .unwrap();
    let models = codex_models(&dir).unwrap();
    assert_eq!(models.len(), 2);
    assert_eq!(models[0].label, "A");
    assert_eq!(models[0].efforts, ["low", "high"]);
    assert_eq!(models[1].efforts, CODEX_FALLBACK_EFFORTS);
    let options = Options { own: ModelEffort::default(), models };
    assert_eq!(options.efforts_for("c"), CODEX_FALLBACK_EFFORTS);
    assert_eq!(options.efforts_for(""), ["low", "high"]);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn claude_options_list_aliases_with_labels() {
    let dir = temp_dir("claude-options");
    let dirs = Dirs { home: dir.clone(), claude: dir.clone(), codex: dir.clone() };
    std::fs::write(dir.join("settings.json"), "{").unwrap();
    let (options, errors) = options(ModelAgent::Claude, &dirs);
    assert_eq!(errors.len(), 1, "a bad file is reported, the models still listed");
    assert_eq!(options.models.len(), CLAUDE_MODELS.len());
    assert_eq!(model_label(ModelAgent::Claude, "opus"), "Opus");
    assert_eq!(model_label(ModelAgent::Claude, "claude-sonnet-5-5"), "Sonnet");
    assert_eq!(model_label(ModelAgent::Codex, "gpt-x"), "gpt-x");
    std::fs::remove_dir_all(&dir).unwrap();
}

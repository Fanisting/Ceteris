//! `tabctl.*`: the runtime methods behind the ceteris-next-tabs agent tools (Ceteris ADR-024,
//! ADR-033, ADR-059, ADR-060), called by the `ceteris-mcp` binary as the pane it runs in.
//!
//! Key design:
//! - Every request names its caller (`caller_pane_id`, from the pane's environment). The
//!   rule is checked on every request against the live snapshot: the caller exists, has
//!   not exited, and for everything except `open_file` and `add_prompt` is marked
//!   Coordinator (`crate::tab_control`). Unmarking a tab cuts it off at once.
//! - Scope is the caller's folder (`tab_control::folder_key`). Tabs elsewhere are not
//!   listed and cannot be named. A coordinator cannot close or type into itself.
//! - The actions reuse the existing runtime methods (`tab.new`, `agent.start`,
//!   `pane.prompt`, `pane.paste`, `pane.send_key`, `pane.read`, `tab.rename`, `tab.open`,
//!   `tab.focus`) through the same parser and dispatcher, so their validation and UI
//!   behaviour stay in one place. Only closing a busy pane needs its own UI request
//!   (`tabs::Request::ClosePane`), because `tab.close` asks the user to confirm.
//! - New tabs open in the caller's window and the caller's tab is focused again, so the
//!   coordinator stays in view; the user clicks the new tab to watch it.
//! - Typing: text first, then the named keys, then Enter after a short pause. Text alone
//!   with submit goes through `pane.prompt`/`pane.paste` submit, which knows how each agent
//!   wants its Enter.
//! - Results keep the field names of the Electron tab control pipe (TabSummary and
//!   friends), so `ceteris-mcp` prints the same texts as the Electron plugin.
//!
//! Do not mark or unmark coordinators here: only the user does that, from the tab menu.
//! Do not open tabs for SSH panes: their login needs the SSH profile flow.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{ApiError, RuntimeTaskState};
use crate::tab_control as registry;

pub(super) const PREFIX: &str = "tabctl.";

/// Methods for `runtime.describe`.
pub(super) const METHODS: [&str; 10] = [
    "tabctl.list",
    "tabctl.get",
    "tabctl.templates",
    "tabctl.create",
    "tabctl.close",
    "tabctl.input",
    "tabctl.read",
    "tabctl.rename",
    "tabctl.open_file",
    "tabctl.add_prompt",
];

/// Ops any live pane may call; the others need the Coordinator role.
const ANY_PANE: [&str; 2] = ["open_file", "add_prompt"];

/// Pause between typed text and the Enter that sends it: an agent reads text and Enter
/// that arrive in one chunk as a paste and inserts a newline instead of sending.
pub(super) const SUBMIT_DELAY: Duration = Duration::from_millis(150);
/// Pause between named keys, so a TUI handles each as its own key press.
pub(super) const KEY_DELAY: Duration = Duration::from_millis(40);
const DEFAULT_READ_LINES: f64 = 80.0;
const MAX_READ_LINES: f64 = 2000.0;
const MAX_INPUT_CHARS: usize = 64 * 1024;
const MAX_OPEN_FILES: usize = 20;
const MAX_NAME_CHARS: usize = 200;
const AGENT_NAME_ATTEMPTS: usize = 20;

/// Named keys `send_input` may press: (name, runtime key, shift, control).
const KEYS: [(&str, &str, bool, bool); 13] = [
    ("enter", "enter", false, false),
    ("escape", "escape", false, false),
    ("tab", "tab", false, false),
    ("shift-tab", "tab", true, false),
    ("backspace", "backspace", false, false),
    ("space", " ", false, false),
    ("up", "up", false, false),
    ("down", "down", false, false),
    ("right", "right", false, false),
    ("left", "left", false, false),
    ("ctrl-c", "c", false, true),
    ("ctrl-d", "d", false, true),
    ("ctrl-l", "l", false, true),
];

/// What the handler needs from the app; the live runtime or a fake in tests.
pub(super) trait Backend {
    /// The current runtime snapshot as JSON (`RuntimeSnapshot`).
    fn snapshot(&self) -> Result<Value, ApiError>;
    /// Runs an existing runtime method (`tab.new`, `pane.read`, ...) and returns its result.
    fn run(&self, method: &str, params: Value) -> Result<Value, ApiError>;
    /// Closes a pane (its tab when it is the last pane) without asking, ending its process.
    fn close_pane(&self, window_id: u64, pane_id: u64) -> Result<Value, ApiError>;
    /// How the viewer shows this file (`markdown`, `pdf`, `image`, `text`), `None` if it cannot.
    fn file_kind(&self, path: &Path) -> Option<&'static str>;
    fn is_file(&self, path: &Path) -> bool;
    /// Whether the file viewer shows this file beside the caller's terminal
    /// pane (Ceteris); the others open as document tabs (PDFs for now).
    fn shows_beside(&self, path: &Path) -> bool;
    /// Whether `path` is a file on `server` (background check: never asks for a
    /// login; a refused login comes back as the error).
    fn remote_is_file(&self, server: &str, path: &str) -> Result<bool, String>;
    /// Adds a preset prompt; `Err` carries the reason it was refused.
    fn add_prompt(
        &self,
        text: &str,
        name: Option<&str>,
    ) -> Result<crate::preset_prompts::Added, String>;
    fn sleep(&self, duration: Duration);
}

fn code_error(code: &str, message: impl Into<String>) -> ApiError {
    ApiError::new(code, message)
}

fn bad_request(message: impl Into<String>) -> ApiError {
    ApiError::invalid_params(message)
}

// ---- snapshot view -------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct View {
    windows: Vec<ViewWindow>,
}

#[derive(Debug, Deserialize)]
struct ViewWindow {
    id: u64,
    tabs: Vec<ViewTab>,
}

#[derive(Debug, Deserialize)]
struct ViewTab {
    #[serde(default)]
    tab_id: Option<String>,
    index: usize,
    active: bool,
    label: String,
    panes: Vec<ViewPane>,
}

#[derive(Debug, Deserialize)]
struct ViewPane {
    id: u64,
    title: String,
    cwd: String,
    ssh_destination: Option<String>,
    #[serde(default)]
    agent: Option<ViewAgent>,
    task_state: RuntimeTaskState,
}

#[derive(Debug, Deserialize)]
struct ViewAgent {
    kind: String,
}

/// One terminal pane and where it sits.
#[derive(Clone, Copy)]
struct Located<'a> {
    window_id: u64,
    tab: &'a ViewTab,
    pane: &'a ViewPane,
}

impl Located<'_> {
    fn folder(&self) -> String {
        registry::folder_key(self.pane.id, self.window_id)
    }

    fn name(&self) -> &str {
        // A tab is one session in Ceteris; a split pane goes by its own title.
        if self.tab.panes.len() == 1 { &self.tab.label } else { &self.pane.title }
    }

    fn template_id(&self) -> String {
        registry::template(self.pane.id).unwrap_or_else(|| match &self.pane.agent {
            Some(agent) => template_id_for_slug(&agent.kind),
            None => "shell".to_owned(),
        })
    }
}

impl View {
    fn load(backend: &dyn Backend) -> Result<Self, ApiError> {
        serde_json::from_value(backend.snapshot()?).map_err(|error| {
            code_error(
                "invalid_runtime_response",
                format!("the runtime snapshot does not have the expected shape: {error}"),
            )
        })
    }

    fn panes(&self) -> impl Iterator<Item = Located<'_>> {
        self.windows.iter().flat_map(|window| {
            window.tabs.iter().flat_map(move |tab| {
                tab.panes.iter().map(move |pane| Located { window_id: window.id, tab, pane })
            })
        })
    }

    fn find(&self, pane_id: u64) -> Option<Located<'_>> {
        self.panes().find(|located| located.pane.id == pane_id)
    }

    /// Panes in the caller's folder, oldest first (pane ids only grow).
    fn folder_panes(&self, caller: &Located<'_>) -> Vec<Located<'_>> {
        let folder = caller.folder();
        let mut panes: Vec<_> = self.panes().filter(|located| located.folder() == folder).collect();
        panes.sort_by_key(|located| located.pane.id);
        panes
    }
}

/// Ceteris template id for a runtime agent slug: Claude Code keeps its Electron id.
fn template_id_for_slug(slug: &str) -> String {
    if slug == "claude" { "claude-code".to_owned() } else { slug.to_owned() }
}

// ---- summaries -----------------------------------------------------------------------

/// Whether a pane's process exited, and its exit code when the reason names one.
fn exit_status(
    backend: &dyn Backend,
    located: &Located<'_>,
) -> Result<(bool, Option<i64>), ApiError> {
    // Only a failed pane can have exited; skip the read for the others.
    if located.pane.task_state != RuntimeTaskState::Failed {
        return Ok((false, None));
    }
    let read = match backend.run(
        "pane.read",
        json!({ "window_id": located.window_id, "pane_id": located.pane.id, "lines": 1 }),
    ) {
        Ok(read) => read,
        // An SSH pane whose connection failed has no session left to read or type into.
        Err(error) if error.code == "ssh_not_ready" => return Ok((true, None)),
        Err(error) => return Err(error),
    };
    let exited = read.get("exited").and_then(Value::as_bool).unwrap_or(false);
    let code = read.get("exit_reason").and_then(Value::as_str).and_then(exit_code);
    Ok((exited, code))
}

/// The number after "code" in an exit reason such as "exited with code 1".
fn exit_code(reason: &str) -> Option<i64> {
    let lower = reason.to_ascii_lowercase();
    let after = &reason[lower.find("code")? + 4..];
    let number: String = after
        .trim_start_matches(|c: char| c.is_whitespace() || c == ':' || c == '=')
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '-')
        .collect();
    number.parse().ok()
}

fn agent_phase(located: &Located<'_>) -> Value {
    if located.pane.agent.is_none() {
        return Value::Null;
    }
    json!(match located.pane.task_state {
        RuntimeTaskState::Running => "working",
        RuntimeTaskState::Attention | RuntimeTaskState::WaitingInput => "blocked",
        RuntimeTaskState::Idle | RuntimeTaskState::Finished | RuntimeTaskState::Failed => "done",
    })
}

/// One tab as the coordinator sees it (Electron `TabSummary`).
fn summarize(
    backend: &dyn Backend,
    located: &Located<'_>,
    caller_id: u64,
) -> Result<Value, ApiError> {
    let (exited, code) = exit_status(backend, located)?;
    let state = if exited {
        "exited"
    } else if located.pane.task_state == RuntimeTaskState::Running {
        "active"
    } else {
        "idle"
    };
    let mut summary = json!({
        "id": located.pane.id.to_string(),
        "name": located.name(),
        "templateId": located.template_id(),
        "state": state,
        "agentPhase": agent_phase(located),
        "coordinator": registry::role(located.pane.id).controls_tabs(),
        "self": located.pane.id == caller_id,
        "cwd": located.pane.cwd,
    });
    if let (true, Some(code)) = (exited, code) {
        summary["exitCode"] = json!(code);
    }
    Ok(summary)
}

// ---- request handling ----------------------------------------------------------------

fn string_arg(args: &Map<String, Value>, key: &str) -> Result<Option<String>, ApiError> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => Ok(Some(value.clone())),
        Some(_) => Err(bad_request(format!("{key} must be a string"))),
    }
}

fn clamp_lines(args: &Map<String, Value>, key: &str, fallback: f64) -> usize {
    let value = args.get(key).and_then(Value::as_f64).filter(|value| value.is_finite());
    value.unwrap_or(fallback).floor().clamp(1.0, MAX_READ_LINES) as usize
}

fn truncate_chars(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// Answers one `tabctl.*` request.
pub(super) fn handle(
    backend: &dyn Backend,
    method: &str,
    params: &Value,
) -> Result<Value, ApiError> {
    let op = method.strip_prefix(PREFIX).filter(|op| METHODS.contains(&method) && !op.is_empty());
    let Some(op) = op else {
        return Err(code_error(
            "method_not_found",
            format!("runtime API method {method:?} does not exist"),
        ));
    };
    let Some(args) = params.as_object() else {
        return Err(bad_request("params must be an object"));
    };
    let caller_id = args.get("caller_pane_id").and_then(Value::as_u64).ok_or_else(|| {
        bad_request("caller_pane_id is required: the pane the agent runs in (CETERIS_PANE_ID)")
    })?;
    let view = View::load(backend)?;
    let caller = view.find(caller_id).ok_or_else(|| {
        code_error(
            "unknown_caller",
            format!(
                "Pane {caller_id} is not open in the running Ceteris. Open the agent in a new \
                 Ceteris tab."
            ),
        )
    })?;
    if exit_status(backend, &caller)?.0 {
        return Err(code_error("not_coordinator", "This tab has exited."));
    }
    if !ANY_PANE.contains(&op) && !registry::role(caller_id).controls_tabs() {
        return Err(code_error(
            "not_coordinator",
            "Only coordinator tabs may control tabs. Right-click this tab in Ceteris and tick \
             Coordinator.",
        ));
    }
    let result = match op {
        "list" => {
            let tabs = view
                .folder_panes(&caller)
                .iter()
                .map(|located| summarize(backend, located, caller_id))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(json!({ "folder": caller.folder(), "tabs": tabs }))
        },
        "get" => summarize(backend, &target(&view, &caller, args.get("tab"), true)?, caller_id),
        "templates" => Ok(Value::Array(templates().iter().map(Template::to_json).collect())),
        "create" => create(backend, &caller, args),
        "close" => {
            let target = target(&view, &caller, args.get("tab"), false)?;
            backend.close_pane(target.window_id, target.pane.id)?;
            log::info!("tabctl close pane_id={} by coordinator {caller_id}", target.pane.id);
            Ok(json!({ "closed": target.pane.id.to_string() }))
        },
        "rename" => rename(backend, &view, &caller, args),
        "input" => input(backend, &view, &caller, args),
        "read" => {
            let target = target(&view, &caller, args.get("tab"), true)?;
            let lines = clamp_lines(args, "lines", DEFAULT_READ_LINES);
            let read = backend.run(
                "pane.read",
                json!({ "window_id": target.window_id, "pane_id": target.pane.id, "lines": lines }),
            )?;
            Ok(json!({
                "tab": summarize(backend, &target, caller_id)?,
                "screen": read.get("text").and_then(Value::as_str).unwrap_or(""),
            }))
        },
        "open_file" => open_file(backend, &view, &caller, args),
        "add_prompt" => add_prompt(backend, caller_id, args),
        _ => unreachable!("METHODS lists every op"),
    };
    if let Err(error) = &result {
        log::info!("tabctl {op} refused for pane {caller_id}: {} {}", error.code, error.message);
    }
    result
}

/// Resolves a tab named by pane id, a unique id prefix of 4 or more characters, or its exact
/// name if only one tab has it. Only tabs in the caller's folder count.
fn target<'a>(
    view: &'a View,
    caller: &Located<'_>,
    reference: Option<&Value>,
    allow_self: bool,
) -> Result<Located<'a>, ApiError> {
    let key = match reference {
        Some(Value::String(key)) if !key.trim().is_empty() => key.trim(),
        _ => return Err(bad_request("tab must be a tab id or name from list_tabs")),
    };
    let tabs = view.folder_panes(caller);
    let mut matches: Vec<_> = tabs.iter().filter(|t| t.pane.id.to_string() == key).collect();
    if matches.is_empty() && key.chars().count() >= 4 {
        matches = tabs.iter().filter(|t| t.pane.id.to_string().starts_with(key)).collect();
    }
    if matches.is_empty() {
        matches = tabs.iter().filter(|t| t.name() == key).collect();
    }
    let found = match matches.as_slice() {
        [] => {
            return Err(code_error(
                "target_not_found",
                format!("No tab \"{key}\" in this folder. Call list_tabs for the current ids."),
            ));
        },
        [one] => **one,
        many => {
            return Err(code_error(
                "ambiguous_target",
                format!("\"{key}\" matches {} tabs; use the full id from list_tabs.", many.len()),
            ));
        },
    };
    if found.pane.id == caller.pane.id && !allow_self {
        return Err(code_error(
            "self_target",
            "A coordinator cannot close or type into its own tab.",
        ));
    }
    Ok(found)
}

struct Template {
    id: String,
    name: &'static str,
    kind: Option<crate::ai_agents::AgentKind>,
    command: Option<String>,
}

impl Template {
    fn to_json(&self) -> Value {
        let mut words = self.command.as_deref().unwrap_or("").split_whitespace();
        let command = words.next();
        let args: Vec<&str> = words.collect();
        json!({ "id": self.id, "name": self.name, "command": command, "args": args })
    }
}

/// Shell plus every agent the runtime knows how to start (`AgentKind::start_command`).
fn templates() -> Vec<Template> {
    let shell = Template { id: "shell".into(), name: "Shell", kind: None, command: None };
    std::iter::once(shell)
        .chain(crate::ai_agents::AgentKind::ALL.into_iter().filter_map(|kind| {
            let command = kind.start_command()?;
            Some(Template {
                id: template_id_for_slug(kind.slug()),
                name: kind.display_name(),
                kind: Some(kind),
                command: Some(command),
            })
        }))
        .collect()
}

fn find_template(reference: &str) -> Result<Template, ApiError> {
    let lower = reference.to_lowercase();
    let all = templates();
    let known = all.iter().map(|t| format!("{} ({})", t.id, t.name)).collect::<Vec<_>>().join(", ");
    all.into_iter()
        .find(|t| {
            t.id == reference
                || t.kind.is_some_and(|kind| kind.slug() == reference)
                || t.name.to_lowercase() == lower
        })
        .ok_or_else(|| {
            code_error("target_not_found", format!("No template \"{reference}\". Known: {known}."))
        })
}

fn action_pane_id(result: &Value, method: &str) -> Result<u64, ApiError> {
    result.pointer("/action/pane_id").and_then(Value::as_u64).ok_or_else(|| {
        code_error("invalid_runtime_response", format!("{method} did not return the new pane id"))
    })
}

fn create(
    backend: &dyn Backend,
    caller: &Located<'_>,
    args: &Map<String, Value>,
) -> Result<Value, ApiError> {
    if caller.pane.ssh_destination.is_some() {
        return Err(bad_request(
            "Opening tabs in an SSH folder is not supported; open them from the Ceteris window.",
        ));
    }
    let reference = string_arg(args, "template")?.map(|t| t.trim().to_owned());
    let template =
        find_template(reference.as_deref().filter(|t| !t.is_empty()).unwrap_or("shell"))?;
    let name =
        truncate_chars(string_arg(args, "name")?.as_deref().unwrap_or("").trim(), MAX_NAME_CHARS);
    let folder = registry::folder(caller.pane.id);
    let cwd = folder
        .clone()
        .or_else(|| (!caller.pane.cwd.is_empty()).then(|| PathBuf::from(&caller.pane.cwd)));
    let window_id = caller.window_id;
    let mut params = json!({ "window_id": window_id });
    if let Some(cwd) = &cwd {
        params["cwd"] = json!(cwd);
    }
    let pane_id = match template.kind {
        None => action_pane_id(&backend.run("tab.new", params)?, "tab.new")?,
        Some(kind) => start_agent(backend, kind, &name, &template.id, params)?,
    };
    registry::set_template(pane_id, &template.id);
    if let Some(folder) = folder {
        registry::set_folder(pane_id, folder);
    }
    log::info!(
        "tabctl create pane_id={pane_id} template={} window_id={window_id} by coordinator {}",
        template.id,
        caller.pane.id
    );
    // Opening a tab focuses it; give the coordinator its view back.
    if caller.tab.active
        && let Some(tab_id) = &caller.tab.tab_id
        && let Err(error) =
            backend.run("tab.focus", json!({ "window_id": window_id, "tab_id": tab_id }))
    {
        log::warn!(
            "tabctl create could not refocus the coordinator tab {tab_id}: {}",
            error.message
        );
    }
    let view = View::load(backend)?;
    let created = view.find(pane_id).ok_or_else(|| {
        code_error("action_failed", format!("the new pane {pane_id} closed right after it opened"))
    })?;
    if !name.is_empty() && created.name() != name {
        backend.run(
            "tab.rename",
            json!({ "window_id": created.window_id, "tab_index": created.tab.index, "name": name }),
        )?;
        let view = View::load(backend)?;
        let renamed = view.find(pane_id).ok_or_else(|| {
            code_error("action_failed", format!("the new pane {pane_id} closed while renaming"))
        })?;
        return summarize(backend, &renamed, caller.pane.id);
    }
    summarize(backend, &created, caller.pane.id)
}

/// Starts an agent through `agent.start`, which needs a name no live agent uses: the tab
/// name or the template id, with a number added until one is free.
fn start_agent(
    backend: &dyn Backend,
    kind: crate::ai_agents::AgentKind,
    name: &str,
    template_id: &str,
    mut params: Value,
) -> Result<u64, ApiError> {
    let base = truncate_chars(if name.is_empty() { template_id } else { name }, 56);
    params["kind"] = json!(kind.slug());
    let mut last = None;
    for attempt in 1..=AGENT_NAME_ATTEMPTS {
        params["name"] =
            json!(if attempt == 1 { base.clone() } else { format!("{base}-{attempt}") });
        match backend.run("agent.start", params.clone()) {
            Ok(result) => return action_pane_id(&result, "agent.start"),
            Err(error) if error.code == "agent_name_conflict" => last = Some(error),
            Err(error) => return Err(error),
        }
    }
    Err(last.expect("at least one attempt ran"))
}

fn rename(
    backend: &dyn Backend,
    view: &View,
    caller: &Located<'_>,
    args: &Map<String, Value>,
) -> Result<Value, ApiError> {
    let target = target(view, caller, args.get("tab"), true)?;
    let name = string_arg(args, "name")?.map(|name| name.trim().to_owned()).unwrap_or_default();
    if name.is_empty() {
        return Err(bad_request("name must be a non-empty string"));
    }
    let name = truncate_chars(&name, MAX_NAME_CHARS);
    backend.run(
        "tab.rename",
        json!({ "window_id": target.window_id, "tab_index": target.tab.index, "name": name }),
    )?;
    let pane_id = target.pane.id;
    let view = View::load(backend)?;
    let renamed = view.find(pane_id).ok_or_else(|| {
        code_error("target_not_found", format!("Tab {pane_id} closed while renaming."))
    })?;
    summarize(backend, &renamed, caller.pane.id)
}

fn input(
    backend: &dyn Backend,
    view: &View,
    caller: &Located<'_>,
    args: &Map<String, Value>,
) -> Result<Value, ApiError> {
    let target = target(view, caller, args.get("tab"), false)?;
    if exit_status(backend, &target)?.0 {
        return Err(code_error(
            "action_failed",
            format!("Tab {} has exited; it takes no input.", target.pane.id),
        ));
    }
    let text = string_arg(args, "text")?.unwrap_or_default();
    let typed = text.chars().count();
    if typed > MAX_INPUT_CHARS {
        return Err(bad_request(format!(
            "text is {typed} characters; the limit is {MAX_INPUT_CHARS}"
        )));
    }
    let key_names: Vec<&str> = KEYS.iter().map(|(name, ..)| *name).collect();
    let keys: Vec<&'static (&str, &str, bool, bool)> = match args.get("keys") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(keys)) => keys
            .iter()
            .map(|key| key.as_str().and_then(|key| KEYS.iter().find(|(name, ..)| *name == key)))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| {
                bad_request(format!("keys must be a list of: {}", key_names.join(", ")))
            })?,
        Some(_) => {
            return Err(bad_request(format!("keys must be a list of: {}", key_names.join(", "))));
        },
    };
    let submit = match args.get("submit") {
        None | Some(Value::Null) => !text.is_empty(),
        Some(Value::Bool(submit)) => *submit,
        Some(_) => return Err(bad_request("submit must be true or false")),
    };
    if text.is_empty() && keys.is_empty() && !submit {
        return Err(bad_request("Nothing to send: give text, keys or submit."));
    }
    let (window_id, pane_id) = (target.window_id, target.pane.id);
    let submit_with_text = submit && keys.is_empty() && !text.is_empty();
    if !text.is_empty() {
        let method = if text.contains(['\r', '\n']) { "pane.paste" } else { "pane.prompt" };
        backend.run(
            method,
            json!({ "window_id": window_id, "pane_id": pane_id, "text": text, "submit": submit_with_text }),
        )?;
    }
    for (index, (_, key, shift, control)) in keys.iter().enumerate() {
        if !text.is_empty() || index > 0 {
            backend.sleep(KEY_DELAY);
        }
        if *key == " " {
            backend.run(
                "pane.prompt",
                json!({ "window_id": window_id, "pane_id": pane_id, "text": " ", "submit": false }),
            )?;
        } else {
            backend.run(
                "pane.send_key",
                json!({
                    "window_id": window_id,
                    "pane_id": pane_id,
                    "key": key,
                    "modifiers": { "shift": shift, "control": control }
                }),
            )?;
        }
    }
    if submit && !submit_with_text {
        if !text.is_empty() || !keys.is_empty() {
            backend.sleep(SUBMIT_DELAY);
        }
        backend.run(
            "pane.send_key",
            json!({ "window_id": window_id, "pane_id": pane_id, "key": "enter" }),
        )?;
    }
    let names: Vec<&str> = keys.iter().map(|(name, ..)| *name).collect();
    log::info!(
        "tabctl input pane_id={pane_id} chars={typed} keys={} submit={submit} by coordinator {}",
        names.len(),
        caller.pane.id
    );
    Ok(json!({ "tab": pane_id.to_string(), "typed": typed, "keys": names, "submitted": submit }))
}

/// The paths of an open_file request, trimmed, in order: `path` or `paths`, never both.
fn requested_paths(args: &Map<String, Value>) -> Result<Vec<String>, ApiError> {
    let many = args.get("paths").filter(|value| !value.is_null());
    if args.get("path").is_some_and(|value| !value.is_null()) && many.is_some() {
        return Err(bad_request("Give path or paths, not both."));
    }
    let list: Vec<&Value> = match many {
        Some(Value::Array(paths)) if !paths.is_empty() => paths.iter().collect(),
        Some(_) => return Err(bad_request("paths must be a non-empty array of strings")),
        None => vec![args.get("path").unwrap_or(&Value::Null)],
    };
    if list.len() > MAX_OPEN_FILES {
        return Err(bad_request(format!(
            "paths has {} entries; at most {MAX_OPEN_FILES} files open at once.",
            list.len()
        )));
    }
    list.into_iter()
        .map(|raw| match raw.as_str().map(str::trim) {
            Some(path) if !path.is_empty() => Ok(path.to_owned()),
            _ => Err(bad_request(if many.is_some() {
                "paths must be an array of non-empty strings"
            } else {
                "path must be a non-empty string"
            })),
        })
        .collect()
}

/// Lexically resolves `path` against `base`: absolute paths win, `.` and `..` fold.
fn resolve(base: &Path, path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in base.join(path).components() {
        match component {
            std::path::Component::CurDir => {},
            std::path::Component::ParentDir => {
                if matches!(out.components().next_back(), Some(std::path::Component::Normal(_))) {
                    out.pop();
                }
            },
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn open_file(
    backend: &dyn Backend,
    view: &View,
    caller: &Located<'_>,
    args: &Map<String, Value>,
) -> Result<Value, ApiError> {
    let target = match args.get("tab") {
        None | Some(Value::Null) => *caller,
        reference => target(view, caller, reference, true)?,
    };
    if let Some(server) = target.pane.ssh_destination.clone() {
        return open_remote_files(backend, &target, &server, caller.pane.id, args);
    }
    let mut files: Vec<(PathBuf, String, &'static str)> = Vec::new();
    for raw in requested_paths(args)? {
        let raw_path = Path::new(&raw);
        let path = if raw_path.is_absolute() {
            resolve(Path::new(""), raw_path)
        } else if target.pane.cwd.is_empty() {
            return Err(bad_request(format!(
                "Tab {} has not reported its current folder; give an absolute path for {raw}.",
                target.pane.id
            )));
        } else {
            resolve(Path::new(&target.pane.cwd), raw_path)
        };
        // The same file named twice (a.md and ./a.md) opens once.
        if files.iter().any(|(seen, ..)| *seen == path) {
            continue;
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| raw.clone());
        let kind = backend.file_kind(&path).ok_or_else(|| {
            bad_request(format!(
                "Ceteris cannot show \"{name}\". It shows Markdown, text, code and data files (.py, .R, .jl, .do, .sql, .csv and more), PDFs and images."
            ))
        })?;
        files.push((path, name, kind));
    }
    let missing: Vec<String> = files
        .iter()
        .filter(|(path, ..)| !backend.is_file(path))
        .map(|(path, ..)| path.display().to_string())
        .collect();
    if !missing.is_empty() {
        let them = if missing.len() > 1 { "them" } else { "it" };
        return Err(code_error(
            "target_not_found",
            format!(
                "No file at {}. Write {them} first, then open {them}; nothing was shown.",
                missing.join(", ")
            ),
        ));
    }
    // Files the viewer shows open beside the target pane in one call: the first
    // on screen, the rest as header pills. The others (PDFs until the PDF view
    // lands) open as document tabs.
    let (beside, tabs): (Vec<&PathBuf>, Vec<&PathBuf>) =
        files.iter().map(|(path, ..)| path).partition(|path| backend.shows_beside(path));
    if let Some((first, rest)) = beside.split_first() {
        backend.run(
            "tab.open",
            json!({
                "window_id": target.window_id,
                "path": first,
                "beside_pane": target.pane.id,
                "also": rest,
            }),
        )?;
    }
    let mut first_tab = None;
    for path in &tabs {
        let opened =
            backend.run("tab.open", json!({ "window_id": target.window_id, "path": path }))?;
        first_tab.get_or_insert_with(|| opened.pointer("/action/tab_id").cloned());
    }
    // Several files only as tabs: bring the first one forward like the first pill.
    if beside.is_empty()
        && tabs.len() > 1
        && let Some(Some(tab_id)) = first_tab
    {
        backend.run("tab.focus", json!({ "window_id": target.window_id, "tab_id": tab_id }))?;
    }
    log::info!(
        "tabctl open_file pane_id={} path={} more={} by pane {}",
        target.pane.id,
        files[0].0.display(),
        files.len() - 1,
        caller.pane.id
    );
    let listed: Vec<Value> = files
        .iter()
        .map(|(path, name, kind)| json!({ "path": path, "name": name, "kind": kind }))
        .collect();
    let mut result = listed[0].clone();
    result["tab"] = summarize(backend, &target, caller.pane.id)?;
    result["files"] = Value::Array(listed);
    Ok(result)
}

/// `open_file` for a pane in an SSH folder: paths resolve against the pane's
/// remote folder and open through the remote viewer (a read only local copy).
fn open_remote_files(
    backend: &dyn Backend,
    target: &Located<'_>,
    server: &str,
    caller_id: u64,
    args: &Map<String, Value>,
) -> Result<Value, ApiError> {
    let mut files: Vec<(String, String, &'static str)> = Vec::new();
    for raw in requested_paths(args)? {
        let relative = !(raw.starts_with('/') || raw.starts_with('~'));
        if relative && target.pane.cwd.is_empty() {
            return Err(bad_request(format!(
                "Tab {} has not reported its folder on {server}; give an absolute path for {raw}.",
                target.pane.id
            )));
        }
        let path = crate::ceteris::remote_entry::resolve_remote_path(&target.pane.cwd, &raw);
        if files.iter().any(|(seen, ..)| *seen == path) {
            continue;
        }
        let name = path.rsplit('/').next().unwrap_or(&path).to_owned();
        let kind = backend
            .file_kind(Path::new(&name))
            .filter(|_| backend.shows_beside(Path::new(&name)))
            .ok_or_else(|| {
                bad_request(format!(
                    "Ceteris cannot show \"{name}\" from {server}. It shows Markdown, text, code and data files, PDFs and images."
                ))
            })?;
        files.push((path, name, kind));
    }
    let mut missing = Vec::new();
    for (path, ..) in &files {
        match backend.remote_is_file(server, path) {
            Ok(true) => {},
            Ok(false) => missing.push(path.clone()),
            Err(error) => {
                return Err(code_error(
                    "remote_unavailable",
                    format!("Cannot check {path} on {server}: {error}. Nothing was shown."),
                ));
            },
        }
    }
    if !missing.is_empty() {
        return Err(code_error(
            "target_not_found",
            format!("No file at {} on {server}; nothing was shown.", missing.join(", ")),
        ));
    }
    let (first, rest) = files.split_first().expect("requested_paths returns at least one path");
    let also: Vec<&String> = rest.iter().map(|(path, ..)| path).collect();
    backend.run(
        "tab.open",
        json!({
            "window_id": target.window_id,
            "path": first.0,
            "beside_pane": target.pane.id,
            "also": also,
            "remote": server,
        }),
    )?;
    log::info!(
        "tabctl open_file remote pane_id={} server={server} path={} more={} by pane {caller_id}",
        target.pane.id,
        first.0,
        files.len() - 1
    );
    let listed: Vec<Value> = files
        .iter()
        .map(|(path, name, kind)| {
            json!({ "path": path, "name": name, "kind": kind, "server": server })
        })
        .collect();
    let mut result = listed[0].clone();
    result["tab"] = summarize(backend, target, caller_id)?;
    result["files"] = Value::Array(listed);
    Ok(result)
}

fn add_prompt(
    backend: &dyn Backend,
    caller_id: u64,
    args: &Map<String, Value>,
) -> Result<Value, ApiError> {
    let Some(Value::String(text)) = args.get("text") else {
        return Err(bad_request("text must be a string: the prompt to save"));
    };
    let name = match args.get("name") {
        None | Some(Value::Null) => None,
        Some(Value::String(name)) => Some(name.as_str()),
        Some(_) => return Err(bad_request("name must be a string when given")),
    };
    let added = backend.add_prompt(text, name).map_err(bad_request)?;
    log::info!(
        "tabctl add_prompt id={} added={} count={} by pane {caller_id}",
        added.prompt.id,
        added.added,
        added.count
    );
    Ok(json!({
        "added": added.added,
        "prompt": { "id": added.prompt.id, "name": added.prompt.name, "text": added.prompt.text },
        "count": added.count,
    }))
}

// ---- the live app --------------------------------------------------------------------

/// The running app: snapshot from the hub, actions through the shared dispatcher.
pub(super) struct LiveBackend<'a> {
    pub(super) sink: &'a super::EventSink,
    pub(super) hub: &'a super::RuntimeHub,
}

impl Backend for LiveBackend<'_> {
    fn snapshot(&self) -> Result<Value, ApiError> {
        let snapshot = self.hub.current().ok_or_else(|| {
            code_error("runtime_unavailable", "the runtime has not published a workspace snapshot")
        })?;
        serde_json::to_value(snapshot)
            .map_err(|error| code_error("serialization_failed", error.to_string()))
    }

    fn run(&self, method: &str, params: Value) -> Result<Value, ApiError> {
        let request = super::ApiRequest::new(String::new(), method, params);
        let command = super::RuntimeCommand::from_request(&request)?;
        super::dispatch_runtime_command(command, self.sink, self.hub)
    }

    fn close_pane(&self, window_id: u64, pane_id: u64) -> Result<Value, ApiError> {
        let command = super::RuntimeCommand::Tab {
            window_id,
            request: super::tabs::Request::ClosePane { pane_id },
        };
        super::dispatch_runtime_command(command, self.sink, self.hub)
    }

    fn file_kind(&self, path: &Path) -> Option<&'static str> {
        if crate::gpui_shell::ceteris::viewer::shows_in_app(path) {
            return crate::ceteris::file_viewer::file_kind(path).map(|kind| kind.as_str());
        }
        if !crate::gpui_shell::doc_tabs::openable_in_app(path) {
            return None;
        }
        let pdf = path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"));
        Some(if crate::display::image_viewer::viewable_file(path) {
            "image"
        } else if crate::display::markdown_view::viewable_file(path) {
            "markdown"
        } else if pdf {
            "pdf"
        } else {
            "text"
        })
    }

    fn is_file(&self, path: &Path) -> bool {
        path.is_file()
    }

    fn shows_beside(&self, path: &Path) -> bool {
        crate::gpui_shell::ceteris::viewer::shows_in_app(path)
    }

    fn remote_is_file(&self, server: &str, path: &str) -> Result<bool, String> {
        let runtime = crate::ssh_session::runtime().map_err(|error| error.to_string())?;
        let stat = runtime.block_on(crate::ceteris::remote_access::stat(
            server,
            path,
            crate::ceteris::sftp_policy::Asker::Background,
            crate::ssh_prompt::PromptOrigin::BACKGROUND,
        ));
        match stat {
            Ok(_) => Ok(true),
            Err(error) if error.contains("is a folder") || error.contains("cannot stat") => {
                Ok(false)
            },
            Err(error) => Err(error),
        }
    }

    fn add_prompt(
        &self,
        text: &str,
        name: Option<&str>,
    ) -> Result<crate::preset_prompts::Added, String> {
        crate::preset_prompts::add_in(&crate::preset_prompts::store_path(), text, name)
    }

    fn sleep(&self, duration: Duration) {
        std::thread::sleep(duration);
    }
}

/// Serves one `tabctl.*` connection (see `transport::handle_connection`).
pub(super) fn connection(
    stream: &mut std::net::TcpStream,
    request: super::ApiRequest,
    sink: &super::EventSink,
    hub: &super::RuntimeHub,
) -> Result<(), std::io::Error> {
    let backend = LiveBackend { sink, hub };
    let response = match handle(&backend, &request.method, &request.params) {
        Ok(result) => super::ApiResponse::success(request.id, result),
        Err(error) => super::ApiResponse::failure(request.id, error),
    };
    super::write_response(stream, &response)
}

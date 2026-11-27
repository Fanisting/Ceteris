//! The ceteris-next-tabs tools: names, input schemas, and how each call maps onto `tabctl.*`
//! runtime methods and back into the text the agent reads.
//!
//! Names, parameters and result texts match the Electron plugin 0.4.1
//! (`extensions/ceteris-tabs/server/ceteris-tabs-mcp.mjs` in the Electron tree), so prompts
//! and habits written for it keep working.
//!
//! Waiting (`wait_for_tab`, and `open_tab` with a prompt) polls `tabctl.get` here, once a
//! second, so every runtime request stays short.
//!
//! Do not check roles or folders here; the app does that on every request.

use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

use crate::runtime::{ControlError, Runtime};

pub const POLL: Duration = Duration::from_millis(1000);
/// Right after `send_input` an agent still shows the "done" of its last turn for a
/// moment; a done seen sooner than this only counts once the tab was seen busy.
pub const SETTLE: Duration = Duration::from_millis(2500);

pub const KEY_NAMES: [&str; 13] = [
    "enter",
    "escape",
    "tab",
    "shift-tab",
    "backspace",
    "space",
    "up",
    "down",
    "right",
    "left",
    "ctrl-c",
    "ctrl-d",
    "ctrl-l",
];

/// The tool list `tools/list` returns inside a pane.
pub fn tool_list() -> Value {
    let tab = json!({
        "type": "string",
        "description": "Tab id from list_tabs, a unique id prefix, or exact tab name"
    });
    let mut open_file_tab = tab.clone();
    open_file_tab["description"] =
        json!("Tab id from list_tabs, a unique id prefix, or exact tab name; default your own tab");
    let empty = json!({ "type": "object", "properties": {}, "additionalProperties": false });
    json!([
        {
            "name": "list_tabs",
            "description": "List the tabs in this folder with id, name, template, state (active/idle/exited), agentPhase (working/blocked/done for Claude Code and Codex, null for shells), and which one is you.",
            "inputSchema": empty
        },
        {
            "name": "list_templates",
            "description": "List the launch templates open_tab accepts (for example shell, claude-code, codex).",
            "inputSchema": empty
        },
        {
            "name": "open_tab",
            "description": "Open a new tab in this folder. With a prompt, waits until the agent is ready, types the prompt and presses Enter. The tab opens in the background; the user clicks it to watch.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "template": { "type": "string", "description": "Template id or name; default \"shell\"" },
                    "name": { "type": "string", "description": "Tab name shown in Ceteris" },
                    "prompt": { "type": "string", "description": "First prompt or command to send once ready" },
                    "ready_timeout_seconds": {
                        "type": "number",
                        "description": "How long to wait for the agent to be ready before sending the prompt; default 60"
                    }
                },
                "additionalProperties": false
            }
        },
        {
            "name": "send_input",
            "description": "Type into a tab: text first, then the named keys in order, then Enter if submit is true (default true when text is given). Use keys to answer prompts, for example [\"escape\"] to interrupt or [\"down\",\"enter\"] to pick the second option.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "tab": tab,
                    "text": { "type": "string" },
                    "keys": { "type": "array", "items": { "type": "string", "enum": KEY_NAMES } },
                    "submit": { "type": "boolean" }
                },
                "required": ["tab"],
                "additionalProperties": false
            }
        },
        {
            "name": "read_tab",
            "description": "Read the last lines of a tab's screen as plain text, with its state.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "tab": tab,
                    "lines": { "type": "number", "description": "How many rows from the end; default 80, at most 2000" }
                },
                "required": ["tab"],
                "additionalProperties": false
            }
        },
        {
            "name": "wait_for_tab",
            "description": "Wait until a tab needs attention: an agent is done or blocked on an approval, a shell has gone quiet, or the tab exited. Returns its state and the last screen lines.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "tab": tab,
                    "timeout_seconds": { "type": "number", "description": "Default 300, at most 1800" },
                    "lines": { "type": "number", "description": "Screen rows to return; default 40" }
                },
                "required": ["tab"],
                "additionalProperties": false
            }
        },
        {
            "name": "rename_tab",
            "description": "Rename a tab in this folder, including your own.",
            "inputSchema": {
                "type": "object",
                "properties": { "tab": tab, "name": { "type": "string" } },
                "required": ["tab", "name"],
                "additionalProperties": false
            }
        },
        {
            "name": "close_tab",
            "description": "Close a tab in this folder and end its process. You cannot close your own tab.",
            "inputSchema": {
                "type": "object",
                "properties": { "tab": tab },
                "required": ["tab"],
                "additionalProperties": false
            }
        },
        {
            "name": "open_file",
            "description": "Show files in Ceteris, next to this terminal tab (or another tab of the folder): Markdown rendered as a page, text, code and data files (.txt, .json, .tex, .py, .R, .sql, .csv and more) as text, PDFs and images as themselves. Works from any tab, no coordinator needed. Files written with the Write or Edit tools of Claude Code and PDFs built by latexmk, typst, pandoc or quarto open on their own. Call this for any other file you produced that the user will want to see (in Codex, for every file you write), and when the user asks to see your answer or a summary in Ceteris, as a tab or as a page: write the files first, then call this with path (one file) or paths (several, up to 20; the first is shown and the others wait as pills in the viewer header). A relative path counts from the current directory of the tab.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "File path, absolute or relative to the tab" },
                    "paths": {
                        "type": "array",
                        "items": { "type": "string" },
                        "minItems": 1,
                        "maxItems": 20,
                        "description": "Several file paths to open at once instead of path; the first is shown"
                    },
                    "tab": open_file_tab
                },
                "additionalProperties": false
            }
        },
        {
            "name": "add_prompt",
            "description": "Save a prompt into the user's preset prompts in Ceteris (the prompts card in the sidebar, left of Skills), where one click types it into an agent tab. Works from any tab, no coordinator needed. Call it when the user asks to save, remember or add a prompt to their prompts, or asks you to write one for them. Give the full prompt as text, written so it works on its own in a new conversation, and a short name of a few words. It only adds: the user edits, reorders and deletes prompts in the card. The same text twice is kept once.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "text": { "type": "string", "description": "The prompt to save, as it should be typed in" },
                    "name": { "type": "string", "description": "Short label for the card, a few words (at most 60 characters)" }
                },
                "required": ["text"],
                "additionalProperties": false
            }
        }
    ])
}

/// Poll and settle times; tests shorten them.
#[derive(Debug, Clone, Copy)]
pub struct Timing {
    pub poll: Duration,
    pub settle: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self { poll: POLL, settle: SETTLE }
    }
}

fn clamp(value: Option<&Value>, fallback: f64, min: f64, max: f64) -> f64 {
    match value.and_then(Value::as_f64) {
        Some(number) if number.is_finite() => number.clamp(min, max),
        _ => fallback,
    }
}

fn str_field<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

/// Copies the listed optional arguments into a params object, leaving out the absent ones.
fn pick(args: &Map<String, Value>, keys: &[&str]) -> Value {
    let mut params = Map::new();
    for key in keys {
        if let Some(value) = args.get(*key) {
            params.insert((*key).to_owned(), value.clone());
        }
    }
    Value::Object(params)
}

/// True when a tab is waiting for someone; see `wait_for_tab`.
pub fn needs_attention(tab: &Value, quiet_polls: u32) -> bool {
    if str_field(tab, "state") == "exited" {
        return true;
    }
    let phase = tab.get("agentPhase").and_then(Value::as_str);
    if matches!(phase, Some("done" | "blocked")) {
        return true;
    }
    // A shell has no phase; two quiet polls in a row count as finished. A tab started
    // from an agent template has no phase only until the app recognizes the agent, so
    // quiet then means "still starting", not "finished".
    phase.is_none() && str_field(tab, "templateId") == "shell" && quiet_polls >= 2
}

/// Polls a tab until it needs attention or the time runs out. Returns the last summary
/// and whether it timed out.
pub fn wait_for_tab(
    runtime: &dyn Runtime,
    tab_ref: &Value,
    timeout: Duration,
    poll: Duration,
    settle: Duration,
) -> Result<(Value, bool), ControlError> {
    let start = Instant::now();
    let deadline = start + timeout;
    let mut quiet_polls = 0;
    let mut seen_busy = false;
    loop {
        let tab = runtime.call("tabctl.get", json!({ "tab": tab_ref }))?;
        quiet_polls = if str_field(&tab, "state") == "idle" { quiet_polls + 1 } else { 0 };
        let attention = needs_attention(&tab, quiet_polls);
        if !attention {
            seen_busy = true;
        }
        let settled =
            seen_busy || start.elapsed() >= settle || str_field(&tab, "state") == "exited";
        if attention && settled {
            return Ok((tab, false));
        }
        if Instant::now() + poll > deadline {
            return Ok((tab, true));
        }
        std::thread::sleep(poll);
    }
}

/// One line per tab, as the Electron plugin printed it.
pub fn describe_tab(tab: &Value) -> String {
    let phase = tab
        .get("agentPhase")
        .and_then(Value::as_str)
        .map(|phase| format!(" {phase}"))
        .unwrap_or_default();
    let flags: Vec<&str> = [("self", "you"), ("coordinator", "coordinator")]
        .into_iter()
        .filter(|(key, _)| tab.get(*key).and_then(Value::as_bool) == Some(true))
        .map(|(_, label)| label)
        .collect();
    let exit = match (str_field(tab, "state"), tab.get("exitCode")) {
        ("exited", Some(code)) if !code.is_null() => format!(" (exit {code})"),
        _ => String::new(),
    };
    let flags = if flags.is_empty() { String::new() } else { format!("  [{}]", flags.join(", ")) };
    let id = match tab.get("id") {
        Some(Value::String(id)) => id.clone(),
        Some(other) => other.to_string(),
        None => String::new(),
    };
    format!(
        "{id}  \"{}\"  {}  {}{phase}{exit}{flags}",
        str_field(tab, "name"),
        str_field(tab, "templateId"),
        str_field(tab, "state"),
    )
}

/// Runs one tool call and returns the text for the agent.
///
/// # Errors
/// The app's refusal or a transport failure, as text the agent reads with `isError`.
pub fn run_tool(
    runtime: &dyn Runtime,
    name: &str,
    args: &Map<String, Value>,
    timing: Timing,
) -> Result<String, ControlError> {
    match name {
        "list_tabs" => {
            let listed = runtime.call("tabctl.list", json!({}))?;
            let tabs = listed.get("tabs").and_then(Value::as_array).cloned().unwrap_or_default();
            let lines: Vec<String> = tabs.iter().map(describe_tab).collect();
            Ok(format!("Folder: {}\n{}", str_field(&listed, "folder"), lines.join("\n")))
        },
        "list_templates" => {
            let templates = runtime.call("tabctl.templates", json!({}))?;
            let lines: Vec<String> = templates
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default()
                .iter()
                .map(|template| {
                    let runs = match template.get("command").and_then(Value::as_str) {
                        Some(command) if !command.is_empty() => {
                            let mut words = vec![command.to_owned()];
                            words.extend(
                                template
                                    .get("args")
                                    .and_then(Value::as_array)
                                    .map(Vec::as_slice)
                                    .unwrap_or_default()
                                    .iter()
                                    .filter_map(Value::as_str)
                                    .map(str::to_owned),
                            );
                            format!("  runs {}", words.join(" "))
                        },
                        _ => "  plain shell".to_owned(),
                    };
                    format!(
                        "{}  \"{}\"{runs}",
                        str_field(template, "id"),
                        str_field(template, "name")
                    )
                })
                .collect();
            Ok(lines.join("\n"))
        },
        "open_tab" => {
            let tab = runtime.call("tabctl.create", pick(args, &["template", "name"]))?;
            let prompt = args.get("prompt").and_then(Value::as_str).unwrap_or("");
            if prompt.is_empty() {
                return Ok(format!("Opened {}", describe_tab(&tab)));
            }
            let timeout = clamp(args.get("ready_timeout_seconds"), 60.0, 1.0, 600.0);
            let id = tab.get("id").cloned().unwrap_or(Value::Null);
            let (ready, timed_out) = wait_for_tab(
                runtime,
                &id,
                Duration::from_secs_f64(timeout),
                timing.poll,
                Duration::ZERO,
            )?;
            let phase = ready.get("agentPhase").and_then(Value::as_str);
            if timed_out || str_field(&ready, "state") == "exited" || phase == Some("blocked") {
                let screen = runtime
                    .call("tabctl.read", json!({ "tab": id, "lines": 30 }))
                    .ok()
                    .map(|read| format!("Screen:\n{}", str_field(&read, "screen")))
                    .unwrap_or_default();
                let why = if timed_out {
                    "it was not ready in time".to_owned()
                } else {
                    format!("it is {}", phase.unwrap_or_else(|| str_field(&ready, "state")))
                };
                return Ok(format!(
                    "Opened {} but did not send the prompt: {why}.\n{screen}",
                    describe_tab(&ready)
                ));
            }
            runtime.call("tabctl.input", json!({ "tab": id, "text": prompt, "submit": true }))?;
            Ok(format!("Opened {} and sent the prompt.", describe_tab(&ready)))
        },
        "send_input" => {
            let sent =
                runtime.call("tabctl.input", pick(args, &["tab", "text", "keys", "submit"]))?;
            let mut parts = Vec::new();
            let typed = sent.get("typed").and_then(Value::as_u64).unwrap_or(0);
            if typed > 0 {
                parts.push(format!("{typed} characters"));
            }
            let keys: Vec<&str> = sent
                .get("keys")
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or_default()
                .iter()
                .filter_map(Value::as_str)
                .collect();
            if !keys.is_empty() {
                parts.push(format!("keys {}", keys.join(", ")));
            }
            if sent.get("submitted").and_then(Value::as_bool) == Some(true) {
                parts.push("Enter".to_owned());
            }
            Ok(format!("Sent {} to {}.", parts.join(", then "), str_field(&sent, "tab")))
        },
        "read_tab" => {
            let read = runtime.call("tabctl.read", pick(args, &["tab", "lines"]))?;
            let tab = read.get("tab").cloned().unwrap_or(Value::Null);
            Ok(format!("{}\n----\n{}", describe_tab(&tab), str_field(&read, "screen")))
        },
        "wait_for_tab" => {
            let timeout = clamp(args.get("timeout_seconds"), 300.0, 1.0, 1800.0);
            let tab_ref = args.get("tab").cloned().unwrap_or(Value::Null);
            let (tab, timed_out) = wait_for_tab(
                runtime,
                &tab_ref,
                Duration::from_secs_f64(timeout),
                timing.poll,
                timing.settle,
            )?;
            let lines = clamp(args.get("lines"), 40.0, 1.0, 2000.0);
            let read = runtime.call(
                "tabctl.read",
                json!({ "tab": tab.get("id").cloned().unwrap_or(Value::Null), "lines": lines }),
            )?;
            Ok(format!(
                "{}{}\n----\n{}",
                if timed_out { "Still busy after the timeout: " } else { "" },
                describe_tab(&tab),
                str_field(&read, "screen")
            ))
        },
        "rename_tab" => {
            let tab = runtime.call("tabctl.rename", pick(args, &["tab", "name"]))?;
            Ok(format!("Renamed: {}", describe_tab(&tab)))
        },
        "close_tab" => {
            let closed = runtime.call("tabctl.close", pick(args, &["tab"]))?;
            let id = match closed.get("closed") {
                Some(Value::String(id)) => id.clone(),
                Some(other) => other.to_string(),
                None => String::new(),
            };
            Ok(format!("Closed {id}."))
        },
        "open_file" => {
            let opened = runtime.call("tabctl.open_file", pick(args, &["path", "paths", "tab"]))?;
            let tab = opened.get("tab").cloned().unwrap_or(Value::Null);
            let shown = format!(
                "Showing {} ({}) beside {}",
                str_field(&opened, "path"),
                str_field(&opened, "kind"),
                describe_tab(&tab)
            );
            let others: Vec<&str> = opened
                .get("files")
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or_default()
                .iter()
                .skip(1)
                .map(|file| str_field(file, "path"))
                .collect();
            if others.is_empty() {
                Ok(shown)
            } else {
                Ok(format!("{shown}\nAlso listed in the viewer header: {}", others.join(", ")))
            }
        },
        "add_prompt" => {
            let saved = runtime.call("tabctl.add_prompt", pick(args, &["text", "name"]))?;
            let name = saved.get("prompt").map(|prompt| str_field(prompt, "name")).unwrap_or("");
            if saved.get("added").and_then(Value::as_bool) == Some(true) {
                let count = saved.get("count").and_then(Value::as_u64).unwrap_or(0);
                Ok(format!("Saved \"{name}\" to the prompts card ({count} prompts)."))
            } else {
                Ok(format!("Already saved as \"{name}\"; nothing changed."))
            }
        },
        other => Err(ControlError(format!("Unknown tool {other}"))),
    }
}

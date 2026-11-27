//! MCP over stdio: one JSON-RPC message per line in, one per line out.
//!
//! Each `tools/call` runs on its own thread, because `wait_for_tab` can take minutes and
//! the client may call other tools meanwhile. Replies are written whole, one line each,
//! under a lock, so two threads never interleave bytes.
//!
//! Do not write anything but MCP messages to stdout; diagnostics go to stderr.

use std::io::{BufRead, Write};
use std::sync::{Arc, Mutex};

use serde_json::{Map, Value, json};

use crate::runtime::Runtime;
use crate::tools::{Timing, run_tool, tool_list};

pub const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");
const SUPPORTED_MCP_VERSIONS: [&str; 3] = ["2024-11-05", "2025-03-26", "2025-06-18"];

pub const INSTRUCTIONS: &str = "You are running in a terminal tab of Ceteris, a terminal app with a file viewer beside each tab. \
open_file works from any tab. In Claude Code with the ceteris-next-tabs plugin, a file you write or \
edit with Write or Edit, and a PDF a latexmk, typst, pandoc or quarto command builds, open next \
to this tab on their own; do not call open_file for them. Call open_file yourself after you \
produce any other file the user will want to see (code, Markdown, a PDF, a figure, data) by \
other means, for example a script that saves a plot, and always in Codex. When the user asks to \
see your answer, a report or a summary \"in Ceteris\", \"as a tab\" or \"as a page\", write it to a \
.md file and open it. Ceteris shows Markdown, text, code and data files, PDFs and images. \
To show several files at once, pass them all in one open_file call as paths: the first is \
shown and the user switches between them with the pills in the viewer header. \
add_prompt also works from any tab: when the user asks to save, remember or add a prompt to \
their prompts (the prompts card in the Ceteris sidebar), call it with the prompt text and a \
short name. \
The other tools control the other terminal tabs of this folder and work only while this tab is \
marked as coordinator in Ceteris; otherwise every call says so. \
Typical loop: list_tabs; open_tab with your own agent template (\"claude-code\" or \"codex\", see \
list_templates) and a prompt to start a worker; \
wait_for_tab until it is done or blocked; read_tab to see its answer; send_input to answer an \
approval prompt (keys) or give the next prompt (text); close_tab when it is finished. \
Tabs are named by the id from list_tabs (a unique prefix of 4+ characters works) or by exact name.";

/// What the server knows: the runtime when it runs in a pane, or why it has no tools.
pub enum Host {
    InCeteris(Arc<dyn Runtime>),
    /// Not in a pane of this app (or the pane env is malformed); the text says which.
    Outside(String),
}

/// What to do with one incoming line.
pub enum Reply {
    /// Write this message now.
    Now(Value),
    /// A tool call: run it off the reading thread, then write the message it returns.
    Later(Box<dyn FnOnce() -> Value + Send>),
    /// A notification; nothing to write.
    None,
}

fn result(id: &Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

/// Answers one parsed JSON-RPC message.
pub fn handle_message(host: &Host, message: &Value, timing: Timing) -> Reply {
    let id = message.get("id").cloned().unwrap_or(Value::Null);
    let is_request = !id.is_null();
    let method = message.get("method").and_then(Value::as_str).unwrap_or("");
    let params = message.get("params").cloned().unwrap_or(Value::Null);
    match method {
        "initialize" => {
            let asked = params.get("protocolVersion").and_then(Value::as_str);
            let version = asked
                .filter(|asked| SUPPORTED_MCP_VERSIONS.contains(asked))
                .unwrap_or(SUPPORTED_MCP_VERSIONS[SUPPORTED_MCP_VERSIONS.len() - 1]);
            let instructions = match host {
                Host::InCeteris(_) => INSTRUCTIONS.to_owned(),
                Host::Outside(why) => why.clone(),
            };
            Reply::Now(result(
                &id,
                json!({
                    "protocolVersion": version,
                    "capabilities": { "tools": {} },
                    "serverInfo": { "name": "ceteris-next-tabs", "version": SERVER_VERSION },
                    "instructions": instructions,
                }),
            ))
        },
        "ping" => Reply::Now(result(&id, json!({}))),
        "tools/list" => {
            let tools = match host {
                Host::InCeteris(_) => tool_list(),
                Host::Outside(_) => json!([]),
            };
            Reply::Now(result(&id, json!({ "tools": tools })))
        },
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("").to_owned();
            let args: Map<String, Value> =
                params.get("arguments").and_then(Value::as_object).cloned().unwrap_or_default();
            let runtime = match host {
                Host::InCeteris(runtime) => runtime.clone(),
                Host::Outside(why) => {
                    return Reply::Now(result(
                        &id,
                        json!({ "content": [{ "type": "text", "text": why }], "isError": true }),
                    ));
                },
            };
            Reply::Later(Box::new(move || {
                let outcome = run_tool(runtime.as_ref(), &name, &args, timing);
                let body = match outcome {
                    Ok(text) => json!({ "content": [{ "type": "text", "text": text }] }),
                    Err(error) => {
                        json!({ "content": [{ "type": "text", "text": error.0 }], "isError": true })
                    },
                };
                result(&id, body)
            }))
        },
        // notifications/initialized, notifications/cancelled and friends.
        _ if !is_request => Reply::None,
        _ => Reply::Now(json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32601, "message": format!("Method not found: {method}") }
        })),
    }
}

fn write_line(out: &Mutex<Box<dyn Write + Send>>, message: &Value) {
    let mut line = serde_json::to_vec(message).expect("a JSON value always serializes");
    line.push(b'\n');
    let mut out = out.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    // A closed stdout means the client is gone; the read loop ends on its own.
    if let Err(error) = out.write_all(&line).and_then(|()| out.flush()) {
        eprintln!("ceteris-mcp: cannot write to the MCP client: {error}");
    }
}

/// Serves MCP until `input` ends. Returns at once then, like the Electron server's
/// `process.exit(0)`: a client that closed stdin reads no more replies, and a pending
/// `wait_for_tab` must not keep the process alive for half an hour.
pub fn serve(host: Host, input: impl BufRead, output: Box<dyn Write + Send>, timing: Timing) {
    let output = Arc::new(Mutex::new(output));
    for line in input.lines() {
        let line = match line {
            Ok(line) => line,
            Err(error) => {
                eprintln!("ceteris-mcp: stdin failed: {error}");
                break;
            },
        };
        if line.trim().is_empty() {
            continue;
        }
        let message: Value = match serde_json::from_str(&line) {
            Ok(message) => message,
            Err(_) => {
                write_line(
                    &output,
                    &json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": "Parse error" } }),
                );
                continue;
            },
        };
        match handle_message(&host, &message, timing) {
            Reply::Now(reply) => write_line(&output, &reply),
            Reply::Later(run) => {
                let output = output.clone();
                std::thread::spawn(move || write_line(&output, &run()));
            },
            Reply::None => {},
        }
    }
}

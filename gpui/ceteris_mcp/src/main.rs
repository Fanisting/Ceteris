//! ceteris-mcp: the native side of the ceteris-next-tabs Claude Code plugin and Codex MCP server
//! for the Ceteris GPUI build, which has no Node.js to run the Electron plugin's scripts.
//!
//! ```text
//! ceteris-mcp                      MCP stdio server (list_tabs, open_tab, open_file, ...)
//! ceteris-mcp hook open-written    Claude Code PostToolUse hook: show the written file
//! ```
//!
//! Both talk to the running app through its Runtime Control API (`tabctl.*` methods) as
//! the pane they run in. Outside a pane of the app the server offers no tools and the
//! hook exits at once.
//!
//! Do not put tool logic or wire details here; see `tools.rs`, `runtime.rs`, `env.rs`.

mod env;
mod mcp;
mod open_written;
mod runtime;
mod tools;

#[cfg(test)]
mod tests;

use std::io::Read;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use serde_json::{Value, json};

use crate::env::PaneContext;
use crate::runtime::{Runtime, TcpRuntime};

/// How long one runtime request may take. `tabctl.create` with an agent template waits for
/// the app to open the tab and type the launch command.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
/// The hook must never hold Claude Code up: short stdin and request deadlines.
const HOOK_TIMEOUT: Duration = Duration::from_secs(3);

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        [] => serve(),
        ["hook", "open-written"] => open_written_hook(),
        ["--version"] => println!("ceteris-mcp {}", mcp::SERVER_VERSION),
        other => {
            eprintln!(
                "ceteris-mcp: unknown arguments {other:?}. Run it with no arguments (MCP server) \
                 or as `ceteris-mcp hook open-written`."
            );
            std::process::exit(2);
        },
    }
}

fn serve() {
    let host = match PaneContext::from_process_env() {
        Ok(Some(context)) => {
            mcp::Host::InCeteris(Arc::new(TcpRuntime { context, timeout: REQUEST_TIMEOUT }))
        },
        Ok(None) => mcp::Host::Outside("Not in a Ceteris tab; no tools.".to_owned()),
        Err(problem) => {
            eprintln!("ceteris-mcp: {problem}");
            mcp::Host::Outside(problem)
        },
    };
    let stdin = std::io::stdin().lock();
    mcp::serve(host, stdin, Box::new(std::io::stdout()), tools::Timing::default());
}

/// Reads at most `limit` of stdin, giving up after `deadline` so a client that keeps stdin
/// open cannot hold the hook.
fn read_stdin(deadline: Duration) -> Option<String> {
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut data = String::new();
        let outcome = std::io::stdin().take(4 * 1024 * 1024).read_to_string(&mut data);
        // The receiver is gone when the deadline passed; nothing is waiting for this.
        let _ = send.send(outcome.ok().map(|_| data));
    });
    receive.recv_timeout(deadline).ok().flatten()
}

/// Exits 0 on every path and prints nothing: a hook must never slow down or interrupt
/// Claude Code over a convenience.
fn open_written_hook() {
    let context = match PaneContext::from_process_env() {
        Ok(Some(context)) => context,
        Ok(None) => return,
        Err(problem) => {
            eprintln!("ceteris-mcp hook: {problem}");
            return;
        },
    };
    let Some(input) = read_stdin(HOOK_TIMEOUT) else { return };
    let Ok(input) = serde_json::from_str::<Value>(&input) else { return };
    let cwd = std::env::current_dir().unwrap_or_default();
    let path = open_written::file_to_open(
        &input,
        &cwd,
        SystemTime::now(),
        &open_written::RealFiles,
        &open_written::Excluded::from_process_env(),
    );
    let Some(path) = path else { return };
    let runtime = TcpRuntime { context, timeout: HOOK_TIMEOUT };
    if let Err(error) = runtime.call("tabctl.open_file", json!({ "path": path.to_string_lossy() }))
    {
        eprintln!("ceteris-mcp hook: {error}");
    }
}

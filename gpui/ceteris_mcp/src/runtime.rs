//! One request to the app's Runtime Control API and its answer.
//!
//! The wire is the app's JSON Lines envelope (`docs/runtime-control-api.md`): one line
//! `{protocol, version, id, token, method, params}` per connection, one line back with
//! `ok` and `result` or `error`. The `tabctl.*` methods this binary calls are described
//! in `pebrel_app/src/runtime_api/tab_control.rs`.
//!
//! Do not decide policy here (who may control which tab). The app checks the calling
//! pane on every request; this module only carries requests.

use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde_json::{Value, json};

use crate::env::{EndpointSource, PaneContext, parse_endpoint};

/// The envelope protocol name and version the app accepts (`runtime_api.rs`).
const PROTOCOL_NAME: &str = "nebula.runtime";
const PROTOCOL_VERSION: u16 = 1;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// A refusal or failure the agent should read as is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlError(pub String);

impl std::fmt::Display for ControlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Anything that answers `tabctl.*` requests: the app over TCP, or a fake in tests.
pub trait Runtime: Send + Sync {
    /// Sends one method call for the calling pane and returns its `result`.
    ///
    /// # Errors
    /// The app's refusal as `"<message> (<code>)"`, or a transport failure that says
    /// what to do next.
    fn call(&self, method: &str, params: Value) -> Result<Value, ControlError>;
}

/// The app reached over loopback TCP with the pane's endpoint.
pub struct TcpRuntime {
    pub context: PaneContext,
    pub timeout: Duration,
}

impl TcpRuntime {
    fn endpoint(&self) -> Result<(u16, String), ControlError> {
        match &self.context.endpoint {
            EndpointSource::Fixed { port, token } => Ok((*port, token.clone())),
            EndpointSource::PortFile(path) => {
                let data = std::fs::read_to_string(path).map_err(|error| {
                    ControlError(format!(
                        "Cannot read the Ceteris address file {} ({error}). Ceteris is not \
                         running, or it was restarted with another data folder; open your \
                         agent in a new Ceteris tab.",
                        path.display()
                    ))
                })?;
                parse_endpoint(&data).ok_or_else(|| {
                    ControlError(format!(
                        "The Ceteris address file {} is not `<port> <token>`; restart Ceteris.",
                        path.display()
                    ))
                })
            },
        }
    }
}

impl Runtime for TcpRuntime {
    fn call(&self, method: &str, mut params: Value) -> Result<Value, ControlError> {
        let (port, token) = self.endpoint()?;
        params["caller_pane_id"] = json!(self.context.pane_id);
        let request = json!({
            "protocol": PROTOCOL_NAME,
            "version": PROTOCOL_VERSION,
            "id": format!("ceteris-mcp-{}-{}", std::process::id(), NEXT_ID.fetch_add(1, Ordering::Relaxed)),
            "token": token,
            "method": method,
            "params": params,
        });
        exchange(port, &request, self.timeout, method)
    }
}

fn exchange(
    port: u16,
    request: &Value,
    timeout: Duration,
    method: &str,
) -> Result<Value, ControlError> {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let unreachable = |error: std::io::Error| {
        ControlError(format!(
            "Cannot reach Ceteris at {address} ({error}). If Ceteris restarted, open your agent \
             in a new tab."
        ))
    };
    let mut stream = TcpStream::connect_timeout(&address, CONNECT_TIMEOUT).map_err(unreachable)?;
    stream.set_read_timeout(Some(timeout)).map_err(unreachable)?;
    stream.set_write_timeout(Some(timeout)).map_err(unreachable)?;
    let mut line = serde_json::to_vec(request).expect("a JSON value always serializes");
    line.push(b'\n');
    stream.write_all(&line).map_err(unreachable)?;
    let mut reply = String::new();
    match BufReader::new(stream).read_line(&mut reply) {
        Ok(0) => {
            return Err(ControlError(
                "Ceteris closed the connection without answering. Its access token changed \
                 (Ceteris restarted); open your agent in a new tab."
                    .into(),
            ));
        },
        Ok(_) => {},
        Err(error)
            if matches!(
                error.kind(),
                std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
            ) =>
        {
            return Err(ControlError(format!(
                "Ceteris did not answer \"{method}\" within {} s.",
                timeout.as_secs()
            )));
        },
        Err(error) => return Err(unreachable(error)),
    }
    decode_reply(&reply)
}

/// The `result` of a reply line, or the app's error as `"<message> (<code>)"`.
pub fn decode_reply(line: &str) -> Result<Value, ControlError> {
    let unreadable =
        || ControlError("Ceteris sent a reply this plugin cannot read; update the plugin.".into());
    let reply: Value = serde_json::from_str(line.trim_end()).map_err(|_| unreadable())?;
    if reply.get("ok").and_then(Value::as_bool) == Some(true) {
        return reply.get("result").cloned().ok_or_else(unreadable);
    }
    let error = reply.get("error").ok_or_else(unreadable)?;
    let code = error.get("code").and_then(Value::as_str).unwrap_or("failed");
    let message = error.get("message").and_then(Value::as_str).ok_or_else(unreadable)?;
    Err(ControlError(format!("{message} ({code})")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn success_returns_result_and_failure_keeps_message_and_code() {
        assert_eq!(decode_reply(r#"{"ok":true,"result":{"a":1}}"#).unwrap(), json!({"a":1}));
        let error = decode_reply(
            r#"{"ok":false,"error":{"code":"not_coordinator","message":"Only coordinator tabs may control tabs."}}"#,
        )
        .unwrap_err();
        assert_eq!(error.0, "Only coordinator tabs may control tabs. (not_coordinator)");
        assert!(decode_reply("not json").unwrap_err().0.contains("cannot read"));
    }
}

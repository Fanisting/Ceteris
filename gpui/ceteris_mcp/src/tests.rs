//! Tests against a fake runtime server on loopback TCP: the MCP framing, and for every tool
//! the `tabctl.*` request it sends and the text it returns.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Map, Value, json};

use crate::env::{EndpointSource, PaneContext};
use crate::mcp::{self, Host, Reply};
use crate::runtime::{Runtime, TcpRuntime};
use crate::tools::{Timing, run_tool};

const TOKEN: &str = "0123456789abcdef0123456789abcdef";
const PANE: u64 = 4_294_967_298;

type Handler = dyn Fn(&str, &Value) -> Result<Value, (&'static str, String)> + Send + Sync;

/// A fake app: answers each connection's one request with `handler`, records requests.
struct FakeRuntime {
    port: u16,
    requests: Arc<Mutex<Vec<Value>>>,
}

impl FakeRuntime {
    fn start(
        handler: impl Fn(&str, &Value) -> Result<Value, (&'static str, String)> + Send + Sync + 'static,
    ) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let recorded = requests.clone();
        let handler: Arc<Handler> = Arc::new(handler);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut line = String::new();
                BufReader::new(stream.try_clone().unwrap()).read_line(&mut line).unwrap();
                let request: Value = serde_json::from_str(&line).unwrap();
                recorded.lock().unwrap().push(request.clone());
                if request["token"] != TOKEN {
                    continue; // like the app: a wrong token gets no answer at all
                }
                // One thread per connection, like the app, so a slow answer blocks no other.
                let handler = handler.clone();
                std::thread::spawn(move || {
                    let reply = match handler(
                        request["method"].as_str().unwrap(),
                        &request["params"],
                    ) {
                        Ok(result) => {
                            json!({"protocol":"nebula.runtime","version":1,"id":request["id"],"ok":true,"result":result})
                        },
                        Err((code, message)) => {
                            json!({"protocol":"nebula.runtime","version":1,"id":request["id"],"ok":false,"error":{"code":code,"message":message}})
                        },
                    };
                    let mut bytes = serde_json::to_vec(&reply).unwrap();
                    bytes.push(b'\n');
                    stream.write_all(&bytes).unwrap();
                });
            }
        });
        Self { port, requests }
    }

    fn runtime(&self) -> TcpRuntime {
        TcpRuntime {
            context: PaneContext {
                pane_id: PANE,
                endpoint: EndpointSource::Fixed { port: self.port, token: TOKEN.into() },
            },
            timeout: Duration::from_secs(5),
        }
    }

    fn methods(&self) -> Vec<String> {
        self.requests
            .lock()
            .unwrap()
            .iter()
            .map(|r| r["method"].as_str().unwrap().to_owned())
            .collect()
    }

    fn params(&self, index: usize) -> Value {
        self.requests.lock().unwrap()[index]["params"].clone()
    }
}

fn fast() -> Timing {
    Timing { poll: Duration::from_millis(10), settle: Duration::from_millis(30) }
}

fn args(value: Value) -> Map<String, Value> {
    value.as_object().unwrap().clone()
}

fn summary(id: &str, name: &str, template: &str, state: &str, phase: Value) -> Value {
    json!({"id": id, "name": name, "templateId": template, "state": state, "agentPhase": phase,
           "coordinator": false, "self": false, "cwd": "C:/w"})
}

#[test]
fn every_request_carries_envelope_token_and_caller_pane() {
    let fake = FakeRuntime::start(|_, _| Ok(json!({"folder": "C:/w", "tabs": []})));
    run_tool(&fake.runtime(), "list_tabs", &Map::new(), fast()).unwrap();
    let request = fake.requests.lock().unwrap()[0].clone();
    assert_eq!(request["protocol"], "nebula.runtime");
    assert_eq!(request["version"], 1);
    assert_eq!(request["token"], TOKEN);
    assert_eq!(request["method"], "tabctl.list");
    assert_eq!(request["params"], json!({"caller_pane_id": PANE}));
}

#[test]
fn list_tabs_prints_one_line_per_tab_with_flags() {
    let fake = FakeRuntime::start(|_, _| {
        let mut me = summary("12", "boss", "claude-code", "active", json!("working"));
        me["self"] = json!(true);
        me["coordinator"] = json!(true);
        let mut gone = summary("13", "sh", "shell", "exited", Value::Null);
        gone["exitCode"] = json!(1);
        Ok(json!({"folder": "C:/w", "tabs": [me, gone]}))
    });
    let text = run_tool(&fake.runtime(), "list_tabs", &Map::new(), fast()).unwrap();
    assert_eq!(
        text,
        "Folder: C:/w\n12  \"boss\"  claude-code  active working  [you, coordinator]\n13  \"sh\"  shell  exited (exit 1)"
    );
}

#[test]
fn list_templates_shows_commands_or_plain_shell() {
    let fake = FakeRuntime::start(|_, _| {
        Ok(json!([
            {"id": "shell", "name": "Shell", "command": null, "args": []},
            {"id": "claude-code", "name": "Claude Code", "command": "claude", "args": ["--x"]}
        ]))
    });
    let text = run_tool(&fake.runtime(), "list_templates", &Map::new(), fast()).unwrap();
    assert_eq!(
        text,
        "shell  \"Shell\"  plain shell\nclaude-code  \"Claude Code\"  runs claude --x"
    );
    assert_eq!(fake.methods(), ["tabctl.templates"]);
}

#[test]
fn open_tab_without_prompt_only_creates() {
    let fake = FakeRuntime::start(|_, _| Ok(summary("20", "w1", "codex", "idle", Value::Null)));
    let text = run_tool(
        &fake.runtime(),
        "open_tab",
        &args(json!({"template": "codex", "name": "w1"})),
        fast(),
    )
    .unwrap();
    assert_eq!(text, "Opened 20  \"w1\"  codex  idle");
    assert_eq!(fake.params(0), json!({"template": "codex", "name": "w1", "caller_pane_id": PANE}));
}

#[test]
fn open_tab_with_prompt_waits_for_ready_then_submits() {
    let polls = Arc::new(Mutex::new(0));
    let seen = polls.clone();
    let fake = FakeRuntime::start(move |method, _| match method {
        "tabctl.create" => Ok(summary("21", "w", "claude-code", "active", Value::Null)),
        "tabctl.get" => {
            let mut n = seen.lock().unwrap();
            *n += 1;
            Ok(if *n < 3 {
                summary("21", "w", "claude-code", "active", Value::Null)
            } else {
                summary("21", "w", "claude-code", "idle", json!("done"))
            })
        },
        "tabctl.input" => Ok(json!({"tab": "21", "typed": 5, "keys": [], "submitted": true})),
        other => panic!("unexpected {other}"),
    });
    let text = run_tool(
        &fake.runtime(),
        "open_tab",
        &args(json!({"template": "claude-code", "prompt": "hello"})),
        fast(),
    )
    .unwrap();
    assert_eq!(text, "Opened 21  \"w\"  claude-code  idle done and sent the prompt.");
    let methods = fake.methods();
    assert_eq!(methods.last().unwrap(), "tabctl.input");
    let input = fake.params(methods.len() - 1);
    assert_eq!(
        input,
        json!({"tab": "21", "text": "hello", "submit": true, "caller_pane_id": PANE})
    );
}

#[test]
fn open_tab_does_not_type_into_a_blocked_agent() {
    let fake = FakeRuntime::start(|method, _| match method {
        "tabctl.create" | "tabctl.get" => Ok(summary("22", "w", "codex", "idle", json!("blocked"))),
        "tabctl.read" => Ok(
            json!({"tab": summary("22", "w", "codex", "idle", json!("blocked")), "screen": "Trust this folder?"}),
        ),
        other => panic!("unexpected {other}"),
    });
    let text = run_tool(
        &fake.runtime(),
        "open_tab",
        &args(json!({"template": "codex", "prompt": "go"})),
        fast(),
    )
    .unwrap();
    assert_eq!(
        text,
        "Opened 22  \"w\"  codex  idle blocked but did not send the prompt: it is blocked.\nScreen:\nTrust this folder?"
    );
    assert!(!fake.methods().contains(&"tabctl.input".to_owned()));
}

#[test]
fn send_input_reports_what_was_sent() {
    let fake = FakeRuntime::start(|_, _| {
        Ok(json!({"tab": "30", "typed": 0, "keys": ["down", "enter"], "submitted": false}))
    });
    let text = run_tool(
        &fake.runtime(),
        "send_input",
        &args(json!({"tab": "30", "keys": ["down", "enter"]})),
        fast(),
    )
    .unwrap();
    assert_eq!(text, "Sent keys down, enter to 30.");
    assert_eq!(
        fake.params(0),
        json!({"tab": "30", "keys": ["down", "enter"], "caller_pane_id": PANE})
    );
}

#[test]
fn read_tab_prints_summary_and_screen() {
    let fake = FakeRuntime::start(|_, params| {
        assert_eq!(params["lines"], 12);
        Ok(json!({"tab": summary("31", "w", "shell", "idle", Value::Null), "screen": "PS C:\\w>"}))
    });
    let text =
        run_tool(&fake.runtime(), "read_tab", &args(json!({"tab": "31", "lines": 12})), fast())
            .unwrap();
    assert_eq!(text, "31  \"w\"  shell  idle\n----\nPS C:\\w>");
}

#[test]
fn wait_for_tab_ignores_a_stale_done_until_settled_and_times_out() {
    // Always "done": counts only after the settle time, then returns without timeout.
    let fake = FakeRuntime::start(|method, _| match method {
        "tabctl.get" => Ok(summary("32", "w", "codex", "idle", json!("done"))),
        "tabctl.read" => {
            Ok(json!({"tab": summary("32", "w", "codex", "idle", json!("done")), "screen": "ok"}))
        },
        other => panic!("unexpected {other}"),
    });
    let started = std::time::Instant::now();
    let text =
        run_tool(&fake.runtime(), "wait_for_tab", &args(json!({"tab": "32"})), fast()).unwrap();
    assert_eq!(text, "32  \"w\"  codex  idle done\n----\nok");
    // Time, not poll count: on a loaded machine one poll can outlast the settle time.
    assert!(
        started.elapsed() >= fast().settle,
        "a done right after send_input must wait for the settle time"
    );
    let gets = fake.methods().iter().filter(|m| *m == "tabctl.get").count();
    assert!(gets >= 2, "the first done is not trusted ({gets} polls)");
    assert_eq!(fake.params(fake.methods().len() - 1)["lines"], 40.0);

    // Never ready: reports the timeout.
    let busy = FakeRuntime::start(|method, _| match method {
        "tabctl.get" => Ok(summary("33", "w", "codex", "active", json!("working"))),
        "tabctl.read" => Ok(json!({"tab": {}, "screen": "..."})),
        other => panic!("unexpected {other}"),
    });
    let text = run_tool(
        &busy.runtime(),
        "wait_for_tab",
        &args(json!({"tab": "33", "timeout_seconds": 1})),
        Timing { poll: Duration::from_millis(400), settle: Duration::ZERO },
    )
    .unwrap();
    assert!(
        text.starts_with("Still busy after the timeout: 33  \"w\"  codex  active working"),
        "{text}"
    );
}

#[test]
fn quiet_shell_counts_as_finished_after_two_polls() {
    use crate::tools::needs_attention;
    let shell = summary("1", "s", "shell", "idle", Value::Null);
    assert!(!needs_attention(&shell, 1));
    assert!(needs_attention(&shell, 2));
    let starting = summary("2", "a", "claude-code", "idle", Value::Null);
    assert!(!needs_attention(&starting, 5), "an agent tab without a phase is still starting");
    assert!(needs_attention(&summary("3", "x", "codex", "exited", Value::Null), 0));
}

#[test]
fn rename_close_open_file_and_add_prompt_map_and_format() {
    let fake = FakeRuntime::start(|method, params| match method {
        "tabctl.rename" => {
            Ok(summary("40", params["name"].as_str().unwrap(), "shell", "idle", Value::Null))
        },
        "tabctl.close" => Ok(json!({"closed": "41"})),
        "tabctl.open_file" => Ok(json!({
            "tab": summary("40", "me", "claude-code", "idle", json!("done")),
            "path": "C:/w/a.md", "name": "a.md", "kind": "markdown",
            "files": [{"path": "C:/w/a.md"}, {"path": "C:/w/b.pdf"}]
        })),
        "tabctl.add_prompt" => Ok(
            json!({"added": params["name"] == "Review", "prompt": {"id": "p-1", "name": "Review", "text": "t"}, "count": 5}),
        ),
        other => panic!("unexpected {other}"),
    });
    let rt = fake.runtime();
    assert_eq!(
        run_tool(&rt, "rename_tab", &args(json!({"tab": "40", "name": "tests"})), fast()).unwrap(),
        "Renamed: 40  \"tests\"  shell  idle"
    );
    assert_eq!(
        run_tool(&rt, "close_tab", &args(json!({"tab": "41"})), fast()).unwrap(),
        "Closed 41."
    );
    assert_eq!(
        run_tool(&rt, "open_file", &args(json!({"paths": ["a.md", "b.pdf"]})), fast()).unwrap(),
        "Showing C:/w/a.md (markdown) beside 40  \"me\"  claude-code  idle done\nAlso listed in the viewer header: C:/w/b.pdf"
    );
    assert_eq!(
        run_tool(&rt, "add_prompt", &args(json!({"text": "t", "name": "Review"})), fast()).unwrap(),
        "Saved \"Review\" to the prompts card (5 prompts)."
    );
    assert_eq!(
        run_tool(&rt, "add_prompt", &args(json!({"text": "t"})), fast()).unwrap(),
        "Already saved as \"Review\"; nothing changed."
    );
    assert_eq!(
        fake.methods(),
        [
            "tabctl.rename",
            "tabctl.close",
            "tabctl.open_file",
            "tabctl.add_prompt",
            "tabctl.add_prompt"
        ]
    );
    assert_eq!(fake.params(2), json!({"paths": ["a.md", "b.pdf"], "caller_pane_id": PANE}));
}

#[test]
fn refusals_come_back_as_message_and_code() {
    let fake = FakeRuntime::start(|_, _| {
        Err(("not_coordinator", "Only coordinator tabs may control tabs.".to_owned()))
    });
    let error = run_tool(&fake.runtime(), "list_tabs", &Map::new(), fast()).unwrap_err();
    assert_eq!(error.0, "Only coordinator tabs may control tabs. (not_coordinator)");
}

#[test]
fn a_wrong_token_or_a_dead_app_says_what_to_do() {
    let fake = FakeRuntime::start(|_, _| Ok(json!({})));
    let mut runtime = fake.runtime();
    runtime.context.endpoint = EndpointSource::Fixed { port: fake.port, token: "f".repeat(32) };
    let error = runtime.call("tabctl.list", json!({})).unwrap_err();
    assert!(error.0.contains("closed the connection without answering"), "{}", error.0);

    let dir = std::env::temp_dir().join(format!("ceteris-mcp-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("runtime.port");
    std::fs::write(&file, format!("{} {TOKEN}", fake.port)).unwrap();
    let from_file = TcpRuntime {
        context: PaneContext { pane_id: PANE, endpoint: EndpointSource::PortFile(file.clone()) },
        timeout: Duration::from_secs(5),
    };
    assert_eq!(from_file.call("tabctl.list", json!({})).unwrap(), json!({}));
    std::fs::remove_dir_all(&dir).unwrap();
    let error = from_file.call("tabctl.list", json!({})).unwrap_err();
    assert!(error.0.contains("Cannot read the Ceteris address file"), "{}", error.0);
    let _: PathBuf = file;
}

// MCP framing

struct ChannelWriter(mpsc::Sender<Vec<u8>>);

impl Write for ChannelWriter {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.send(bytes.to_vec()).unwrap();
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn now_reply(host: &Host, message: Value) -> Option<Value> {
    match mcp::handle_message(host, &message, fast()) {
        Reply::Now(reply) => Some(reply),
        Reply::Later(run) => Some(run()),
        Reply::None => None,
    }
}

#[test]
fn initialize_negotiates_the_protocol_and_reports_instructions() {
    let outside = Host::Outside("Not in a Ceteris tab; no tools.".into());
    let reply = now_reply(
        &outside,
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}),
    )
    .unwrap();
    assert_eq!(reply["result"]["protocolVersion"], "2025-03-26");
    assert_eq!(reply["result"]["serverInfo"]["name"], "ceteris-next-tabs");
    assert_eq!(reply["result"]["instructions"], "Not in a Ceteris tab; no tools.");
    let unknown = now_reply(
        &outside,
        json!({"jsonrpc":"2.0","id":2,"method":"initialize","params":{"protocolVersion":"1999-01-01"}}),
    )
    .unwrap();
    assert_eq!(unknown["result"]["protocolVersion"], "2025-06-18");
    let fake = FakeRuntime::start(|_, _| Ok(json!({})));
    let inside = Host::InCeteris(Arc::new(fake.runtime()));
    let reply =
        now_reply(&inside, json!({"jsonrpc":"2.0","id":3,"method":"initialize","params":{}}))
            .unwrap();
    assert_eq!(reply["result"]["instructions"], mcp::INSTRUCTIONS);
}

#[test]
fn tools_are_offered_only_inside_a_pane() {
    let outside = Host::Outside("no".into());
    let reply = now_reply(&outside, json!({"jsonrpc":"2.0","id":1,"method":"tools/list"})).unwrap();
    assert_eq!(reply["result"]["tools"], json!([]));
    let fake = FakeRuntime::start(|_, _| Ok(json!({})));
    let inside = Host::InCeteris(Arc::new(fake.runtime()));
    let reply = now_reply(&inside, json!({"jsonrpc":"2.0","id":1,"method":"tools/list"})).unwrap();
    let names: Vec<&str> = reply["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "list_tabs",
            "list_templates",
            "open_tab",
            "send_input",
            "read_tab",
            "wait_for_tab",
            "rename_tab",
            "close_tab",
            "open_file",
            "add_prompt"
        ]
    );
    let call = now_reply(
        &outside,
        json!({"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"list_tabs"}}),
    )
    .unwrap();
    assert_eq!(call["result"]["isError"], true);
}

#[test]
fn tool_errors_are_results_and_unknown_methods_are_errors() {
    let fake = FakeRuntime::start(|_, _| {
        Err(("target_not_found", "No tab \"zz\" in this folder.".into()))
    });
    let host = Host::InCeteris(Arc::new(fake.runtime()));
    let reply = now_reply(
        &host,
        json!({"jsonrpc":"2.0","id":"a","method":"tools/call","params":{"name":"read_tab","arguments":{"tab":"zz"}}}),
    )
    .unwrap();
    assert_eq!(reply["id"], "a");
    assert_eq!(reply["result"]["isError"], true);
    assert_eq!(
        reply["result"]["content"][0]["text"],
        "No tab \"zz\" in this folder. (target_not_found)"
    );
    let unknown =
        now_reply(&host, json!({"jsonrpc":"2.0","id":4,"method":"resources/list"})).unwrap();
    assert_eq!(unknown["error"]["code"], -32601);
    assert!(
        now_reply(&host, json!({"jsonrpc":"2.0","method":"notifications/initialized"})).is_none()
    );
    let call = now_reply(
        &host,
        json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"nope"}}),
    )
    .unwrap();
    assert_eq!(call["result"]["content"][0]["text"], "Unknown tool nope");
}

#[test]
fn serve_frames_lines_and_answers_a_slow_call_after_a_fast_one() {
    let gate = Arc::new(Mutex::new(()));
    let held = gate.lock().unwrap();
    let release = gate.clone();
    let fake = FakeRuntime::start(move |method, _| {
        if method == "tabctl.read" {
            drop(release.lock().unwrap()); // blocks until the test lets go
        }
        Ok(json!({"tab": {}, "screen": "", "folder": "f", "tabs": []}))
    });
    let host = Host::InCeteris(Arc::new(fake.runtime()));
    let (send, receive) = mpsc::channel();
    let input = concat!(
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"read_tab\",\"arguments\":{\"tab\":\"1\"}}}\n",
        "\n",
        "not json\n",
        "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{\"name\":\"list_tabs\"}}\n",
    );
    let (done_send, done) = mpsc::channel();
    std::thread::spawn(move || {
        mcp::serve(host, input.as_bytes(), Box::new(ChannelWriter(send)), fast());
        done_send.send(()).unwrap();
    });
    let line = |receive: &mpsc::Receiver<Vec<u8>>| -> Value {
        let bytes = receive.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(bytes.last(), Some(&b'\n'), "each message is one whole line");
        serde_json::from_slice(&bytes).unwrap()
    };
    assert_eq!(line(&receive)["error"]["code"], -32700);
    assert_eq!(line(&receive)["id"], 2, "a fast call is not stuck behind a slow one");
    done.recv_timeout(Duration::from_secs(5)).expect("serve returns when stdin ends");
    drop(held);
    assert_eq!(line(&receive)["id"], 1);
}

//! Tests for the `tabctl.*` methods against a fake backend: one rule per test, with the
//! runtime methods each request turns into.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};

use super::ApiError;
use super::tab_control::{Backend, KEY_DELAY, SUBMIT_DELAY, handle};
use crate::preset_prompts::{Added, PresetPrompt};
use crate::tab_control::{self as registry, Role};

type Handler = Box<dyn Fn(&str, &Value, &RefCell<Value>) -> Result<Value, ApiError>>;

struct Fake {
    snapshot: RefCell<Value>,
    calls: RefCell<Vec<(String, Value)>>,
    sleeps: RefCell<Vec<Duration>>,
    files: Vec<PathBuf>,
    handler: Handler,
}

impl Fake {
    fn new(snapshot: Value) -> Self {
        Self {
            snapshot: RefCell::new(snapshot),
            calls: RefCell::default(),
            sleeps: RefCell::default(),
            files: Vec::new(),
            handler: Box::new(|_, _, _| Ok(json!({}))),
        }
    }

    fn on_run(
        mut self,
        handler: impl Fn(&str, &Value, &RefCell<Value>) -> Result<Value, ApiError> + 'static,
    ) -> Self {
        self.handler = Box::new(handler);
        self
    }

    fn methods(&self) -> Vec<String> {
        self.calls.borrow().iter().map(|(method, _)| method.clone()).collect()
    }

    fn params_of(&self, method: &str) -> Vec<Value> {
        self.calls.borrow().iter().filter(|(m, _)| m == method).map(|(_, p)| p.clone()).collect()
    }
}

impl Backend for Fake {
    fn snapshot(&self) -> Result<Value, ApiError> {
        Ok(self.snapshot.borrow().clone())
    }

    fn run(&self, method: &str, params: Value) -> Result<Value, ApiError> {
        self.calls.borrow_mut().push((method.to_owned(), params.clone()));
        (self.handler)(method, &params, &self.snapshot)
    }

    fn close_pane(&self, window_id: u64, pane_id: u64) -> Result<Value, ApiError> {
        self.calls
            .borrow_mut()
            .push(("close_pane".into(), json!({"window_id": window_id, "pane_id": pane_id})));
        Ok(json!({}))
    }

    fn file_kind(&self, path: &Path) -> Option<&'static str> {
        match path.extension()?.to_str()? {
            "md" => Some("markdown"),
            "pdf" => Some("pdf"),
            "png" => Some("image"),
            "txt" | "py" => Some("text"),
            _ => None,
        }
    }

    fn is_file(&self, path: &Path) -> bool {
        self.files.iter().any(|file| file == path)
    }

    fn remote_is_file(&self, server: &str, path: &str) -> Result<bool, String> {
        if server == "down" {
            return Err("connection refused".into());
        }
        Ok(self.files.iter().any(|file| file.to_string_lossy() == path))
    }

    fn shows_beside(&self, path: &Path) -> bool {
        self.file_kind(path).is_some_and(|kind| kind != "pdf")
    }

    fn add_prompt(&self, text: &str, name: Option<&str>) -> Result<Added, String> {
        if text.is_empty() {
            return Err("The prompt text is empty.".into());
        }
        let prompt = PresetPrompt {
            id: "p-1".into(),
            name: name.unwrap_or("derived").into(),
            text: text.into(),
        };
        Ok(Added { added: true, prompt, count: 5 })
    }

    fn sleep(&self, duration: Duration) {
        self.sleeps.borrow_mut().push(duration);
    }
}

fn root() -> PathBuf {
    // Any absolute folder; the fake backend never touches the disk.
    std::env::temp_dir().join("tabctl-work")
}

fn cwd() -> String {
    root().display().to_string()
}

fn pane(id: u64, state: &str, agent: Option<&str>) -> Value {
    json!({
        "id": id, "active": true, "title": format!("pane {id}"), "cwd": cwd(), "branch": "",
        "ssh_destination": null, "running_program": null,
        "agent": agent.map(|kind| json!({"kind": kind})), "task_state": state, "state_change_seq": 1
    })
}

fn tab(index: usize, active: bool, label: &str, panes: Vec<Value>) -> Value {
    json!({
        "tab_id": format!("{:032x}", 0xabc0 + index), "index": index, "active": active,
        "label": label, "kind": "terminal", "bell": false, "focused_pane_id": null,
        "layout": null, "panes": panes
    })
}

fn snapshot(windows: Vec<(u64, Vec<Value>)>) -> Value {
    json!({
        "revision": 1, "process_id": 1, "app_version": "test", "protocol_version": 1,
        "detached_windows": 0,
        "windows": windows.into_iter().map(|(id, tabs)| json!({
            "id": id, "focused": true, "session_exempt": false, "active_tab": 0,
            "focused_pane_id": null, "tabs": tabs
        })).collect::<Vec<_>>()
    })
}

fn call(fake: &Fake, op: &str, caller: u64, args: Value) -> Result<Value, ApiError> {
    let mut params = args;
    params["caller_pane_id"] = json!(caller);
    handle(fake, &format!("tabctl.{op}"), &params)
}

/// A coordinator at `base` and two workers in window 1, one more tab in window 2.
fn folder(base: u64) -> Fake {
    registry::set_role(base, Role::Coordinator);
    Fake::new(snapshot(vec![
        (
            1,
            vec![
                tab(0, true, "boss", vec![pane(base, "running", Some("claude"))]),
                tab(1, false, "worker", vec![pane(base + 2, "idle", Some("codex"))]),
                tab(2, false, "sh", vec![pane(base + 1, "idle", None)]),
            ],
        ),
        (2, vec![tab(0, true, "elsewhere", vec![pane(base + 3, "idle", None)])]),
    ]))
}

#[test]
fn an_unknown_caller_is_refused() {
    let fake = folder(1000);
    let error = call(&fake, "list", 999_999, json!({})).unwrap_err();
    assert_eq!(error.code, "unknown_caller");
    let error = handle(&fake, "tabctl.list", &json!({})).unwrap_err();
    assert_eq!(error.code, "invalid_params");
}

#[test]
fn only_coordinators_control_tabs_but_any_pane_opens_files_and_saves_prompts() {
    let mut fake = folder(1100);
    fake.files.push(root().join("a.md"));
    let error = call(&fake, "list", 1101, json!({})).unwrap_err();
    assert_eq!(error.code, "not_coordinator");
    assert!(error.message.contains("tick Coordinator"));
    assert!(call(&fake, "open_file", 1101, json!({"path": "a.md"})).is_ok());
    assert!(call(&fake, "add_prompt", 1101, json!({"text": "hi"})).is_ok());
    registry::set_role(1100, Role::Worker);
    assert_eq!(call(&fake, "list", 1100, json!({})).unwrap_err().code, "not_coordinator");
}

#[test]
fn list_shows_the_folder_oldest_first_with_phases_and_flags() {
    let fake = folder(1200);
    registry::set_template(1201, "shell");
    let listed = call(&fake, "list", 1200, json!({})).unwrap();
    assert_eq!(listed["folder"], "window 1");
    let tabs = listed["tabs"].as_array().unwrap();
    let ids: Vec<&str> = tabs.iter().map(|t| t["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["1200", "1201", "1202"], "window 2 is another folder");
    assert_eq!(tabs[0]["templateId"], "claude-code");
    assert_eq!(tabs[0]["state"], "active");
    assert_eq!(tabs[0]["agentPhase"], "working");
    assert_eq!(tabs[0]["self"], true);
    assert_eq!(tabs[0]["coordinator"], true);
    assert_eq!(tabs[1]["agentPhase"], Value::Null);
    assert_eq!(tabs[2]["templateId"], "codex");
    assert_eq!(tabs[2]["agentPhase"], "done");
    assert_eq!(tabs[2]["name"], "worker");
}

#[test]
fn a_registered_folder_groups_panes_across_windows() {
    let fake = folder(1300);
    for pane in [1300, 1303] {
        registry::set_folder(pane, PathBuf::from("C:/proj"));
    }
    let listed = call(&fake, "list", 1300, json!({})).unwrap();
    assert_eq!(listed["folder"], "C:/proj");
    let ids: Vec<&str> =
        listed["tabs"].as_array().unwrap().iter().map(|t| t["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["1300", "1303"]);
}

#[test]
fn tabs_resolve_by_id_prefix_or_exact_name_within_the_folder() {
    let fake = folder(1400);
    assert_eq!(call(&fake, "get", 1400, json!({"tab": "1402"})).unwrap()["id"], "1402");
    assert_eq!(call(&fake, "get", 1400, json!({"tab": "worker"})).unwrap()["id"], "1402");
    assert_eq!(
        call(&fake, "get", 1400, json!({"tab": "140"})).unwrap_err().code,
        "target_not_found"
    );
    assert_eq!(call(&fake, "get", 1400, json!({"tab": "1401"})).unwrap()["id"], "1401");
    assert_eq!(
        call(&fake, "get", 1400, json!({"tab": "elsewhere"})).unwrap_err().code,
        "target_not_found"
    );
    assert_eq!(call(&fake, "get", 1400, json!({"tab": 1402})).unwrap_err().code, "invalid_params");
}

#[test]
fn a_shared_prefix_is_ambiguous() {
    registry::set_role(14_500, Role::Coordinator);
    let fake = Fake::new(snapshot(vec![(
        1,
        vec![
            tab(0, true, "a", vec![pane(14_500, "idle", None)]),
            tab(1, false, "b", vec![pane(14_501, "idle", None)]),
        ],
    )]));
    assert_eq!(
        call(&fake, "get", 14_500, json!({"tab": "1450"})).unwrap_err().code,
        "ambiguous_target"
    );
}

#[test]
fn a_coordinator_cannot_close_or_type_into_itself_but_may_rename_and_read_itself() {
    let fake = folder(1500).on_run(|method, _, _| match method {
        "pane.read" => Ok(json!({"text": "me"})),
        _ => Ok(json!({})),
    });
    assert_eq!(call(&fake, "close", 1500, json!({"tab": "1500"})).unwrap_err().code, "self_target");
    assert_eq!(
        call(&fake, "input", 1500, json!({"tab": "1500", "text": "x"})).unwrap_err().code,
        "self_target"
    );
    assert_eq!(call(&fake, "read", 1500, json!({"tab": "1500"})).unwrap()["screen"], "me");
    assert!(call(&fake, "rename", 1500, json!({"tab": "1500", "name": "boss 2"})).is_ok());
}

#[test]
fn close_ends_the_pane_without_confirmation() {
    let fake = folder(1600);
    assert_eq!(
        call(&fake, "close", 1600, json!({"tab": "1602"})).unwrap(),
        json!({"closed": "1602"})
    );
    assert_eq!(fake.params_of("close_pane"), [json!({"window_id": 1, "pane_id": 1602})]);
}

#[test]
fn read_clamps_lines_and_returns_the_screen_with_the_summary() {
    let fake = folder(1700).on_run(|_, _, _| Ok(json!({"text": "PS C:\\work>"})));
    let read = call(&fake, "read", 1700, json!({"tab": "1701", "lines": 99_999.7})).unwrap();
    assert_eq!(read["screen"], "PS C:\\work>");
    assert_eq!(read["tab"]["id"], "1701");
    assert_eq!(fake.params_of("pane.read")[0]["lines"], 2000);
    call(&fake, "read", 1700, json!({"tab": "1701"})).unwrap();
    assert_eq!(fake.params_of("pane.read")[1]["lines"], 80);
}

#[test]
fn rename_trims_and_refuses_an_empty_name() {
    let fake = folder(1800);
    call(&fake, "rename", 1800, json!({"tab": "1801", "name": "  tests  "})).unwrap();
    assert_eq!(
        fake.params_of("tab.rename"),
        [json!({"window_id": 1, "tab_index": 2, "name": "tests"})]
    );
    assert_eq!(
        call(&fake, "rename", 1800, json!({"tab": "1801", "name": " "})).unwrap_err().code,
        "invalid_params"
    );
}

#[test]
fn templates_list_shell_and_startable_agents() {
    let fake = folder(1900);
    let templates = call(&fake, "templates", 1900, json!({})).unwrap();
    let list = templates.as_array().unwrap();
    assert_eq!(list[0], json!({"id": "shell", "name": "Shell", "command": null, "args": []}));
    assert!(list.iter().any(|t| t["id"] == "claude-code" && t["command"] == "claude"));
    assert!(list.iter().any(|t| t["id"] == "codex" && t["command"] == "codex"));
}

fn add_pane_on_create(
    base: u64,
) -> impl Fn(&str, &Value, &RefCell<Value>) -> Result<Value, ApiError> {
    move |method, params, snapshot| match method {
        "tab.new" | "agent.start" => {
            let new_id = base + 10;
            let label =
                params.get("name").and_then(Value::as_str).unwrap_or("PowerShell").to_owned();
            let mut snapshot = snapshot.borrow_mut();
            let tabs = snapshot["windows"][0]["tabs"].as_array_mut().unwrap();
            let index = tabs.len();
            tabs.push(tab(index, false, &label, vec![pane(new_id, "idle", None)]));
            Ok(json!({"action": {"window_id": 1, "pane_id": new_id}}))
        },
        "tab.rename" => {
            let index = params["tab_index"].as_u64().unwrap() as usize;
            snapshot.borrow_mut()["windows"][0]["tabs"][index]["label"] = params["name"].clone();
            Ok(json!({}))
        },
        _ => Ok(json!({})),
    }
}

#[test]
fn create_shell_opens_in_the_callers_window_and_folder_and_refocuses_the_caller() {
    let fake = folder(2000).on_run(add_pane_on_create(2000));
    let created = call(&fake, "create", 2000, json!({"name": "builds"})).unwrap();
    assert_eq!(created["id"], "2010");
    assert_eq!(created["templateId"], "shell");
    assert_eq!(created["name"], "builds");
    assert_eq!(fake.params_of("tab.new"), [json!({"window_id": 1, "cwd": cwd()})]);
    assert_eq!(
        fake.params_of("tab.focus"),
        [json!({"window_id": 1, "tab_id": format!("{:032x}", 0xabc0)})]
    );
    assert_eq!(fake.params_of("tab.rename")[0]["name"], "builds");
    assert_eq!(registry::template(2010).as_deref(), Some("shell"));
}

#[test]
fn create_agent_retries_taken_agent_names() {
    let base = 2100;
    let make = add_pane_on_create(base);
    let fake = folder(base).on_run(move |method, params, snapshot| {
        if method == "agent.start" && params["name"] == "worker" {
            return Err(ApiError::new("agent_name_conflict", "taken"));
        }
        make(method, params, snapshot)
    });
    let created =
        call(&fake, "create", base, json!({"template": "Codex", "name": "worker"})).unwrap();
    assert_eq!(created["templateId"], "codex");
    let starts = fake.params_of("agent.start");
    assert_eq!(starts.len(), 2);
    assert_eq!(starts[1]["name"], "worker-2");
    assert_eq!(starts[1]["kind"], "codex");
    assert_eq!(created["name"], "worker", "the tab keeps the asked name");
}

#[test]
fn create_refuses_unknown_templates_and_ssh_folders() {
    let fake = folder(2200);
    let error = call(&fake, "create", 2200, json!({"template": "nope"})).unwrap_err();
    assert_eq!(error.code, "target_not_found");
    assert!(error.message.contains("claude-code (Claude Code)"));
    registry::set_role(2250, Role::Coordinator);
    let mut remote = pane(2250, "idle", None);
    remote["ssh_destination"] = json!("me@host");
    let ssh = Fake::new(snapshot(vec![(1, vec![tab(0, true, "ssh", vec![remote])])]));
    assert_eq!(call(&ssh, "create", 2250, json!({})).unwrap_err().code, "invalid_params");
    assert!(ssh.methods().is_empty());
}

#[test]
fn input_text_alone_submits_through_the_prompt() {
    let fake = folder(2300);
    let sent = call(&fake, "input", 2300, json!({"tab": "1", "text": "x"}));
    assert_eq!(sent.unwrap_err().code, "target_not_found");
    let sent = call(&fake, "input", 2300, json!({"tab": "2302", "text": "run tests"})).unwrap();
    assert_eq!(sent, json!({"tab": "2302", "typed": 9, "keys": [], "submitted": true}));
    assert_eq!(fake.methods(), ["pane.prompt"]);
    assert_eq!(fake.params_of("pane.prompt")[0]["submit"], true);
    assert!(fake.sleeps.borrow().is_empty());
}

#[test]
fn input_types_text_then_keys_then_enter_with_pauses() {
    let fake = folder(2400);
    let sent = call(
        &fake,
        "input",
        2400,
        json!({"tab": "2402", "text": "a", "keys": ["shift-tab", "space", "ctrl-c"], "submit": true}),
    )
    .unwrap();
    assert_eq!(sent["keys"], json!(["shift-tab", "space", "ctrl-c"]));
    assert_eq!(
        fake.methods(),
        ["pane.prompt", "pane.send_key", "pane.prompt", "pane.send_key", "pane.send_key"]
    );
    let keys = fake.params_of("pane.send_key");
    assert_eq!(keys[0]["key"], "tab");
    assert_eq!(keys[0]["modifiers"], json!({"shift": true, "control": false}));
    assert_eq!(keys[1]["key"], "c");
    assert_eq!(keys[1]["modifiers"]["control"], true);
    assert_eq!(keys[2], json!({"window_id": 1, "pane_id": 2402, "key": "enter"}));
    assert_eq!(fake.params_of("pane.prompt")[0]["submit"], false);
    assert_eq!(*fake.sleeps.borrow(), [KEY_DELAY, KEY_DELAY, KEY_DELAY, SUBMIT_DELAY]);
}

#[test]
fn input_multiline_text_is_pasted_and_bad_input_is_refused() {
    let fake = folder(2500);
    call(&fake, "input", 2500, json!({"tab": "2502", "text": "a\nb"})).unwrap();
    assert_eq!(fake.methods(), ["pane.paste"]);
    let error = call(&fake, "input", 2500, json!({"tab": "2502", "keys": ["f13"]})).unwrap_err();
    assert!(error.message.contains("keys must be a list of: enter"));
    let error = call(&fake, "input", 2500, json!({"tab": "2502"})).unwrap_err();
    assert!(error.message.contains("Nothing to send"));
    let long = "x".repeat(64 * 1024 + 1);
    assert_eq!(
        call(&fake, "input", 2500, json!({"tab": "2502", "text": long})).unwrap_err().code,
        "invalid_params"
    );
}

#[test]
fn an_exited_pane_takes_no_input_and_reports_its_exit_code() {
    registry::set_role(2600, Role::Coordinator);
    let fake = Fake::new(snapshot(vec![(
        1,
        vec![
            tab(0, true, "boss", vec![pane(2600, "idle", None)]),
            tab(1, false, "dead", vec![pane(2601, "failed", None)]),
        ],
    )]))
    .on_run(|method, _, _| match method {
        "pane.read" => {
            Ok(json!({"text": "", "exited": true, "exit_reason": "process exited with code 3"}))
        },
        _ => Ok(json!({})),
    });
    let summary = call(&fake, "get", 2600, json!({"tab": "2601"})).unwrap();
    assert_eq!(summary["state"], "exited");
    assert_eq!(summary["exitCode"], 3);
    assert_eq!(
        call(&fake, "input", 2600, json!({"tab": "2601", "text": "x"})).unwrap_err().code,
        "action_failed"
    );
}

#[test]
fn an_exited_caller_is_refused() {
    registry::set_role(2700, Role::Coordinator);
    let fake = Fake::new(snapshot(vec![(
        1,
        vec![tab(0, true, "boss", vec![pane(2700, "failed", None)])],
    )]))
    .on_run(|_, _, _| Ok(json!({"text": "", "exited": true})));
    let error = call(&fake, "list", 2700, json!({})).unwrap_err();
    assert_eq!(error.message, "This tab has exited.");
}

#[test]
fn open_file_resolves_dedupes_shows_beside_the_pane_and_tabs_pdfs() {
    let mut fake = folder(2800).on_run(|method, params, _| match method {
        "tab.open" => Ok(json!({"action": {"window_id": 1, "tab_id": params["path"].clone()}})),
        _ => Ok(json!({})),
    });
    fake.files = vec![root().join("a.md"), root().join("c.py"), root().join("out").join("b.pdf")];
    let opened = call(
        &fake,
        "open_file",
        2801,
        json!({"paths": ["a.md", "./a.md", "out/../out/b.pdf", "c.py"]}),
    )
    .unwrap();
    assert_eq!(opened["path"], json!(root().join("a.md")));
    assert_eq!(opened["kind"], "markdown");
    assert_eq!(opened["tab"]["id"], "2801");
    assert_eq!(opened["files"].as_array().unwrap().len(), 3);
    let opens = fake.params_of("tab.open");
    assert_eq!(opens.len(), 2);
    assert_eq!(opens[0]["beside_pane"], 2801);
    assert_eq!(opens[0]["path"], json!(root().join("a.md")));
    assert_eq!(opens[0]["also"], json!([root().join("c.py")]));
    assert_eq!(opens[1]["path"], json!(root().join("out").join("b.pdf")));
    assert!(opens[1].get("beside_pane").is_none());
    assert!(fake.params_of("tab.focus").is_empty());
}

#[test]
fn open_file_with_only_pdfs_focuses_the_first_tab() {
    let mut fake = folder(2850).on_run(|method, params, _| match method {
        "tab.open" => Ok(json!({"action": {"window_id": 1, "tab_id": params["path"].clone()}})),
        _ => Ok(json!({})),
    });
    fake.files = vec![root().join("a.pdf"), root().join("b.pdf")];
    call(&fake, "open_file", 2851, json!({"paths": ["a.pdf", "b.pdf"]})).unwrap();
    assert_eq!(fake.params_of("tab.open").len(), 2);
    assert_eq!(fake.params_of("tab.focus")[0]["tab_id"], json!(root().join("a.pdf")));
}

#[test]
fn open_file_checks_every_file_before_showing_any() {
    let mut fake = folder(2900);
    fake.files = vec![root().join("a.md")];
    let error = call(&fake, "open_file", 2901, json!({"paths": ["a.md", "gone.md"]})).unwrap_err();
    assert_eq!(error.code, "target_not_found");
    assert!(error.message.contains("gone.md"));
    let error = call(&fake, "open_file", 2901, json!({"path": "setup.exe"})).unwrap_err();
    assert!(error.message.contains("cannot show \"setup.exe\""));
    let error =
        call(&fake, "open_file", 2901, json!({"path": "a.md", "paths": ["a.md"]})).unwrap_err();
    assert!(error.message.contains("not both"));
    let many: Vec<String> = (0..21).map(|i| format!("{i}.md")).collect();
    assert!(
        call(&fake, "open_file", 2901, json!({"paths": many}))
            .unwrap_err()
            .message
            .contains("at most 20")
    );
    assert!(fake.params_of("tab.open").is_empty());
}

#[test]
fn add_prompt_needs_text_and_maps_refusals() {
    let fake = folder(3000);
    let saved = call(&fake, "add_prompt", 3001, json!({"text": "Review", "name": "R"})).unwrap();
    assert_eq!(
        saved,
        json!({"added": true, "prompt": {"id": "p-1", "name": "R", "text": "Review"}, "count": 5})
    );
    assert_eq!(call(&fake, "add_prompt", 3001, json!({})).unwrap_err().code, "invalid_params");
    assert_eq!(
        call(&fake, "add_prompt", 3001, json!({"text": ""})).unwrap_err().message,
        "The prompt text is empty."
    );
}

#[test]
fn unknown_methods_are_not_found() {
    let fake = folder(3100);
    assert_eq!(
        handle(&fake, "tabctl.nope", &json!({"caller_pane_id": 3100})).unwrap_err().code,
        "method_not_found"
    );
}

fn remote_folder(base: u64, server: &str) -> Fake {
    registry::set_role(base, Role::Coordinator);
    let mut remote = pane(base + 1, "idle", Some("claude"));
    remote["ssh_destination"] = json!(server);
    remote["cwd"] = json!("/srv/app");
    Fake::new(snapshot(vec![(1, vec![tab(0, true, "remote", vec![remote])])]))
}

#[test]
fn open_file_in_an_ssh_folder_opens_remote_copies_beside_the_pane() {
    let mut fake = remote_folder(3100, "me@box");
    fake.files = vec![PathBuf::from("/srv/app/model.py"), PathBuf::from("/srv/notes.md")];
    let opened =
        call(&fake, "open_file", 3101, json!({"paths": ["model.py", "../notes.md"]})).unwrap();
    assert_eq!(opened["path"], "/srv/app/model.py");
    assert_eq!(opened["server"], "me@box");
    let opens = fake.params_of("tab.open");
    assert_eq!(opens.len(), 1);
    assert_eq!(opens[0]["remote"], "me@box");
    assert_eq!(opens[0]["beside_pane"], 3101);
    assert_eq!(opens[0]["also"], json!(["/srv/notes.md"]));
}

#[test]
fn open_file_in_an_ssh_folder_checks_files_and_reports_the_server() {
    let fake = remote_folder(3200, "me@box");
    let error = call(&fake, "open_file", 3201, json!({"path": "gone.md"})).unwrap_err();
    assert_eq!(error.code, "target_not_found");
    assert!(error.message.contains("/srv/app/gone.md on me@box"));
    let down = remote_folder(3300, "down");
    let error = call(&down, "open_file", 3301, json!({"path": "a.md"})).unwrap_err();
    assert_eq!(error.code, "remote_unavailable");
    assert!(fake.params_of("tab.open").is_empty() && down.params_of("tab.open").is_empty());
}

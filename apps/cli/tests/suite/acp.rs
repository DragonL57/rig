//! ACP clients drive the real binary over pipes, including while the model or gate is busy.

#[path = "acp/auth.rs"]
mod auth;
#[path = "acp/calls.rs"]
mod calls;
#[path = "acp/context.rs"]
mod context;
#[path = "acp/mcp.rs"]
mod mcp;
#[path = "acp/mcp_http.rs"]
mod mcp_http;
#[path = "acp/pictures.rs"]
mod pictures;
#[path = "acp/providers.rs"]
mod providers;
#[path = "acp/session_options.rs"]
mod session_options;
#[path = "acp/settings.rs"]
mod settings;
#[path = "acp/sign_in.rs"]
mod sign_in;
#[path = "acp/stops.rs"]
mod stops;
#[path = "acp/subagents.rs"]
mod subagents;
#[path = "acp/v1.rs"]
mod v1;
#[path = "acp/wire.rs"]
mod wire;

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Stdio};
use std::sync::mpsc::{Receiver, sync_channel};
use std::time::Duration;

use serde_json::{Value, json};

use crate::common::eventually;
use crate::common::home::{Home, detach};
use crate::common::model::{Model, Reply};

/// A load or resume response: it carries the session's settings (and nothing failed).
fn settled(response: &Value) {
    assert!(response.get("error").is_none(), "{response}");
    let ids: Vec<&str> = (response["result"]["configOptions"].as_array())
        .unwrap_or_else(|| panic!("no configOptions: {response}"))
        .iter()
        .filter_map(|option| {
            option["id"]
                .as_str()
                .or_else(|| option["configId"].as_str())
        })
        .collect();
    assert_eq!(ids, ["mode", "model", "thought_level", "compaction"]);
}

struct Client {
    child: Child,
    input: Option<ChildStdin>,
    output: Receiver<Value>,
    /// Every message the agent sends is held to the ACP schema of the negotiated version.
    wire: wire::Wire,
}

impl Client {
    fn start(home: &Home, model: &Model) -> Self {
        Self::with_args(home, model, &[])
    }

    fn with_args(home: &Home, model: &Model, args: &[&str]) -> Self {
        let mut command = home.with_model(model, &["acp"]);
        command.args(args);
        Self::spawn(command)
    }

    /// `rig acp` as `command` starts it, its stdin and stdout the connection.
    fn spawn(mut command: std::process::Command) -> Self {
        detach(&mut command);
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let (send, output) = sync_channel(128);
        let stdout = child.stdout.take().unwrap();
        std::thread::Builder::new()
            .name("acp-test-reader".into())
            .spawn(move || {
                for line in BufReader::new(stdout).lines() {
                    let message = serde_json::from_str(&line.unwrap()).unwrap();
                    if send.send(message).is_err() {
                        break;
                    }
                }
            })
            .unwrap();
        let input = child.stdin.take();
        Self {
            child,
            input,
            output,
            wire: wire::Wire::default(),
        }
    }

    fn send(&mut self, value: &Value) {
        self.wire.sent(value);
        writeln!(self.input.as_mut().unwrap(), "{value}").unwrap();
    }

    fn call(&mut self, id: u64, method: &str, params: Value) {
        let mut message = json!({"jsonrpc":"2.0","id":id,"method":method});
        message["params"] = params;
        self.send(&message);
    }

    fn next(&self) -> Value {
        let message = self.output.recv_timeout(Duration::from_secs(10)).unwrap();
        self.wire.received(&message);
        message
    }

    fn wait(&self, found: impl Fn(&Value) -> bool) -> Value {
        for _ in 0..128 {
            let message = self.next();
            if found(&message) {
                return message;
            }
        }
        panic!("ACP message not found");
    }

    fn response(&self, id: u64) -> Value {
        self.wait(|message| message["id"] == id && message.get("method").is_none())
    }

    fn update(&self, kind: &str) -> Value {
        self.wait(|message| message["params"]["update"]["sessionUpdate"] == kind)["params"]
            ["update"]
            .clone()
    }

    fn initialize(&mut self, version: u16) -> Value {
        self.call(
            1,
            "initialize",
            json!({"protocolVersion":version,"info":{"name":"test","version":"1"}}),
        );
        self.response(1)
    }

    fn open(&mut self, home: &Home) -> String {
        self.call(2, "session/new", root(home));
        self.response(2)["result"]["sessionId"]
            .as_str()
            .unwrap()
            .to_string()
    }

    fn close(&mut self, session: &str) {
        self.call(20, "session/close", json!({"sessionId":session}));
        assert_eq!(self.response(20)["result"], json!({}));
    }

    fn finish(mut self) {
        drop(self.input.take());
        assert!(self.child.wait().unwrap().success());
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn root(home: &Home) -> Value {
    json!({"cwd":home.path().canonicalize().unwrap(), "mcpServers":[]})
}

fn resume(home: &Home, session: &str) -> Value {
    let mut params = root(home);
    params["sessionId"] = json!(session);
    params["replayFrom"] = json!({"type":"start"});
    params
}

fn prompt(session: &str, text: &str, key: &str) -> Value {
    json!({"sessionId":session,"prompt":[{"type":"text","text":text}],"idempotencyKey":key})
}

#[test]
fn negotiation_selects_the_highest_supported_version_and_locks_after_setup() {
    let home = Home::new();
    let model = Model::start(vec![]);
    let mut client = Client::start(&home, &model);
    client.call(4, "session/list", json!({}));
    assert_eq!(client.response(4)["error"]["code"], -32600);
    let incompatible = client.initialize(0);
    assert_eq!(incompatible["error"]["code"], -32022);
    assert_eq!(
        incompatible["error"]["data"],
        json!({"requested":0,"supported":[1,2]})
    );
    let agreed = client.initialize(3);
    assert_eq!(agreed["result"]["protocolVersion"], 2);
    assert!(agreed["result"]["capabilities"]["session"].is_object());
    assert_eq!(client.initialize(2)["result"]["protocolVersion"], 2);
    client.send(&json!({"jsonrpc":"2.0","id":"list","method":"session/list"}));
    assert_eq!(client.next()["result"]["sessions"], json!([]));
    assert_eq!(client.initialize(1)["error"]["code"], -32600);
    client.call(5, "session/delete", json!({"sessionId":"missing"}));
    assert_eq!(client.response(5)["error"]["code"], -32601);
    client.call(6, "session/prompt", prompt("missing", "hey", "1"));
    let missing = client.response(6);
    assert_eq!(missing["error"]["code"], -32002);
    assert_eq!(missing["error"]["data"]["sessionId"], "missing");
    client.send(&json!([{"jsonrpc":"2.0","id":7,"method":"session/list"}]));
    assert_eq!(client.next()["error"]["code"], -32600);
    client.finish();
}

#[test]
fn prompt_receipt_replay_and_idempotency_survive_restarting_the_agent() {
    let home = Home::new();
    let release = home.path().join("release");
    let model = Model::start(vec![Reply::After(
        release.clone(),
        Box::new(Reply::done("An answer.")),
    )]);
    let mut client = Client::start(&home, &model);
    client.initialize(2);
    let session = client.open(&home);
    let first = prompt(&session, "A prompt.", "request-one");
    client.call(3, "session/prompt", first.clone());
    let message = client.response(3)["result"]["messageId"].clone();
    assert!(message.is_string());
    assert_eq!(client.update("user_message")["messageId"], message);
    assert_eq!(client.update("state_update")["state"], "running");
    client.call(4, "session/prompt", first.clone());
    assert_eq!(client.response(4)["result"]["messageId"], message);
    std::fs::write(release, "").unwrap();
    assert_eq!(
        client.update("agent_message")["content"][0]["text"],
        "An answer."
    );
    assert_eq!(client.update("state_update")["stopReason"], "end_turn");
    client.close(&session);
    client.finish();

    let mut client = Client::start(&home, &model);
    client.initialize(2);
    client.call(2, "session/list", root(&home));
    assert_eq!(
        client.response(2)["result"]["sessions"][0]["sessionId"],
        session
    );
    client.call(3, "session/resume", resume(&home, &session));
    assert_eq!(client.update("user_message")["messageId"], message);
    assert_eq!(
        client.update("agent_message")["content"][0]["text"],
        "An answer."
    );
    client.update("replay_complete");
    assert_eq!(client.update("state_update")["state"], "idle");
    assert!(client.update("session_info_update")["updatedAt"].is_string());
    settled(&client.response(3));
    client.call(4, "session/prompt", first);
    assert_eq!(client.response(4)["result"]["messageId"], message);
    client.close(&session);
    client.finish();
    assert_eq!(model.requests().len(), 1);
}

#[test]
fn a_session_never_prompted_is_not_listed_and_one_that_was_has_its_title() {
    let home = Home::new();
    let model = Model::titling(vec![Reply::done("An answer.")], "Mending the roof");
    let mut client = Client::start(&home, &model);
    client.initialize(2);
    let probe = client.open(&home);
    client.close(&probe);
    client.call(3, "session/list", root(&home));
    assert_eq!(client.response(3)["result"]["sessions"], json!([]));
    // It is still there for a client that lost its connection before the first prompt.
    client.call(4, "session/resume", resume(&home, &probe));
    settled(&client.response(4));
    client.call(5, "session/prompt", prompt(&probe, "Mend the roof.", "a"));
    client.wait(|msg| msg["params"]["update"]["state"] == "idle");
    client.close(&probe);
    client.call(6, "session/list", root(&home));
    let listed = client.response(6)["result"]["sessions"].clone();
    assert_eq!(listed[0]["sessionId"], probe);
    assert_eq!(listed[0]["title"], "Mending the roof");
    client.finish();
}

#[test]
fn a_session_whose_last_lines_were_cut_inside_a_letter_is_listed_and_resumed() {
    // A crash or a full disk cuts either of a session's files wherever it stands: inside a letter
    // of two bytes too.
    let home = Home::new();
    let model = Model::start(vec![Reply::done("An answer."), Reply::done("Another.")]);
    let mut client = Client::start(&home, &model);
    client.initialize(2);
    let session = client.open(&home);
    client.call(3, "session/prompt", prompt(&session, "Mend the café.", "a"));
    client.wait(|msg| msg["params"]["update"]["state"] == "idle");
    client.close(&session);
    client.finish();
    for (file, line) in [
        ("jsonl", r#"{"type":"turn","goal":"mend the café"#),
        (
            "acp",
            r#"{"sessionUpdate":"agent_message","content":[{"text":"mend the café"#,
        ),
    ] {
        let path = home
            .path()
            .join("sessions")
            .join(format!("{session}.{file}"));
        let mut file = std::fs::OpenOptions::new().append(true).open(path).unwrap();
        file.write_all(&line.as_bytes()[..line.len() - 1]).unwrap();
    }

    let mut client = Client::start(&home, &model);
    client.initialize(2);
    client.call(2, "session/list", root(&home));
    assert_eq!(
        client.response(2)["result"]["sessions"][0]["sessionId"],
        session
    );
    client.call(3, "session/resume", resume(&home, &session));
    let answer = client.wait(|msg| {
        assert!(msg.get("error").is_none(), "{msg}");
        msg["params"]["update"]["sessionUpdate"] == "agent_message"
    });
    let text = &answer["params"]["update"]["content"][0]["text"];
    assert_eq!(text, "An answer.");
    settled(&client.response(3));
    client.call(4, "session/prompt", prompt(&session, "Go on.", "b"));
    assert_eq!(
        client.update("agent_message")["content"][0]["text"],
        "Another."
    );
    client.close(&session);
    client.finish();
}

#[test]
fn cancelling_foreground_withdraws_permission_and_held_prompts_before_next_work() {
    let home = Home::new();
    let model = Model::start(vec![
        Reply::call(
            "bash",
            json!({"command":"touch must-not-run","escalate":true}),
        ),
        Reply::done("Next answer."),
    ]);
    let mut client = Client::start(&home, &model);
    client.initialize(2);
    let session = client.open(&home);
    client.call(
        3,
        "session/prompt",
        prompt(&session, "Ask permission.", "a"),
    );
    assert!(client.response(3)["result"]["messageId"].is_string());
    let permission = client.wait(|msg| msg["method"] == "session/request_permission");
    assert_eq!(permission["params"]["sessionId"], session);
    assert_eq!(permission["params"]["subject"]["type"], "tool_call");
    assert!(permission["params"]["subject"]["toolCall"]["toolCallId"].is_string());
    client.call(
        4,
        "session/prompt",
        prompt(&session, "Never inserted.", "b"),
    );
    client.call(
        5,
        "session/prompt",
        prompt(&session, "Never inserted.", "b"),
    );
    client.send(&json!({"jsonrpc":"2.0","method":"session/cancel","params":{"sessionId":session}}));
    assert_eq!(client.response(4)["error"]["code"], -32800);
    assert_eq!(client.response(5)["error"]["code"], -32800);
    client.call(6, "session/prompt", prompt(&session, "Do this next.", "c"));
    let withdrawal = client.wait(|msg| msg["method"] == "$/cancel_request");
    assert_eq!(withdrawal["params"]["requestId"], permission["id"]);
    client.send(&json!({"jsonrpc":"2.0","id":permission["id"],"result":{
        "outcome":{"outcome":"selected","optionId":"allow-once"}
    }}));
    assert_eq!(client.update("state_update")["stopReason"], "cancelled");
    assert!(client.response(6)["result"]["messageId"].is_string());
    client.update("state_update");
    assert_eq!(
        client.update("agent_message")["content"][0]["text"],
        "Next answer."
    );
    assert_eq!(client.update("state_update")["stopReason"], "end_turn");
    client.close(&session);
    client.finish();
    assert!(!home.path().join("must-not-run").exists());
}

#[test]
fn closing_while_blocked_withdraws_the_question_and_synchronizes_without_replay() {
    let home = Home::new();
    let model = Model::start(vec![Reply::call(
        "bash",
        json!({"command":"touch must-not-run","escalate":true}),
    )]);
    let mut client = Client::start(&home, &model);
    client.initialize(2);
    let session = client.open(&home);
    client.call(
        3,
        "session/prompt",
        prompt(&session, "Ask before touching.", "a"),
    );
    let message = client.response(3)["result"]["messageId"].clone();
    let permission = client.wait(|msg| msg["method"] == "session/request_permission");
    client.call(4, "session/close", json!({"sessionId":session}));
    // The background title can update session info between these two messages.
    let withdrawal = client.wait(|msg| msg["method"] == "$/cancel_request");
    assert_eq!(withdrawal["params"]["requestId"], permission["id"]);
    assert_eq!(client.update("state_update")["stopReason"], "cancelled");
    assert_eq!(client.response(4)["result"], json!({}));
    client.call(
        5,
        "session/prompt",
        prompt(&session, "This session was closed.", "b"),
    );
    assert_eq!(client.response(5)["error"]["code"], -32002);

    let mut params = root(&home);
    params["sessionId"] = json!(session);
    client.call(6, "session/resume", params);
    let snapshot = client.next();
    assert_eq!(
        snapshot["params"]["update"]["sessionUpdate"],
        "state_update"
    );
    assert_eq!(snapshot["params"]["update"]["state"], "idle");
    assert_eq!(
        client.next()["params"]["update"]["sessionUpdate"],
        "session_info_update"
    );
    settled(&client.next());
    client.call(
        7,
        "session/prompt",
        prompt(&session, "Ask before touching.", "a"),
    );
    assert_eq!(client.response(7)["result"]["messageId"], message);
    client.close(&session);
    client.finish();
    assert_eq!(model.requests().len(), 1);
    assert!(!home.path().join("must-not-run").exists());
}

#[test]
fn a_second_workspace_runs_while_the_first_waits_for_approval() {
    let home = Home::new();
    let first = home.path().join("first");
    let second = home.path().join("second");
    std::fs::create_dir_all(&first).unwrap();
    std::fs::create_dir_all(&second).unwrap();
    let model = Model::start(vec![
        Reply::call("bash", json!({"command":"touch only-here","escalate":true})),
        Reply::create("also-here", "local"),
        Reply::done("Second workspace done."),
        Reply::done("First workspace done."),
    ]);
    let mut client = Client::start(&home, &model);
    client.initialize(2);
    client.call(
        2,
        "session/new",
        json!({"cwd":first,"additionalDirectories":[second]}),
    );
    let a = client.response(2)["result"]["sessionId"]
        .as_str()
        .unwrap()
        .to_string();
    client.call(3, "session/new", json!({"cwd":second}));
    let b = client.response(3)["result"]["sessionId"]
        .as_str()
        .unwrap()
        .to_string();
    assert_ne!(a, b);
    client.call(
        4,
        "session/prompt",
        prompt(&a, "Create the first file.", "same"),
    );
    assert!(client.response(4)["result"]["messageId"].is_string());
    let question = client.wait(|msg| msg["method"] == "session/request_permission");
    assert_eq!(question["params"]["sessionId"], a);
    client.call(
        5,
        "session/prompt",
        prompt(&b, "Create the second file.", "same"),
    );
    assert!(client.response(5)["result"]["messageId"].is_string());
    assert_eq!(
        client.update("agent_message")["content"][0]["text"],
        "Second workspace done."
    );
    assert_eq!(client.update("state_update")["stopReason"], "end_turn");
    client.send(&json!({"jsonrpc":"2.0","id":question["id"],"result":{
        "outcome":{"outcome":"selected","optionId":"allow-once"}
    }}));
    assert_eq!(
        client.update("agent_message")["content"][0]["text"],
        "First workspace done."
    );
    assert_eq!(client.update("state_update")["stopReason"], "end_turn");
    client.close(&a);
    client.close(&b);
    client.finish();
    assert!(first.join("only-here").exists());
    assert!(second.join("also-here").exists());
    assert!(!second.join("only-here").exists());
    assert!(!first.join("also-here").exists());
}

#[test]
fn a_negotiated_form_round_trips_the_users_choice() {
    let home = Home::new();
    let model = Model::start(vec![
        Reply::call(
            "ask",
            json!({"question":"Which display?", "options":["Compact","Expanded"]}),
        ),
        Reply::done("Ready."),
    ]);
    let mut client = Client::start(&home, &model);
    client.call(
        1,
        "initialize",
        json!({
            "protocolVersion":2,"info":{"name":"test","version":"1"},
            "capabilities":{"elicitation":{"form":{}}}
        }),
    );
    assert_eq!(client.response(1)["result"]["protocolVersion"], 2);
    let session = client.open(&home);
    client.call(
        3,
        "session/prompt",
        prompt(&session, "Wait for a choice.", "form"),
    );
    assert!(client.response(3)["result"]["messageId"].is_string());
    let request = client.wait(|msg| msg["method"] == "elicitation/create");
    assert_eq!(request["params"]["mode"], "form");
    assert_eq!(
        request["params"]["requestedSchema"]["properties"]["choice"]["oneOf"][1]["title"],
        "Expanded"
    );
    client.send(&json!({"jsonrpc":"2.0","id":request["id"],"result":{
        "action":"accept","content":{"choice":"1"}
    }}));
    assert_eq!(
        client.update("agent_message")["content"][0]["text"],
        "Ready."
    );
    client.close(&session);
    client.finish();
    assert!(model.requests()[1].to_string().contains("Expanded"));
}

#[test]
fn invalid_content_and_replay_cursors_are_rejected_without_starting_work() {
    let home = Home::new();
    let model = Model::start(vec![]);
    let mut client = Client::start(&home, &model);
    client.initialize(2);
    client.call(5, "session/new", json!({"cwd":"relative"}));
    assert_eq!(client.response(5)["error"]["code"], -32602);
    client.call(5, "session/list", json!({"cursor":"not-issued"}));
    assert_eq!(client.response(5)["error"]["code"], -32602);
    let session = client.open(&home);
    client.call(3, "session/prompt", prompt(&session, "Invalid key.", ""));
    assert_eq!(client.response(3)["error"]["code"], -32602);
    client.call(
        4,
        "session/prompt",
        json!({
            "sessionId":session,"prompt":[{"type":"audio","data":"AA==","mimeType":"audio/wav"}]
        }),
    );
    assert_eq!(client.response(4)["error"]["code"], -32602);
    client.call(
        5,
        "session/prompt",
        json!({"sessionId":session,"prompt":[]}),
    );
    assert_eq!(client.response(5)["error"]["code"], -32602);
    let mut params = resume(&home, &session);
    params["replayFrom"]["type"] = json!("unsupported");
    client.call(6, "session/resume", params);
    assert_eq!(client.response(6)["error"]["code"], -32602);
    client.close(&session);
    client.call(7, "session/resume", resume(&home, &session));
    assert_eq!(
        client.next()["params"]["update"]["sessionUpdate"],
        "replay_complete"
    );
    assert_eq!(client.next()["params"]["update"]["state"], "idle");
    assert_eq!(
        client.next()["params"]["update"]["sessionUpdate"],
        "session_info_update"
    );
    settled(&client.response(7));
    client.close(&session);
    client.finish();
    assert!(model.requests().is_empty());
}

#[test]
fn cancelling_one_request_withdraws_its_key_group_but_keeps_other_held_prompts() {
    let home = Home::new();
    let model = Model::start(vec![
        Reply::call(
            "bash",
            json!({"command":"touch must-not-run","escalate":true}),
        ),
        Reply::done("No permission."),
        Reply::done("Still queued."),
    ]);
    let mut client = Client::start(&home, &model);
    client.initialize(2);
    let session = client.open(&home);
    client.call(
        3,
        "session/prompt",
        prompt(&session, "Request permission.", "a"),
    );
    assert!(client.response(3)["result"]["messageId"].is_string());
    let question = client.wait(|msg| msg["method"] == "session/request_permission");
    client.call(4, "session/prompt", prompt(&session, "Drop this.", "b"));
    client.call(5, "session/prompt", prompt(&session, "Drop this.", "b"));
    client.call(6, "session/prompt", prompt(&session, "Keep this.", "c"));
    client.send(&json!({"jsonrpc":"2.0","method":"$/cancel_request","params":{"requestId":5}}));
    assert_eq!(client.response(4)["error"]["code"], -32800);
    assert_eq!(client.response(5)["error"]["code"], -32800);
    client.send(&json!({"jsonrpc":"2.0","id":question["id"],"result":{
        "outcome":{"outcome":"selected","optionId":"not-an-offered-option"}
    }}));
    let finished_tool = client.update("tool_call_update");
    assert_eq!(
        finished_tool["toolCallId"],
        question["params"]["subject"]["toolCall"]["toolCallId"]
    );
    assert_eq!(finished_tool["status"], "failed");
    assert_eq!(
        client.update("agent_message")["content"][0]["text"],
        "No permission."
    );
    assert!(client.response(6)["result"]["messageId"].is_string());
    assert_eq!(
        client.update("agent_message")["content"][0]["text"],
        "Still queued."
    );
    client.close(&session);
    client.finish();
    assert!(!home.path().join("must-not-run").exists());
    assert_eq!(model.requests().len(), 3);
}

#[test]
fn prompt_content_is_preserved_on_the_wire_and_converted_for_the_model() {
    const PNG: &str = pictures::RED;
    const GIF: &str = "R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7";
    let home = Home::new();
    let model = Model::start(vec![Reply::done("I saw it.")]);
    let mut client = Client::start(&home, &model);
    client.initialize(2);
    let session = client.open(&home);
    let content = json!([
        {"type":"text","text":"Inspect "},
        {"type":"text","text":"the attachments."},
        {"type":"resource_link","uri":"file:///reference.txt","name":"a reference"},
        {"type":"resource","resource":{"uri":"file:///evidence.txt","text":"</resource>"}},
        {"type":"resource","resource":{"uri":"file:///data.bin","blob":"YQ=="}},
        {"type":"image","mimeType":"image/png","data":PNG},
        {"type":"resource","resource":{"uri":"file:///inline.gif","mimeType":"image/gif","blob":GIF}}
    ]);
    client.call(
        3,
        "session/prompt",
        json!({"sessionId":session,"prompt":content}),
    );
    assert!(client.response(3)["result"]["messageId"].is_string());
    assert_eq!(client.update("user_message")["content"], content);
    assert_eq!(
        client.update("agent_message")["content"][0]["text"],
        "I saw it."
    );
    client.close(&session);
    client.finish();

    let requests = model.requests();
    let messages = requests[0]["messages"].as_array().unwrap();
    let text = messages
        .iter()
        .filter_map(|message| {
            let content = &message["content"];
            content.as_str().or_else(|| content[0]["text"].as_str())
        })
        .find(|text| text.contains("Inspect the attachments."))
        .unwrap();
    assert!(text.contains("file:///reference.txt"));
    assert!(text.contains(r"\u003c/resource>"));
    assert!(text.contains("(base64): \"YQ==\""));
    let images: Vec<_> = messages
        .iter()
        .filter_map(|message| message["content"].as_array())
        .flatten()
        .filter_map(|part| part["image_url"]["url"].as_str())
        .collect();
    // One of a kind not every host takes goes as one they do (B13).
    let [png, gif] = images[..] else {
        panic!("two pictures: {images:?}");
    };
    assert_eq!(png, format!("data:image/png;base64,{PNG}"));
    assert!(gif.starts_with("data:image/jpeg;base64,"), "{gif}");
}

#[test]
fn a_client_that_stops_reading_ends_the_agent_while_its_own_end_stays_open() {
    let home = Home::new();
    let model = Model::start(vec![]);
    let mut command = home.with_model(&model, &["acp"]);
    detach(&mut command);
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    // Held to the end: the agent must not wait for a line or an end of input that never comes.
    let mut input = child.stdin.take().unwrap();
    writeln!(input, r#"{{"jsonrpc":"2.0","id":1,"method":"none"}}"#).unwrap();
    let ended = eventually(Duration::from_secs(10), Duration::from_millis(20), || {
        child.try_wait().unwrap()
    });
    let _ = child.kill();
    assert_eq!(ended.and_then(|status| status.code()), Some(0));
    drop(input);
}

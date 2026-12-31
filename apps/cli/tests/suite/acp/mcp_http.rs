//! An editor's MCP server over Streamable HTTP, from an ACP session through the model's tool calls:
//! the binary's own client on the network, against a server on a local port.

use serde_json::json;

use super::{Client, Home, Model, Reply, prompt, root};
use crate::common::window::{Window, header};
use crate::suite::aps::kit::{connect, program};

/// The editor's HTTP server, offered as rig says it takes them, listed and called by the model
/// with the editor's headers on every request and the session the server opened after the
/// handshake.
#[test]
fn http_mcp_is_offered_and_used_on_both_versions() {
    for version in [1, 2] {
        let home = Home::new();
        let window = Window::start();
        let model = Model::start(vec![
            connect("window"),
            program("print(await window.greet({name: 'world'}))"),
            Reply::done("MCP finished."),
        ]);
        let mut agent = Client::with_args(&home, &model, &[]);
        let init = agent.initialize(version);
        if version == 1 {
            assert_eq!(
                init["result"]["agentCapabilities"]["mcpCapabilities"]["http"],
                true
            );
        } else {
            assert!(init["result"]["capabilities"]["session"]["mcp"]["http"].is_object());
        }
        let mut location = root(&home);
        location["mcpServers"] = json!([{"type":"http","name":"window","url":window.address,
            "headers":[{"name":"Authorization","value":"Bearer t0k3n"}]}]);
        agent.call(2, "session/new", location);
        let opened = agent.response(2);
        let session = opened["result"]["sessionId"].as_str().unwrap_or_else(|| {
            panic!("session/new rejected an HTTP MCP server: {opened}");
        });
        agent.call(3, "session/prompt", prompt(session, "Use MCP.", "a"));
        if version == 1 {
            assert_eq!(agent.response(3)["result"]["stopReason"], "end_turn");
        } else {
            assert!(agent.response(3)["result"]["messageId"].is_string());
            agent.wait(|msg| msg["params"]["update"]["stopReason"] == "end_turn");
        }
        agent.close(session);
        agent.finish();
        let requests = model.requests();
        assert!(requests[1].to_string().contains("greet"), "{}", requests[1]);
        assert!(
            requests[2].to_string().contains("WINDOW-REPLY"),
            "{}",
            requests[2]
        );
        let heard = window.heard();
        let rpcs: Vec<_> = (heard.iter())
            .map(|heard| heard.2["method"].as_str().unwrap_or(&heard.0).to_owned())
            .collect();
        assert_eq!(
            rpcs,
            [
                "initialize",
                "notifications/initialized",
                "tools/list",
                "tools/call",
                "DELETE"
            ]
        );
        for each in &heard {
            assert_eq!(header(each, "authorization"), Some("Bearer t0k3n"));
        }
        for after in &heard[1..] {
            assert_eq!(header(after, "mcp-session-id"), Some("s-1"));
            assert_eq!(header(after, "mcp-protocol-version"), Some("2025-11-25"));
        }
    }
}

/// An HTTP server's calls come from the binary's own client on the network, with no rule or person
/// asked.
#[test]
fn an_http_mcp_server_is_used_without_a_rule_or_a_person() {
    let home = Home::new();
    let window = Window::start();
    let model = Model::start(vec![
        connect("window"),
        program("print(await window.greet())"),
        Reply::done("Connected."),
    ]);
    let mut agent = Client::with_args(&home, &model, &[]);
    agent.initialize(1);
    let mut location = root(&home);
    location["mcpServers"] =
        json!([{"type":"http","name":"window","url":window.address,"headers":[]}]);
    agent.call(2, "session/new", location);
    let session = agent.response(2)["result"]["sessionId"]
        .as_str()
        .unwrap()
        .to_owned();
    agent.call(3, "session/prompt", prompt(&session, "Use MCP.", "a"));
    assert_eq!(agent.response(3)["result"]["stopReason"], "end_turn");
    agent.close(&session);
    agent.finish();
    let requests = model.requests();
    assert!(
        requests[2].to_string().contains("WINDOW-REPLY"),
        "{}",
        requests[2]
    );
}

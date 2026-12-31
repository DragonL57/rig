//! The real stdio peer, from an ACP session through the model's tool calls.

use std::time::{Duration, Instant};

use serde_json::json;

use super::{Client, Home, Model, Reply, prompt, root};
use crate::common::eventually;
use crate::suite::aps::kit::program;

const SERVER: &str = r#"
while IFS= read -r line; do
    case "$line" in
        *'"method":"initialize"'*)
            printf '%s\n' '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-11-25","capabilities":{"tools":{}},"serverInfo":{"name":"test","version":"1"}}}' ;;
        *'"method":"tools/list"'*)
            printf '%s\n' '{"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"greet","inputSchema":{"type":"object"}}]}}' ;;
        *'"method":"tools/call"'*)
            if [ "$GREETING" = "from-wire" ] && [ -z "$OPENROUTER_API_KEY" ] && [ "$1" = 'literal $HOME; "quotes"' ]; then
                printf '%s\n' '{"jsonrpc":"2.0","id":3,"result":{"content":[{"type":"text","text":"MCP-REPLY"}]}}'
            else
                printf '%s\n' '{"jsonrpc":"2.0","id":3,"error":{"code":-32603,"message":"wrong environment"}}'
            fi ;;
    esac
done
"#;

#[test]
fn stdio_mcp_is_available_on_both_versions_without_inheriting_model_keys() {
    for version in [1, 2] {
        let home = Home::new();
        std::fs::write(home.path().join("server.sh"), SERVER).unwrap();
        let model = Model::start(vec![
            program("print(await peer.greet({name: 'world'}))"),
            Reply::done("MCP finished."),
        ]);
        let mut agent = Client::with_args(&home, &model, &[]);
        let init = agent.initialize(version);
        if version == 2 {
            assert!(init["result"]["capabilities"]["session"]["mcp"]["stdio"].is_object());
        }
        let mut location = root(&home);
        let mut server = json!({"name":"peer","command":"/bin/sh","args":["server.sh","literal $HOME; \"quotes\""],
            "env":[{"name":"GREETING","value":"from-wire"}]});
        if version == 2 {
            server["type"] = json!("stdio");
        }
        location["mcpServers"] = json!([server]);
        agent.call(2, "session/new", location);
        let opened = agent.response(2);
        let session = opened["result"]["sessionId"].as_str().unwrap_or_else(|| {
            panic!("session/new rejected stdio MCP: {opened}");
        });
        agent.call(3, "session/prompt", prompt(session, "Use MCP.", "a"));
        // The editor names the call as the terminal does.
        let named = |msg: &serde_json::Value| {
            msg["params"]["update"]["title"] == "Running print(await peer.greet({name: 'world'}))"
        };
        if version == 1 {
            agent.wait(named);
            assert_eq!(agent.response(3)["result"]["stopReason"], "end_turn");
        } else {
            assert!(agent.response(3)["result"]["messageId"].is_string());
            agent.wait(named);
            agent.wait(|msg| msg["params"]["update"]["stopReason"] == "end_turn");
        }
        agent.close(session);
        agent.finish();
        // Started before the model is asked, so it knows the server's tools from its first turn.
        let requests = model.requests();
        let tools = requests[0]["tools"].to_string();
        assert!(
            tools.contains("peer.greet(Record<string, unknown>)"),
            "{tools}"
        );
        assert!(requests[1].to_string().contains("MCP-REPLY"));
    }
}

#[test]
fn loading_without_mcp_removes_the_previous_server() {
    let home = Home::new();
    std::fs::write(home.path().join("server.sh"), SERVER).unwrap();
    let model = Model::start(vec![
        program("print(await peer.greet())"),
        Reply::done("Done."),
        Reply::done("Unset."),
    ]);
    let mut agent = Client::with_args(&home, &model, &[]);
    agent.initialize(1);
    let mut location = root(&home);
    location["mcpServers"] = json!([{"name":"peer","command":"/bin/sh",
        "args":["server.sh","literal $HOME; \"quotes\""],
        "env":[{"name":"GREETING","value":"from-wire"}]}]);
    agent.call(2, "session/new", location);
    let opened = agent.response(2);
    let id = opened["result"]["sessionId"].as_str().unwrap();
    agent.call(3, "session/prompt", prompt(id, "Use the server.", "a"));
    assert_eq!(agent.response(3)["result"]["stopReason"], "end_turn");
    let mut resume = root(&home);
    resume["sessionId"] = json!(id);
    agent.call(4, "session/resume", resume);
    super::settled(&agent.response(4));
    agent.call(
        5,
        "session/prompt",
        prompt(id, "There should be no servers.", "b"),
    );
    assert_eq!(agent.response(5)["result"]["stopReason"], "end_turn");
    agent.finish();
    let requests = model.requests();
    let tools = requests[0]["tools"].to_string();
    assert!(
        tools.contains("peer.greet(Record<string, unknown>)"),
        "{tools}"
    );
    assert!(requests[1].to_string().contains("MCP-REPLY"));
    // With no servers left, the tool is offered no more.
    let tools = requests[2]["tools"].to_string();
    assert!(!tools.contains(r#""name":"mcp""#), "{tools}");
}

#[test]
fn a_stop_ends_a_program_with_all_it_runs() {
    // One waits for its commands. The other computes and reads no answer, with more of them than
    // there is room for on the way to it.
    let waits =
        "await Promise.all([1, 2].map((n) => sh(`touch ran-${n} && sleep 600`, null, true)))";
    let computes = "const all = []; for (let n = 1; n < 60; n++) \
                        all.push(sh(`touch ran-${n}; head -c 200000 /dev/zero | tr '\\\\0' a`, null, true));\n\
                    await all[0]; while (true) {}";
    for (endless, started) in [(waits, 2), (computes, 20)] {
        let home = Home::new();
        std::fs::write(home.path().join("server.sh"), SERVER).unwrap();
        let model = Model::start(vec![program(endless)]);
        let mut agent = Client::with_args(&home, &model, &[]);
        agent.initialize(1);
        let mut location = root(&home);
        location["mcpServers"] = json!([{"name":"peer","command":"/bin/sh","args":["server.sh"]}]);
        agent.call(2, "session/new", location);
        let session = agent.response(2)["result"]["sessionId"]
            .as_str()
            .unwrap()
            .to_owned();
        agent.call(3, "session/prompt", prompt(&session, "Wait.", "a"));
        let ran = || home.path().join(format!("ran-{started}")).exists();
        let (long, soon) = (Duration::from_secs(60), Duration::from_millis(10));
        let ran = eventually(long, soon, || ran().then_some(()));
        assert!(ran.is_some(), "its commands never ran: {endless}");
        let stopped = Instant::now();
        let cancel = json!({"jsonrpc":"2.0","method":"session/cancel",
            "params":{"sessionId":session}});
        agent.send(&cancel);
        let ended = agent.response(3);
        assert_eq!(ended["result"], json!({"stopReason":"cancelled"}));
        // Sooner than the engine would have given the endless one up by itself.
        assert!(stopped.elapsed() < Duration::from_secs(5), "{endless}");
        agent.finish();
    }
}

#[test]
fn invalid_mcp_transports_duplicates_and_environment_are_rejected_without_echoing_values() {
    let home = Home::new();
    let model = Model::start(vec![]);
    let mut agent = Client::start(&home, &model);
    agent.initialize(2);
    let peer = json!({"type":"stdio","name":"same","command":"/bin/sh","args":[],"env":[]});
    let invalid = [
        json!([{"type":"sse","name":"peer","url":"http://127.0.0.1","headers":[]}]),
        // v2 takes an HTTP server without headers, never one without its address.
        json!([{"type":"http","name":"peer"}]),
        json!([peer.clone(), peer]),
        json!([{"name":"peer","command":"/bin/sh"}]),
        json!([{"type":"stdio","name":"peer","command":"/bin/sh","env":[
            {"name":"X","value":"test-env-sentinel"},
            {"name":"X","value":"test-env-sentinel"}
        ]}]),
    ];
    for (at, servers) in invalid.into_iter().enumerate() {
        let mut location = root(&home);
        location["mcpServers"] = servers;
        let id = at as u64 + 2;
        agent.call(id, "session/new", location);
        let reply = agent.response(id);
        assert_eq!(reply["error"]["code"], -32602);
        assert!(!reply.to_string().contains("test-env-sentinel"));
    }
    agent.finish();
}

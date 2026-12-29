//! The stable v1 client contract, including the order of updates and prompt responses.

use serde_json::{Value, json};

use super::{Client, Home, Model, Reply, prompt, resume, root};

/// The next message that is not a title or the commands' list, which come when they will.
fn next_signal(agent: &Client) -> Value {
    agent.wait(|msg| {
        let kind = &msg["params"]["update"]["sessionUpdate"];
        kind != "session_info_update" && kind != "available_commands_update"
    })
}

#[test]
fn v1_negotiates_without_client_info_and_loads_the_same_history_v2_wrote() {
    let home = Home::new();
    let model = Model::start(vec![Reply::done("From v2."), Reply::done("From v1.")]);
    let mut agent = Client::start(&home, &model);
    agent.initialize(2);
    let session = agent.open(&home);
    agent.call(
        3,
        "session/prompt",
        prompt(&session, "First turn.", "first"),
    );
    assert!(agent.response(3)["result"]["messageId"].is_string());
    agent.update("agent_message");
    agent.close(&session);
    agent.finish();

    let mut agent = Client::start(&home, &model);
    agent.call(1, "initialize", json!({"protocolVersion":1}));
    let init = agent.response(1)["result"].clone();
    assert_eq!(init["protocolVersion"], 1);
    assert_eq!(init["agentInfo"]["name"], "rig");
    assert_eq!(init["agentCapabilities"]["loadSession"], true);
    assert!(init["agentCapabilities"]["sessionCapabilities"]["list"].is_object());
    assert!(init.get("capabilities").is_none());
    agent.call(2, "session/list", root(&home));
    assert_eq!(
        agent.response(2)["result"]["sessions"][0]["sessionId"],
        session
    );
    let mut location = root(&home);
    location["sessionId"] = json!(session);
    agent.call(3, "session/load", location.clone());
    let user = agent.next();
    assert_eq!(
        user["params"]["update"]["sessionUpdate"],
        "user_message_chunk"
    );
    assert_eq!(user["params"]["update"]["content"]["text"], "First turn.");
    let answer = next_signal(&agent);
    assert_eq!(
        answer["params"]["update"]["sessionUpdate"],
        "agent_message_chunk"
    );
    assert_eq!(answer["params"]["update"]["content"]["text"], "From v2.");
    super::settled(&agent.next());
    agent.close(&session);
    agent.call(4, "session/resume", location);
    super::settled(&agent.next());
    agent.call(
        5,
        "session/prompt",
        prompt(&session, "Second turn.", "first"),
    );
    let answer = next_signal(&agent);
    assert_eq!(
        answer["params"]["update"]["sessionUpdate"],
        "agent_message_chunk"
    );
    assert_eq!(answer["params"]["update"]["content"]["text"], "From v1.");
    assert_eq!(
        agent.response(5)["result"],
        json!({"stopReason":"end_turn"})
    );
    agent.close(&session);
    agent.finish();

    let mut agent = Client::start(&home, &model);
    agent.initialize(2);
    agent.call(6, "session/resume", resume(&home, &session));
    agent.update("agent_message");
    assert_eq!(
        agent.update("agent_message")["content"][0]["text"],
        "From v1."
    );
    agent.update("replay_complete");
    super::settled(&agent.response(6));
    agent.call(7, "session/load", root(&home));
    assert_eq!(agent.response(7)["error"]["code"], -32601);
    agent.finish();
    assert_eq!(model.requests().len(), 2);
}

#[test]
fn v1_permission_does_not_complete_the_prompt_and_approval_runs_the_tool() {
    let home = Home::new();
    let model = Model::start(vec![
        Reply::call("bash", json!({"command":"touch permitted","escalate":true})),
        Reply::done("Done."),
    ]);
    let mut agent = Client::start(&home, &model);
    agent.initialize(1);
    let session = agent.open(&home);
    agent.call(
        3,
        "session/prompt",
        prompt(&session, "Run with permission.", "unused"),
    );
    let tool = next_signal(&agent);
    assert_eq!(tool["params"]["update"]["sessionUpdate"], "tool_call");
    let id = &tool["params"]["update"]["toolCallId"];
    let permission = next_signal(&agent);
    assert_eq!(permission["method"], "session/request_permission");
    assert_eq!(permission["params"]["toolCall"]["toolCallId"], *id);
    assert!(
        permission["params"]["toolCall"]["title"]
            .as_str()
            .unwrap()
            .contains("touch permitted")
    );
    assert!(permission["params"].get("subject").is_none());
    assert!(!home.path().join("permitted").exists());
    agent.send(&json!({"jsonrpc":"2.0","id":permission["id"],"result":{
        "outcome":{"outcome":"selected","optionId":"allow-once"}
    }}));
    let done = agent.update("tool_call_update");
    assert_eq!(done["toolCallId"], *id);
    assert_eq!(done["status"], "completed");
    assert_eq!(
        agent.update("agent_message_chunk")["content"]["text"],
        "Done."
    );
    assert_eq!(
        agent.response(3)["result"],
        json!({"stopReason":"end_turn"})
    );
    agent.finish();
    assert!(home.path().join("permitted").exists());
}

#[test]
fn v1_cancellation_finishes_the_prompt_and_ignores_a_late_approval() {
    let home = Home::new();
    let model = Model::start(vec![
        Reply::call(
            "bash",
            json!({"command":"touch must-not-run","escalate":true}),
        ),
        Reply::done("Ready again."),
    ]);
    let mut agent = Client::start(&home, &model);
    agent.initialize(1);
    let session = agent.open(&home);
    agent.call(
        3,
        "session/prompt",
        prompt(&session, "Request approval.", "unused"),
    );
    let permission = agent.wait(|msg| msg["method"] == "session/request_permission");
    agent.call(
        4,
        "session/prompt",
        prompt(&session, "Drop this.", "unused"),
    );
    agent.send(&json!({"jsonrpc":"2.0","method":"session/cancel","params":{"sessionId":session}}));
    assert_eq!(
        agent.response(4)["result"],
        json!({"stopReason":"cancelled"})
    );
    agent.send(&json!({"jsonrpc":"2.0","id":permission["id"],"result":{
        "outcome":{"outcome":"selected","optionId":"allow-once"}
    }}));
    assert_eq!(agent.update("tool_call_update")["status"], "failed");
    assert_eq!(
        agent.response(3)["result"],
        json!({"stopReason":"cancelled"})
    );
    agent.call(
        5,
        "session/prompt",
        prompt(&session, "Next turn.", "unused"),
    );
    assert_eq!(
        agent.update("agent_message_chunk")["content"]["text"],
        "Ready again."
    );
    assert_eq!(
        agent.response(5)["result"],
        json!({"stopReason":"end_turn"})
    );
    agent.finish();
    assert!(!home.path().join("must-not-run").exists());
}

#[test]
fn v1_cancelling_a_prompt_rpc_only_stops_the_matching_turn() {
    let home = Home::new();
    let model = Model::start(vec![
        Reply::call(
            "bash",
            json!({"command":"touch must-not-run","escalate":true}),
        ),
        Reply::done("Queued turn finished."),
    ]);
    let mut agent = Client::start(&home, &model);
    agent.initialize(1);
    let session = agent.open(&home);
    agent.call(
        3,
        "session/prompt",
        prompt(&session, "Request approval.", ""),
    );
    let permission = agent.wait(|msg| msg["method"] == "session/request_permission");
    agent.call(4, "session/prompt", prompt(&session, "Stay queued.", ""));
    agent.send(&json!({"jsonrpc":"2.0","method":"$/cancel_request","params":{"requestId":3}}));
    let withdrawal = agent.wait(|msg| msg["method"] == "$/cancel_request");
    assert_eq!(withdrawal["params"]["requestId"], permission["id"]);
    assert_eq!(
        agent.response(3)["result"],
        json!({"stopReason":"cancelled"})
    );
    assert_eq!(
        agent.update("agent_message_chunk")["content"]["text"],
        "Queued turn finished."
    );
    assert_eq!(
        agent.response(4)["result"],
        json!({"stopReason":"end_turn"})
    );
    agent.finish();
    assert!(!home.path().join("must-not-run").exists());
    assert_eq!(model.requests().len(), 2);
}

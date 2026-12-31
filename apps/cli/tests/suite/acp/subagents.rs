//! The agents a session starts, as child sessions: announced on the parent before anything of
//! theirs, their task as a message from the parent, their work and state on their own ids
//! (mirrored on the parent), the client allowed only to cancel them, and a v1 client that does not
//! show children seeing none.

use super::{Client, prompt, root};
use crate::common::home::Home;
use crate::common::model::{Model, Reply};
use serde_json::{Value, json};

/// What only the child's requests carry: its brief.
const CHILD: &str = "You are `scout`";

fn spawn() -> Reply {
    Reply::call(
        "agents",
        json!({"action":"spawn","task":"Check the build.","name":"scout"}),
    )
}

fn create(agent: &mut Client, home: &Home) -> String {
    agent.call(2, "session/new", root(home));
    agent.response(2)["result"]["sessionId"]
        .as_str()
        .unwrap()
        .to_string()
}

/// Every message until `done` holds, in order.
fn until(agent: &Client, done: impl Fn(&Value) -> bool) -> Vec<Value> {
    let mut seen = vec![];
    loop {
        let message = agent.next();
        let stop = done(&message);
        seen.push(message);
        if stop {
            return seen;
        }
    }
}

fn updates<'a>(seen: &'a [Value], session: &str, kind: &str) -> Vec<&'a Value> {
    (seen.iter())
        .filter(|m| {
            m["params"]["sessionId"] == session && m["params"]["update"]["sessionUpdate"] == kind
        })
        .map(|m| &m["params"]["update"])
        .collect()
}

#[test]
fn a_child_is_announced_works_on_its_own_id_and_its_state_is_mirrored() {
    let home = Home::new();
    let model = Model::start(vec![
        spawn(),
        Reply::only_for(CHILD, Reply::done("The build passes.")),
    ]);
    let mut agent = Client::start(&home, &model);
    agent.initialize(2);
    let parent = create(&mut agent, &home);
    agent.call(3, "session/prompt", prompt(&parent, "Start scout.", "a"));
    let seen = until(&agent, |m| {
        m["params"]["update"]["sessionUpdate"] == "subagent_update"
            && m["params"]["update"]["state"]["state"] == "idle"
    });

    let announced = updates(&seen, &parent, "subagent_update");
    let child = announced[0]["sessionId"].as_str().unwrap().to_string();
    assert_eq!(announced[0]["title"], "scout");
    assert_eq!(announced[0]["capabilities"], json!({"cancel":{}}));
    let first = (seen.iter())
        .position(|m| m["params"]["sessionId"] == child)
        .expect("the child's own updates");
    let announcement = (seen.iter())
        .position(|m| m["params"]["update"]["sessionUpdate"] == "subagent_update")
        .unwrap();
    assert!(
        announcement < first,
        "announced before anything of the child"
    );

    let task = updates(&seen, &child, "session_message");
    assert_eq!(task[0]["senderSessionId"], json!(parent));
    assert_eq!(task[0]["recipientSessionId"], json!(child));
    assert_eq!(task[0]["content"][0]["text"], "Check the build.");
    let said = updates(&seen, &child, "agent_message");
    assert_eq!(said[0]["content"][0]["text"], "The build passes.");
    let states: Vec<&Value> = updates(&seen, &child, "state_update")
        .into_iter()
        .map(|update| &update["state"])
        .collect();
    assert_eq!(states, [&json!("running"), &json!("idle")]);
    let mirrored: Vec<&Value> = (announced.iter())
        .filter_map(|update| update.get("state"))
        .collect();
    assert_eq!(
        mirrored,
        [
            &json!({"state":"running"}),
            &json!({"state":"idle","stopReason":"end_turn"})
        ]
    );

    for method in [
        "session/prompt",
        "session/close",
        "session/set_config_option",
    ] {
        agent.call(9, method, json!({"sessionId":child}));
        assert_eq!(
            agent.response(9)["error"]["code"],
            -32602,
            "{method} for a child"
        );
    }
    agent.call(10, "session/list", json!({}));
    let listed = agent.response(10)["result"]["sessions"].to_string();
    assert!(
        !listed.contains(&child),
        "session/list leaves children out: {listed}"
    );
    agent.close(&parent);
    agent.finish();
}

#[test]
fn cancelling_a_child_stops_its_work() {
    let home = Home::new();
    let model = Model::start(vec![
        spawn(),
        Reply::only_for(CHILD, Reply::call("bash", json!({"command":"sleep 600"}))),
    ]);
    let mut agent = Client::start(&home, &model);
    agent.initialize(2);
    let parent = create(&mut agent, &home);
    agent.call(3, "session/prompt", prompt(&parent, "Start scout.", "a"));
    let seen = until(&agent, |m| {
        m["params"]["update"]["sessionUpdate"] == "subagent_update"
            && m["params"]["update"]["state"]["state"] == "running"
    });
    let child = seen
        .iter()
        .find_map(|m| m["params"]["update"]["sessionId"].as_str())
        .unwrap()
        .to_string();
    agent.send(&json!({"jsonrpc":"2.0","method":"session/cancel","params":{"sessionId":child}}));
    let seen = until(&agent, |m| {
        m["params"]["update"]["sessionUpdate"] == "subagent_update"
            && m["params"]["update"]["state"]["state"] == "idle"
    });
    let idle = &seen.last().unwrap()["params"]["update"]["state"];
    assert_eq!(idle["stopReason"], "cancelled");
    agent.close(&parent);
    agent.finish();
}

#[test]
fn a_v1_client_that_shows_no_children_sees_none() {
    let home = Home::new();
    let model = Model::start(vec![
        spawn(),
        Reply::only_for(CHILD, Reply::done("The build passes.")),
    ]);
    let mut agent = Client::start(&home, &model);
    agent.initialize(1);
    let parent = create(&mut agent, &home);
    agent.call(3, "session/prompt", prompt(&parent, "Start scout.", "a"));
    let seen = until(&agent, |m| m["id"] == 3);
    assert_eq!(seen.last().unwrap()["result"]["stopReason"], "end_turn");
    for message in &seen {
        let kind = &message["params"]["update"]["sessionUpdate"];
        assert!(
            kind != "subagent_update" && kind != "session_message",
            "{message}"
        );
        if message["method"] == "session/update" {
            assert_eq!(message["params"]["sessionId"], json!(parent), "{message}");
        }
    }
    agent.close(&parent);
    agent.finish();
}

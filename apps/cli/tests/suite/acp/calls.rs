//! What a client is told of a call as data, beside its title, on both versions: the command and
//! where it runs, the files, and how it ended.

use serde_json::{Value, json};

use super::{Client, prompt};
use crate::common::home::Home;
use crate::common::model::{Model, Reply};

/// Every update about a call until the task's answer, in order.
fn told(agent: &Client) -> Vec<Value> {
    let mut calls = vec![];
    loop {
        let update = agent.next()["params"]["update"].clone();
        match update["sessionUpdate"].as_str() {
            Some("tool_call" | "tool_call_update") => calls.push(update),
            Some("agent_message" | "agent_message_chunk") => return calls,
            _ => {}
        }
    }
}

#[test]
fn a_call_says_its_command_its_files_and_how_it_ended_as_data() {
    for version in [1, 2] {
        let home = Home::new();
        let root = home.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join("src")).unwrap();
        // Its line breaks and tabs are the file's it writes: a client may run it again.
        let command = "cat >/dev/null <<'END'\nall:\n\ttrue\nEND\nexit 3";
        let model = Model::start(vec![
            Reply::call("bash", json!({"command":command,"workdir":"src"})),
            Reply::create("src/new.txt", "words"),
            Reply::call("bash", json!({"command":"ls","workdir":"nowhere"})),
            Reply::done("Done."),
        ]);
        let mut agent = Client::start(&home, &model);
        agent.initialize(version);
        let session = agent.open(&home);
        agent.call(3, "session/prompt", prompt(&session, "Work.", "a"));
        let calls = told(&agent);
        assert_eq!(calls.len(), 6, "{calls:?}");
        assert_eq!(
            calls[0]["rawInput"],
            json!({"command":command,"cwd":root.join("src")})
        );
        assert_eq!(calls[1]["rawOutput"], json!({"exitCode":3}));
        // What was done, once it is; a call that never ran keeps what it asked to do.
        let title = |at: usize| calls[at]["title"].as_str().unwrap_or_default();
        assert!(title(0).starts_with("Running cat"), "{}", calls[0]);
        assert!(title(1).starts_with("Ran cat"), "{}", calls[1]);
        assert!(calls[5].get("title").is_none(), "{}", calls[5]);
        assert_eq!(
            calls[2]["locations"],
            json!([{"path":root.join("src/new.txt")}])
        );
        assert!(calls[3].get("rawOutput").is_none(), "{}", calls[3]);
        assert_eq!(calls[5]["status"], "failed");
        assert_eq!(
            calls[5]["rawOutput"]["message"],
            calls[5]["content"][0]["content"]["text"]
        );
        agent.close(&session);
        agent.finish();
    }
}

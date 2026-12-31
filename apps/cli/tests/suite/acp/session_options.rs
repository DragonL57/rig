//! v2's `session/options` and the initial values a setup request takes, which the agent promises
//! together with `capabilities.session.options` (v2 session-config-options): an entry the session
//! cannot take is left out and the session opens; a malformed list refuses the request.

use serde_json::{Value, json};

use super::{Client, root};
use crate::common::home::Home;
use crate::common::model::Model;

/// The `thought_level` option, and one of its values other than the current one.
fn another_level(options: &Value) -> (Value, String) {
    let options = options.as_array().unwrap();
    let level = options
        .iter()
        .find(|option| option["configId"] == "thought_level")
        .unwrap()
        .clone();
    let other = (level["options"].as_array().unwrap().iter())
        .map(|value| value["value"].as_str().unwrap().to_string())
        .find(|value| *value != level["currentValue"])
        .unwrap();
    (level, other)
}

#[test]
fn a_client_asks_the_options_before_a_session_and_opens_one_with_its_own() {
    let (home, model) = (Home::new(), Model::start(vec![]));
    let mut agent = Client::start(&home, &model);
    let hello = agent.initialize(2);
    assert_eq!(
        hello["result"]["capabilities"]["session"]["options"],
        json!({})
    );
    let cwd = root(&home)["cwd"].clone();
    agent.call(2, "session/options", json!({"cwd":cwd}));
    let offered = agent.response(2)["result"].clone();
    assert!(offered["availableCommands"].is_array(), "{offered}");
    let (_, other) = another_level(&offered["configOptions"]);

    let mut new = root(&home);
    new["configOptions"] = json!([{"configId":"thought_level","type":"id","value":other}]);
    agent.call(3, "session/new", new);
    let created = agent.response(3)["result"].clone();
    let (level, _) = another_level(&created["configOptions"]);
    assert_eq!(
        level["currentValue"],
        json!(other),
        "the session opened at the level given"
    );

    let session = created["sessionId"].clone();
    agent.call(4, "session/options", json!({"cwd":cwd,"sessionId":session}));
    let (level, _) = another_level(&agent.response(4)["result"]["configOptions"]);
    assert_eq!(
        level["currentValue"],
        json!(other),
        "an open session's own options"
    );
    agent.finish();
}

#[test]
fn an_entry_the_session_cannot_take_is_left_out_and_the_session_opens_as_it_would() {
    let (home, model) = (Home::new(), Model::start(vec![]));
    let mut agent = Client::start(&home, &model);
    agent.initialize(2);
    let cwd = root(&home)["cwd"].clone();
    agent.call(2, "session/options", json!({"cwd":cwd}));
    let (default, _) = another_level(&agent.response(2)["result"]["configOptions"]);
    for (id, entry) in (3_u64..).zip([
        json!({"configId":"no-such-option","type":"id","value":"x"}),
        json!({"configId":"thought_level","type":"id","value":"no-such-level"}),
        json!({"configId":"thought_level","type":"boolean","value":true}),
    ]) {
        let mut new = root(&home);
        new["configOptions"] = json!([entry]);
        agent.call(id, "session/new", new);
        let created = agent.response(id);
        let (level, _) = another_level(&created["result"]["configOptions"]);
        assert_eq!(level["currentValue"], default["currentValue"], "{entry}");
    }
    agent.finish();
}

#[test]
fn two_entries_for_one_option_or_a_value_type_rig_lacks_refuse_the_session() {
    let (home, model) = (Home::new(), Model::start(vec![]));
    let mut agent = Client::start(&home, &model);
    agent.initialize(2);
    for entries in [
        json!([
            {"configId":"thought_level","type":"id","value":"high"},
            {"configId":"thought_level","type":"id","value":"high"}
        ]),
        json!([{"configId":"thought_level","type":"_range","value":3}]),
    ] {
        let mut new = root(&home);
        new["configOptions"] = entries.clone();
        agent.call(2, "session/new", new);
        assert_eq!(agent.response(2)["error"]["code"], -32602, "{entries}");
    }
    agent.call(3, "session/list", json!({}));
    let listed = agent.response(3)["result"]["sessions"].clone();
    assert_eq!(listed, json!([]), "a refused session/new opened nothing");
    agent.finish();
}

#[test]
fn the_options_of_a_session_that_does_not_exist_are_not_found() {
    let (home, model) = (Home::new(), Model::start(vec![]));
    let mut agent = Client::start(&home, &model);
    agent.initialize(2);
    let cwd = root(&home)["cwd"].clone();
    agent.call(
        2,
        "session/options",
        json!({"cwd":cwd,"sessionId":"no-such-session"}),
    );
    assert_eq!(agent.response(2)["error"]["code"], -32002);
    agent.finish();
}

#[test]
fn a_resumed_session_takes_the_initial_values_given_with_it() {
    let (home, model) = (Home::new(), Model::start(vec![]));
    let mut agent = Client::start(&home, &model);
    agent.initialize(2);
    agent.call(2, "session/new", root(&home));
    let created = agent.response(2)["result"].clone();
    let (_, other) = another_level(&created["configOptions"]);
    let mut resume = root(&home);
    resume["sessionId"] = created["sessionId"].clone();
    resume["configOptions"] = json!([{"configId":"thought_level","type":"id","value":other}]);
    agent.call(3, "session/resume", resume);
    let resumed = agent.response(3)["result"].clone();
    let (level, _) = another_level(&resumed["configOptions"]);
    assert_eq!(level["currentValue"], json!(other), "{resumed}");
    agent.finish();
}

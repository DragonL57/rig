//! A session's settings from the client: the mode (v1's modes and the `mode` option in step), the
//! model and its reasoning level, each taking effect at the next task; and the `/commands` llx
//! carries out itself.

use super::{Client, prompt, root};
use crate::common::home::Home;
use crate::common::model::{LOCAL_MODEL, Model, Reply};
use serde_json::{Value, json};

/// The option `id` of `options`, whichever key the version names it by.
fn option<'a>(options: &'a Value, id: &str) -> &'a Value {
    (options.as_array().unwrap().iter())
        .find(|option| option["id"] == id || option["configId"] == id)
        .unwrap_or_else(|| panic!("no option {id}: {options}"))
}

fn values(option: &Value) -> Vec<String> {
    let options = option["options"].as_array().unwrap();
    (options.iter())
        .flat_map(|item| match item["options"].as_array() {
            Some(group) => group.clone(),
            None => vec![item.clone()],
        })
        .map(|item| item["value"].as_str().unwrap().to_string())
        .collect()
}

fn create(agent: &mut Client, home: &Home) -> (String, Value) {
    agent.call(2, "session/new", root(home));
    let created = agent.response(2)["result"].clone();
    (created["sessionId"].as_str().unwrap().to_string(), created)
}

#[test]
fn v1_modes_and_the_mode_option_stay_in_step_and_plan_refuses_a_change() {
    let home = Home::new();
    let model = Model::start(vec![Reply::create("a.md", "a"), Reply::done("Done.")]);
    let mut agent = Client::start(&home, &model);
    agent.initialize(1);
    let (session, created) = create(&mut agent, &home);
    assert_eq!(created["modes"]["currentModeId"], "default");
    let modes: Vec<&str> = (created["modes"]["availableModes"]
        .as_array()
        .unwrap()
        .iter())
    .map(|mode| mode["id"].as_str().unwrap())
    .collect();
    assert_eq!(modes, ["default", "plan", "bypass"]);
    assert_eq!(
        option(&created["configOptions"], "mode")["currentValue"],
        "default"
    );
    let commands = agent.update("available_commands_update");
    let names: Vec<&str> = (commands["availableCommands"].as_array().unwrap().iter())
        .map(|command| command["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        ["init", "diff", "status", "usage", "mode", "autocompact"]
    );

    agent.call(
        3,
        "session/set_mode",
        json!({"sessionId":session,"modeId":"plan"}),
    );
    assert_eq!(agent.response(3)["result"], json!({}));
    let told = agent.update("config_option_update");
    assert_eq!(
        option(&told["configOptions"], "mode")["currentValue"],
        "plan"
    );

    agent.call(4, "session/prompt", prompt(&session, "Write a.md.", "a"));
    let done = agent.response(4);
    assert_eq!(done["result"]["stopReason"], "end_turn", "{done}");
    assert!(
        !home.path().join("a.md").exists(),
        "plan must not change files"
    );

    let set = json!({"sessionId":session,"configId":"mode","value":"default"});
    agent.call(5, "session/set_config_option", set);
    let options = agent.response(5)["result"]["configOptions"].clone();
    assert_eq!(option(&options, "mode")["currentValue"], "default");
    assert_eq!(
        agent.update("current_mode_update")["currentModeId"],
        "default"
    );
    agent.close(&session);
    agent.finish();
}

#[test]
fn the_model_and_its_level_apply_from_the_next_task_and_bad_values_are_refused() {
    let home = Home::new();
    let model = Model::start(vec![Reply::done("One."), Reply::done("Two.")]);
    let mut agent = Client::start(&home, &model);
    agent.initialize(2);
    let (session, created) = create(&mut agent, &home);
    assert!(created["availableCommands"].is_array());
    let models = option(&created["configOptions"], "model");
    let current = models["currentValue"].as_str().unwrap().to_string();
    let other = (values(models).into_iter())
        .find(|value| *value != current && value.starts_with("openrouter/"))
        .expect("another OpenRouter model to switch to");

    let set = json!({"sessionId":session,"configId":"model","type":"id","value":other});
    agent.call(3, "session/set_config_option", set);
    // The change is told before the response that carries it.
    let first = agent.wait(|msg| {
        msg["id"] == 3 || msg["params"]["update"]["sessionUpdate"] == "config_option_update"
    });
    let told = &first["params"]["update"];
    assert_eq!(told["sessionUpdate"], "config_option_update", "{first}");
    assert_eq!(
        option(&told["configOptions"], "model")["currentValue"],
        json!(other)
    );
    let options = agent.response(3)["result"]["configOptions"].clone();
    assert_eq!(option(&options, "model")["currentValue"], json!(other));
    let levels = values(option(&options, "thought_level"));
    if let Some(level) = levels.last() {
        let set = json!({"sessionId":session,"configId":"thought_level","type":"id","value":level});
        agent.call(4, "session/set_config_option", set);
        let options = agent.response(4)["result"]["configOptions"].clone();
        assert_eq!(
            option(&options, "thought_level")["currentValue"],
            json!(level)
        );
    }

    agent.call(5, "session/prompt", prompt(&session, "Hello.", "a"));
    agent.update("state_update");
    agent.wait(|msg| msg["params"]["update"]["state"] == "idle");
    let asked = model.requests();
    let id = other.strip_prefix("openrouter/").unwrap();
    assert_eq!(
        asked.last().unwrap()["model"],
        id,
        "the task asks the model chosen"
    );

    for (n, (config, value)) in [
        ("nosuch", "x"),
        ("model", "openrouter/no-such-model"),
        ("mode", "nosuch"),
    ]
    .into_iter()
    .enumerate()
    {
        let id = 10 + n as u64;
        let set = json!({"sessionId":session,"configId":config,"type":"id","value":value});
        agent.call(id, "session/set_config_option", set);
        assert_eq!(
            agent.response(id)["error"]["code"],
            -32602,
            "{config}={value}"
        );
    }
    agent.close(&session);
    agent.finish();
}

#[test]
fn a_mode_switched_in_an_editor_is_told_as_one_the_person_can_approve_in() {
    // The gate asks the editor, so neither the session nor an agent it starts after the switch may
    // read that no one is there to approve.
    let home = Home::new();
    let model = Model::start(vec![
        Reply::done("Planned."),
        Reply::call(
            "agents",
            json!({"action":"spawn","task":"Check the build.","name":"scout"}),
        ),
        Reply::only_for("You are `scout`", Reply::done("It builds.")),
    ]);
    let mut agent = Client::with_args(&home, &model, &["--mode", "plan"]);
    agent.initialize(1);
    let (session, _) = create(&mut agent, &home);
    agent.call(3, "session/prompt", prompt(&session, "Plan it.", "a"));
    agent.response(3);
    let set = json!({"sessionId":session,"modeId":"default"});
    agent.call(4, "session/set_mode", set);
    assert_eq!(agent.response(4)["result"], json!({}));
    agent.call(5, "session/prompt", prompt(&session, "Do it.", "b"));
    agent.response(5);
    agent.close(&session);
    agent.finish();
    let asked: Vec<String> = (model.requests().iter()).map(Value::to_string).collect();
    let told = |request: &String| {
        let (_, note) = request.split_once(r"<mode_change>\n")?;
        Some(note.split_once("</mode_change>")?.0.to_string())
    };
    let of = |child: bool| {
        (asked.iter())
            .filter(|request| request.contains("You are `scout`") == child)
            .find_map(told)
            .expect("told of the mode")
    };
    for note in [of(false), of(true)] {
        assert!(note.contains("is asked of the person"), "{note}");
        assert!(!note.contains("no one is at"), "{note}");
    }
}

#[test]
fn a_session_thinks_at_the_models_own_level_until_another_is_chosen() {
    let home = Home::new();
    let model = Model::start(vec![]);
    let mut agent = Client::start(&home, &model);
    agent.initialize(1);
    let (session, created) = create(&mut agent, &home);
    let level = option(&created["configOptions"], "thought_level");
    let own = level["currentValue"].as_str().unwrap().to_string();
    let offered = values(level);
    assert!(offered.contains(&own), "{own}: {offered:?}");
    // Every level is one the model takes: none that llx would pick at each task.
    assert!(!offered.iter().any(|level| level == "auto"), "{offered:?}");
    let other = offered.iter().find(|level| **level != own).unwrap();
    for (n, value) in [None, Some(other), Some(&own)].into_iter().enumerate() {
        let id = 10 + 2 * n as u64;
        if let Some(value) = value {
            let set = json!({"sessionId":session,"configId":"thought_level","value":value});
            agent.call(id, "session/set_config_option", set);
            let options = agent.response(id)["result"]["configOptions"].clone();
            assert_eq!(option(&options, "thought_level")["currentValue"], **value);
        }
        agent.call(
            id + 1,
            "session/prompt",
            prompt(&session, "Go.", &n.to_string()),
        );
        agent.response(id + 1);
    }
    agent.close(&session);
    agent.finish();
    let asked = model.requests();
    let thought: Vec<&Value> = asked.iter().map(|request| &request["reasoning"]).collect();
    assert_eq!(
        thought.len(),
        3,
        "a task asks its model and no other: {asked:?}"
    );
    assert_ne!(thought[0], thought[1], "{thought:?}");
    assert_eq!(thought[0], thought[2], "{thought:?}");
}

#[test]
fn a_level_chosen_goes_with_the_person_to_another_model_and_a_models_own_does_not() {
    let home = Home::new();
    let model = Model::start(vec![]);
    home.with_host(&model);
    let mut agent = Client::with_args(&home, &model, &["--provider", "box"]);
    agent.initialize(1);
    let (session, created) = create(&mut agent, &home);
    let now = |options: &Value| option(options, "thought_level")["currentValue"].clone();
    // The host's model takes no level but `off`, its own; the others take `high`, and the first of
    // them `off` too, but starts at a level of its own.
    assert_eq!(now(&created["configOptions"]), "off");
    let (haiku, astra) = ("anthropic/claude-haiku-5.5", "openai/gpt-6.3-astra");
    let steps = [
        ("model", format!("openrouter/{haiku}"), "medium"),
        ("thought_level", "high".into(), "high"),
        ("model", format!("openrouter/{astra}"), "high"),
        ("model", format!("box/{LOCAL_MODEL}"), "off"),
        ("model", format!("openrouter/{astra}"), "medium"),
    ];
    for (id, (config, value, level)) in (10..).zip(steps) {
        let set = json!({"sessionId":session,"configId":config,"value":value});
        agent.call(id, "session/set_config_option", set);
        let options = agent.response(id)["result"]["configOptions"].clone();
        assert_eq!(now(&options), level, "{config} = {value}");
    }
    agent.close(&session);
    agent.finish();
}

#[test]
fn a_host_the_settings_name_is_offered_with_the_models_it_runs() {
    // ACP's config options (acp-tck ACP-CONFIG-001, ACP-SCHEMA-001): a select's current value is
    // one of its options, and v2's schema wants a select to offer some. A host the settings name
    // is a provider of its own, as /model shows it, so its models are the model option's.
    let home = Home::new();
    let model = Model::start(vec![]);
    home.with_host(&model);
    let current = format!("box/{LOCAL_MODEL}");
    for version in [1, 2] {
        let mut agent = Client::spawn(home.llx(&["acp", "--provider", "box"]));
        agent.initialize(version);
        let (session, created) = create(&mut agent, &home);
        let models = option(&created["configOptions"], "model");
        assert_eq!(
            models["currentValue"],
            json!(current),
            "v{version}: {models}"
        );
        assert!(values(models).contains(&current), "v{version}: {models}");
        agent.close(&session);
        agent.finish();
    }
}

#[test]
fn commands_llx_carries_out_answer_without_the_model_and_init_is_a_task() {
    let home = Home::new();
    let model = Model::start(vec![Reply::done("Wrote AGENTS.md.")]);
    let mut agent = Client::start(&home, &model);
    agent.initialize(1);
    let (session, _) = create(&mut agent, &home);

    agent.call(3, "session/prompt", prompt(&session, "/status", "a"));
    let said = agent.update("agent_message_chunk");
    assert!(
        said["content"]["text"]
            .as_str()
            .unwrap()
            .contains("default"),
        "{said}"
    );
    assert_eq!(agent.response(3)["result"]["stopReason"], "end_turn");

    agent.call(4, "session/prompt", prompt(&session, "/mode plan", "b"));
    // The mode the task switched to is told within the task, before its response.
    assert_eq!(agent.update("current_mode_update")["currentModeId"], "plan");
    let told = agent.update("config_option_update");
    assert_eq!(
        option(&told["configOptions"], "mode")["currentValue"],
        "plan"
    );
    assert_eq!(agent.response(4)["result"]["stopReason"], "end_turn");

    // A size typed is kept, and the command alone says which holds.
    for (id, text) in [(5, "/autocompact 200k"), (6, "/autocompact")] {
        agent.call(id, "session/prompt", prompt(&session, text, text));
        let said = agent.update("agent_message_chunk");
        let said = said["content"]["text"].as_str().unwrap();
        assert!(said.contains("200k tokens"), "{text}: {said}");
        assert_eq!(agent.response(id)["result"]["stopReason"], "end_turn");
    }
    assert!(model.requests().is_empty(), "no command asked the model");

    agent.call(7, "session/prompt", prompt(&session, "/init", "c"));
    assert_eq!(agent.response(7)["result"]["stopReason"], "end_turn");
    let asked = serde_json::to_string(&model.requests()).unwrap();
    assert!(asked.contains("AGENTS.md"), "/init is a task for the model");
    agent.close(&session);
    agent.finish();
}

/// How a conversation is compacted is one choice for every session: picked in the client's menu or
/// typed as a command, it is kept, and every session open is told.
#[test]
fn the_way_a_conversation_is_compacted_is_one_option_all_sessions_share() {
    let home = Home::new();
    let model = Model::start(vec![]);
    let mut agent = Client::with_args(&home, &model, &["--autocompact", "100k"]);
    agent.initialize(2);
    let (first, created) = create(&mut agent, &home);
    let way = option(&created["configOptions"], "compaction");
    assert_eq!(way["currentValue"], "trim");
    assert_eq!(values(way), ["trim", "summary"]);
    let told = |way: &Value| {
        way["description"]
            .as_str()
            .is_some_and(|told| !told.is_empty())
    };
    assert!(way["options"].as_array().unwrap().iter().all(told), "{way}");
    // The specification keeps the names without `_` for itself.
    assert_eq!(way["category"], "_compaction");
    agent.call(3, "session/new", root(&home));
    let second = agent.response(3)["result"]["sessionId"].clone();
    let second = second.as_str().unwrap();

    let set = json!({"sessionId":first,"configId":"compaction","type":"id","value":"summary"});
    agent.call(4, "session/set_config_option", set);
    let options = agent.response(4)["result"]["configOptions"].clone();
    assert_eq!(option(&options, "compaction")["currentValue"], "summary");
    let now = |agent: &Client, session: &str| {
        let told = agent.wait(|message| {
            message["params"]["sessionId"] == session
                && message["params"]["update"]["sessionUpdate"] == "config_option_update"
        });
        let options = &told["params"]["update"]["configOptions"];
        option(options, "compaction")["currentValue"].clone()
    };
    assert_eq!(now(&agent, second), "summary");
    // Kept with the size the command line gave, for the sessions to come.
    let kept = || {
        let file = home.path().join("config/llx/settings.json");
        let settings: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        settings["autocompact"].clone()
    };
    assert_eq!(kept(), "100k summary");

    let typed = prompt(second, "/autocompact trim", "a");
    agent.call(5, "session/prompt", typed);
    assert_eq!(now(&agent, &first), "trim");
    assert_eq!(kept(), "100k");
    agent.close(&first);
    agent.close(second);
    agent.finish();
}

#[test]
fn v2_a_mode_switched_in_a_task_is_told_before_it_goes_idle() {
    // v2 prompt lifecycle: "The Agent MUST send any pending updates for the foreground work that
    // ended before sending its idle update."
    let home = Home::new();
    let model = Model::start(vec![]);
    let mut agent = Client::start(&home, &model);
    agent.initialize(2);
    let (session, _) = create(&mut agent, &home);
    agent.call(3, "session/prompt", prompt(&session, "/mode plan", "a"));
    let first = agent.wait(|msg| {
        let update = &msg["params"]["update"];
        update["sessionUpdate"] == "config_option_update" || update["state"] == "idle"
    });
    let update = &first["params"]["update"];
    assert_eq!(update["sessionUpdate"], "config_option_update", "{first}");
    assert_eq!(
        option(&update["configOptions"], "mode")["currentValue"],
        "plan"
    );
    agent.wait(|msg| msg["params"]["update"]["state"] == "idle");
    agent.close(&session);
    agent.finish();
}

#[test]
fn a_value_of_another_type_is_refused_and_changes_nothing() {
    // v2 session-config-options: "Agents MUST reject an unknown `configId` or invalid value,
    // including an unsupported value `type` or a `type` that doesn't match the option, with
    // `-32602` and leave the configuration unchanged." v2's `type` is required ("id" for a
    // select); v1's schema reads a missing `type`, or one it does not know with a string, as a
    // value's id, and "boolean" as a boolean. Every option llx offers is a select, and a value is
    // one it offers, exactly as offered.
    let home = Home::new();
    let model = Model::start(vec![]);
    let cases = [
        (
            2,
            vec![
                json!({"type":"boolean","value":true}),
                json!({"type":"_custom","value":"plan"}),
                json!({"value":"plan"}),
                json!({"type":"id","value":true}),
                json!({"type":"id","value":" plan "}),
                json!({"type":"id","value":"PLAN"}),
            ],
        ),
        (
            1,
            vec![
                json!({"type":"boolean","value":true}),
                json!({"value":" plan "}),
            ],
        ),
    ];
    for (version, bad) in cases {
        let mut agent = Client::start(&home, &model);
        agent.initialize(version);
        let (session, created) = create(&mut agent, &home);
        let before = option(&created["configOptions"], "mode")["currentValue"].clone();
        assert_eq!(before, "default");
        for (n, fields) in bad.into_iter().enumerate() {
            let mut set = json!({"sessionId":session,"configId":"mode"});
            for (key, value) in fields.as_object().unwrap() {
                set[key] = value.clone();
            }
            let id = 10 + n as u64;
            agent.call(id, "session/set_config_option", set);
            let reply = agent.response(id);
            assert_eq!(
                reply["error"]["code"], -32602,
                "v{version} {fields}: {reply}"
            );
            // Read back through a change that changes nothing: the mode is as it was.
            let level = &option(&created["configOptions"], "thought_level")["currentValue"];
            let same = json!({"sessionId":session,"configId":"thought_level","type":"id",
                "value":level});
            agent.call(id + 100, "session/set_config_option", same);
            let options = agent.response(id + 100)["result"]["configOptions"].clone();
            assert_eq!(
                option(&options, "mode")["currentValue"],
                before,
                "v{version} {fields}"
            );
        }
        // v1 reads a type it does not know, of any kind, with a string, as the value's id.
        let good = match version {
            1 => json!({"sessionId":session,"configId":"mode","type":42,"value":"plan"}),
            _ => json!({"sessionId":session,"configId":"mode","type":"id","value":"plan"}),
        };
        agent.call(30, "session/set_config_option", good);
        let options = agent.response(30)["result"]["configOptions"].clone();
        assert_eq!(
            option(&options, "mode")["currentValue"],
            "plan",
            "v{version}"
        );
        agent.close(&session);
        agent.finish();
    }
}

#[test]
fn a_hosts_model_is_offered_once_and_chosen_whatever_its_name_holds() {
    // v2 session-config-options: a select's values are its options' ids, each one the client can
    // send back: a model a host lists twice is offered once, and a host whose name holds a `/`
    // is still the provider of the value the client sends.
    let home = Home::new();
    let model = Model::start(vec![]);
    let host = json!({"name": "team/box", "url": model.base, "models": ["m1", "m1", "m2"]});
    home.with_settings(&json!({"hosts": [host]}));
    let mut agent = Client::spawn(home.llx(&["acp", "--provider", "team/box"]));
    agent.initialize(2);
    let (session, created) = create(&mut agent, &home);
    let offered = values(option(&created["configOptions"], "model"));
    let hosts: Vec<&String> = offered
        .iter()
        .filter(|v| v.starts_with("team/box/"))
        .collect();
    assert_eq!(hosts, ["team/box/m1", "team/box/m2"], "{offered:?}");
    let set = json!({"sessionId":session,"configId":"model","type":"id","value":"team/box/m2"});
    agent.call(3, "session/set_config_option", set);
    let options = agent.response(3)["result"]["configOptions"].clone();
    assert_eq!(option(&options, "model")["currentValue"], "team/box/m2");
    agent.close(&session);
    agent.finish();
}

#[test]
fn hosts_whose_names_overlap_offer_each_value_where_it_is_read() {
    // v2 session-config-options: each option's value is one the client can send back and that
    // reads as that option. With hosts `team` and `team/box`, `team/box/m` is `team/box`'s; the
    // current model is offered as it is, whatever it reads as.
    let home = Home::new();
    let (model, other) = (Model::start(vec![]), Model::start(vec![]));
    let hosts = json!([
        {"name": "team", "url": model.base, "models": ["box/m", "n"]},
        {"name": "team/box", "url": other.base, "models": ["m"]},
    ]);
    home.with_settings(&json!({"hosts": hosts}));
    let mut agent = Client::spawn(home.llx(&["acp", "--provider", "team"]));
    agent.initialize(2);
    let (session, created) = create(&mut agent, &home);
    assert!(created["configOptions"].is_array(), "{created}");
    let models = option(&created["configOptions"], "model");
    let current = models["currentValue"].as_str().unwrap().to_string();
    let offered = values(models);
    assert!(offered.contains(&current), "{models}");
    let twice = (offered.iter())
        .filter(|v| v.as_str() == "team/box/m")
        .count();
    assert_eq!(twice, 1, "{offered:?}");
    for (id, value) in [(3, "team/n"), (4, "team/box/m")] {
        let set = json!({"sessionId":session,"configId":"model","type":"id","value":value});
        agent.call(id, "session/set_config_option", set);
        let reply = agent.response(id);
        let options = reply["result"]["configOptions"].clone();
        assert!(options.is_array(), "{value}: {reply}");
        assert_eq!(
            option(&options, "model")["currentValue"],
            value,
            "{options}"
        );
    }
    agent.close(&session);
    agent.finish();
}

//! §7.3.1 and §7.3.2: `hooks.json` read and validated, and each failure kept to its boundary (the
//! whole hooks component, one event member, one handler); §10.1 for its version; §4.1 for its
//! commands. A handler is seen to load when it runs (most cases use `SessionStart`, which runs
//! once in every `exec`); a valid handler beside the ones a case checks must run.

use serde_json::{Value, json};

use super::kit::{HOOKS_SCHEMA, Handler, Lab, Plugin, Says, answering, bash, ok, stderr};
use crate::common::model::{Model, Reply, said};

/// How a case wraps the `hooks` member into a whole `hooks.json`.
type Top = fn(Value) -> Value;

/// A `hooks.json` whose `SessionStart` holds `entries`.
fn session_start(plugin: &Plugin, entries: &[Value]) {
    plugin.hooks(&json!({"$schema": HOOKS_SCHEMA, "hooks": {"SessionStart": entries}}));
}

/// An entry for `handler` (its script written), `fields` added.
fn entry(plugin: &Plugin, handler: &Handler, fields: &Value) -> Value {
    let mut entry = plugin.handler(handler, &Says::nothing());
    for (key, value) in fields.as_object().unwrap() {
        entry[key] = value.clone();
    }
    entry
}

/// One `exec` that answers at once.
fn run(lab: &Lab, plugins: &[&Plugin]) -> std::process::Output {
    let model = answering("Done.");
    let out = lab.exec(&model, plugins, &[], "go");
    ok(&out);
    out
}

#[test]
fn core_7_3_1_the_hooks_json_example_runs_each_event() {
    // §7.3.1: "Example: `hooks.json`" — one handler for each of the five events; §11.1: a client
    // that supports hooks "implements `SessionStart`, `UserPromptSubmit`, `PreToolUse`,
    // `PostToolUse`, and `Stop` as defined in §7.3."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let events = [
        "SessionStart",
        "UserPromptSubmit",
        "PreToolUse",
        "PostToolUse",
        "Stop",
    ];
    let handlers: Vec<Handler> = events.iter().map(|event| lab.handler(event)).collect();
    let nothing = Says::nothing();
    let entries: Vec<(&str, &Handler, &Says)> = (events.iter().zip(&handlers))
        .map(|(event, handler)| (*event, handler, &nothing))
        .collect();
    plugin.on(&entries);
    let model = Model::start(vec![bash("echo hi"), Reply::done("Done.")]);
    ok(&lab.exec(&model, &[&plugin], &[], "go"));
    for (event, handler) in events.iter().zip(&handlers) {
        assert_eq!(handler.runs(), 1, "{event}");
        assert_eq!(handler.inputs()[0]["hook_event_name"], *event);
    }
}

#[test]
fn core_7_3_2_a_hooks_json_that_is_not_json_disables_only_hooks() {
    // §7.3.2: "If `hooks.json` is not valid JSON ... the client MUST disable the portable hooks
    // component for that plugin and continue loading other component types."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let handler = lab.handler("never");
    let entry = plugin.handler(&handler, &Says::nothing());
    let text = json!({"$schema": HOOKS_SCHEMA, "hooks": {"SessionStart": [entry]}}).to_string();
    plugin.write("hooks.json", &text[..text.len() - 1]);
    plugin.skill("probe-skill", "PROBE-SKILL-MARK");
    let model = answering("Done.");
    ok(&lab.exec(&model, &[&plugin], &[], "go"));
    assert!(said(&model, 0).contains("PROBE-SKILL-MARK"));
    assert_eq!(handler.runs(), 0);
}

#[test]
fn core_7_3_1_the_top_level_is_closed_and_complete() {
    // §7.3.1: "`hooks.json` MUST be a JSON object containing the required `$schema` and `hooks`
    // fields, with no other top-level fields. `hooks` MUST be an object"; §7.3.2: otherwise the
    // client MUST disable the portable hooks component for that plugin.
    let lab = Lab::new();
    let control_plugin = lab.plugin("control-plugin");
    let control = lab.handler("control");
    control_plugin.on(&[("SessionStart", &control, &Says::nothing())]);
    let tops: [(&str, Top); 5] = [
        ("no-schema", |hooks| json!({ "hooks": hooks })),
        (
            "mcp-schema",
            |hooks| json!({"$schema": super::kit::MCP_SCHEMA, "hooks": hooks}),
        ),
        (
            "extra-field",
            |hooks| json!({"$schema": HOOKS_SCHEMA, "hooks": hooks, "version": 1}),
        ),
        (
            "hooks-array",
            |hooks| json!({"$schema": HOOKS_SCHEMA, "hooks": [hooks]}),
        ),
        (
            "no-hooks",
            |hooks| json!({"$schema": HOOKS_SCHEMA, "SessionStart": hooks["SessionStart"]}),
        ),
    ];
    let mut plugins = vec![];
    let mut handlers = vec![];
    for (name, top) in tops {
        let plugin = lab.plugin(name);
        let handler = lab.handler(name);
        let entry = plugin.handler(&handler, &Says::nothing());
        plugin.hooks(&top(json!({ "SessionStart": [entry] })));
        plugins.push(plugin);
        handlers.push(handler);
    }
    let mut all: Vec<&Plugin> = plugins.iter().collect();
    all.push(&control_plugin);
    run(&lab, &all);
    assert_eq!(control.runs(), 1);
    for handler in &handlers {
        assert_eq!(handler.runs(), 0, "{}", handler.name);
    }
}

#[test]
fn core_10_1_a_hooks_json_of_another_version_disables_hooks() {
    // §7.3.2: "... targets an Agent Plugins version for which the client has no supported or
    // explicitly recognized compatible version, targets a different Agent Plugins version than
    // `plugin.json` ... the client MUST disable the portable hooks component"; §10.1: "A mismatch
    // makes that component's configuration invalid".
    let lab = Lab::new();
    let control_plugin = lab.plugin("control-plugin");
    let control = lab.handler("control");
    control_plugin.on(&[("SessionStart", &control, &Says::nothing())]);
    let versions = [("older", "1.0.0"), ("future", "9.4.0")];
    let mut plugins = vec![];
    let mut handlers = vec![];
    for (name, version) in versions {
        let plugin = lab.plugin(name);
        let handler = lab.handler(name);
        let entry = plugin.handler(&handler, &Says::nothing());
        let schema = format!("https://agent-plugins.org/schemas/{version}/hooks.schema.json");
        plugin.hooks(&json!({"$schema": schema, "hooks": {"SessionStart": [entry]}}));
        plugins.push(plugin);
        handlers.push(handler);
    }
    run(&lab, &[&plugins[0], &plugins[1], &control_plugin]);
    assert_eq!(control.runs(), 1);
    assert_eq!(handlers[0].runs(), 0);
    assert_eq!(handlers[1].runs(), 0);
}

#[test]
fn core_7_3_1_an_empty_hooks_object_is_valid() {
    // §7.3.1: "An empty `hooks` object is valid."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    plugin.hooks(&json!({"$schema": HOOKS_SCHEMA, "hooks": {}}));
    plugin.skill("probe-skill", "PROBE-SKILL-MARK");
    let model = answering("Done.");
    let out = lab.exec(&model, &[&plugin], &[], "go");
    ok(&out);
    assert!(said(&model, 0).contains("PROBE-SKILL-MARK"));
    assert!(!stderr(&out).contains("hooks.json"), "{}", stderr(&out));
}

#[test]
fn core_7_3_2_an_event_it_does_not_define_is_skipped_and_reported() {
    // §7.3.2: "If a member of `hooks` has an event name not defined by this specification ... the
    // client MUST skip that member and continue loading other events and component types. The
    // client SHOULD report the invalid member."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let control = lab.handler("control");
    let lower = lab.handler("lower");
    let ended = lab.handler("ended");
    let hooks = json!({"$schema": HOOKS_SCHEMA, "hooks": {
        "SessionStart": [entry(&plugin, &control, &json!({}))],
        "sessionstart": [entry(&plugin, &lower, &json!({}))],
        "SessionEnd": [entry(&plugin, &ended, &json!({}))]
    }});
    plugin.hooks(&hooks);
    let out = run(&lab, &[&plugin]);
    assert_eq!(control.runs(), 1);
    assert_eq!(lower.runs(), 0);
    assert_eq!(ended.runs(), 0);
    let stderr = stderr(&out);
    assert!(
        stderr.contains("sessionstart") && stderr.contains("SessionEnd"),
        "{stderr}"
    );
}

#[test]
fn core_7_3_2_an_event_whose_value_is_not_a_nonempty_array_is_skipped() {
    // §7.3.1: "`hooks` MUST be an object whose member names identify hook events and whose
    // member values are nonempty arrays"; §7.3.2: "... or its value is not a nonempty array, the
    // client MUST skip that member and continue loading other events".
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let prompt = lab.handler("prompt");
    let stop = lab.handler("stop");
    let hooks = json!({"$schema": HOOKS_SCHEMA, "hooks": {
        "SessionStart": [],
        "Stop": entry(&plugin, &stop, &json!({})),
        "UserPromptSubmit": [entry(&plugin, &prompt, &json!({}))]
    }});
    plugin.hooks(&hooks);
    run(&lab, &[&plugin]);
    assert_eq!(prompt.runs(), 1);
    assert_eq!(stop.runs(), 0);
}

/// Which handlers made with `fields` run, beside a valid one in the same member that must.
fn running(cases: &[(&str, Value)]) -> Vec<bool> {
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let control = lab.handler("control");
    let handlers: Vec<Handler> = cases.iter().map(|(name, _)| lab.handler(name)).collect();
    let mut entries: Vec<Value> = (cases.iter().zip(&handlers))
        .map(|((_, fields), handler)| entry(&plugin, handler, fields))
        .collect();
    entries.push(entry(&plugin, &control, &json!({})));
    session_start(&plugin, &entries);
    run(&lab, &[&plugin]);
    assert_eq!(control.runs(), 1, "the valid handler runs");
    handlers.iter().map(|handler| handler.runs() > 0).collect()
}

#[test]
fn core_7_3_1_a_handler_with_a_field_it_does_not_define_is_skipped() {
    // §7.3.1: "Each handler is a closed object with the following fields: `command`, `args`,
    // `extensions`"; §7.3.2: "If an individual handler does not satisfy the requirements in
    // §7.3.1 ... the client MUST skip that handler and continue loading other handlers".
    let cases = [
        ("typed", json!({"type": "command"})),
        ("timed", json!({"timeout": 30})),
        ("with-env", json!({"env": {"A": "b"}})),
        ("with-cwd", json!({"cwd": "./"})),
    ];
    assert_eq!(running(&cases), [false; 4]);
}

#[test]
fn core_7_3_1_handler_fields_have_their_types() {
    // §7.3.1: `command` string, required; `args` string[]; hooks.schema.json: `command` has
    // `minLength: 1`.
    let cases = [
        ("empty-command", json!({"command": ""})),
        ("number-command", json!({"command": 5})),
        ("args-string", json!({"args": "--x"})),
        ("args-numbers", json!({"args": [1, 2]})),
    ];
    assert_eq!(running(&cases), [false; 4]);
}

#[test]
fn core_7_3_1_a_handler_without_a_command_is_skipped() {
    // §7.3.1: `command` is required.
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let control = lab.handler("control");
    let control_entry = entry(&plugin, &control, &json!({}));
    session_start(&plugin, &[json!({"args": ["x"]}), json!({}), control_entry]);
    run(&lab, &[&plugin]);
    assert_eq!(control.runs(), 1);
}

#[test]
fn core_8_1_handler_extensions_are_objects_whose_unknown_namespaces_are_not_validated() {
    // §8.1: "A client MUST ignore members of `extensions` for namespaces it does not implement,
    // without validating the contents of their object values."; Appendix A: "Skip only the
    // affected handler if its `extensions` field or a namespace value is not an object".
    let cases = [
        (
            "foreign",
            json!({"extensions": {"com.example.client": {"setting": [true, null]}}}),
        ),
        ("not-object", json!({"extensions": ["com.example.client"]})),
        (
            "member-not-object",
            json!({"extensions": {"com.example.client": "on"}}),
        ),
    ];
    assert_eq!(running(&cases), [true, false, false]);
}

#[test]
fn core_7_3_1_the_command_is_one_bare_or_plugin_relative_token() {
    // §7.3.1: "The `command` field MUST contain a single executable token, not a shell command
    // string. It MUST be either a bare executable name or a plugin-relative path beginning with
    // `./`."; "Clients MUST NOT perform placeholder expansion in `command`."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let names = ["bare", "spaced", "split", "placed", "unprefixed"];
    let handlers: Vec<Handler> = names.iter().map(|name| lab.handler(name)).collect();
    for handler in &handlers {
        plugin.handler(handler, &Says::nothing());
    }
    plugin.script("hooks/my hook", &handlers[1].script(&Says::nothing()));
    session_start(
        &plugin,
        &[
            json!({"command": "sh", "args": ["${PLUGIN_ROOT}/hooks/bare"]}),
            json!({"command": "./hooks/my hook"}),
            json!({"command": "./hooks/split --flag"}),
            json!({"command": "${PLUGIN_ROOT}/hooks/placed"}),
            json!({"command": "hooks/unprefixed"}),
        ],
    );
    run(&lab, &[&plugin]);
    let ran: Vec<bool> = handlers.iter().map(|handler| handler.runs() > 0).collect();
    assert_eq!(ran, [true, true, false, false, false]);
}

#[test]
fn core_4_1_a_handler_command_resolving_outside_the_root_is_skipped() {
    // §4.1: "If a hook handler `command` fails containment, the client MUST treat that handler as
    // invalid under §7.3.2."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let outside = lab.folder("outside");
    let names = ["parent", "through", "linked"];
    let handlers: Vec<Handler> = names.iter().map(|name| lab.handler(name)).collect();
    for handler in &handlers {
        outside.handler(handler, &Says::nothing());
    }
    plugin.link("hooks/linked", &outside.root.join("hooks/linked"));
    let control = lab.handler("control");
    session_start(
        &plugin,
        &[
            json!({"command": "../outside/hooks/parent"}),
            json!({"command": "./hooks/../../outside/hooks/through"}),
            json!({"command": "./hooks/linked"}),
            entry(&plugin, &control, &json!({})),
        ],
    );
    run(&lab, &[&plugin]);
    assert_eq!(control.runs(), 1);
    for handler in &handlers {
        assert_eq!(handler.runs(), 0, "{}", handler.name);
    }
}

#[test]
fn core_7_3_2_a_handler_that_cannot_be_launched_fails_alone() {
    // §7.3.2: "If a handler cannot be launched ... the invocation fails and produces no portable
    // hook result."; §11.3: a failure isolated to a component entry MUST NOT prevent the client
    // from loading independently valid components.
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    plugin.write("hooks/not-executable", "#!/bin/sh\nexit 0\n");
    let control = lab.handler("control");
    let context = Says::always(r#"{"additional_context":"LAUNCHED-CONTEXT"}"#);
    let control_entry = plugin.handler(&control, &context);
    session_start(
        &plugin,
        &[
            json!({"command": "./hooks/missing"}),
            json!({"command": "./hooks/not-executable"}),
            control_entry,
        ],
    );
    let model = answering("Done.");
    ok(&lab.exec(&model, &[&plugin], &[], "go"));
    assert!(said(&model, 0).contains("LAUNCHED-CONTEXT"));
}

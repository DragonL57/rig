//! §7.3.3 command execution and results, and §9 as it bears on hook handlers: every handler of
//! every plugin given the same input, a fresh process in the plugin root, one JSON object on a
//! closed stdin, the output read only as the specification defines it, and the plugin variables.

use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::kit::{
    HOOKS_SCHEMA, Handler, Lab, PLUGIN_SCHEMA, Plugin, Says, bash, conforms, lookup, networked, ok,
};
use crate::common::model::{Model, Reply, said};

const EVENTS: [&str; 5] = [
    "SessionStart",
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "Stop",
];

/// The schema definition of each event's input.
fn definition(event: &str) -> &'static str {
    match event {
        "SessionStart" => "sessionStartInput",
        "UserPromptSubmit" => "userPromptSubmitInput",
        "PreToolUse" => "preToolUseInput",
        "PostToolUse" => "postToolUseInput",
        _ => "stopInput",
    }
}

/// A plugin `dir` with one recording handler per event (no opinion), named `<dir>-<event>`.
fn every_event(lab: &Lab, dir: &str) -> (Plugin, Vec<Handler>) {
    let plugin = lab.plugin(dir);
    let handlers: Vec<Handler> = (EVENTS.iter())
        .map(|event| lab.handler(&format!("{dir}-{event}")))
        .collect();
    let nothing = Says::nothing();
    let entries: Vec<(&str, &Handler, &Says)> = (EVENTS.iter().zip(&handlers))
        .map(|(event, handler)| (*event, handler, &nothing))
        .collect();
    plugin.on(&entries);
    (plugin, handlers)
}

/// A task with one command and an answer, run with `plugins` and `-y`.
fn one_call(lab: &Lab, plugins: &[&Plugin]) {
    let model = Model::start(vec![bash("echo one-call"), Reply::done("Done.")]);
    ok(&lab.exec(&model, plugins, &[], "run it"));
}

#[test]
fn core_7_3_3_every_handler_of_every_plugin_gets_the_same_input() {
    // §7.3.3: "the client MUST invoke every handler for that event that was not skipped under
    // §7.3.2, across all enabled plugins, with the same event input."
    let lab = Lab::new();
    let (first, ones) = every_event(&lab, "first");
    let (second, twos) = every_event(&lab, "second");
    one_call(&lab, &[&first, &second]);
    for ((one, two), event) in ones.iter().zip(&twos).zip(EVENTS) {
        assert_eq!(one.runs(), 1, "{event}");
        assert_eq!(one.inputs(), two.inputs(), "{event}");
    }
}

#[test]
fn core_7_3_3_each_invocation_is_a_fresh_process_in_the_plugin_root() {
    // §7.3.3: "For each hook invocation, the client MUST launch a fresh handler process with the
    // configured `command` and `args`, use the plugin root as its working directory".
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let pre = lab.handler("pre");
    plugin.on(&[("PreToolUse", &pre, &Says::nothing())]);
    let model = Model::start(vec![
        bash("echo one"),
        bash("echo two"),
        bash("echo three"),
        Reply::done("Done."),
    ]);
    ok(&lab.exec(&model, &[&plugin], &[], "run them"));
    let starts = pre.starts();
    assert_eq!(starts.len(), 3);
    let mut pids: Vec<&str> = starts.iter().map(|start| start.get("pid")).collect();
    pids.sort_unstable();
    pids.dedup();
    assert_eq!(pids.len(), 3, "{pids:?}");
    for start in &starts {
        assert_eq!(start.get("cwd"), plugin.path());
    }
}

#[test]
fn core_7_3_3_stdin_holds_one_json_object_and_is_closed() {
    // §7.3.3: "The client MUST write exactly one UTF-8 JSON object, followed only by optional JSON
    // whitespace, to the handler's standard input and then close standard input."
    let lab = Lab::new();
    let (plugin, handlers) = every_event(&lab, "probe");
    one_call(&lab, &[&plugin]);
    for (handler, event) in handlers.iter().zip(EVENTS) {
        assert!(handler.finished(), "{event}: stdin was never closed");
        for raw in handler.raw() {
            let value: Value = serde_json::from_str(&raw).unwrap();
            assert!(value.is_object(), "{event}: {raw}");
        }
    }
}

#[test]
fn core_7_3_3_every_input_carries_the_common_fields() {
    // §7.3.3: every event input includes `hook_event_name`, `session_id` and `cwd`; "It MUST use
    // the same `session_id` for hook invocations it associates with the same root agent
    // session."; "`cwd` MUST be an absolute path. It describes the client working directory for
    // the agent".
    let lab = Lab::new();
    let (plugin, handlers) = every_event(&lab, "probe");
    one_call(&lab, &[&plugin]);
    let mut sessions = vec![];
    for (handler, event) in handlers.iter().zip(EVENTS) {
        let input = &handler.inputs()[0];
        assert_eq!(input["hook_event_name"], event);
        assert_eq!(input["cwd"], lab.work(), "{event}");
        let session = input["session_id"].as_str().unwrap();
        assert!(!session.is_empty(), "{event}");
        sessions.push(session.to_string());
    }
    sessions.dedup();
    assert_eq!(sessions.len(), 1, "{sessions:?}");
}

#[test]
fn core_7_3_3_inputs_hold_only_the_properties_the_specification_defines() {
    // §7.3.3: "In every event-input object whose properties Agent Plugins defines, a client MUST
    // NOT include a property unless it is defined by an Agent Plugins version the client
    // implements." Each input is held to its definition in hooks.schema.json.
    let lab = Lab::new();
    let (plugin, handlers) = every_event(&lab, "probe");
    plugin.servers(&[("weather", &lab.server("weather"))]);
    let patch = "*** Begin Patch\n*** Add File: made.md\n+new\n*** End Patch";
    let model = Model::start(vec![
        bash("echo one"),
        Reply::call("apply_patch", json!({ "input": patch })),
        lookup("weather"),
        Reply::done("Done."),
    ]);
    ok(&lab.exec(&model, &[&plugin], &[], "go"));
    for (handler, event) in handlers.iter().zip(EVENTS) {
        assert!(handler.runs() > 0, "{event}");
        for input in handler.inputs() {
            conforms(definition(event), &input);
        }
    }
}

#[test]
fn core_7_3_3_whitespace_alone_is_no_opinion() {
    // §7.3.3: "no bytes or only JSON whitespace to standard output, expressing no opinion".
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let (quiet, spaces, allow) = (
        lab.handler("quiet"),
        lab.handler("spaces"),
        lab.handler("allow"),
    );
    plugin.on(&[
        ("PreToolUse", &quiet, &Says::nothing()),
        ("PreToolUse", &spaces, &Says::always(" \n\t\r\n ")),
        (
            "PreToolUse",
            &allow,
            &Says::always(r#"{"decision":"allow"}"#),
        ),
    ]);
    let model = Model::start(vec![networked("touch made.txt"), Reply::done("Done.")]);
    ok(&lab.exec(&model, &[&plugin], &[], "make it"));
    assert!(lab.work.join("made.txt").exists(), "{}", said(&model, 1));
}

/// Whether the networked command ran when every PreToolUse handler printed one of `outs` and
/// ended with `code`, each its own handler; invalid output is ignored and the call goes on.
fn runs_when_ignored(outs: &[&str], code: i32) -> bool {
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let handlers: Vec<Handler> = (0..outs.len())
        .map(|at| lab.handler(&format!("out-{at}")))
        .collect();
    let says: Vec<Says> = outs
        .iter()
        .map(|out| Says::always(out).exit(code))
        .collect();
    let entries: Vec<(&str, &Handler, &Says)> = (handlers.iter().zip(&says))
        .map(|(handler, says)| ("PreToolUse", handler, says))
        .collect();
    plugin.on(&entries);
    let model = Model::start(vec![networked("touch made.txt"), Reply::done("Done.")]);
    ok(&lab.exec(&model, &[&plugin], &[], "make it"));
    for handler in &handlers {
        assert_eq!(handler.runs(), 1, "{}", handler.name);
    }
    lab.work.join("made.txt").exists()
}

#[test]
fn core_7_3_3_output_beyond_one_object_is_ignored() {
    // §7.3.3: output beyond one JSON object is invalid and expresses no decision, so the single
    // allow-all mode follows its normal flow and runs the command.
    let outs = [
        "{\"decision\":\"allow\"} and more",
        "{\"decision\":\"allow\"}{\"decision\":\"allow\"}",
        "{\"decision\":\"allow\"}\n{\"decision\":\"allow\"}\n",
        "Allowing.\n{\"decision\":\"allow\"}",
    ];
    assert!(runs_when_ignored(&outs, 0));
}

#[test]
fn core_7_3_3_an_object_outside_the_output_schema_is_ignored() {
    // §7.3.3: "exactly one JSON object satisfying the event's output schema"; "In particular,
    // `{}` is not a no-opinion result." Invalid output is ignored rather than obeyed.
    let outs = [
        "[{\"decision\":\"allow\"}]",
        "{\"decision\":\"allow\",\"why\":\"fine\"}",
        "{\"decision\":\"Allow\"}",
        "\"allow\"",
        "allow",
        "{}",
    ];
    assert!(runs_when_ignored(&outs, 0));
}

#[test]
fn core_7_3_3_a_nonzero_exit_is_a_failure_not_a_decision() {
    // §7.3.3: "A nonzero exit status is a handler failure, not a portable decision." The model
    // never sees the handler's output as a decision, and the call proceeds.
    assert!(runs_when_ignored(&["{\"decision\":\"allow\"}"], 1));
    assert!(runs_when_ignored(&["{\"decision\":\"allow\"}"], 2));
}

#[test]
fn core_7_3_3_the_client_waits_for_a_handler_to_exit() {
    // §7.3.3: the client MUST "wait for the handler to exit or time out before processing its
    // result".
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let slow = lab.handler("slow");
    let says = Says::always(r#"{"additional_context":"SLOW-CONTEXT"}"#).first("/bin/sleep 2");
    plugin.on(&[("SessionStart", &slow, &says)]);
    let model = super::kit::answering("Done.");
    ok(&lab.exec(&model, &[&plugin], &[], "go"));
    assert!(said(&model, 0).contains("SLOW-CONTEXT"));
}

/// A handler that writes `kib` KiB of spaces to `stream` (`1` or `2`) before it answers allow.
fn flooding(stream: u8, kib: usize) -> Says {
    let line = " ".repeat(1023);
    Says::always(r#"{"decision":"allow"}"#).first(&format!(
        "i=0; while [ $i -lt {kib} ]; do printf '%s\\n' '{line}' >&{stream}; i=$((i+1)); done"
    ))
}

#[test]
fn core_7_3_3_standard_error_cannot_keep_a_handler_from_completing() {
    // §7.3.3: the client MUST "ensure that standard error cannot prevent the process from
    // completing".
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let loud = lab.handler("loud");
    plugin.on(&[("PreToolUse", &loud, &flooding(2, 256))]);
    let model = Model::start(vec![bash("echo hi"), Reply::done("Done.")]);
    let started = Instant::now();
    ok(&lab.exec(&model, &[&plugin], &[], "go"));
    assert_eq!(loud.runs(), 1);
    assert!(
        started.elapsed() < Duration::from_secs(30),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn core_7_3_3_standard_output_is_read_while_the_handler_runs() {
    // §7.3.3: the client "MUST consume standard output while the handler runs".
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let wordy = lab.handler("wordy");
    plugin.on(&[("PreToolUse", &wordy, &flooding(1, 256))]);
    let model = Model::start(vec![bash("echo hi"), Reply::done("Done.")]);
    let started = Instant::now();
    ok(&lab.exec(&model, &[&plugin], &[], "go"));
    assert_eq!(wordy.runs(), 1);
    assert!(
        started.elapsed() < Duration::from_secs(30),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn core_9_1_handlers_get_the_plugin_variables() {
    // §9.1: "Clients that launch plugin subprocesses ... MUST provide `PLUGIN_ROOT` and
    // `PLUGIN_DATA` in each subprocess environment. `PLUGIN_ROOT` is the absolute path to the
    // filesystem-resolved plugin root. `PLUGIN_DATA` is the absolute path to a client-managed
    // persistent data directory dedicated to that installed plugin instance."; "the client MUST
    // then set `PLUGIN_ROOT` and `PLUGIN_DATA` ..., replacing any entries with equivalent names".
    let lab = Lab::new();
    let first = lab.plugin("first");
    let second = lab.plugin("second");
    let (one, two) = (lab.handler("one"), lab.handler("two"));
    first.on(&[("SessionStart", &one, &Says::nothing())]);
    second.on(&[("SessionStart", &two, &Says::nothing())]);
    let model = super::kit::answering("Done.");
    let dirs = [first.root.as_path(), second.root.as_path()];
    let mut command = lab.exec_command(&model, &dirs, &[], "go");
    command
        .env("PLUGIN_ROOT", "/bogus-root")
        .env("PLUGIN_DATA", "/bogus-data");
    ok(&lab.run(command));
    let (a, b) = (&one.starts()[0], &two.starts()[0]);
    assert_eq!(a.get("root"), first.path());
    assert_eq!(b.get("root"), second.path());
    for start in [a, b] {
        assert!(
            std::path::Path::new(start.get("data")).is_absolute(),
            "{start:?}"
        );
        assert_ne!(start.get("data"), "/bogus-data");
        assert_eq!(start.get("writable"), "yes", "{start:?}");
    }
    assert_ne!(a.get("data"), b.get("data"));
}

#[test]
fn core_9_1_plugin_data_is_kept_across_plugin_updates() {
    // §9.1: the client "MUST preserve its contents across plugin updates."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let handler = lab.handler("keeper");
    plugin.manifest(&json!({"$schema": PLUGIN_SCHEMA, "name": "probe", "version": "1.0.0"}));
    plugin.on(&[("SessionStart", &handler, &Says::nothing())]);
    ok(&lab.exec(&super::kit::answering("Done."), &[&plugin], &[], "go"));
    plugin.manifest(&json!({"$schema": PLUGIN_SCHEMA, "name": "probe", "version": "1.1.0"}));
    plugin.on(&[(
        "SessionStart",
        &handler,
        &Says::nothing().first(": updated"),
    )]);
    ok(&lab.exec(&super::kit::answering("Done."), &[&plugin], &[], "go"));
    let starts = handler.starts();
    assert_eq!(starts.len(), 2);
    assert_eq!(starts[0].get("state"), "no");
    assert_eq!(starts[1].get("state"), "yes", "{starts:?}");
    assert_eq!(starts[0].get("data"), starts[1].get("data"));
}

#[test]
fn core_9_2_handler_args_expand_the_two_placeholders_and_nothing_else() {
    // §7.3.1: "The `args` field MUST support `${PLUGIN_ROOT}` and `${PLUGIN_DATA}` expansion.";
    // §9.2: "Unrecognized placeholder-like text MUST remain literal."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let handler = lab.handler("expanded");
    let mut entry = plugin.handler(&handler, &Says::nothing());
    let args = [
        "--policy",
        "${PLUGIN_ROOT}/config/tool-policy.json",
        "--state-dir=${PLUGIN_DATA}/tool-policy",
        "$HOME",
        "${HOME}",
        "${PLUGIN_ROOT",
        "${plugin_data}",
    ];
    entry["args"] = json!(args);
    plugin.hooks(&json!({"$schema": HOOKS_SCHEMA, "hooks": {"SessionStart": [entry]}}));
    ok(&lab.exec(&super::kit::answering("Done."), &[&plugin], &[], "go"));
    let start = &handler.starts()[0];
    let (root, data) = (plugin.path(), start.get("data"));
    assert_eq!(
        start.args,
        [
            "--policy".to_string(),
            format!("{root}/config/tool-policy.json"),
            format!("--state-dir={data}/tool-policy"),
            "$HOME".into(),
            "${HOME}".into(),
            "${PLUGIN_ROOT".into(),
            "${plugin_data}".into(),
        ]
    );
}

#[test]
fn core_4_1_5_handler_args_are_opaque_and_passed_apart() {
    // §4.1: "command arguments ... are opaque strings"; §7.3.1: the client "MUST preserve
    // `command` as one token and pass `args` separately."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let handler = lab.handler("opaque");
    let mut entry = plugin.handler(&handler, &Says::nothing());
    let args = [
        "../../etc/hosts",
        "a b",
        "; touch pwned",
        "",
        "$(touch pwned)",
    ];
    entry["args"] = json!(args);
    plugin.hooks(&json!({"$schema": HOOKS_SCHEMA, "hooks": {"SessionStart": [entry]}}));
    ok(&lab.exec(&super::kit::answering("Done."), &[&plugin], &[], "go"));
    let start = &handler.starts()[0];
    assert_eq!(start.get("argc"), "5");
    assert_eq!(start.args, args);
    assert!(!plugin.root.join("pwned").exists());
}

#[test]
fn core_7_3_3_input_is_utf8() {
    // §7.3.3: "The client MUST write exactly one UTF-8 JSON object".
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let handler = lab.handler("prompt");
    plugin.on(&[("UserPromptSubmit", &handler, &Says::nothing())]);
    let prompt = "na\u{ef}ve caf\u{e9} \u{2713} \u{65e5}\u{672c} \u{1f600}";
    ok(&lab.exec(&super::kit::answering("Done."), &[&plugin], &[], prompt));
    let input = &handler.inputs()[0];
    assert!(
        input["prompt"].as_str().unwrap().contains(prompt),
        "{input}"
    );
}

#[test]
fn a_hook_that_could_not_start_is_said_once() {
    // The bug: each call went on as if the guard had agreed, and only the log knew.
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    plugin.script("hooks/guard", "#!/no/such/interpreter\n");
    // The interpreter is not installed: `env` starts, and the hook never does.
    plugin.script("hooks/node", "#!/usr/bin/env no-such-node\n");
    let guards = json!([{"command": "./hooks/guard"}, {"command": "./hooks/node"}]);
    plugin.hooks(&json!({"$schema": HOOKS_SCHEMA, "hooks": {"PreToolUse": guards}}));
    let model = Model::start(vec![bash("true"), bash("true"), Reply::done("Done.")]);
    let output = lab.exec(&model, &[&plugin], &[], "go");
    ok(&output);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let mut told: Vec<&str> = (stderr.lines())
        .filter(|line| line.starts_with("rig: plugin probe"))
        .collect();
    // The hooks of one event run at once.
    told.sort_unstable();
    assert_eq!(
        told,
        [
            "rig: plugin probe: its hook ./hooks/guard did not start (No such file or directory \
             (os error 2)): rig goes on without it",
            "rig: plugin probe: its hook ./hooks/node did not start (exited 127): rig goes on \
             without it",
        ],
        "{stderr}"
    );
}

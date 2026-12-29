//! §7.3.7 `PostToolUse`: after each completed tool result and before the model reads it, with the
//! call's id, input and result; its context in the request after the result; the result profiles.

use serde_json::{Value, json};

use super::kit::{
    CHILD, Lab, MCP_SCHEMA, Says, bash, connect, everything, lookup, ok, program, quoted,
};
use super::pre_tool::operations;
use crate::common::model::{Model, Reply, said};
use crate::common::window::Window;

#[test]
fn core_7_3_7_runs_after_the_result_with_the_calls_id_input_and_result() {
    // §7.3.7: "`PostToolUse` runs when a tool call produces its completed result for the agent";
    // "The client MUST use the same `tool_use_id` for `PreToolUse` and `PostToolUse` events that
    // refer to the same call."; `tool_name`, `tool_input` and `tool_result` are required.
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let (pre, post) = (lab.handler("pre"), lab.handler("post"));
    let early = lab.root.join("early");
    let check = format!(
        "[ -e {} ] || printf early > {}",
        quoted(lab.work.join("post.txt").to_str().unwrap()),
        quoted(early.to_str().unwrap())
    );
    plugin.on(&[
        ("PreToolUse", &pre, &Says::nothing()),
        ("PostToolUse", &post, &Says::nothing().first(&check)),
    ]);
    let arguments = json!({"command": "touch post.txt && echo POST-OUTPUT-MARK"});
    let model = Model::start(vec![
        Reply::call("bash", arguments.clone()),
        Reply::done("Done."),
    ]);
    ok(&lab.exec(&model, &[&plugin], &["-y"], "go"));
    assert!(!early.exists(), "PostToolUse ran before the call ended");
    let (before, after) = (&pre.inputs()[0], &post.inputs()[0]);
    assert_eq!(after["hook_event_name"], "PostToolUse");
    assert_eq!(after["tool_use_id"], before["tool_use_id"]);
    assert_eq!(after["tool_name"], "bash");
    assert_eq!(after["tool_input"], arguments);
    assert!(
        after["tool_result"]
            .to_string()
            .contains("POST-OUTPUT-MARK"),
        "{after}"
    );
}

#[test]
fn core_7_3_7_its_context_is_in_the_request_after_the_result() {
    // §7.3.7: "Before continuing the agent from the associated tool result, the client MUST
    // include the content of every successfully returned `additional_context` value".
    let lab = Lab::new();
    let first = lab.plugin("first");
    let second = lab.plugin("second");
    let (a, b) = (lab.handler("a"), lab.handler("b"));
    first.on(&[(
        "PostToolUse",
        &a,
        &Says::always(r#"{"additional_context":"Run the integration tests before finishing."}"#),
    )]);
    second.on(&[(
        "PostToolUse",
        &b,
        &Says::always(r#"{"additional_context":"POST-BETA"}"#),
    )]);
    let model = Model::start(vec![bash("echo tested"), Reply::done("Done.")]);
    ok(&lab.exec(&model, &[&first, &second], &["-y"], "test it"));
    assert!(!said(&model, 0).contains("POST-BETA"));
    let after = said(&model, 1);
    assert!(
        after.contains("Run the integration tests before finishing."),
        "{after}"
    );
    assert!(after.contains("POST-BETA"), "{after}");
}

#[test]
fn core_7_3_7_the_shell_result_has_the_output_and_the_exit_code() {
    // §7.3.7, shell result: "`output` contains the returned standard output and standard error as
    // one string."; "A completed command with a nonzero exit code uses this same result
    // representation"; an emitted profile uses the input projection of §7.3.6.
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let post = lab.handler("post");
    plugin.on(&[("PostToolUse", &post, &Says::nothing())]);
    let command = "echo OUT-MARK; echo ERR-MARK >&2; exit 3";
    let model = Model::start(vec![bash(command), Reply::done("Done.")]);
    ok(&lab.exec(&model, &[&plugin], &["-y"], "go"));
    let profile = &post.inputs()[0]["tool_profile"];
    assert_eq!(profile["name"], "shell", "{profile}");
    assert_eq!(profile["input"], json!({ "command": command }));
    assert_eq!(profile["result"]["exit_code"], 3, "{profile}");
    let output = profile["result"]["output"].as_str().unwrap();
    assert!(
        output.contains("OUT-MARK") && output.contains("ERR-MARK"),
        "{profile}"
    );
}

#[test]
fn core_7_3_7_the_file_modification_result_is_empty_or_an_error() {
    // §7.3.7, file modification result: "a successful `result` MUST be an empty object"; "For a
    // failure of the requested modification operation ... `result` MUST instead be a closed
    // object containing only `error`, a string carrying the returned failure diagnostic."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let post = lab.handler("post");
    plugin.on(&[("PostToolUse", &post, &Says::nothing())]);
    let failing = "*** Begin Patch\n*** Update File: missing.ts\n@@\n-a\n+b\n*** End Patch";
    let model = Model::start(vec![
        Reply::create("made.ts", "made"),
        Reply::call("apply_patch", json!({ "input": failing })),
        Reply::done("Done."),
    ]);
    ok(&lab.exec(&model, &[&plugin], &["-y"], "go"));
    let inputs = post.inputs();
    assert_eq!(inputs.len(), 2);
    let made = lab.work.join("made.ts").to_str().unwrap().to_string();
    let ok_profile = &inputs[0]["tool_profile"];
    assert_eq!(
        operations(ok_profile),
        [json!({"kind": "write", "path": made}).to_string()].into()
    );
    assert_eq!(ok_profile["result"], json!({}));
    let failed = &inputs[1]["tool_profile"];
    assert_eq!(failed["name"], "file.modify");
    let result = failed["result"].as_object().unwrap();
    assert_eq!(result.keys().collect::<Vec<_>>(), ["error"], "{failed}");
    assert!(!result["error"].as_str().unwrap().is_empty());
}

#[test]
fn core_7_3_7_a_denied_call_does_not_reach_it() {
    // §7.3.7: "A call denied before execution ... does not reach this event."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let (pre, post) = (lab.handler("pre"), lab.handler("post"));
    plugin.on(&[
        (
            "PreToolUse",
            &pre,
            &Says::when("forbidden", r#"{"decision":"deny","reason":"No."}"#),
        ),
        ("PostToolUse", &post, &Says::nothing()),
    ]);
    let model = Model::start(vec![
        bash("echo forbidden"),
        bash("echo permitted"),
        Reply::done("Done."),
    ]);
    ok(&lab.exec(&model, &[&plugin], &["-y"], "go"));
    let (befores, afters) = (pre.inputs(), post.inputs());
    assert_eq!(befores.len(), 2);
    assert_eq!(afters.len(), 1);
    assert_eq!(afters[0]["tool_use_id"], befores[1]["tool_use_id"]);
    assert_eq!(afters[0]["tool_input"]["command"], "echo permitted");
}

#[test]
fn core_7_3_7_each_call_has_its_own_id() {
    // §7.3.7: `tool_use_id` is an "Opaque identifier for the completed tool call, unique within
    // the session."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let (pre, post) = (lab.handler("pre"), lab.handler("post"));
    plugin.on(&[
        ("PreToolUse", &pre, &Says::nothing()),
        ("PostToolUse", &post, &Says::nothing()),
    ]);
    let model = Model::start(vec![
        bash("echo one"),
        bash("echo one"),
        bash("echo two"),
        Reply::done("Done."),
    ]);
    ok(&lab.exec(&model, &[&plugin], &["-y"], "go"));
    let ids = |inputs: Vec<Value>| -> Vec<String> {
        (inputs.iter())
            .map(|input| input["tool_use_id"].as_str().unwrap().to_string())
            .collect()
    };
    let (befores, afters) = (ids(pre.inputs()), ids(post.inputs()));
    assert_eq!(befores, afters);
    let mut unique = afters.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), 3, "{afters:?}");
}

#[test]
fn core_7_3_7_a_failed_handler_does_not_hold_the_agent() {
    // §7.3.7: "A failed invocation contributes no context and MUST NOT by itself prevent the agent
    // from continuing."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let post = lab.handler("post");
    let says = Says::always(r#"{"additional_context":"FAILED-POST-CONTEXT"}"#).exit(1);
    plugin.on(&[("PostToolUse", &post, &says)]);
    let model = Model::start(vec![bash("echo hi"), Reply::done("Carried on.")]);
    let out = lab.exec(&model, &[&plugin], &["-y"], "go");
    ok(&out);
    assert_eq!(post.runs(), 1);
    assert_eq!(model.requests().len(), 2);
    assert!(!everything(&model).contains("FAILED-POST-CONTEXT"));
}

#[test]
fn core_7_3_7_it_runs_for_a_subagent_call_and_its_context_reaches_the_subagent() {
    // §7.3.7: "The event applies to every root-agent or subagent tool call"; "For a subagent tool
    // call, this is the subagent's context."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let post = lab.handler("post");
    let says = Says::when(
        "child-call",
        r#"{"additional_context":"CHILD-POST-CONTEXT"}"#,
    );
    plugin.on(&[("PostToolUse", &post, &says)]);
    let model = Model::start(vec![
        Reply::call(
            "agents",
            json!({"action": "spawn", "task": "Check the build.", "name": "scout"}),
        ),
        Reply::only_for(CHILD, bash("echo child-call")),
        Reply::only_for(CHILD, Reply::done("Checked.")),
    ]);
    ok(&lab.exec(&model, &[&plugin], &["-y"], "start scout"));
    let requests = model.requests();
    let reached = (requests.iter())
        .map(Value::to_string)
        .any(|text| text.contains(CHILD) && text.contains("CHILD-POST-CONTEXT"));
    assert!(reached, "{}", everything(&model));
}

#[test]
fn core_7_3_7_an_mcp_result_is_the_call_tool_result() {
    // §7.3.7, MCP result: "For the `mcp` profile, `result` MUST be the completed MCP
    // `CallToolResult` object, without its JSON-RPC response envelope."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let post = lab.handler("post");
    plugin.on(&[("PostToolUse", &post, &Says::nothing())]);
    let server = lab.server("weather");
    plugin.servers(&[("weather", &server)]);
    let model = Model::start(vec![lookup("weather"), Reply::done("Done.")]);
    ok(&lab.exec(&model, &[&plugin], &["-y"], "go"));
    // The listing of a server not met before, the call, then the program they were made by.
    let inputs = post.inputs();
    assert_eq!(inputs.len(), 3);
    for at in [0, 2] {
        assert!(inputs[at].get("tool_profile").is_none(), "{}", inputs[at]);
    }
    assert!(
        inputs[1]["tool_result"]
            .to_string()
            .contains(&server.reply())
    );
    let profile = &inputs[1]["tool_profile"];
    assert_eq!(profile["name"], "mcp", "{}", inputs[1]);
    assert_eq!(
        profile["input"],
        json!({"name": "lookup", "arguments": {"q": "weather"}})
    );
    assert_eq!(profile["result"], server.result());
}

/// A run whose model calls `tool` of a plugin's remote server whose `X-Tenant` header is
/// `tenant`; the `PostToolUse` input of that call.
fn remote_call(tool: &str, tenant: &str) -> Value {
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let post = lab.handler("post");
    plugin.on(&[("PostToolUse", &post, &Says::nothing())]);
    let window = Window::start();
    let entry = json!({"type": "streamable-http", "url": window.address,
        "headers": {"X-Tenant": tenant}});
    plugin.mcp(&json!({"$schema": MCP_SCHEMA, "mcpServers": {"window": entry}}));
    let call = program(&format!("await window.{tool}()"));
    let model = Model::start(vec![call, Reply::done("Done.")]);
    ok(&lab.exec(&model, &[&plugin], &["-y"], "go"));
    // Its server listed first, and the program ended last.
    let mut inputs = post.inputs();
    assert_eq!(inputs.len(), 3, "{inputs:?}");
    inputs.remove(1)
}

#[test]
fn core_7_3_7_an_mcp_error_result_is_a_completed_result() {
    // §7.3.7, MCP result: "A result with `isError: true` is a completed tool result and reaches
    // this event."; its fields "retain their MCP-defined meanings, including ... `isError`".
    let input = remote_call("fail", "tenant-a");
    let expected = json!({"content": [{"type": "text", "text": "WINDOW-FAILED"}], "isError": true});
    assert_eq!(input["tool_profile"]["result"], expected, "{input}");
}

#[test]
fn core_7_3_7_an_mcp_result_is_the_one_returned_to_the_agent() {
    // §7.3.7, MCP result: "`result` MUST be the completed MCP `CallToolResult` object returned to
    // the agent ... When the client limits, removes, or replaces parts of the server's result
    // before returning it to the agent, `result` reflects those changes". rig takes a server's
    // header values out of what it returns, so the hook reads the result without them.
    let tenant = "tenant-key-7Qx2";
    let input = remote_call("echo", tenant);
    let result = &input["tool_profile"]["result"];
    let text = result["content"][0]["text"].as_str().unwrap_or_default();
    assert!(text.starts_with("tenant "), "{result}");
    assert!(!text.contains(tenant), "{result}");
    assert!(!input.to_string().contains(tenant), "{input}");
}

#[test]
fn core_7_3_7_listing_an_mcp_servers_tools_has_no_profile() {
    // §7.3.6: the `mcp` profile applies to a `tools/call`; listing a server's tools is no such
    // call, so it has none, though its PostToolUse runs, as the program's that asks for it does.
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let post = lab.handler("post");
    plugin.on(&[("PostToolUse", &post, &Says::nothing())]);
    let server = lab.server("weather");
    plugin.servers(&[("weather", &server)]);
    let model = Model::start(vec![connect("weather"), Reply::done("Done.")]);
    ok(&lab.exec(&model, &[&plugin], &["-y"], "go"));
    let inputs = post.inputs();
    assert_eq!(inputs.len(), 2, "{inputs:?}");
    for input in &inputs {
        assert_eq!(input["tool_name"], "mcp", "{input}");
        assert!(input.get("tool_profile").is_none(), "{input}");
    }
}

#[test]
fn core_7_3_7_a_call_the_client_refused_never_reaches_it() {
    // §7.3.7: a call denied before it ran produced no completed result, so no `PostToolUse` runs
    // for it; one that ran and failed still does.
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let post = lab.handler("post");
    plugin.on(&[("PostToolUse", &post, &Says::nothing())]);
    let model = Model::start(vec![
        bash("touch refused.txt"),
        bash("exit 4"),
        Reply::done("Done."),
    ]);
    ok(&lab.exec(&model, &[&plugin], &["--deny", "bash(touch *)"], "go"));
    assert!(!lab.work.join("refused.txt").exists());
    let inputs = post.inputs();
    assert_eq!(inputs.len(), 1, "{inputs:?}");
    assert_eq!(inputs[0]["tool_input"]["command"], "exit 4");
}

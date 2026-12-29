//! §7.3.6 `PreToolUse`: before every tool call, root or subagent, and before the gate asks
//! anyone; `deny` refuses the call with its reason to the model, `allow` settles only the
//! discretionary permission; the portable profiles. Host choices: `tool_name` is rig's own,
//! `tool_input` the call's arguments as the model sent them, `tool_profile` the shell profile for
//! `bash` and the file-modification profile for `apply_patch`, omitted for the other tools.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use super::kit::{CHILD, Lab, Says, bash, escalated, everything, lookup, ok, program};
use super::lane::Acp;
use crate::common::model::{Model, Reply, said};

const ALLOW: &str = r#"{"decision":"allow"}"#;

fn deny(reason: &str) -> String {
    json!({"decision": "deny", "reason": reason}).to_string()
}

#[test]
fn core_7_3_6_runs_before_each_call_with_its_native_name_and_input() {
    // §7.3.6: "`PreToolUse` runs after the client has determined a tool call's name and input,
    // but before it ... begins executing the tool."; `tool_use_id`, `tool_name`, `tool_input` are
    // required. Host choice: `tool_input` is the call's arguments as the model sent them.
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let pre = lab.handler("pre");
    // The handler sees whether the command already ran.
    let says = Says::nothing().first(&format!(
        "[ -e {} ] && printf ran > {}",
        super::kit::quoted(lab.work.join("ran.txt").to_str().unwrap()),
        super::kit::quoted(lab.root.join("too-late").to_str().unwrap())
    ));
    plugin.on(&[("PreToolUse", &pre, &says)]);
    let arguments = json!({"command": "touch ran.txt"});
    let model = Model::start(vec![
        Reply::call("bash", arguments.clone()),
        Reply::done("Done."),
    ]);
    ok(&lab.exec(&model, &[&plugin], &["-y"], "go"));
    assert!(lab.work.join("ran.txt").exists());
    assert!(
        !lab.root.join("too-late").exists(),
        "the hook ran after the command"
    );
    let input = &pre.inputs()[0];
    assert_eq!(input["hook_event_name"], "PreToolUse");
    assert_eq!(input["tool_name"], "bash");
    assert_eq!(input["tool_input"], arguments);
    assert!(!input["tool_use_id"].as_str().unwrap().is_empty());
}

#[test]
fn core_7_3_6_deny_refuses_the_call_and_the_model_reads_why() {
    // §7.3.6: "When a tool call is denied, the client MUST make at least one returned denial
    // reason available to the requesting agent as an explanation of why the call did not
    // execute". Host choice: the model receives the failure with the hook's reason.
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let pre = lab.handler("pre");
    let reason = "Commands that publish packages are not permitted.";
    plugin.on(&[("PreToolUse", &pre, &Says::always(&deny(reason)))]);
    let model = Model::start(vec![bash("touch published.txt"), Reply::done("Done.")]);
    ok(&lab.exec(&model, &[&plugin], &["-y"], "publish"));
    assert!(!lab.work.join("published.txt").exists());
    assert!(said(&model, 1).contains(reason), "{}", said(&model, 1));
}

#[test]
fn host_7_3_6_the_commands_a_split_names_are_calls_the_hooks_see() {
    // §7.3.6: "before every tool call". Host choice: the commands named in a `split` (a part's
    // check, the check of the whole) and those that read a part's files run as `bash` calls of
    // their own, so a hook that judges commands judges these too, and what it denies does not run.
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let pre = lab.handler("pre");
    let whole = r#""command":"touch whole""#;
    plugin.on(&[(
        "PreToolUse",
        &pre,
        &Says::when(whole, &deny("Not the whole.")),
    )]);
    let part = |name: &str| {
        let (file, check) = (format!("{name}.txt"), format!("grep done {name}.txt"));
        json!({"name": name, "files": [file], "check": check})
    };
    let write = |name: &str| {
        let reply = Reply::create(&format!("{name}.txt"), "done");
        Reply::only_for(&format!("You are `{name}`,"), reply)
    };
    let split = json!({
        "action": "split", "task": "write it", "parts": [part("a"), part("b")], "then": "touch whole",
    });
    let ends = Reply::only_for("All the parts have ended", Reply::done("Done."));
    let model = Model::start(vec![
        Reply::call("agents", split),
        write("a"),
        write("b"),
        ends,
    ]);
    ok(&lab.exec(&model, &[&plugin], &["-y"], "go"));
    let inputs = pre.inputs();
    let mut commands: Vec<&str> = (inputs.iter())
        .filter(|input| input["tool_name"] == "bash")
        .map(|input| input["tool_input"]["command"].as_str().unwrap())
        .collect();
    commands.sort_unstable();
    let twice = ["grep done a.txt"; 2]
        .into_iter()
        .chain(["grep done b.txt"; 2]);
    let seen: Vec<&str> = ["cat -- a.txt", "cat -- b.txt"]
        .into_iter()
        .chain(twice)
        .chain(["touch whole"])
        .collect();
    assert_eq!(commands, seen);
    assert!(!lab.work.join("whole").exists());
    assert!(
        said(&model, 3).contains("Not the whole."),
        "{}",
        said(&model, 3)
    );
}

#[test]
fn core_7_3_6_a_denied_patch_changes_nothing() {
    // §7.3.6: "If any handler returns `deny`, the tool call is denied."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let pre = lab.handler("pre");
    plugin.on(&[("PreToolUse", &pre, &Says::always(&deny("No new files.")))]);
    let model = Model::start(vec![
        Reply::create("blocked.md", "text"),
        Reply::done("Done."),
    ]);
    ok(&lab.exec(&model, &[&plugin], &["-y"], "write it"));
    assert!(!lab.work.join("blocked.md").exists());
    assert!(
        said(&model, 1).contains("No new files."),
        "{}",
        said(&model, 1)
    );
}

#[test]
fn core_7_3_6_allow_settles_what_would_be_refused_for_want_of_an_answer() {
    // §7.3.6: "if any handler returns `allow` ... the client treats discretionary permission for
    // that tool call as satisfied without requesting it separately." Host choice: a command that
    // would be asked, or refused for lack of an answer, runs.
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let pre = lab.handler("pre");
    plugin.on(&[("PreToolUse", &pre, &Says::always(ALLOW))]);
    let model = Model::start(vec![escalated("touch made.txt"), Reply::done("Done.")]);
    ok(&lab.exec(&model, &[&plugin], &[], "make it"));
    assert!(lab.work.join("made.txt").exists(), "{}", said(&model, 1));
}

#[test]
fn core_7_3_6_allow_never_overrides_a_deny_rule() {
    // §7.3.6: "The client MUST NOT use `allow` to override a denial from ... an applicable client
    // or organization policy".
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let pre = lab.handler("pre");
    plugin.on(&[("PreToolUse", &pre, &Says::always(ALLOW))]);
    let model = Model::start(vec![escalated("touch made.txt"), Reply::done("Done.")]);
    let extra = ["--deny", "bash(touch *)"];
    ok(&lab.exec(&model, &[&plugin], &extra, "make it"));
    assert_eq!(pre.runs(), 1);
    assert!(!lab.work.join("made.txt").exists());
}

#[test]
fn core_7_3_6_allow_never_widens_the_sandbox() {
    // §7.3.6: "The client MUST NOT use `allow` to override a denial from ... a sandbox or
    // capability boundary". Plan mode runs commands in the read-only sandbox.
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let pre = lab.handler("pre");
    plugin.on(&[("PreToolUse", &pre, &Says::always(ALLOW))]);
    let model = Model::start(vec![bash("echo x > made.txt"), Reply::done("Done.")]);
    ok(&lab.exec(&model, &[&plugin], &["--mode", "plan"], "make it"));
    assert_eq!(pre.runs(), 1);
    assert!(!lab.work.join("made.txt").exists());
}

#[test]
fn core_7_3_6_deny_wins_over_allow() {
    // §7.3.6: "1. If any handler returns `deny`, the tool call is denied. 2. Otherwise, if any
    // handler returns `allow` ..."
    let lab = Lab::new();
    let first = lab.plugin("first");
    let second = lab.plugin("second");
    let (allow, refuse) = (lab.handler("allow"), lab.handler("deny"));
    first.on(&[("PreToolUse", &allow, &Says::always(ALLOW))]);
    second.on(&[(
        "PreToolUse",
        &refuse,
        &Says::always(&deny("Second plugin says no.")),
    )]);
    let model = Model::start(vec![bash("touch made.txt"), Reply::done("Done.")]);
    ok(&lab.exec(&model, &[&first, &second], &["-y"], "make it"));
    assert!(!lab.work.join("made.txt").exists());
    assert!(said(&model, 1).contains("Second plugin says no."));
}

#[test]
fn core_7_3_6_a_failing_handler_never_lets_a_denied_call_through() {
    // §7.3.6: "Failure handling MUST NOT cause a tool call denied by a successful handler to
    // proceed."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let (failing, refuse) = (lab.handler("failing"), lab.handler("deny"));
    plugin.on(&[
        ("PreToolUse", &failing, &Says::always(ALLOW).exit(4)),
        (
            "PreToolUse",
            &refuse,
            &Says::always(&deny("Refused here.")).first("/bin/sleep 1"),
        ),
    ]);
    let model = Model::start(vec![bash("touch made.txt"), Reply::done("Done.")]);
    ok(&lab.exec(&model, &[&plugin], &["-y"], "make it"));
    assert_eq!(failing.runs(), 1);
    assert!(!lab.work.join("made.txt").exists());
}

#[test]
fn core_7_3_6_no_opinion_follows_the_normal_flow() {
    // §7.3.6: "3. Otherwise, the hooks component expresses no opinion and the client follows its
    // normal permission flow."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let pre = lab.handler("pre");
    plugin.on(&[("PreToolUse", &pre, &Says::nothing())]);
    let refused = Model::start(vec![escalated("touch asked.txt"), Reply::done("Done.")]);
    ok(&lab.exec(&refused, &[&plugin], &[], "make it"));
    assert!(!lab.work.join("asked.txt").exists());
    let allowed = Model::start(vec![escalated("touch yes.txt"), Reply::done("Done.")]);
    ok(&lab.exec(&allowed, &[&plugin], &["-y"], "make it"));
    assert!(lab.work.join("yes.txt").exists());
    assert_eq!(pre.runs(), 2);
}

#[test]
fn core_7_3_6_it_runs_for_a_subagent_call_and_its_deny_holds_there() {
    // §7.3.6: "The event applies to every root-agent or subagent tool call that the client
    // mediates and can intercept at that point."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let pre = lab.handler("pre");
    let says = Says::when("child-made", &deny("Children may not write."));
    plugin.on(&[("PreToolUse", &pre, &says)]);
    let model = Model::start(vec![
        Reply::call(
            "agents",
            json!({"action": "spawn", "task": "Check the build.", "name": "scout"}),
        ),
        Reply::only_for(CHILD, bash("touch child-made.txt")),
        Reply::only_for(CHILD, Reply::done("Could not write.")),
    ]);
    ok(&lab.exec(&model, &[&plugin], &["-y"], "start scout"));
    assert!(everything(&model).contains(CHILD), "the agent ran");
    let seen = pre.inputs();
    assert!(
        seen.iter()
            .any(|input| input["tool_input"]["command"] == "touch child-made.txt"),
        "{seen:?}"
    );
    assert!(!lab.work.join("child-made.txt").exists());
}

#[test]
fn core_7_3_6_the_shell_profile_is_the_exact_command() {
    // §7.3.6, shell profile: "`command` MUST be the complete command source string that the
    // client would cause the shell to interpret for the pending call if it proceeds unchanged."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let pre = lab.handler("pre");
    plugin.on(&[("PreToolUse", &pre, &Says::nothing())]);
    let command = "printf '%s\\n' \"a  b\" | wc -c\necho 'done'";
    let model = Model::start(vec![bash(command), Reply::done("Done.")]);
    ok(&lab.exec(&model, &[&plugin], &["-y"], "go"));
    let input = &pre.inputs()[0];
    assert_eq!(
        input["tool_profile"],
        json!({"name": "shell", "input": {"command": command}})
    );
}

/// The operations of a `file.modify` profile, as a set.
pub(super) fn operations(profile: &Value) -> BTreeSet<String> {
    assert_eq!(profile["name"], "file.modify", "{profile}");
    (profile["input"]["operations"].as_array().unwrap().iter())
        .map(Value::to_string)
        .collect()
}

#[test]
fn core_7_3_6_the_file_modification_profile_lists_every_operation() {
    // §7.3.6, file modification profile: "`operations` MUST include an entry for each combination
    // of operation kind and associated path or paths requested by the pending call."; "When a
    // single requested file modification both edits and moves the same file, the client MUST
    // include corresponding `edit` and `move` entries, and `edit.path` MUST equal `move.from`.";
    // "Every `path`, `from`, and `to` value MUST be the absolute filesystem path".
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let pre = lab.handler("pre");
    plugin.on(&[("PreToolUse", &pre, &Says::nothing())]);
    std::fs::write(lab.work.join("old.ts"), "old\n").unwrap();
    std::fs::write(lab.work.join("unused.ts"), "unused\n").unwrap();
    let patch = "*** Begin Patch\n*** Add File: new.ts\n+new\n\
                 *** Update File: old.ts\n*** Move to: renamed.ts\n@@\n-old\n+changed\n\
                 *** Delete File: unused.ts\n*** End Patch";
    let arguments = json!({ "input": patch });
    let model = Model::start(vec![
        Reply::call("apply_patch", arguments.clone()),
        Reply::done("Done."),
    ]);
    ok(&lab.exec(&model, &[&plugin], &["-y"], "change them"));
    let input = &pre.inputs()[0];
    assert_eq!(input["tool_name"], "apply_patch");
    assert_eq!(input["tool_input"], arguments);
    let at = |name: &str| lab.work.join(name).to_str().unwrap().to_string();
    let expected: BTreeSet<String> = [
        json!({"kind": "write", "path": at("new.ts")}),
        json!({"kind": "edit", "path": at("old.ts")}),
        json!({"kind": "move", "from": at("old.ts"), "to": at("renamed.ts")}),
        json!({"kind": "delete", "path": at("unused.ts")}),
    ]
    .iter()
    .map(Value::to_string)
    .collect();
    assert_eq!(operations(&input["tool_profile"]), expected);
}

#[test]
fn core_7_3_6_other_tools_carry_no_profile() {
    // §7.3.6: "When it determines that a profile applies, it MUST include the corresponding
    // `tool_profile`; otherwise, it MUST omit `tool_profile`." Host choice: omitted for `ask`,
    // `agents` and `jobs`.
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let pre = lab.handler("pre");
    plugin.on(&[("PreToolUse", &pre, &Says::nothing())]);
    let arguments = json!({"action": "spawn", "task": "Check the build.", "name": "scout"});
    let model = Model::start(vec![
        Reply::call("agents", arguments.clone()),
        Reply::only_for(CHILD, Reply::done("The build passes.")),
    ]);
    ok(&lab.exec(&model, &[&plugin], &["-y"], "start scout"));
    let inputs = pre.inputs();
    let spawn = inputs
        .iter()
        .find(|input| input["tool_name"] == "agents")
        .unwrap();
    assert_eq!(spawn["tool_input"], arguments);
    assert!(spawn.get("tool_profile").is_none(), "{spawn}");
}

#[test]
fn core_7_3_6_an_mcp_call_is_never_given_the_shell_profile() {
    // §7.3.6: the shell profile "applies to a non-MCP tool whose defined operation is to have an
    // operating-system command shell interpret a command string"; the `mcp` profile "applies to a
    // pending call that the client would send as an MCP `tools/call` request", with `name` and
    // `arguments` identical to the request's.
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let pre = lab.handler("pre");
    plugin.on(&[("PreToolUse", &pre, &Says::nothing())]);
    let server = lab.server("weather");
    plugin.servers(&[("weather", &server)]);
    let model = Model::start(vec![lookup("weather"), Reply::done("Done.")]);
    ok(&lab.exec(&model, &[&plugin], &["-y"], "go"));
    assert!(said(&model, 1).contains(&server.reply()));
    // The program, then the listing of a server not met before, neither such a request; then the
    // call.
    let inputs = pre.inputs();
    assert_eq!(inputs.len(), 3);
    for input in &inputs[..2] {
        assert!(input.get("tool_profile").is_none(), "{input}");
    }
    assert_eq!(inputs[1]["tool_input"], json!({"server": "weather"}));
    let expected = json!({"name": "mcp",
        "input": {"name": "lookup", "arguments": {"q": "weather"}}});
    assert_eq!(inputs[2]["tool_profile"], expected, "{}", inputs[2]);
}

#[test]
fn core_7_3_6_an_mcp_call_without_arguments_profiles_them_empty() {
    // §7.3.6, MCP tool profile: "when the request omits `arguments`, the profile value MUST be an
    // empty object"; a program that gives none, or null, sends none.
    for call in [
        "print(await weather.lookup())",
        "print(await weather.lookup(null))",
    ] {
        let lab = Lab::new();
        let plugin = lab.plugin("probe");
        let pre = lab.handler("pre");
        plugin.on(&[("PreToolUse", &pre, &Says::nothing())]);
        let server = lab.server("weather");
        plugin.servers(&[("weather", &server)]);
        let model = Model::start(vec![program(call), Reply::done("Done.")]);
        ok(&lab.exec(&model, &[&plugin], &["-y"], "go"));
        let answer = said(&model, 1);
        assert!(answer.contains(&server.reply()), "{call}: {answer}");
        let input = &pre.inputs()[2];
        let native = json!({"server": "weather", "tool": "lookup", "arguments": {}});
        assert_eq!(input["tool_input"], native, "{call}");
        let expected = json!({"name": "mcp", "input": {"name": "lookup", "arguments": {}}});
        assert_eq!(input["tool_profile"], expected, "{call}: {input}");
    }
}

#[test]
fn core_7_3_6_it_settles_the_call_before_the_client_is_asked() {
    // §7.3.6: "before it requests any discretionary permission that the hook result could
    // satisfy". Host choice: PreToolUse runs before the gate asks anyone; in an ACP session that
    // is the client's permission request.
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let pre = lab.handler("pre");
    let says = Says::when("acp-allowed", ALLOW).or_when("acp-denied", &deny("Not in ACP."));
    plugin.on(&[("PreToolUse", &pre, &says)]);
    let model = Model::start(vec![
        escalated("touch acp-allowed.txt"),
        Reply::done("Made."),
        escalated("touch acp-denied.txt"),
        Reply::done("Refused."),
    ]);
    let mut acp = Acp::start(&lab, &model, &[&plugin], &[]);
    let session = acp.new_session();
    let allowed = acp.prompt(&session, "make the allowed file");
    let denied = acp.prompt(&session, "make the denied file");
    acp.finish();
    assert_eq!(pre.runs(), 2);
    assert_eq!(allowed.permissions, 0, "allow asked the client");
    assert_eq!(denied.permissions, 0, "deny asked the client");
    assert!(lab.work.join("acp-allowed.txt").exists());
    assert!(!lab.work.join("acp-denied.txt").exists());
}

#[test]
fn core_7_3_6_a_cut_call_is_hooked_as_it_is_carried_out() {
    // §7.3.6: "The client MUST emit `PreToolUse` after applying any client-side transformation
    // that changes the pending call's name or input ... so that handlers receive the call that
    // would be dispatched. If the call changes after a handler returned `allow`, that `allow`
    // describes a different call"; §7.3.7: the input the call ran with. Host choice (B7): a patch
    // the output limit cut off is carried out as the patch of its whole sections.
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let (pre, post) = (lab.handler("pre"), lab.handler("post"));
    plugin.on(&[
        ("PreToolUse", &pre, &Says::nothing()),
        ("PostToolUse", &post, &Says::nothing()),
    ]);
    let written =
        r#"{"input": "*** Begin Patch\n*** Add File: first.md\n+one\n*** Add File: second.md\n+tw"#;
    let model = Model::start(vec![
        Reply::cut("apply_patch", written),
        Reply::done("Done."),
    ]);
    ok(&lab.exec(&model, &[&plugin], &["-y"], "go"));
    assert!(lab.work.join("first.md").exists());
    assert!(!lab.work.join("second.md").exists());
    let (pres, posts) = (pre.inputs(), post.inputs());
    assert_eq!((pres.len(), posts.len()), (1, 1), "{pres:?} {posts:?}");
    let input = pres[0]["tool_input"].to_string();
    assert!(input.contains("first.md"), "{input}");
    assert!(
        !input.contains("second.md"),
        "the hook was shown what never ran: {input}"
    );
    let operations = &pres[0]["tool_profile"]["input"]["operations"];
    assert_eq!(operations.as_array().map(Vec::len), Some(1), "{operations}");
    assert_eq!(posts[0]["tool_input"], pres[0]["tool_input"]);
}

#[test]
fn core_7_3_6_a_cut_call_nothing_of_which_runs_reaches_no_hook() {
    // §7.3.6-7: the hooks see a call that would be dispatched and a completed result; a command
    // the output limit cut off is never run (B7), so neither event runs for it.
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let (pre, post) = (lab.handler("pre"), lab.handler("post"));
    plugin.on(&[
        ("PreToolUse", &pre, &Says::nothing()),
        ("PostToolUse", &post, &Says::nothing()),
    ]);
    let written = r#"{"command": "touch made && rm -r buil"#;
    let model = Model::start(vec![Reply::cut("bash", written), Reply::done("Done.")]);
    ok(&lab.exec(&model, &[&plugin], &["-y"], "go"));
    assert!(!lab.work.join("made").exists());
    assert!(said(&model, 1).contains("cut off"), "{}", said(&model, 1));
    assert_eq!((pre.inputs().len(), post.inputs().len()), (0, 0));
}

#[test]
fn core_7_3_6_the_file_profile_names_every_file_the_patch_changes() {
    // §7.3.6, file.modify: the profile's `operations` are the file modifications the call
    // requests, all of them. The patch reads a header with spaces before it as a header, so the
    // profile does too: a hook sees every file the patch writes.
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let pre = lab.handler("pre");
    plugin.on(&[("PreToolUse", &pre, &Says::nothing())]);
    let patch = "*** Begin Patch\n*** Add File: plain.md\n+a\n  *** Add File: indented.md\n+b\n*** End Patch";
    let model = Model::start(vec![
        Reply::call("apply_patch", json!(patch)),
        Reply::done("Done."),
    ]);
    ok(&lab.exec(&model, &[&plugin], &["-y"], "go"));
    assert!(lab.work.join("indented.md").exists(), "the patch wrote it");
    let operations = pre.inputs()[0]["tool_profile"]["input"]["operations"].clone();
    let paths: Vec<String> = (operations.as_array().unwrap().iter())
        .map(|op| op["path"].as_str().unwrap_or_default().to_string())
        .collect();
    assert_eq!(paths.len(), 2, "{operations}");
    assert!(paths[1].ends_with("indented.md"), "{operations}");
}

#[test]
fn core_7_3_6_the_file_profile_reads_a_home_path_as_the_patch_does() {
    // §7.3.6, file.modify: each operation's path is "the absolute path of the file" the call
    // modifies; the patch reads `~/` as the home directory, so the profile does too.
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let pre = lab.handler("pre");
    plugin.on(&[("PreToolUse", &pre, &Says::nothing())]);
    let patch = "*** Begin Patch\n*** Add File: ~/homed.md\n+a\n*** End Patch";
    let model = Model::start(vec![
        Reply::call("apply_patch", json!(patch)),
        Reply::done("Done."),
    ]);
    ok(&lab.exec(&model, &[&plugin], &["-y"], "go"));
    let operations = pre.inputs()[0]["tool_profile"]["input"]["operations"].clone();
    let path = operations[0]["path"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    assert!(!path.contains('~'), "{operations}");
    assert!(path.ends_with("/homed.md"), "{operations}");
}

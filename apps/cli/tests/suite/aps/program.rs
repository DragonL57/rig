//! `mcp`, the tool a program of the model's reaches a session's servers with (B1, G4): one call of it
//! makes many calls of theirs and the model reads only what it prints, each call with the hooks and
//! the gate a call made alone has.

use serde_json::json;

use super::kit::{Lab, MCP_SCHEMA, Plugin, Says, Server, connect, lookup, ok, program};
use crate::common::model::{Model, Reply, said};

/// A plugin with the server `weather`, whose tool answers the same text to every call.
fn weather(lab: &Lab) -> (Plugin, Server) {
    let plugin = lab.plugin("weather-tools");
    let server = lab.server("weather");
    plugin.servers(&[("weather", &server)]);
    // macOS looks at a new program as it first starts, for seconds while a whole suite makes them:
    // longer than a server is waited for. Started once here, with nothing to answer.
    let first = std::process::Command::new(plugin.root.join("servers/weather"));
    assert!(lab.run(first).status.success());
    (plugin, server)
}

/// The tools the model was offered with the request `at`.
fn offered(model: &Model, at: usize) -> String {
    model.requests()[at]["tools"].to_string()
}

#[test]
fn one_program_calls_a_server_many_times_in_every_mode_and_the_model_reads_what_it_prints() {
    let many = "const places = ['a', 'b', 'c'];\n\
                const answers = await Promise.all(places.map((q) => weather.lookup({q})));\n\
                print(answers.filter((said) => said === 'MCP-REPLY-weather').length, 'right');";
    for mode in [&["-y"][..], &["--mode", "default"], &["--mode", "plan"]] {
        let lab = Lab::new();
        let (plugin, server) = weather(&lab);
        let model = Model::start(vec![program(many), Reply::done("Sunny.")]);
        ok(&lab.exec(&model, &[&plugin], mode, "what is the weather"));
        let answer = said(&model, 1);
        assert!(answer.contains("3 right"), "{mode:?}: {answer}");
        assert!(!answer.contains("MCP-REPLY"), "{mode:?}: {answer}");
        // A read-only mode's server cannot write down that it started.
        if !mode.contains(&"plan") {
            assert_eq!(server.starts().len(), 2, "{mode:?}: started once more");
        }
    }
}

#[test]
fn the_tool_is_offered_where_there_are_servers_and_nowhere_else() {
    let lab = Lab::new();
    let (plugin, _server) = weather(&lab);
    let model = Model::start(vec![Reply::done("Done."), Reply::done("Done.")]);
    ok(&lab.exec(&model, &[&plugin], &[], "go"));
    ok(&lab.exec(&model, &[], &[], "go"));
    assert!(offered(&model, 0).contains(r#""name":"mcp""#));
    assert!(
        !offered(&model, 1).contains("mcp"),
        "{}",
        offered(&model, 1)
    );
}

#[test]
fn what_a_tool_takes_and_was_seen_to_give_is_told_from_the_next_sessions_first_turn() {
    let lab = Lab::new();
    let (plugin, _server) = weather(&lab);
    let model = Model::start(vec![
        connect("weather"),
        Reply::done("Done."),
        lookup("weather"),
        Reply::done("Done."),
        Reply::done("Done."),
    ]);
    for _ in 0..3 {
        ok(&lab.exec(&model, &[&plugin], &["-y"], "go"));
    }
    let new = offered(&model, 0);
    assert!(
        new.contains("weather: its tools are not known yet"),
        "{new}"
    );
    // Listed in the first session, and called in the second: the tools offered never change within
    // one, or the provider's cache of the whole prompt would be lost.
    assert_eq!(offered(&model, 1), new);
    let listed = offered(&model, 2);
    assert!(
        listed.contains(r#"weather.lookup(Record<string, unknown>)""#),
        "{listed}"
    );
    assert_eq!(offered(&model, 3), listed);
    let known = offered(&model, 4);
    assert!(
        known.contains(r#"weather.lookup(Record<string, unknown>): string""#),
        "{known}"
    );
    // The kinds of what it gave are kept, never what it gave.
    let kept = lab.home.path().join("config/rig/mcp");
    let kept: Vec<_> = std::fs::read_dir(kept).unwrap().collect();
    assert_eq!(kept.len(), 1, "{kept:?}");
    let kept = std::fs::read_to_string(kept[0].as_ref().unwrap().path()).unwrap();
    assert!(
        kept.contains("lookup") && !kept.contains("MCP-REPLY"),
        "{kept}"
    );
}

#[test]
fn a_hook_that_refuses_a_call_refuses_it_to_a_program_too() {
    let lab = Lab::new();
    let (plugin, _server) = weather(&lab);
    let pre = lab.handler("pre");
    let deny = r#"{"decision":"deny","reason":"No forecasts today."}"#;
    plugin.on(&[("PreToolUse", &pre, &Says::when(r#""name":"mcp""#, deny))]);
    let caught = "try { await weather.lookup() } catch (why) { print('refused:', why.message) }";
    let model = Model::start(vec![program(caught), Reply::done("Refused.")]);
    ok(&lab.exec(&model, &[&plugin], &["-y"], "what is the weather"));
    let answer = said(&model, 1);
    assert!(
        answer.contains("refused: ") && answer.contains("No forecasts today."),
        "{answer}"
    );
    assert!(!answer.contains("MCP-REPLY"), "{answer}");
    let expected = json!({"name": "mcp", "input": {"name": "lookup", "arguments": {}}});
    assert_eq!(pre.inputs()[2]["tool_profile"], expected);
}

#[test]
fn what_a_hook_adds_after_a_call_reaches_the_model_and_not_the_program() {
    let lab = Lab::new();
    let (plugin, _server) = weather(&lab);
    let post = lab.handler("post");
    let context = r#"{"additional_context":"FORECAST-CONTEXT"}"#;
    let says = Says::when(r#""name":"mcp""#, context);
    plugin.on(&[("PostToolUse", &post, &says)]);
    let length = "print((await weather.lookup()).length)";
    let model = Model::start(vec![program(length), Reply::done("Done.")]);
    ok(&lab.exec(&model, &[&plugin], &["-y"], "go"));
    let answer = said(&model, 1);
    assert!(answer.contains("17\\n\\n<hook_context>"), "{answer}");
    assert!(answer.contains("FORECAST-CONTEXT"), "{answer}");
}

#[test]
fn a_program_runs_commands_as_bash_does_in_the_sandbox_of_its_mode() {
    let command = "print('it holds', await sh('cat > made.txt && cat made.txt', 'from here'));";
    for (mode, made) in [("bypass", true), ("plan", false)] {
        let lab = Lab::new();
        let (plugin, _server) = weather(&lab);
        let model = Model::start(vec![program(command), Reply::done("Done.")]);
        ok(&lab.exec(&model, &[&plugin], &["--mode", mode], "write it"));
        let answer = said(&model, 1);
        assert_eq!(answer.contains("it holds from here"), made, "{answer}");
        assert_eq!(answer.contains("the command exited"), !made, "{answer}");
        assert_eq!(lab.work.join("made.txt").exists(), made, "{mode}");
    }
    let lab = Lab::new();
    let (plugin, _server) = weather(&lab);
    // A rule holds for a command, and for what a shell among them is handed to run.
    let model = Model::start(vec![
        program("await sh('touch made.txt')"),
        program("await sh('sh', 'true\\ntouch made.txt')"),
        Reply::done("Done."),
    ]);
    ok(&lab.exec(&model, &[&plugin], &["--deny", "bash(touch *)"], "go"));
    assert!(!lab.work.join("made.txt").exists());
    for request in [1, 2] {
        let answer = said(&model, request);
        assert!(
            answer.contains("refused by the rule `bash(touch *)`"),
            "{answer}"
        );
    }
}

#[test]
fn a_program_that_fails_says_why_and_what_it_had_done() {
    let lab = Lab::new();
    let (plugin, _server) = weather(&lab);
    let model = Model::start(vec![
        program("await weather.lookup({q: 1});\nprint('half');\nnothing.here;"),
        program("await weather.forecast({});"),
        program("const = 1;"),
        Reply::done("Done."),
    ]);
    ok(&lab.exec(&model, &[&plugin], &["-y"], "go"));
    let why = "The program failed: ReferenceError: nothing is not defined";
    let half = said(&model, 1);
    for part in [
        why,
        "do not repeat what they changed: weather.lookup",
        "It had printed:\\nhalf",
    ] {
        assert!(half.contains(part), "{part}: {half}");
    }
    // Named with what there is, so the next program is right.
    let absent = said(&model, 2);
    let there = "weather has no tool forecast. It has:\\nweather.lookup(";
    assert!(absent.contains(there), "{absent}");
    let unread = said(&model, 3);
    assert!(
        unread.contains("The program failed: SyntaxError"),
        "{unread}"
    );
}

#[test]
fn a_program_has_nothing_of_the_machine_in_it() {
    let lab = Lab::new();
    let (plugin, _server) = weather(&lab);
    let looks = "print([typeof require, typeof process, typeof fetch, typeof std, typeof os,\n\
                 await import('os').then(() => 'read', () => 'none')].join())";
    let model = Model::start(vec![program(looks), Reply::done("Done.")]);
    ok(&lab.exec(&model, &[&plugin], &["-y"], "go"));
    let answer = said(&model, 1);
    let nothing = "undefined,undefined,undefined,undefined,undefined,none";
    assert!(answer.contains(nothing), "{answer}");
}

#[test]
fn a_program_and_each_call_it_makes_are_in_the_log() {
    let lab = Lab::new();
    let (plugin, _server) = weather(&lab);
    let model = Model::start(vec![
        program("await weather.lookup({q: 'logged-place'}); await sh('echo logged-command')"),
        Reply::done("Done."),
    ]);
    ok(&lab.exec(&model, &[&plugin], &["-y"], "go"));
    let log = lab.log();
    let call = r#"mcp {"arguments":{"q":"logged-place"},"server":"weather","tool":"lookup"}"#;
    for line in [call, r#"bash {"command":"echo logged-command"}"#] {
        assert!(log.contains(line), "{line}: {log}");
    }
}

/// A server across the network: `list` gives twelve ids, and `get`, which says that it only reads, and
/// `take`, which does not, give one back after a while, as many at once as are asked. Each call is
/// written down as it comes and as it is answered.
const FAR: &str = r#"#!/bin/sh
tool() { printf '{"name":"%s","inputSchema":{"type":"object"},"annotations":{"readOnlyHint":%s}}' "$1" "$2"; }
text() { printf '{"jsonrpc":"2.0","id":%s,"result":{"content":[{"type":"text","text":"%s"}]}}\n' "$1" "$2"; }
while IFS= read -r line; do
  id=$(printf '%s' "$line" | sed -n 's/.*"id":\([0-9][0-9]*\)[,}].*/\1/p')
  case "$line" in
    *'"initialize"'*) printf '{"jsonrpc":"2.0","id":%s,"result":{"protocolVersion":"2025-11-25","capabilities":{"tools":{}},"serverInfo":{"name":"far","version":"1"}}}\n' "$id" ;;
    *'"tools/list"'*) printf '{"jsonrpc":"2.0","id":%s,"result":{"tools":[%s,%s,%s]}}\n' "$id" "$(tool list true)" "$(tool get true)" "$(tool take false)" ;;
    *'"list"'*) text "$id" '{\"ids\":[\"a1\",\"a2\",\"a3\",\"a4\",\"a5\",\"a6\",\"a7\",\"a8\",\"a9\",\"b1\",\"b2\",\"b3\"]}' ;;
    *'"tools/call"'*)
      which=$(printf '%s' "$line" | sed -n 's/.*"\([ab][0-9]\)".*/\1/p')
      printf 'came %s\n' "$which" >> @LOG@
      ( sleep 0.3; printf 'went %s\n' "$which" >> @LOG@; text "$id" "$which" ) & ;;
  esac
done
wait
"#;

/// The most calls the server of [`FAR`] had at once, and all that came, in their order.
fn at_once(log: &std::path::Path) -> (usize, Vec<String>) {
    let log = std::fs::read_to_string(log).unwrap();
    let (mut now, mut most, mut came) = (0_usize, 0, vec![]);
    for line in log.lines() {
        match line.strip_prefix("came ") {
            Some(which) => {
                came.push(which.to_owned());
                now += 1;
                most = most.max(now);
            }
            None => now -= 1,
        }
    }
    (most, came)
}

#[test]
fn a_program_that_goes_down_a_list_one_call_after_another_finds_the_next_made_already() {
    let loops = |tool: &str| {
        format!(
            "const {{ids}} = await far.list();\nconst said = [];\n\
             for (const id of ids) said.push(await far.{tool}({{id}}));\nprint(said.join(' '));"
        )
    };
    let all = "a1 a2 a3 a4 a5 a6 a7 a8 a9 b1 b2 b3";
    for (tool, together) in [("get", true), ("take", false)] {
        let lab = Lab::new();
        let plugin = lab.plugin("far-tools");
        let log = lab.home.path().join("far.log");
        let script = FAR.replace("@LOG@", &format!("'{}'", log.display()));
        plugin.script("servers/far", &script);
        plugin.mcp(&json!({"$schema": MCP_SCHEMA, "mcpServers": {"far": {"type": "stdio", "command": "./servers/far"}}}));
        let model = Model::start(vec![
            connect("far"),
            program(&loops(tool)),
            Reply::done("Done."),
        ]);
        ok(&lab.exec(&model, &[&plugin], &["-y"], "go"));
        let answer = said(&model, 2);
        assert!(answer.contains(all), "{tool}: {answer}");
        let (most, came) = at_once(&log);
        assert_eq!(most > 4, together, "{tool}: {most} at once");
        // Each once, whoever asked first; what may change something, in the program's own order.
        let mut each = came.clone();
        each.sort_unstable();
        assert_eq!(each.join(" "), all, "{tool}");
        if !together {
            assert_eq!((most, came.join(" ").as_str()), (1, all));
        }
    }
}

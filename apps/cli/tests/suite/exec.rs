//! `rig exec` as a script runs it, thinking with the scripted model: the answer alone on stdout,
//! the trace on stderr, `--json` lines, and the exit codes of the public contract.

use serde_json::{Value, json};

use crate::common::home::{Home, text};
use crate::common::model::{Model, Reply, progress, said, wrote};

/// The tools a request offered, by name.
fn names(request: &Value) -> Vec<String> {
    (request["tools"].as_array().unwrap().iter())
        .map(|tool| tool["function"]["name"].as_str().unwrap().to_string())
        .collect()
}

/// A task that runs one command, then answers.
fn one_command() -> Model {
    Model::start(vec![
        Reply::call("bash", json!({"command": "echo hi"})),
        Reply::done("All good."),
    ])
}

#[test]
fn the_answer_alone_goes_to_stdout_and_piped_stdin_reaches_the_model() {
    let (home, model) = (Home::new(), one_command());
    let out = home.exec(&model, &["exec", "-y", "check it"], "some context\n");
    let stderr = text(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    assert_eq!(text(&out.stdout), "All good.\n");
    assert!(stderr.contains("echo hi"), "{stderr}");
    let asked = said(&model, 0);
    assert!(
        asked.contains("<stdin>") && asked.contains("some context"),
        "{asked}"
    );
}

#[test]
fn json_lines_parse_and_end_with_the_exit_code_of_the_process() {
    let (home, model) = (Home::new(), one_command());
    let out = home.exec(&model, &["exec", "--json", "-y", "check it"], "");
    let events: Vec<Value> = text(&out.stdout)
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(events[0]["type"], "run.started", "{events:?}");
    let last = events.last().unwrap();
    assert_eq!(last["type"], "run.completed", "{events:?}");
    assert_eq!(last["exit_code"], json!(out.status.code().unwrap()));
    assert_eq!(out.status.code(), Some(0));
}

#[test]
fn with_no_terminal_a_command_that_leaves_the_sandbox_runs_only_with_yes_or_in_bypass_mode() {
    let home = Home::new();
    let made = home.path().join("made.txt");
    for (flags, runs) in [
        (&[][..], false),
        (&["-y"][..], true),
        (&["--mode", "bypass"][..], true),
    ] {
        let _ = std::fs::remove_file(&made);
        let model = Model::start(vec![
            Reply::call(
                "bash",
                json!({"command": "echo hi > made.txt", "escalate": true}),
            ),
            Reply::done("Done."),
        ]);
        let args = [&["exec"], flags, &["make it"]].concat();
        let out = home.exec(&model, &args, "");
        assert_eq!(
            out.status.code(),
            Some(0),
            "{flags:?}: {}",
            text(&out.stderr)
        );
        assert_eq!(made.exists(), runs, "{flags:?}");
        // Refused, the model reads why and what the person can do.
        let told = said(&model, 1);
        assert_eq!(!runs, told.contains("--yes (-y)"), "{flags:?}: {told}");
    }
}

/// The default mode works in the workspace without asking: a command writes there, in its
/// sandbox, and nowhere else; a workspace that is the home directory (every file the person has)
/// only reads, as every workspace does on Linux, where Landlock could keep no `.git` in it.
#[test]
fn the_default_mode_writes_the_workspace_alone_and_never_the_home() {
    let home = Home::new();
    let work = home.path().join("work");
    std::fs::create_dir_all(&work).unwrap();
    let command = "echo in > made.txt; echo out > ../out.txt; echo end";
    let writes = cfg!(target_os = "macos");
    for (dir, made) in [(&work, writes), (&home.path().to_path_buf(), false)] {
        let model = Model::start(vec![
            Reply::call("bash", json!({ "command": command })),
            Reply::done("Done."),
        ]);
        let place = dir.to_str().unwrap();
        let out = home.exec(&model, &["exec", "-C", place, "make it"], "");
        assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
        assert_eq!(
            dir.join("made.txt").exists(),
            made,
            "{}: {}",
            dir.display(),
            said(&model, 1)
        );
        let told = said(&model, 1);
        assert!(
            told.contains("`escalate`") && told.contains("end"),
            "{told}"
        );
    }
    assert!(!home.path().parent().unwrap().join("out.txt").exists());
    assert!(!home.path().join("out.txt").exists());
}

#[test]
fn o_writes_the_answer_and_schema_prints_the_data_alone() {
    let home = Home::new();
    let out = home.exec(&one_command(), &["exec", "-y", "-o", "answer.txt", "x"], "");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let written = std::fs::read_to_string(home.path().join("answer.txt")).unwrap();
    assert_eq!(written, "All good.\n");
    let schema =
        r#"{"type":"object","properties":{"version":{"type":"string"}},"required":["version"]}"#;
    // The work ends with a message; then the data is asked for, with the `result` call forced.
    let model = Model::start(vec![
        Reply::done("It is 1.2."),
        Reply::data(&json!({"version": "1.2"})),
    ]);
    let args = [
        "exec",
        "--schema",
        schema,
        "-o",
        "data.json",
        "which version",
    ];
    let out = home.exec(&model, &args, "");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "{\"version\":\"1.2\"}\n");
    let written = std::fs::read_to_string(home.path().join("data.json")).unwrap();
    assert_eq!(written, "{\"version\":\"1.2\"}\n");
    let requests = model.requests();
    assert_eq!(requests.len(), 2);
    // `result` is offered from the first request, and the data's request offers the same tools:
    // the prompt cache holds to the end.
    assert_eq!(requests[0]["tool_choice"], "auto");
    assert!(names(&requests[0]).iter().any(|name| name == "result"));
    assert_eq!(names(&requests[1]), names(&requests[0]));
    // Over chat completions the call is asked for in words, not forced: hosts refuse a named
    // choice while their model thinks.
    assert_eq!(requests[1]["tool_choice"], "auto");
}

#[test]
fn no_data_exits_one_and_out_of_turns_exits_two() {
    let home = Home::new();
    // `--schema`, and the data never matches: two fixes, then the run ends with none.
    let schema =
        r#"{"type":"object","properties":{"version":{"type":"string"}},"required":["version"]}"#;
    let script = vec![
        Reply::done("Could not."),
        Reply::data(&json!({})),
        Reply::data(&json!({})),
        Reply::data(&json!({})),
    ];
    let out = home.exec(
        &Model::start(script),
        &["exec", "--schema", schema, "x"],
        "",
    );
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "", "no prose where data is expected");
    let model = Model::start(vec![Reply::call("bash", json!({"command": "echo hi"}))]);
    let out = home.exec(&model, &["exec", "-y", "--max-turns", "1", "x"], "");
    assert_eq!(out.status.code(), Some(2), "{}", text(&out.stderr));
}

#[test]
fn a_message_with_no_call_ends_the_run_and_nothing_invites_the_model_to_stop() {
    let home = Home::new();
    // No tool ends the task and nothing invites the model to stop: its first message with no
    // call is the answer, and the only user messages it ever saw are the context (what lasts, then
    // what is this session's), the goal and, once its work had begun, the question how many pieces
    // it is.
    let model = Model::start(vec![
        Reply::call("bash", json!({"command": "echo hi"})),
        Reply::done("Done, I think."),
        Reply::done("never asked for"),
    ]);
    let out = home.exec(&model, &["exec", "-y", "--json", "x"], "");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let requests = model.requests();
    assert_eq!(requests.len(), 2);
    let messages = requests[1]["messages"].as_array().unwrap();
    let users: Vec<String> = (messages.iter())
        .filter(|message| message["role"] == "user")
        .map(|message| message["content"].to_string())
        .collect();
    assert_eq!(users.len(), 4, "{users:#?}");
    assert!(
        users[0].contains("No project instructions") && users[1].contains("<environment>"),
        "{users:#?}"
    );
    assert!(users[0].contains("Five jobs, in order"), "{users:#?}");
    assert!(users[2].contains("Goal: x"), "{users:#?}");
    assert!(
        users[3].contains("how many pieces need nothing"),
        "{users:#?}"
    );
    let last: Value = serde_json::from_str(text(&out.stdout).lines().last().unwrap()).unwrap();
    assert_eq!(
        (last["status"].as_str(), last["answer"].as_str()),
        (Some("done"), Some("Done, I think."))
    );
}

#[test]
fn a_task_stops_once_its_turns_have_cost_the_budget() {
    let home = Home::new();
    // The scripted model charges 0.0001 a completion.
    let script: Vec<Reply> = (0..10)
        .map(|_| Reply::call("bash", json!({"command": "true"})))
        .collect();
    let model = Model::start(script);
    let out = home.exec(&model, &["exec", "-y", "--budget", "0.00015", "x"], "");
    let stderr = text(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{stderr}");
    assert!(stderr.contains("the budget ran out ($0.00015;"), "{stderr}");
    assert_eq!(model.requests().len(), 2);
}

#[test]
fn a_run_that_ends_with_its_task_offers_jobs_as_it_can_run_them() {
    // No session outlives the task: a schedule would never run, and a monitor is held to ten
    // minutes, so neither is promised.
    let home = Home::new();
    let model = Model::start(vec![
        Reply::call("jobs", json!({"action": "remind"})),
        Reply::done("Done."),
    ]);
    let out = home.exec(&model, &["exec", "x"], "");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let tools = model.requests()[0]["tools"].clone();
    let jobs = (tools.as_array().unwrap().iter())
        .find(|tool| tool["function"]["name"] == "jobs")
        .unwrap()
        .to_string();
    assert!(!jobs.contains("schedule"), "{jobs}");
    assert!(
        !jobs.contains("new task"),
        "the task waits for its monitor: {jobs}"
    );
    assert!(!jobs.contains("1800000"), "{jobs}");
    assert!(jobs.contains("at most 600000"), "{jobs}");
    let refused = said(&model, 1);
    assert!(
        refused.contains("no action `remind`") && !refused.contains("schedule"),
        "{refused}"
    );
}

/// The strings a schema holds to a length or a shape, each as where it is and the keyword.
fn held(schema: &Value, at: &str, found: &mut Vec<String>) {
    match schema {
        Value::Object(map) => {
            if map.get("type") == Some(&json!("string")) {
                for keyword in ["minLength", "maxLength", "pattern", "format"] {
                    if map.contains_key(keyword) {
                        found.push(format!("{at}: {keyword}"));
                    }
                }
            }
            for (key, value) in map {
                held(value, &format!("{at}.{key}"), found);
            }
        }
        Value::Array(items) => (items.iter()).for_each(|item| held(item, at, found)),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {}
    }
}

#[test]
fn no_tool_holds_a_text_of_the_models_to_a_length_or_a_shape() {
    // A host that writes a call's arguments by the tool's schema makes a string held to a length
    // one with no escape in it: a command then arrives with no newline, quote or backslash, a
    // heredoc as its first line alone. A tool answers an empty or an odd text itself.
    let (home, model) = (Home::new(), one_command());
    let out = home.exec(&model, &["exec", "-y", "check it"], "");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let tools = model.requests()[0]["tools"].clone();
    let mut found = Vec::new();
    for tool in tools.as_array().unwrap() {
        let name = tool["function"]["name"].as_str().unwrap();
        held(&tool["function"]["parameters"], name, &mut found);
    }
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_task_has_no_turn_limit_but_the_one_given() {
    let home = Home::new();
    let mut script: Vec<Reply> = (0..60)
        .map(|at| Reply::call("bash", json!({"command": format!("true {at}")})))
        .collect();
    script.push(Reply::done("Done."));
    let model = Model::start(script);
    let out = home.exec(&model, &["exec", "-y", "x"], "");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(model.requests().len(), 61);
}

#[test]
fn a_refused_key_exits_three_and_says_what_to_do() {
    let (home, model) = (Home::new(), Model::start(vec![Reply::Refused(401)]));
    let out = home.exec(&model, &["exec", "x"], "");
    let stderr = text(&out.stderr);
    assert_eq!(out.status.code(), Some(3), "{stderr}");
    assert!(
        stderr.contains("refused the key") && stderr.contains("/login"),
        "{stderr}"
    );
}

#[test]
fn a_picture_that_cannot_be_attached_stops_before_any_model() {
    let home = Home::new();
    std::fs::write(home.path().join("notes.txt"), "not a picture").unwrap();
    for picture in ["missing.png", "notes.txt"] {
        let model = one_command();
        let out = home.exec(&model, &["exec", "-i", picture, "x"], "");
        let stderr = text(&out.stderr);
        assert_eq!(out.status.code(), Some(3), "{picture}: {stderr}");
        assert!(
            stderr.contains("--image") && stderr.contains(picture),
            "{stderr}"
        );
        assert!(
            model.requests().is_empty(),
            "{picture}: the model was called"
        );
    }
}

#[test]
fn a_trajectory_that_cannot_be_written_stops_before_any_model() {
    // A run whose record was asked for and cannot be kept would be paid for and leave nothing:
    // said at once, as a picture that cannot be attached is.
    let home = Home::new();
    let model = Model::start(vec![Reply::done("Done.")]);
    let blocker = home.path().join("a-file");
    std::fs::write(&blocker, "x").unwrap();
    let under = blocker.join("trajectory.json");
    let out = home.exec(
        &model,
        &["exec", "--atif", under.to_str().unwrap(), "x"],
        "",
    );
    let stderr = text(&out.stderr);
    assert_eq!(out.status.code(), Some(3), "{stderr}");
    assert!(stderr.contains("--atif"), "{stderr}");
    assert!(model.requests().is_empty(), "the model was asked");
}

#[test]
fn the_time_limit_holds_while_the_task_waits_on_a_quiet_monitor() {
    let home = Home::new();
    let model = Model::start(vec![
        Reply::call(
            "jobs",
            json!({"action": "monitor", "name": "quiet", "command": "sleep 30"}),
        ),
        Reply::done("Watching it."),
    ]);
    let started = std::time::Instant::now();
    let out = home.exec(&model, &["exec", "-y", "--timeout", "2", "x"], "");
    let stderr = text(&out.stderr);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(15),
        "it waited {:?}: {stderr}",
        started.elapsed()
    );
    assert_eq!(out.status.code(), Some(2), "{stderr}");
    assert!(stderr.contains("time limit"), "{stderr}");
}

#[test]
fn the_time_limit_ends_a_command_that_is_still_running() {
    let home = Home::new();
    let model = Model::start(vec![Reply::call("bash", json!({"command": "sleep 60"}))]);
    let started = std::time::Instant::now();
    let out = home.exec(&model, &["exec", "-y", "--timeout", "2", "x"], "");
    let stderr = text(&out.stderr);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(15),
        "the command outlived the limit: {:?}: {stderr}",
        started.elapsed()
    );
    assert_eq!(out.status.code(), Some(2), "{stderr}");
    assert!(stderr.contains("time limit"), "{stderr}");
}

#[test]
fn an_agent_is_offered_the_tools_of_the_main_session() {
    let home = Home::new();
    let model = Model::start(vec![Reply::call(
        "agents",
        json!({"action": "spawn", "task": "say hi", "name": "scout"}),
    )]);
    let out = home.exec(&model, &["exec", "-y", "start scout"], "");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let requests = model.requests();
    assert!(
        requests.len() >= 3,
        "the agent asked too: {}",
        requests.len()
    );
    let main = names(&requests[0]);
    assert_eq!(
        main,
        ["bash", "apply_patch", "agents", "jobs", "web_search"]
    );
    for request in &requests {
        assert_eq!(names(request), main, "one list, one prompt cache");
    }
}

#[test]
fn a_patch_cut_off_at_the_output_limit_writes_the_files_that_are_whole() {
    let home = Home::new();
    let written =
        r#"{"input": "*** Begin Patch\n*** Add File: a.md\n+a\n*** Add File: b.md\n+the st"#;
    let model = Model::start(vec![
        Reply::cut("apply_patch", written),
        Reply::done("Done."),
    ]);
    let out = home.exec(&model, &["exec", "-y", "x"], "");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(
        std::fs::read_to_string(home.path().join("a.md")).unwrap(),
        "a\n"
    );
    assert!(
        !home.path().join("b.md").exists(),
        "the file the cut fell in"
    );
    let told = said(&model, 1);
    assert!(told.contains("cut off") && told.contains("b.md"), "{told}");
}

#[test]
fn a_command_cut_off_at_the_output_limit_is_not_run() {
    let home = Home::new();
    // Cut midway, the command may be missing its end: here, the rest of a path.
    let written = r#"{"command": "touch made && rm -r buil"#;
    let model = Model::start(vec![Reply::cut("bash", written), Reply::done("Done.")]);
    let out = home.exec(&model, &["exec", "-y", "x"], "");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(!home.path().join("made").exists(), "the cut command ran");
    let told = said(&model, 1);
    assert!(told.contains("cut off"), "{told}");
}

/// `text` with what changes from run to run made fixed: each duration (`0.1s`, as `N.Ns`) and
/// the session's id.
fn steady(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let (mut out, mut at) = (String::new(), 0);
    while at < chars.len() {
        let digits = chars[at..]
            .iter()
            .take_while(|c| c.is_ascii_digit())
            .count();
        let after = |n: usize| chars.get(at + digits + n).copied().unwrap_or(' ');
        let duration = digits > 0
            && (at == 0 || !chars[at - 1].is_ascii_alphanumeric() && chars[at - 1] != '.')
            && after(0) == '.'
            && after(1).is_ascii_digit()
            && after(2) == 's'
            && !after(3).is_ascii_alphanumeric();
        if duration {
            out.push_str("N.Ns");
            at += digits + 3;
        } else if chars[at..].starts_with(&['s', 'e', 's', 's', 'i', 'o', 'n', ' ', ' ']) {
            out.push_str("session  <id>");
            at += 9;
            while chars
                .get(at)
                .is_some_and(|c| c.is_ascii_alphanumeric() || *c == '-')
            {
                at += 1;
            }
        } else {
            out.push(chars[at]);
            at += 1;
        }
    }
    out
}

/// A task of three commands, the last stopped as its turn spends the budget, with `-v`: its
/// stderr, with `env` set.
fn traced(env: &[(&str, &str)]) -> String {
    let (home, model) = (
        Home::new(),
        Model::start(vec![
            Reply::call("bash", json!({"command": "echo hi"})),
            Reply::call("bash", json!({"command": "echo oops; exit 3"})),
            Reply::call("bash", json!({"command": "sleep 10"})),
        ]),
    );
    let args = ["exec", "-v", "-y", "--budget", "0.00025", "check it"];
    let mut command = home.with_model(&model, &args);
    command.envs(env.iter().copied());
    let out = home.exec_command(command, "");
    assert_eq!(out.status.code(), Some(2), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "");
    steady(&text(&out.stderr))
}

#[test]
fn the_trace_on_stderr_shows_each_call_each_turn_and_how_the_task_ended() {
    insta::assert_snapshot!(traced(&[]), @"
    rig: reading additional input from stdin (</dev/null to skip it)
      · anthropic/claude-haiku-5.5 · 1,000 in · 20 out · $0.0001 · N.Ns · first word N.Ns
    • Ran echo hi
      └ hi
      · anthropic/claude-haiku-5.5 · 1,000 in · 20 out · $0.0001 · N.Ns · first word N.Ns

    • Ran echo oops; exit 3
      └ oops
        Exit code: 3
      · anthropic/claude-haiku-5.5 · 1,000 in · 20 out · $0.0001 · N.Ns · first word N.Ns

    • Ran sleep 10
      └ Stopped: by the person (the command and everything it started were killed)

    ─ Ran out after N.Ns · 3 turns · $0.0003 ───────────────────────────────────────────────────────────
    agent    anthropic/claude-haiku-5.5 · 3,000 in · 60 out · $0.0003 · N.Ns
    session  <id>
    ■ the budget ran out ($0.00025; raise it with --budget)
    ");
}

#[test]
fn a_tab_a_command_prints_is_air_in_the_trace_and_a_tab_to_the_model() {
    let (home, model) = (
        Home::new(),
        Model::start(vec![
            Reply::call("bash", json!({"command": "printf 'ok\\tpkg\\n'"})),
            Reply::done("All good."),
        ]),
    );
    let out = home.exec(&model, &["exec", "-y", "check it"], "");
    let stderr = text(&out.stderr);
    assert!(stderr.contains("  └ ok  pkg\n"), "{stderr}");
    assert!(model.requests()[1].to_string().contains(r"ok\tpkg"));
}

#[test]
fn the_trace_is_coloured_where_colour_is_forced() {
    let trace = traced(&[("CLICOLOR_FORCE", "1")]).replace('\x1b', "␛");
    insta::assert_snapshot!(trace, @"
    rig: reading additional input from stdin (</dev/null to skip it)
    ␛[2m  · anthropic/claude-haiku-5.5 · 1,000 in · 20 out · $0.0001 · N.Ns · first word N.Ns␛[0m
    ␛[32m• ␛[0m␛[1mRan␛[0m echo hi
    ␛[2m  └ ␛[0m␛[2mhi␛[0m
    ␛[2m  · anthropic/claude-haiku-5.5 · 1,000 in · 20 out · $0.0001 · N.Ns · first word N.Ns␛[0m

    ␛[31m• ␛[0m␛[1mRan␛[0m echo oops; exit 3
    ␛[2m  └ ␛[0m␛[2moops␛[0m
    ␛[2m    ␛[0m␛[31mExit code: 3␛[0m
    ␛[2m  · anthropic/claude-haiku-5.5 · 1,000 in · 20 out · $0.0001 · N.Ns · first word N.Ns␛[0m

    ␛[31m• ␛[0m␛[1mRan␛[0m sleep 10
    ␛[2m  └ ␛[0m␛[31mStopped: by the person (the command and everything it started were killed)␛[0m

    ␛[2m─ Ran out after N.Ns · 3 turns · $0.0003 ───────────────────────────────────────────────────────────␛[0m
    ␛[2magent    anthropic/claude-haiku-5.5 · 3,000 in · 60 out · $0.0003 · N.Ns␛[0m
    ␛[2msession  <id>␛[0m
    ␛[31m■ ␛[0m␛[31mthe␛[0m␛[31m ␛[0m␛[31mbudget␛[0m␛[31m ␛[0m␛[31mran␛[0m␛[31m ␛[0m␛[31mout␛[0m␛[31m ␛[0m␛[31m($0.00025;␛[0m␛[31m ␛[0m␛[31mraise␛[0m␛[31m ␛[0m␛[31mit␛[0m␛[31m ␛[0m␛[31mwith␛[0m␛[31m ␛[0m␛[31m--budget)␛[0m
    ");
}

#[test]
fn a_deny_on_a_command_refuses_a_monitor_that_runs_it_too() {
    let home = Home::new();
    let marker = home.path().join("marker");
    let command = format!("touch {}", marker.display());
    let model = Model::start(vec![
        Reply::call(
            "jobs",
            json!({"action": "monitor", "name": "touching", "command": command}),
        ),
        Reply::done("Done."),
    ]);
    let args = ["exec", "-y", "--deny", "bash(touch *)", "x"];
    let out = home.exec(&model, &args, "");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(!marker.exists(), "the monitor ran a denied command");
    let answered = said(&model, 1);
    assert!(
        answered.contains("refused by the rule `bash(touch *)`"),
        "{answered}"
    );
}

#[test]
fn a_server_on_this_machine_is_called_with_no_key_for_the_model_it_runs() {
    let (home, model) = (Home::new(), one_command());
    home.with_local(&model);
    // No key at all: the host asks for none.
    let command = home.rig(&["exec", "-y", "--provider", "box", "check it"]);
    let out = home.exec_command(command, "");
    let stderr = text(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    assert_eq!(text(&out.stdout), "All good.\n");
    let requests = model.requests();
    let first = &requests[0];
    // The model the host says it runs, streamed with its usage asked for, and none of another
    // host's fields.
    assert_eq!(first["model"], crate::common::model::LOCAL_MODEL);
    assert_eq!(first["stream"], json!(true));
    assert_eq!(first["stream_options"], json!({"include_usage": true}));
    assert_eq!(first["max_tokens"], json!(8_192));
    assert_eq!(first.get("session_id"), None);
    assert_eq!(first.get("usage"), None);
    assert!(names(first).contains(&"apply_patch".to_string()));
}

#[test]
fn rig_engine_thinks_or_does_not_and_takes_no_other_level() {
    let home = Home::new();
    let run = |level: &[&str]| {
        let model = one_command();
        // The well-known host, listening elsewhere.
        home.with_settings(&json!({"local": [{"name": "local", "url": model.base}]}));
        let args = [&["exec", "-y", "--provider", "local"], level, &["go"]].concat();
        (home.exec_command(home.rig(&args), ""), model.requests())
    };
    for (level, sent) in [(&[][..], "none"), (&["--reasoning", "high"], "high")] {
        let (out, requests) = run(level);
        assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
        assert!(!requests.is_empty());
        assert!(requests.iter().all(|r| r["reasoning_effort"] == sent));
    }
    let (out, requests) = run(&["--reasoning", "low"]);
    let stderr = text(&out.stderr);
    assert_eq!(out.status.code(), Some(3), "{stderr}");
    assert!(stderr.contains("off, high"), "{stderr}");
    assert!(requests.is_empty());
}

#[test]
fn a_local_servers_pace_is_asked_for_and_told_in_the_trace_the_events_and_the_spend() {
    let call = json!({"tool_calls": [{"index": 0, "id": "c1", "type": "function",
        "function": {"name": "bash", "arguments": "{\"command\": \"echo hi\"}"}}]});
    let model = Model::start(vec![
        Reply::Events(vec![
            progress(1480, 896, 2_000),
            wrote(&call, (59, 10_000.4), Some("tool_calls")),
        ]),
        // Slower, over more tokens: the task's speed is of all its tokens over all their time.
        Reply::Events(vec![wrote(
            &json!({"content": "All good."}),
            (100, 30_000.0),
            Some("stop"),
        )]),
    ]);
    let home = Home::new();
    home.with_local(&model);
    let args = ["exec", "-v", "--json", "-y", "--provider", "box", "go"];
    let out = home.exec_command(home.rig(&args), "");
    let stderr = text(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    let requests = model.requests();
    assert_eq!(requests[0]["return_progress"], true);
    assert_eq!(requests[0]["timings_per_token"], true);
    let events: Vec<Value> = (text(&out.stdout).lines())
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let turn = events.iter().find(|event| event["type"] == "turn").unwrap();
    assert_eq!(turn["read_tokens_per_second"], 288.6, "{turn}");
    assert_eq!(turn["written_tokens_per_second"], 5.9, "{turn}");
    assert!(turn["first_word_ms"].is_u64(), "{turn}");
    let agent = &events.last().unwrap()["usage"]["agent"];
    assert_eq!(agent["written_tokens_per_second"], 4.0, "{agent}");
    assert!(
        stderr.contains(" · read 288.6/s · wrote 5.9/s\n"),
        "{stderr}"
    );
    assert!(
        stderr.contains(" · 2 turns · 4.0 tokens/s · $0.0000 ─"),
        "{stderr}"
    );
    // Kept with the session: what it spent says it later.
    let spend = text(&home.run(&["spend"]).stdout);
    assert!(
        spend.contains("read 288.6 tokens/s · wrote 4.0 tokens/s"),
        "{spend}"
    );
}

#[test]
fn a_host_anywhere_is_called_as_a_plain_host_of_chat_completions() {
    let (home, model) = (Home::new(), one_command());
    home.with_host(&model);
    let command = home.rig(&["exec", "-y", "--provider", "box", "check it"]);
    let out = home.exec_command(command, "");
    let stderr = text(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    assert_eq!(text(&out.stdout), "All good.\n");
    let requests = model.requests();
    let first = &requests[0];
    // The model it lists, streamed with its usage asked for as any host's reply is (a long one is
    // then read for as long as it keeps arriving), and a reply as long as any host's.
    assert_eq!(first["model"], crate::common::model::LOCAL_MODEL);
    assert_eq!(first["stream"], json!(true));
    assert_eq!(first["stream_options"], json!({"include_usage": true}));
    assert_eq!(first["max_tokens"], json!(32_000));
    assert_eq!(first.get("session_id"), None);
    // What only a server on this machine says of its pace is not asked of another.
    assert_eq!(first.get("return_progress"), None);
    assert_eq!(first.get("timings_per_token"), None);
}

#[test]
fn a_host_at_a_catalog_providers_address_is_called_as_that_provider() {
    let (home, model) = (Home::new(), one_command());
    // The catalog knows a provider at this address: what it says of the model holds for the
    // host the settings name there, under whatever name.
    let catalog = json!({"acme": {"id": "acme", "name": "Acme", "env": ["ACME_API_KEY"], "models": {
        "big": {"name": "Big", "release_date": "2026-09-01", "modalities": {"output": ["text"]},
          "capabilities": {"tools": {"supported": true},
            "reasoning": {"supported": true, "effort": ["low", "medium", "high"]}},
          "limit": {"context": 200_000, "output": 20_000},
          "api": {"chat-completions": {"base_url": model.base}}}}}});
    let config = home.path().join("config/rig");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(config.join("catalog.json"), catalog.to_string()).unwrap();
    home.with_settings(&json!({"hosts": [{"name": "mine", "url": model.base, "key": "sk-mine"}]}));
    let command = home.rig(&["exec", "-y", "--provider", "mine", "check it"]);
    let out = home.exec_command(command, "");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let first = &model.requests()[0];
    // The catalog's model, not the one the host lists, at a level the catalog says it takes.
    assert_eq!(first["model"], "big");
    assert!(first.get("reasoning_effort").is_some(), "{first}");
}

#[test]
fn a_hosts_model_the_catalog_knows_is_called_with_what_the_catalog_says_of_it() {
    let (home, model) = (Home::new(), one_command());
    // The host is nobody the catalog knows; the model it serves is, under its vendor's name.
    let catalog = json!({"anthropic": {"id": "anthropic", "name": "Anthropic", "models": {
        "big": {"name": "Big", "release_date": "2026-09-01", "modalities": {"output": ["text"]},
          "capabilities": {"tools": {"supported": true},
            "reasoning": {"supported": true, "effort": ["low", "medium", "high"]}},
          "limit": {"context": 200_000, "output": 20_000},
          "api": {"chat-completions": {"base_url": "https://api.vendor.test/v1"}}}}}});
    let config = home.path().join("config/rig");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(config.join("catalog.json"), catalog.to_string()).unwrap();
    let host = json!({"name": "proxy", "url": model.base, "models": ["anthropic/big", "own"]});
    home.with_settings(&json!({"hosts": [host]}));
    let run = |id: &str| {
        let command = home.rig(&["exec", "-y", "--provider", "proxy", "-m", id, "go"]);
        let out = home.exec_command(command, "");
        assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    };
    run("anthropic/big");
    let known = &model.requests()[0];
    // Its level, its reply's limit, and the cache marks its vendor's models need.
    assert_eq!(known["model"], "anthropic/big");
    assert!(known.get("reasoning_effort").is_some(), "{known}");
    assert_eq!(known["max_tokens"], json!(20_000));
    assert!(
        known["messages"][0]["content"][0]
            .get("cache_control")
            .is_some(),
        "{known}"
    );
    run("own");
    let unknown = model.requests().last().unwrap().clone();
    assert!(unknown.get("reasoning_effort").is_none(), "{unknown}");
    assert!(unknown["messages"][0]["content"].is_string(), "{unknown}");
}

#[test]
fn a_host_that_says_no_cost_is_priced_from_the_catalog_where_it_knows_the_model() {
    let script = || {
        vec![
            Reply::call("bash", json!({"command": "echo hi"})),
            Reply::done("Ok."),
        ]
    };
    let (home, model) = (Home::new(), Model::unbilled(script()));
    // $1 a million tokens in, $5 out: 1,000 in and 20 out a request is $0.0011, twice.
    let catalog = json!({"anthropic": {"id": "anthropic", "name": "Anthropic", "models": {
        "big": {"name": "Big", "release_date": "2026-09-01", "modalities": {"output": ["text"]},
          "capabilities": {"tools": {"supported": true}},
          "limit": {"context": 200_000, "output": 20_000},
          "cost": {"text": {"input": {"price": 1.0}, "output": {"price": 5.0}}},
          "api": {"chat-completions": {"base_url": "https://api.vendor.test/v1"}}}}}});
    let config = home.path().join("config/rig");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(config.join("catalog.json"), catalog.to_string()).unwrap();
    let host = json!({"name": "proxy", "url": model.base, "models": ["anthropic/big", "own"]});
    home.with_settings(&json!({"hosts": [host]}));
    let run = |id: &str| {
        let args = ["exec", "-y", "--provider", "proxy", "-m", id, "go"];
        let out = home.exec_command(home.rig(&args), "");
        assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
        text(&out.stderr)
    };
    let known = run("anthropic/big");
    assert!(known.contains("$0.0022"), "{known}");
    // A model the catalog has nothing of costs what the host said: nothing.
    let unknown = run("own");
    assert!(unknown.contains("$0.0000"), "{unknown}");
}

#[test]
fn a_host_whose_models_the_settings_list_is_called_for_the_one_named() {
    let (home, model) = (Home::new(), one_command());
    let host = json!({"name": "box", "url": model.base, "models": ["mine", "other"],
        "context": 100_000, "output": 5_000});
    home.with_settings(&json!({"hosts": [host]}));
    let command = home.rig(&["exec", "-y", "--provider", "box", "-m", "other", "check it"]);
    let out = home.exec_command(command, "");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let first = &model.requests()[0];
    assert_eq!(first["model"], "other");
    assert_eq!(first["max_tokens"], json!(5_000));
}

#[test]
fn a_server_on_this_machine_that_does_not_answer_is_said_so() {
    let home = Home::new();
    home.with_settings(&json!({"local": [{"name": "box", "url": "http://127.0.0.1:1"}]}));
    let out = home.run(&["exec", "--provider", "box", "hi"]);
    let stderr = text(&out.stderr);
    assert_eq!(out.status.code(), Some(3), "{stderr}");
    assert!(
        stderr.contains("box does not answer at http://127.0.0.1:1/v1: start it"),
        "{stderr}"
    );
}

#[test]
fn openrouter_is_asked_for_the_providers_the_settings_name() {
    let (home, model) = (Home::new(), one_command());
    let provider = json!({"only": ["deepinfra/fp8"], "allow_fallbacks": false});
    home.with_settings(&json!({"openrouter": {"provider": provider}}));
    let out = home.exec(&model, &["exec", "-y", "check it"], "");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    // OpenRouter's own routing object, as the person wrote it, on every request of the task.
    let requests = model.requests();
    assert!(requests.iter().all(|sent| sent["provider"] == provider));
}

#[test]
fn a_host_anywhere_is_not_sent_openrouters_routing() {
    let (home, model) = (Home::new(), one_command());
    let host = json!({"name": "box", "url": model.base, "key": "sk-box"});
    let provider = json!({"only": ["deepinfra"]});
    home.with_settings(&json!({"hosts": [host], "openrouter": {"provider": provider}}));
    let command = home.rig(&["exec", "-y", "--provider", "box", "check it"]);
    let out = home.exec_command(command, "");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(model.requests()[0].get("provider"), None);
}

#[test]
fn an_answer_that_could_not_be_kept_is_refused_before_a_model_is_asked() {
    // The bug: it was found out once the task had been paid for.
    let (home, model) = (Home::new(), Model::start(vec![]));
    std::fs::create_dir_all(home.path().join("made")).unwrap();
    for (option, file) in [
        ("-o", "out/answer.md"),
        ("-o", "made"),
        ("-o", "out/"),
        ("--atif", "made"),
    ] {
        let out = home.exec(&model, &["exec", option, file, "x"], "");
        let stderr = text(&out.stderr);
        assert_eq!(out.status.code(), Some(3), "{option} {file}: {stderr}");
        assert!(stderr.contains(&format!("{option} {file}")), "{stderr}");
        assert!(model.requests().is_empty(), "{option} {file}: asked");
    }
    for file in ["/dev/stdout", "/dev/null", "made/answer.md"] {
        let out = home.exec(&model, &["exec", "-o", file, "x"], "");
        let stderr = text(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "{file}: {stderr}");
    }
}

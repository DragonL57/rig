//! What the binary does alike on every system it is released for: the one part of the suite that
//! runs on Windows too, where the rest has no pseudo-terminal, signal or file mode to work with. A
//! test here takes nothing of the system but a POSIX shell (Git's bash, on Windows).

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Stdio};
use std::sync::mpsc::{Receiver, sync_channel};
use std::time::Duration;

use serde_json::{Value, json};

use crate::common::home::output;
use crate::common::home::{Home, detach, text};
use crate::common::model::{Model, Reply, said};

/// Longer than any answer takes: a Windows runner starts a shell in a second or two.
const PATIENCE: Duration = Duration::from_secs(60);

#[test]
fn the_version_is_printed() {
    let out = Home::new().run(&["--version"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let version = format!("rig {}", env!("CARGO_PKG_VERSION"));
    assert_eq!(text(&out.stdout).trim(), version);
}

/// The five fixed templates are written by hand and validated with no model call (C5).
#[test]
fn spec_init_and_validate_use_the_fixed_templates() {
    let home = Home::new();
    let project = home.path().join("rig");
    std::fs::create_dir_all(&project).unwrap();
    let out = output(
        home.rig(&["spec", "init", "Build a queue"])
            .current_dir(&project),
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(project.join("spec/INDEX.md").is_file());
    assert!(project.join("spec/ARCHITECTURE.md").is_file());
    assert!(
        project
            .join("spec/tasks/RIG-1 - Build-a-queue.md")
            .is_file()
    );
    let out = output(home.rig(&["spec", "validate"]).current_dir(&project));
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stdout).contains("spec/ARCHITECTURE.md"));
}

/// A decision file is written from its fixed template with the next number (C5).
#[test]
fn spec_new_writes_a_decision_from_its_template() {
    let home = Home::new();
    let project = home.path().join("rig");
    std::fs::create_dir_all(&project).unwrap();
    let out = output(
        home.rig(&["spec", "init", "Build a queue"])
            .current_dir(&project),
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let out = output(
        home.rig(&["spec", "new", "decision", "One writer"])
            .current_dir(&project),
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let written =
        std::fs::read_to_string(project.join("spec/decisions/2 - One-writer.md")).unwrap();
    assert!(written.contains("id: DECISION-2"), "{written}");
    assert!(written.contains("## Alternatives"), "{written}");
}

/// A quick question executes without a spec; a real task initializes one and tags problems as data.
#[test]
fn a_real_task_initializes_the_spec_and_a_question_does_not() {
    let home = Home::new();
    let project = home.path().join("rig");
    std::fs::create_dir_all(&project).unwrap();
    let dir = project.to_str().unwrap();
    let model = Model::start(vec![Reply::done("A gate asks before an effect.")]);
    let out = home.exec(
        &model,
        &["exec", "-C", dir, "--spec", "auto", "-y", "what is a gate?"],
        "",
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(!project.join("spec").exists());

    let model = Model::start(vec![Reply::done("Fixed.")]);
    let out = home.exec(
        &model,
        &[
            "exec",
            "-C",
            dir,
            "--spec",
            "auto",
            "-y",
            "fix the failing test",
        ],
        "",
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(
        project
            .join("spec/tasks/RIG-1 - fix-the-failing-test.md")
            .is_file()
    );
    assert!(said(&model, 0).contains("<spec_data>"));
}

/// `-C DIR` on `rig spec` selects the project for it (C2).
#[test]
fn spec_honours_the_top_level_cd_option() {
    let home = Home::new();
    let project = home.path().join("rig");
    std::fs::create_dir_all(&project).unwrap();
    let dir = project.to_str().unwrap();
    let out = output(&mut home.rig(&["spec", "-C", dir, "init", "Build a queue"]));
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(project.join("spec/INDEX.md").is_file());
    assert!(project.join("spec/ARCHITECTURE.md").is_file());
}

/// The command reaches the shell as it was written: quotes, backslashes, a glob, several lines.
#[test]
fn a_task_runs_a_posix_command_and_a_patch_and_answers() {
    let home = Home::new();
    let command = "printf '%s\\n' 'c:\\\\dir' \"it's \\\"quoted\\\"\" '*.none' > out.txt\n\
                   tr a-z A-Z < out.txt; exit 3";
    let model = Model::start(vec![
        Reply::call("bash", json!({ "command": command })),
        Reply::create("docs/made.txt", "one\ntwo"),
        Reply::done("Both done."),
    ]);
    let out = home.exec(&model, &["exec", "-y", "do both"], "");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "Both done.\n");
    let told = said(&model, 1);
    assert!(told.contains("Exit code: 3"), "{told}");
    assert!(told.contains("*.NONE"), "{told}");
    let written = std::fs::read_to_string(home.path().join("out.txt")).unwrap();
    assert_eq!(written, "c:\\\\dir\nit's \"quoted\"\n*.none\n");
    let made = std::fs::read_to_string(home.path().join("docs/made.txt")).unwrap();
    assert_eq!(made, "one\ntwo\n");
}

/// A command no one can allow does not run where nothing confines it (B3): with no sandbox the
/// default mode refuses each, and the model is told there is none; a patch is still made.
#[cfg(windows)]
#[test]
fn with_no_sandbox_a_command_no_one_allowed_is_refused() {
    let home = Home::new();
    let command = json!({"command": "echo hi > made.txt"});
    let model = Model::start(vec![
        Reply::call("bash", command.clone()),
        Reply::create("patched.txt", "one"),
        Reply::done("Done."),
    ]);
    let out = home.exec(&model, &["exec", "do it"], "");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let told = said(&model, 1);
    assert!(told.contains("not allowed"), "{told}");
    assert!(!home.path().join("made.txt").exists());
    assert!(home.path().join("patched.txt").exists());
    let context = model.requests()[0].to_string();
    assert!(context.contains("no sandbox"), "{context}");
    let model = Model::start(vec![Reply::call("bash", command), Reply::done("Done.")]);
    home.exec(&model, &["exec", "--mode", "plan", "read"], "");
    let told = said(&model, 1);
    assert!(told.contains("Windows has no sandbox"), "{told}");
    assert!(!home.path().join("made.txt").exists());
}

/// `rig acp` and its two pipes.
struct Editor {
    child: Child,
    input: ChildStdin,
    output: Receiver<Value>,
}

impl Editor {
    fn start(mut command: std::process::Command) -> Self {
        detach(&mut command);
        command.stdin(Stdio::piped()).stdout(Stdio::piped());
        let mut child = command.spawn().unwrap();
        let (send, output) = sync_channel(256);
        let stdout = child.stdout.take().unwrap();
        let reader = std::thread::Builder::new().name("everywhere-acp".into());
        reader
            .spawn(move || {
                for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                    let _ = send.send(serde_json::from_str(&line).unwrap());
                }
            })
            .unwrap();
        let input = child.stdin.take().unwrap();
        Self {
            child,
            input,
            output,
        }
    }

    fn send(&mut self, message: &Value) {
        writeln!(self.input, "{message}").unwrap();
    }

    /// The answer to `method`, asked with `params`.
    fn ask(&mut self, id: u64, method: &str, params: &Value) -> Value {
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        self.answer(id)
    }

    fn answer(&self, id: u64) -> Value {
        loop {
            let message = self.output.recv_timeout(PATIENCE).unwrap();
            if message["id"] == id && message.get("method").is_none() {
                return message;
            }
        }
    }

    /// The editor closes its end, and rig ends well.
    fn leave(self) {
        let Self {
            mut child, input, ..
        } = self;
        drop(input);
        assert!(child.wait().unwrap().success());
    }
}

#[test]
fn an_editor_is_answered_while_signed_out() {
    let mut editor = Editor::start(Home::new().rig(&["acp"]));
    let told = editor.ask(1, "initialize", &json!({"protocolVersion": 1}));
    assert_eq!(told["result"]["protocolVersion"], 1, "{told}");
    assert_eq!(told["result"]["agentInfo"]["name"], "rig", "{told}");
    editor.leave();
}

#[test]
fn an_editors_turn_runs_and_a_cancelled_one_ends_with_its_command() {
    let home = Home::new();
    let model = Model::start(vec![
        Reply::call("bash", json!({"command": "echo from the shell"})),
        Reply::done("Read."),
        Reply::call(
            "bash",
            json!({"command": "echo up > up.txt; sleep 5; echo late > late.txt"}),
        ),
        Reply::done("Never said."),
    ]);
    let args = ["acp", "--mode", "bypass"];
    let mut editor = Editor::start(home.with_model(&model, &args));
    editor.ask(1, "initialize", &json!({"protocolVersion": 1}));
    let place = json!({"cwd": home.path(), "mcpServers": []});
    let opened = editor.ask(2, "session/new", &place);
    let session = opened["result"]["sessionId"].clone();
    assert!(session.is_string(), "{opened}");
    let prompt =
        |text: &str| json!({"sessionId": session, "prompt": [{"type": "text", "text": text}]});
    let ended = editor.ask(3, "session/prompt", &prompt("read"));
    assert_eq!(ended["result"]["stopReason"], "end_turn", "{ended}");
    assert!(said(&model, 1).contains("from the shell"));

    let params = prompt("wait");
    editor.send(&json!({"jsonrpc": "2.0", "id": 4, "method": "session/prompt", "params": params}));
    let up = home.path().join("up.txt");
    let looked = Duration::from_millis(50);
    crate::common::eventually(PATIENCE, looked, || up.exists().then_some(())).unwrap();
    let cancel = json!({"sessionId": session});
    editor.send(&json!({"jsonrpc": "2.0", "method": "session/cancel", "params": cancel}));
    let ended = editor.answer(4);
    assert_eq!(ended["result"]["stopReason"], "cancelled", "{ended}");
    let late = home.path().join("late.txt");
    let came = crate::common::eventually(Duration::from_secs(6), looked, || {
        late.exists().then_some(())
    });
    assert!(came.is_none(), "the command outlived its stop");
    editor.leave();
}

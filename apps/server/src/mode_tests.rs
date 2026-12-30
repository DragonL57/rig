use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;
use contracts::gate::Subject;

use crate::gate::{Asker, TerminalGate};
use crate::modes::{Modes, built};
use crate::testing::Typed;
use protocol::Approval;

/// Asking at a terminal that reads `typed`, when there is one.
fn asking<'a>(
    mode: &'a ModeCell,
    typed: Option<&'a Typed>,
    waited: &'a (dyn Fn(Duration) + Sync),
) -> ModeGate<'a> {
    let asker = typed.map(|typed| {
        let at_terminal = TerminalGate {
            prompter: typed,
            asking: Box::leak(Box::default()),
        };
        Box::new(at_terminal) as Box<dyn Asker + 'a>
    });
    ModeGate::new(mode, asker, waited)
}

/// A built-in mode with the command line's `rules` beside its own.
fn ruled(name: &str, rules: &Rules) -> Mode {
    Modes::built_in().with(rules).named(name).unwrap()
}

fn effect(tool: &str) -> Effect<'_> {
    Effect {
        tool,
        subject: Subject::None,
        summary: "the summary",
        needs: Needs::Sandbox,
    }
}

fn command(line: &str) -> Effect<'_> {
    Effect {
        tool: "bash",
        subject: Subject::Command(line),
        summary: line,
        needs: Needs::Sandbox,
    }
}

/// An effect that must reach beyond its sandbox: a command the model escalated.
fn open(tool: &str) -> Effect<'_> {
    Effect {
        needs: Needs::Open,
        ..effect(tool)
    }
}

/// A read-only exchange beyond the sandbox: `web_search` (B1a, K5).
fn network_read(tool: &str) -> Effect<'_> {
    Effect {
        needs: Needs::ReadOnlyNetwork,
        ..effect(tool)
    }
}

fn denied(verdict: Verdict) -> String {
    match verdict {
        Verdict::Deny(why) => why,
        Verdict::Allow | Verdict::Workspace | Verdict::ReadOnly => panic!("allowed"),
    }
}

#[test]
fn default_works_in_the_workspace_without_asking() {
    let mode = ModeCell::new(built("default"));
    let typed = Typed::new(&[]);
    let waited = |_: Duration| panic!("nobody waited");
    let gate = asking(&mode, Some(&typed), &waited);
    for tool in ["bash", "apply_patch", "jobs"] {
        assert_eq!(gate.check(effect(tool)), Verdict::Workspace, "{tool}");
    }
    let gate = asking(&mode, None, &waited);
    assert_eq!(gate.check(command("cargo test")), Verdict::Workspace);
    assert!(typed.asked.lock().unwrap().is_empty(), "nobody was asked");
}

#[test]
fn default_asks_what_reaches_beyond_the_sandbox_and_refuses_it_without_anyone() {
    let mode = ModeCell::new(built("default"));
    let typed = Typed::new(&["y\n"]);
    let waited = |_: Duration| {};
    let gate = asking(&mode, Some(&typed), &waited);
    assert_eq!(gate.check(open("bash")), Verdict::Allow);
    assert_eq!(typed.asked.lock().unwrap().len(), 1);
    let gate = asking(&mode, None, &waited);
    assert_eq!(denied(gate.check(open("bash"))), NO_ONE);
    assert_eq!(denied(gate.check(open("apply_patch"))), NO_ONE);
}

#[test]
fn a_read_only_mode_refuses_what_must_leave_its_sandbox() {
    let more = Rules::new(&["bash".into()], &[]).unwrap();
    let mode = ModeCell::new(ruled("plan", &more));
    let typed = Typed::new(&["y\n"]);
    let waited = |_: Duration| panic!("nobody waited");
    let gate = asking(&mode, Some(&typed), &waited);
    let why = denied(gate.check(open("bash")));
    assert!(why.contains("read-only") && why.contains("plan"), "{why}");
    assert!(typed.asked.lock().unwrap().is_empty(), "nobody was asked");
}

#[test]
fn plan_allows_a_read_only_network_effect_without_asking_or_a_rule() {
    let mode = ModeCell::new(built("plan"));
    let typed = Typed::new(&[]);
    let waited = |_: Duration| panic!("nobody waited");
    let gate = asking(&mode, Some(&typed), &waited);
    assert_eq!(gate.check(network_read("bash")), Verdict::Allow);
    assert_eq!(gate.settled(network_read("bash")), Some(Verdict::Allow));
    assert!(typed.asked.lock().unwrap().is_empty(), "nobody was asked");
    let gate = asking(&mode, None, &waited);
    assert_eq!(gate.check(network_read("bash")), Verdict::Allow);
}

#[test]
fn plan_still_refuses_a_denied_read_only_network_effect() {
    let more = Rules::new(&[], &["bash".into()]).unwrap();
    let mode = ModeCell::new(ruled("plan", &more));
    let waited = |_: Duration| {};
    let gate = asking(&mode, None, &waited);
    let why = denied(gate.check(network_read("bash")));
    assert!(why.contains("bash") && !why.contains("read-only"), "{why}");
}

#[test]
fn default_asks_a_read_only_network_effect_when_no_rule_settles_it() {
    let mode = ModeCell::new(built("default"));
    let typed = Typed::new(&["y\n"]);
    let waited = |_: Duration| {};
    let gate = asking(&mode, Some(&typed), &waited);
    assert_eq!(gate.check(network_read("bash")), Verdict::Allow);
    assert_eq!(typed.asked.lock().unwrap().len(), 1);
    let gate = asking(&mode, None, &waited);
    assert_eq!(denied(gate.check(network_read("bash"))), NO_ONE);
    let rules = Rules::new(&["bash".into()], &[]).unwrap();
    mode.set(ruled("default", &rules));
    let gate = asking(&mode, None, &waited);
    assert_eq!(gate.check(network_read("bash")), Verdict::Allow);
}

#[test]
fn plan_runs_commands_read_only_without_asking_and_its_deny_rules_still_refuse() {
    let mode = ModeCell::new(built("plan"));
    let typed = Typed::new(&["y\n"]);
    let waited = |_: Duration| {};
    let gate = asking(&mode, Some(&typed), &waited);
    assert_eq!(gate.check(command("rm -rf src")), Verdict::ReadOnly);
    assert_eq!(gate.check(effect("jobs")), Verdict::ReadOnly);
    assert!(typed.asked.lock().unwrap().is_empty(), "nobody was asked");
    let more = Rules::new(&["bash".into()], &["bash(curl *)".into()]).unwrap();
    mode.set(ruled("plan", &more));
    let gate = asking(&mode, None, &waited);
    assert_eq!(
        gate.check(command("cargo test")),
        Verdict::ReadOnly,
        "an allow does not open it"
    );
    assert!(denied(gate.check(command("curl x"))).contains("plan"));
}

#[test]
fn the_command_lines_rules_join_the_modes() {
    let rules = Rules::new(&["bash(cargo test *)".into()], &["bash(git push *)".into()]).unwrap();
    let mode = ModeCell::new(ruled("default", &rules));
    let waited = |_: Duration| {};
    let gate = asking(&mode, None, &waited);
    assert_eq!(
        gate.check(command("cargo test -q")),
        Verdict::Allow,
        "as it is"
    );
    assert_eq!(gate.check(command("cargo build")), Verdict::Workspace);
    assert!(denied(gate.check(command("git push x"))).contains("bash(git push *)"));
    mode.set(ruled("bypass", &rules));
    assert!(denied(gate.check(command("git push"))).contains("bash(git push *)"));
    assert_eq!(gate.check(command("git status")), Verdict::Allow);
}

/// An asker whose person answers "always" each time, counted.
struct Always<'a>(&'a AtomicUsize);

impl Asker for Always<'_> {
    fn approve(&self, _: &Effect, _: &str) -> Option<Approval> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Some(Approval::Always)
    }
}

#[test]
fn always_is_kept_by_mode() {
    let mode = ModeCell::new(built("default"));
    let asked = AtomicUsize::new(0);
    let count = || asked.load(Ordering::SeqCst);
    let gate = ModeGate::new(&mode, Some(Box::new(Always(&asked))), &|_| {});
    assert_eq!(gate.check(open("bash")), Verdict::Allow);
    assert_eq!(gate.check(open("bash")), Verdict::Allow);
    assert_eq!(count(), 1, "always holds across calls");
    mode.set(Mode::new("review", "", Rules::default(), Reach::Anything));
    assert_eq!(gate.check(open("bash")), Verdict::Allow);
    assert_eq!(gate.check(open("bash")), Verdict::Allow);
    assert_eq!(count(), 2, "review asks once for itself");
    mode.set(built("default"));
    assert_eq!(gate.check(open("bash")), Verdict::Allow);
    assert_eq!(gate.check(open("jobs")), Verdict::Allow);
    assert_eq!(count(), 3, "only bash was always");
}

/// An escalated `line`, as `bash` puts it to the gate: its summary the command and what is said
/// after it.
fn escalated<'a>(line: &'a str, summary: &'a str) -> Effect<'a> {
    Effect {
        summary,
        needs: Needs::Open,
        ..command(line)
    }
}

#[test]
fn always_holds_only_for_what_was_asked() {
    let mode = ModeCell::new(built("default"));
    let asked = AtomicUsize::new(0);
    let gate = ModeGate::new(&mode, Some(Box::new(Always(&asked))), &|_| {});
    let asks = |effect: Effect| {
        let before = asked.load(Ordering::SeqCst);
        assert_eq!(gate.check(effect), Verdict::Allow);
        asked.load(Ordering::SeqCst) > before
    };
    let run = |line: &str| asks(escalated(line, &format!("{line}  (outside the sandbox)")));
    // A package manager's subcommand is held with any arguments.
    assert!(run("npm install"));
    assert!(!run("npm install left-pad"));
    for other in [
        "npm run deploy",
        "git push",
        "npm install x && git push",
        "npm install $(cat list)",
        "LD_PRELOAD=x npm install",
        "npm install x > ~/.zshrc",
        "npm install x; git push",
        "npm install --script-shell ./x",
    ] {
        assert!(run(other), "{other}");
    }
    // Anything else is held as that very command.
    assert!(run("curl https://example.com/a"));
    assert!(!run("curl https://example.com/a"));
    assert!(run("curl https://example.com/b"));
    // Where it runs is part of what was asked; which agent asks is not.
    let home = "npm install  (in ~, outside the workspace)  (outside the sandbox)";
    assert!(asks(escalated("npm install", home)));
    let agent = "[agent scout] npm install  (outside the sandbox)";
    assert!(!asks(escalated("npm install", agent)));
    // A patch is held file by file.
    let patch = |path: &'static str| Effect {
        tool: "apply_patch",
        subject: Subject::Path(path),
        summary: path,
        needs: Needs::Open,
    };
    assert!(asks(patch(".git/config")));
    assert!(!asks(patch(".git/config")));
    assert!(asks(patch(".git/hooks/pre-commit")));
}

#[test]
fn always_said_to_one_mcp_server_opens_neither_the_shell_nor_another() {
    let mode = ModeCell::new(built("default"));
    let asked = AtomicUsize::new(0);
    let gate = ModeGate::new(&mode, Some(Box::new(Always(&asked))), &|_| {});
    let count = || asked.load(Ordering::SeqCst);
    let call = |address: &'static str| Effect {
        tool: "bash",
        subject: Subject::Address(address),
        summary: "call a tool",
        needs: Needs::Open,
    };
    gate.check(call("https://docs.test/mcp tools/list"));
    gate.check(call("https://docs.test/mcp tools/call search"));
    assert_eq!(count(), 1, "the server is held, whatever is done there");
    gate.check(call("https://other.test/mcp tools/call search"));
    gate.check(open("bash"));
    assert_eq!(count(), 3);
}

#[test]
fn bypass_allows_without_asking() {
    let mode = ModeCell::new(built("bypass"));
    let typed = Typed::new(&[]);
    let waited = |_: Duration| panic!("nobody waited");
    let gate = asking(&mode, Some(&typed), &waited);
    for tool in ["bash", "jobs"] {
        assert_eq!(gate.check(effect(tool)), Verdict::Allow, "{tool}");
    }
    assert_eq!(gate.check(network_read("bash")), Verdict::Allow);
    assert!(typed.asked.lock().unwrap().is_empty());
}

#[test]
fn the_time_the_person_takes_is_told() {
    let mode = ModeCell::new(built("default"));
    let typed = Typed::new(&["n\n"]);
    let told = Mutex::new(vec![]);
    let waited = |took: Duration| told.lock().unwrap().push(took);
    let gate = asking(&mode, Some(&typed), &waited);
    assert!(matches!(gate.check(open("bash")), Verdict::Deny(_)));
    assert_eq!(told.lock().unwrap().len(), 1);
}

#[test]
fn the_context_states_the_rules_and_what_becomes_of_the_rest() {
    let default = built("default");
    let more = Rules::new(&["bash(cargo test *)".into()], &[]).unwrap();
    let text = describe(&ruled("default", &more), false, false);
    assert!(
        text.starts_with("default:") && text.contains("bash(cargo test *)"),
        "{text}"
    );
    assert!(text.contains("is refused"), "{text}");
    assert!(describe(&default, true, false).contains("is asked"));
    assert!(describe(&default, true, true).contains("`ask`"));
    assert!(
        !describe(&default, true, false).contains("`ask`"),
        "in exec"
    );
    assert!(
        !describe(&default, false, true).contains("`ask`"),
        "with no terminal"
    );
    // A read-only mode is where a plan is made: its questions are the person's to settle too.
    let plan = built("plan");
    assert!(describe(&plan, true, true).contains("`ask`"), "in plan");
    assert!(
        !describe(&plan, false, true).contains("`ask`"),
        "plan, no terminal"
    );
}

#[test]
fn a_mode_that_allows_every_tool_refuses_nothing_in_its_text() {
    for terminal in [true, false] {
        let text = describe(&built("bypass"), terminal, false);
        assert!(
            text.starts_with("bypass:") && text.contains("whatever they do"),
            "{text}"
        );
        assert!(
            !text.contains("is asked")
                && !text.contains("is refused")
                && !text.contains("every part"),
            "{text}"
        );
    }
    assert!(describe(&built("bypass"), true, true).contains("`ask`"));
}

#[cfg(unix)]
#[test]
fn a_read_only_mode_tells_the_model_its_commands_change_nothing() {
    for terminal in [true, false] {
        let text = describe(&built("plan"), terminal, false);
        assert!(
            text.starts_with("plan:") && text.contains("sandbox"),
            "{text}"
        );
        assert!(
            !text.contains("is asked") && !text.contains("is refused"),
            "{text}"
        );
        assert!(
            text.contains("web search is allowed without asking"),
            "{text}"
        );
    }
}

#[cfg(unix)]
#[test]
fn the_default_mode_tells_the_model_where_its_commands_write_and_how_to_reach_further() {
    let text = describe(&built("default"), true, false);
    assert!(
        text.contains("sandbox") && text.contains("workspace") && text.contains("`escalate`"),
        "{text}"
    );
    assert!(text.contains("is asked"), "{text}");
    let text = describe(&built("default"), false, false);
    assert!(
        text.contains("`escalate`") && text.contains("is refused"),
        "{text}"
    );
}

#[test]
fn a_switch_and_the_list_tell_the_person_each_mode_in_one_short_line() {
    // The bug: Shift+Tab printed the whole text the model is given, three rows of it for `plan`.
    let modes = Modes::built_in();
    assert_eq!(switched(&built("plan")), "Mode: plan. Read-only.\n");
    assert_eq!(
        switched(&built("bypass")),
        "Mode: bypass. Everything runs without asking (-y).\n"
    );
    assert_eq!(
        list(&built("plan"), modes.all()),
        "  default     Works in the workspace without asking\n\
         * plan        Read-only\n  \
         bypass      Everything runs without asking (-y)\n"
    );
}

/// An editor's MCP server over HTTP, through the mode as it is: a rule on its whole address lets
/// its uses through unasked, the same server with another query is asked as any effect beyond the
/// sandbox, and with no one to ask refused.
#[test]
fn a_rule_on_an_mcp_servers_address_settles_its_uses_through_the_mode() {
    let allow = ["bash(https://h.test/mcp?team=a&x=1 tools/*)".into()];
    let rules = Rules::new(&allow, &[]).unwrap();
    let mode = ModeCell::new(ruled("default", &rules));
    let waited = |_: Duration| {};
    let gate = asking(&mode, None, &waited);
    let using = |address| Effect {
        tool: "bash",
        subject: Subject::Address(address),
        summary: "list the MCP tools of window",
        needs: Needs::Open,
    };
    let ours = using("https://h.test/mcp?team=a&x=1 tools/list");
    assert_eq!(gate.check(ours), Verdict::Allow);
    let theirs = using("https://h.test/mcp?team=b&x=1 tools/list");
    assert_eq!(denied(gate.check(theirs)), NO_ONE);
}

/// Where the system has no sandbox the model is told so, and what happens to a command instead.
#[test]
fn a_system_with_no_sandbox_is_not_said_to_have_one() {
    let refused = unconfined(Reach::ReadOnly, true);
    assert!(refused.contains("every command is refused"), "{refused}");
    let asked = unconfined(Reach::Workspace, true);
    assert!(asked.contains("asked of the person"), "{asked}");
    let alone = unconfined(Reach::Workspace, false);
    assert!(
        alone.contains("a command no rule allows is refused"),
        "{alone}"
    );
    for said in [refused, asked, alone] {
        assert!(said.contains("no sandbox"), "{said}");
    }
}

/// Says not to ask again, once the others had the time to come and wait behind it.
struct Unhurried(AtomicUsize);

impl Asker for &Unhurried {
    fn approve(&self, _: &Effect, _: &str) -> Option<Approval> {
        self.0.fetch_add(1, Ordering::SeqCst);
        let (_held, never) = std::sync::mpsc::sync_channel::<()>(0);
        let _ = never.recv_timeout(Duration::from_millis(200));
        Some(Approval::Always)
    }
}

#[test]
fn calls_made_at_once_ask_one_question_when_its_answer_settles_them_all() {
    // A program calls a server many times at once: each was a question of its own, though the first
    // was answered with "don't ask again".
    let mode = ModeCell::new(built("default"));
    let unhurried = Unhurried(AtomicUsize::new(0));
    let waited = |_: Duration| {};
    let gate = ModeGate::new(&mode, Some(Box::new(&unhurried)), &waited);
    std::thread::scope(|scope| {
        for _ in 0..8 {
            let call = std::thread::Builder::new().name("call".into());
            let ask = || assert_eq!(gate.check(open("bash")), Verdict::Allow);
            call.spawn_scoped(scope, ask).unwrap();
        }
    });
    assert_eq!(unhurried.0.load(Ordering::SeqCst), 1);
}

/// Says no to every question.
struct Never(AtomicUsize);

impl Asker for &Never {
    fn approve(&self, _: &Effect, _: &str) -> Option<Approval> {
        self.0.fetch_add(1, Ordering::SeqCst);
        let (_held, never) = std::sync::mpsc::sync_channel::<()>(0);
        let _ = never.recv_timeout(Duration::from_millis(200));
        Some(Approval::No(Some("use the cache".into())))
    }
}

#[test]
fn one_no_answers_every_call_of_a_program_and_none_of_the_next() {
    use contracts::chat::ToolCall;
    use contracts::hooks::Hooks;
    use contracts::tool::{ToolError, ToolOutput};
    let mode = ModeCell::new(built("default"));
    let never = Never(AtomicUsize::new(0));
    let waited = |_: Duration| {};
    let gate = ModeGate::new(&mode, Some(Box::new(&never)), &waited);
    let output = crate::output::Output::new(false, false, None);
    let calls = crate::compose::Calls::new(&output, None);
    // As a program's calls come: many at once, and more as those end.
    let program = |id: &str| {
        let call = ToolCall {
            id: id.into(),
            name: "mcp".into(),
            arguments: serde_json::Value::Null,
        };
        let work = || {
            let refused = || match gate.check(open("bash")) {
                Verdict::Deny(why) => Err(ToolError::Failed(why)),
                Verdict::Allow | Verdict::Workspace | Verdict::ReadOnly => {
                    Ok(ToolOutput::default())
                }
            };
            for _ in 0..3 {
                // Each call reads the person's own words.
                let why = calls.call(&call, &refused).unwrap_err().to_string();
                assert!(why.contains("use the cache"), "{why}");
            }
        };
        std::thread::scope(|scope| {
            for _ in 0..4 {
                let thread = std::thread::Builder::new().name("call".into());
                thread.spawn_scoped(scope, work).unwrap();
            }
        });
    };
    program("program-0");
    assert_eq!(never.0.load(Ordering::SeqCst), 1);
    program("program-1");
    assert_eq!(never.0.load(Ordering::SeqCst), 2);
    // The model's own calls are each a question, whatever a program was told.
    for asked in [3, 4] {
        assert!(denied(gate.check(open("bash"))).contains("use the cache"));
        assert_eq!(never.0.load(Ordering::SeqCst), asked);
    }
}

#[test]
fn what_takes_no_person_is_settled_and_what_would_be_asked_is_not_until_they_said_always() {
    let mode = ModeCell::new(built("default"));
    let asked = AtomicUsize::new(0);
    let gate = ModeGate::new(&mode, Some(Box::new(Always(&asked))), &|_| {});
    assert_eq!(gate.settled(effect("bash")), Some(Verdict::Workspace));
    assert_eq!(gate.settled(open("bash")), None);
    assert_eq!(gate.settled(network_read("bash")), None);
    assert_eq!(gate.check(open("bash")), Verdict::Allow);
    // Asked once, by the call that was made: settled from then on.
    assert_eq!(gate.settled(open("bash")), Some(Verdict::Allow));
    assert_eq!(asked.load(Ordering::SeqCst), 1);
    mode.set(built("plan"));
    assert!(matches!(gate.settled(open("bash")), Some(Verdict::Deny(_))));
    assert_eq!(gate.settled(network_read("bash")), Some(Verdict::Allow));
    // Once the task is stopped it is refused, asked or not.
    let stopped = crate::gate::Stoppable {
        inner: &gate,
        stopped: &|| true,
    };
    assert!(matches!(
        stopped.settled(effect("bash")),
        Some(Verdict::Deny(_))
    ));
}

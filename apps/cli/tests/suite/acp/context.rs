//! The context an ACP session's first request carries, byte for byte (the prompt cache depends on
//! it), and that gathering it holds nobody.

use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;
use std::process::Command;

use super::*;
use crate::common::home::output;

/// Programs of the test's own, first on the `PATH`: every runtime the context names, and a `git`
/// that answers once `answers` exists.
struct Programs {
    dir: Home,
    answers: PathBuf,
}

impl Programs {
    fn new() -> Self {
        let dir = Home::new();
        let answers = dir.path().join("answers");
        let git = format!(
            "[ \"$1\" = --version ] && exit\n\
             while [ ! -e '{}' ]; do sleep 0.02; done\n\
             case \"$*\" in\n\
             *status*) printf '## main\\n M parser.rs\\n';;\n\
             *log*) printf 'abc1234 The first commit\\n';;\n\
             esac\n",
            answers.display()
        );
        for (name, body) in [
            ("git", git.as_str()),
            ("python3", ""),
            ("node", ""),
            ("bun", ""),
            ("rg", ""),
        ] {
            let file = dir.path().join(name);
            std::fs::write(&file, format!("#!/bin/sh\n{body}")).unwrap();
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        // The system may check a new program as it is first run, for seconds beside other tests'
        // (macOS): not inside the 3 s rig gives git.
        let ran = output(Command::new(dir.path().join("git")).arg("--version"));
        assert!(ran.status.success());
        Self { dir, answers }
    }

    /// `git` answers from now on.
    fn answer(&self) {
        std::fs::write(&self.answers, "").unwrap();
    }

    /// An ACP agent that finds these programs, its workspace a repository with instructions.
    fn agent(&self, home: &Home, model: &Model) -> Client {
        std::fs::create_dir_all(home.path().join(".git")).unwrap();
        std::fs::write(home.path().join("AGENTS.md"), "Say it plainly.\n").unwrap();
        let mut command = home.with_model(model, &["acp"]);
        let system = std::env::var("PATH").unwrap();
        command.env("PATH", format!("{}:{system}", self.dir.path().display()));
        Client::spawn(command)
    }
}

/// The first request `model` was sent holds the whole context of the workspace of
/// [`Programs::agent`], nothing more and nothing in another place. The day and the mode's rules
/// are the request's own: what they say is `context_tests.rs`' and `mode_tests.rs`' to hold.
fn holds_the_context(home: &Home, model: &Model) {
    let request = &model.requests()[0];
    // What lasts between sessions, marked for the cache, then what is this one's.
    let (lasting, now) = (&request["messages"][1], &request["messages"][2]);
    let context = now["content"].as_str().unwrap();
    let line = |name: &str| {
        (context.lines())
            .find(|line| line.starts_with(name))
            .unwrap()
    };
    let root = home.path().canonicalize().unwrap();
    let expected = format!(
        "<context>\n<environment>\nWorking directory: {root} (the workspace root)\n\
         System: {os} {arch}\n\
         Runtimes: python3, node, bun (for a script: use whichever makes the job simplest)\n\
         Search: `rg`\n\
         Pictures and PDFs: `cat` shows you one, or several at once, as large as you can see it, a \
         long page in parts: look yourself, with no OCR, no cropping and no conversion\n{date}\n{mode}\n</environment>\n\n\
         <repository>\nBranch: main\n\
         Changes (`git status --short`, as the session began):\n M parser.rs\n\
         Last commits:\nabc1234 The first commit\n</repository>\n</context>",
        root = root.display(),
        os = std::env::consts::OS,
        arch = std::env::consts::ARCH,
        date = line("Date: "),
        mode = line("Mode: default: "),
    );
    assert_eq!(context, expected);
    let expected = format!(
        "<project_instructions path=\"{root}/AGENTS.md\">\nSay it plainly.\n\
         </project_instructions>\n</context>",
        root = root.display(),
    );
    let said = lasting["content"][0]["text"].as_str().unwrap();
    assert!(said.contains("Five jobs, in order"), "{said}");
    assert_eq!(said.split("\n\n").last().unwrap_or_default(), expected);
}

#[test]
fn a_sessions_first_request_holds_the_whole_context() {
    let (home, programs) = (Home::new(), Programs::new());
    let model = Model::start(vec![Reply::done("Done.")]);
    programs.answer();
    let mut agent = programs.agent(&home, &model);
    agent.initialize(2);
    let session = agent.open(&home);
    agent.call(3, "session/prompt", prompt(&session, "Look.", "one"));
    agent.wait(|message| message["params"]["update"]["state"] == "idle");
    holds_the_context(&home, &model);
    agent.finish();
}

#[test]
fn a_session_opens_while_git_is_still_asked_and_its_context_says_what_git_answered() {
    // Every session of the connection waits on the thread that opens one: git's 3 s in a large
    // tree would hold them all. Here git answers only once the session is open.
    let (home, programs) = (Home::new(), Programs::new());
    let model = Model::start(vec![Reply::done("Done.")]);
    let mut agent = programs.agent(&home, &model);
    agent.initialize(2);
    let session = agent.open(&home);
    programs.answer();
    agent.call(3, "session/prompt", prompt(&session, "Look.", "one"));
    agent.wait(|message| message["params"]["update"]["state"] == "idle");
    holds_the_context(&home, &model);
    agent.finish();
}

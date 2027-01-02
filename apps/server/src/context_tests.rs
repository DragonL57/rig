use contracts::history::Turn;

use super::*;
use crate::instructions::{FILE_LIMIT, TOTAL_LIMIT};
use crate::testing::Scratch;

fn environment(root: &Path) -> Environment<'_> {
    Environment {
        root,
        private: &[],
        now: 1_792_627_200,
        runtimes: &[],
        answer: Answer::Plain,
        skills: "",
        repository: "",
    }
}

#[test]
fn what_lasts_between_sessions_holds_nothing_that_changes_with_one() {
    // The prompt cache holds a prompt up to where it changes: a commit, a day or a mode apart, two
    // sessions of a workspace open with the same instructions, word for word (C4).
    let scratch = Scratch::new();
    scratch.file("AGENTS.md", "Say it plainly.");
    let first = gather(&environment(scratch.path()));
    let later = gather(&Environment {
        repository: "<repository>\nBranch: main\n</repository>",
        now: 1_792_627_200 + 86_400,
        ..environment(scratch.path())
    });
    assert_eq!(first.lasting, later.lasting);
    assert!(first.lasting.contains("Say it plainly."));
    let (place, repository) = (
        later.now.find("</environment>").unwrap(),
        later.now.find("<repository>").unwrap(),
    );
    assert!(place < repository, "{}", later.now);
    assert!(!later.now.contains("Say it plainly."), "said once");
    assert!(!first.now.contains("<repository>"));
}

#[test]
fn an_answer_the_interface_draws_is_told_the_forms_it_draws_and_a_plain_one_is_not() {
    let scratch = Scratch::new();
    let drawn = gather(&Environment {
        answer: Answer::Drawn(flowdown_widgets::Sections::none()),
        ..environment(scratch.path())
    });
    let asked_lean = drawn.plain;
    let drawn = drawn.lasting;
    let (forms, instructions) = (
        drawn.find("<answer_format>\n# Answer format").unwrap(),
        drawn.find("No project instructions").unwrap(),
    );
    // Before the instructions: the person's own say how they want an answer, and come last.
    assert!(forms < instructions, "{drawn}");
    assert!(drawn.contains("> [!STEPS]") && drawn.contains("\n</answer_format>\n\n"));
    let plain = gather(&environment(scratch.path())).lasting;
    for needed in [
        "# Native rendering",
        "#### Best case",
        "not a prose quote block",
    ] {
        assert!(drawn.contains(needed), "missing {needed:?} in {drawn}");
        assert!(!plain.contains(needed), "{needed:?} in {plain}");
        assert!(!asked_lean.contains(needed), "{needed:?} in {asked_lean}");
    }
    assert!(
        !plain.contains("answer_format") && !plain.contains("[!"),
        "{plain}"
    );
    // A lean conversation is told none of the forms, whatever draws its answer; `lasting` adds
    // only the standing workflow block on top of the same instructions (K10).
    assert!(plain.contains(&asked_lean), "{asked_lean}");
}

#[test]
fn the_workflow_is_told_in_lasting_but_not_in_a_lean_conversation() {
    let scratch = Scratch::new();
    let gathered = gather(&environment(scratch.path()));
    let text = &gathered.lasting;
    assert!(text.contains("Five jobs, in order"), "{text}");
    assert!(text.contains("Fan out independent reads"), "{text}");
    assert!(!gathered.plain.contains("Five jobs, in order"));
    assert!(!gathered.now.contains("Five jobs, in order"));
}

#[test]
fn the_workflow_states_the_two_loops_tool_results_and_checked_phase_notes() {
    let scratch = Scratch::new();
    let text = gather(&environment(scratch.path())).lasting;
    for needed in [
        "outer loop",
        "inner loop",
        "one result per call",
        "no tool call ends the task",
        "self-contained brief",
        "short note",
        "actual outcome",
        "ask for a smaller part",
    ] {
        assert!(text.contains(needed), "missing {needed:?} in {text}");
    }
}

#[test]
fn the_workflow_captures_corrections_and_records_adversarial_disagreements() {
    let scratch = Scratch::new();
    let text = gather(&environment(scratch.path())).lasting;
    let body = |from: &str, to: &str| {
        let start = text.find(from).unwrap() + from.len();
        let end = text.get(start..).unwrap().find(to).unwrap() + start;
        text.get(start..end).unwrap()
    };
    let remember = body("4. Remember it.", "5. Know when to stop.");
    for needed in [
        "while the reason is fresh",
        "intent, acceptance criteria and decisions",
        "changed the code or the requirement",
    ] {
        assert!(
            remember.contains(needed),
            "missing {needed:?} in {remember}"
        );
    }
    let review = body("5. Review", "6. Finalize");
    for needed in [
        "defends the implementation",
        "accepted risk",
        "follow-up",
        "human call",
        "skim settled calls",
        "reopen",
    ] {
        assert!(review.contains(needed), "missing {needed:?} in {review}");
    }
}

#[test]
fn the_strict_loop_names_the_stages_in_order_and_gates_commit_on_the_person() {
    let scratch = Scratch::new();
    let text = gather(&environment(scratch.path())).lasting;
    let stages = [
        "1. Research",
        "2. Plan",
        "3. Plan review",
        "4. Implement",
        "5. Review",
        "6. Finalize",
    ];
    let mut at = 0;
    for stage in stages {
        let rest = text.get(at..).unwrap();
        assert!(rest.contains(stage), "missing {stage:?} in order in {text}");
        let found = rest.find(stage).unwrap();
        at += found + stage.len();
    }
    assert!(text.contains("commit or push"), "{text}");
    assert!(text.contains("only when the person's goal names"), "{text}");

    let body = |from: &str, to: &str| {
        let start = text.find(from).unwrap() + from.len();
        let end = text.get(start..).unwrap().find(to).unwrap() + start;
        text.get(start..end).unwrap()
    };
    let research = body("1. Research", "2. Plan");
    assert!(research.contains("agents spawn"), "{research}");
    assert!(research.contains("no writes"), "{research}");
    let plan = body("2. Plan", "3. Plan review");
    assert!(plan.contains("check that proves the change"), "{plan}");
    assert!(plan.contains("`spec/`"), "{plan}");
    let review_plan = body("3. Plan review", "4. Implement");
    assert!(
        review_plan.contains("fresh-context reviewer"),
        "{review_plan}"
    );
    assert!(review_plan.contains("no writes"), "{review_plan}");
    let implement = body("4. Implement", "5. Review");
    assert!(implement.contains("agents split"), "{implement}");
    assert!(implement.contains("failing check per part"), "{implement}");
    assert!(implement.contains("one writer per file"), "{implement}");
    let review = body("5. Review", "6. Finalize");
    assert!(review.contains("at most"), "{review}");
    assert!(review.contains("two rounds"), "{review}");
    assert!(review.contains("concrete anchored findings"), "{review}");
    let finalize = text.get(text.find("6. Finalize").unwrap()..).unwrap();
    assert!(finalize.contains("rig spec validate"), "{finalize}");
    assert!(finalize.contains("scripts/check"), "{finalize}");
}

#[test]
fn a_spec_pointer_is_in_now_only_when_the_project_has_a_spec() {
    let scratch = Scratch::new();
    assert!(
        !gather(&environment(scratch.path()))
            .now
            .contains("<spec_data>")
    );
    scratch.file(
        "spec/INDEX.md",
        "## Current task\nRIG-1\n\n## Next check\n`cargo test`\n",
    );
    scratch.file("spec/ARCHITECTURE.md", "## Rules\n- C-1: no cycles.\n");
    let now = gather(&environment(scratch.path())).now;
    assert!(now.contains("<spec_data>"), "{now}");
    assert!(now.contains("Current task:"), "{now}");
    assert!(now.contains("Next check:"), "{now}");
    assert!(now.contains("Rules:"), "{now}");
    assert!(now.contains("</spec_data>"), "{now}");
}

#[test]
fn the_workflow_assigns_context_to_each_state() {
    let scratch = Scratch::new();
    let gathered = gather(&environment(scratch.path()));
    let text = &gathered.lasting;
    assert!(text.contains("## Context by state"), "{text}");
    assert!(!gathered.plain.contains("## Context by state"));
    assert!(!gathered.now.contains("## Context by state"));
    let section = text
        .get(text.find("## Context by state").unwrap()..)
        .unwrap();
    for needed in [
        "stable prefix carries general rules",
        "tagged data",
        "Read only the rule and document",
        "durable facts",
        "acceptance criteria",
        "owned files",
        "anchored findings naming paths and lines",
        "current task and rules",
        "stop conditions",
        "plan text",
        "self-contained brief",
        "rejected approaches",
        "failing check",
        "what it did, found",
        "diff and the check report",
        "validation results",
    ] {
        assert!(section.contains(needed), "missing {needed:?} in {section}");
    }
    for forbidden in [
        "apps/",
        "packages/",
        "scripts/",
        "spec/tasks/",
        "RIG-",
        "cargo ",
        ".rs",
    ] {
        assert!(
            !section.contains(forbidden),
            "project-specific {forbidden:?} in {section}"
        );
    }
}

#[test]
fn the_native_bridge_is_told_when_widgets_are_enabled_too() {
    let scratch = Scratch::new();
    let with_widgets = gather(&Environment {
        answer: Answer::Drawn(flowdown_widgets::Sections::all()),
        ..environment(scratch.path())
    })
    .lasting;
    assert!(with_widgets.contains("<slider"), "{with_widgets}");
    assert!(
        with_widgets.contains("# Native rendering"),
        "{with_widgets}"
    );
}

#[cfg(unix)]
#[test]
fn the_runtimes_on_the_path_are_named_in_a_fixed_order_and_only_those() {
    use std::os::unix::fs::PermissionsExt;
    let scratch = Scratch::new();
    let program = |dir: &str, name: &str, mode: u32| {
        let path = scratch.file(&format!("{dir}/{name}"), "#!/bin/sh\n");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    program("a", "bun", 0o755);
    program("b", "python3", 0o755);
    // Not a program: no one can run it.
    program("b", "node", 0o644);
    program("b", "rg", 0o755);
    let path = std::env::join_paths([scratch.path().join("a"), scratch.path().join("b")]).unwrap();
    assert_eq!(runtimes(&path), ["python3", "bun", "rg"]);
    assert!(runtimes(std::ffi::OsStr::new("")).is_empty());
}

#[test]
fn the_environment_names_the_runtimes_found_and_says_nothing_when_there_are_none() {
    let scratch = Scratch::new();
    let found = Environment {
        runtimes: &["python3", "node"],
        ..environment(scratch.path())
    };
    assert!(
        describe(&found).contains("\nRuntimes: python3, node (for a script: use whichever"),
        "{}",
        describe(&found)
    );
    assert!(!describe(&environment(scratch.path())).contains("Runtimes"));
}

#[test]
fn the_environment_says_how_to_search_by_whether_rg_is_there() {
    let scratch = Scratch::new();
    let with = describe(&Environment {
        runtimes: &["python3", "rg"],
        ..environment(scratch.path())
    });
    assert!(with.contains("\nSearch: `rg`"), "{with}");
    assert!(!with.contains("python3, rg"), "{with}");
    let without = describe(&environment(scratch.path()));
    assert!(
        without.contains("\nSearch: `grep` (`rg` is not installed)"),
        "{without}"
    );
}

#[test]
fn instructions_run_from_the_repository_root_down_to_the_workspace() {
    let scratch = Scratch::new();
    std::fs::create_dir_all(scratch.path().join("repo/.git")).unwrap();
    scratch.file("AGENTS.md", "outside the repository");
    scratch.file("repo/AGENTS.md", "root rules");
    scratch.file("repo/app/AGENTS.md", "app rules");
    scratch.file("repo/app/web/README.md", "not instructions");
    let workspace = scratch.path().join("repo/app/web");
    let found = instructions(&workspace, &[]).0;
    assert!(!found.contains("outside the repository"));
    let (root, app) = (
        found.find("root rules").unwrap(),
        found.find("app rules").unwrap(),
    );
    assert!(root < app, "the deeper file comes later: {found}");
    assert!(found.contains(&format!(
        "<project_instructions path=\"{}\">",
        written(&scratch.path().join("repo/AGENTS.md"))
    )));
    assert_eq!(found.matches("</project_instructions>").count(), 2);
}

#[test]
fn a_workspace_with_no_instruction_file_says_so_and_no_search_for_one_is_needed() {
    let scratch = Scratch::new();
    std::fs::create_dir_all(scratch.path().join("repo/.git")).unwrap();
    let found = instructions(&scratch.path().join("repo"), &[]).0;
    assert!(
        found.contains(NONE_FOUND),
        "the model is told, rather than left to walk the disk for one: {found}"
    );
    scratch.file("repo/AGENTS.md", "root rules");
    assert!(
        !instructions(&scratch.path().join("repo"), &[])
            .0
            .contains(NONE_FOUND)
    );
}

#[test]
fn outside_a_repository_only_the_workspace_counts() {
    // Inside a repository the walk rightly finds it, so this needs a directory outside any.
    let Some(scratch) = Scratch::outside_repository() else {
        eprintln!(
            "SKIPPED outside_a_repository_only_the_workspace_counts: every temporary directory \
             is inside a git repository"
        );
        return;
    };
    scratch.file("AGENTS.md", "parent rules");
    scratch.file("work/AGENTS.md", "work rules");
    let found = instructions(&scratch.path().join("work"), &[]).0;
    assert!(found.contains("work rules"));
    assert!(!found.contains("parent rules"));
    assert_eq!(
        instructions(&scratch.path().join("nowhere"), &[]).0,
        NONE_FOUND
    );
}

#[test]
fn instructions_are_capped_per_file_and_in_all() {
    let scratch = Scratch::new();
    std::fs::create_dir_all(scratch.path().join(".git")).unwrap();
    scratch.file("AGENTS.md", &"a".repeat(FILE_LIMIT + 10));
    scratch.file("b/AGENTS.md", &"b".repeat(FILE_LIMIT + 10));
    scratch.file("b/c/AGENTS.md", "c rules");
    let found = instructions(&scratch.path().join("b/c"), &[]).0;
    assert!(found.contains(&"a".repeat(FILE_LIMIT)));
    assert!(!found.contains(&"a".repeat(FILE_LIMIT + 1)));
    assert_eq!(found.matches("[10 more bytes not shown").count(), 2);
    assert!(found.len() < TOTAL_LIMIT + 1024, "{} bytes", found.len());
    assert!(
        !found.contains("c rules"),
        "nothing is left for a third file"
    );
}

#[test]
fn a_cut_never_splits_a_character() {
    assert_eq!(cut("h\u{e9}llo", 2), "h");
    assert_eq!(cut("short", 10), "short");
}

#[test]
fn the_environment_says_where_when_and_how() {
    let scratch = Scratch::new();
    let text = gather(&environment(scratch.path())).now;
    assert!(text.starts_with("<environment>\n"));
    assert!(text.contains(&format!("Working directory: {}", written(scratch.path()))));
    assert!(text.contains("Date: 2026-10-22 (UTC)"));
    assert!(text.contains("</environment>"));
}

#[test]
fn a_resumed_session_tells_what_was_asked_before() {
    let scratch = Scratch::new();
    let session = Session {
        id: "1-ab".into(),
        turns: vec![
            turn("fix the parser", "Fixed it."),
            turn("add a test", "Added."),
        ],
        ..Session::default()
    };
    let text = going_on(scratch.path(), &session);
    assert!(text.contains("<previous_session id=\"1-ab\">"));
    assert!(text.contains("1. Task: fix the parser\n   Ended: done\n   Answer: Fixed it."));
    assert!(text.contains("2. Task: add a test"));
    let empty = Session::default();
    assert!(!going_on(scratch.path(), &empty).contains("previous_session"));
}

fn turn(goal: &str, answer: &str) -> Turn {
    Turn {
        goal: goal.into(),
        answer: answer.into(),
        status: "done".into(),
        at: 1,
        steps: vec![],
    }
}

#[test]
fn a_huge_earlier_task_hides_neither_itself_nor_the_others() {
    let scratch = Scratch::new();
    let piped = format!(
        "fix it\n\n<stdin>\n{}\n</stdin>",
        "log line\n".repeat(12_000)
    );
    let session = Session {
        id: "1-ab".into(),
        turns: vec![
            turn("first task", "One."),
            turn(&"x".repeat(100_000), "Two."),
            turn(&piped, "Three."),
        ],
        ..Session::default()
    };
    let text = going_on(scratch.path(), &session);
    assert!(text.contains("1. Task: first task"), "{text}");
    assert!(text.contains(&format!("2. Task: {}…", "x".repeat(GOAL_LIMIT))));
    assert!(text.contains("3. Task: fix it [with stdin, not kept here]"));
    assert!(!text.contains("log line"));
}

#[test]
fn a_session_from_another_workspace_says_where_it_ran() {
    let scratch = Scratch::new();
    let here = scratch.path().display().to_string();
    let mut session = Session {
        id: "1-ab".into(),
        workspace: "/elsewhere/repo".into(),
        turns: vec![turn("fix the parser", "Fixed it.")],
        ..Session::default()
    };
    let text = going_on(scratch.path(), &session);
    assert!(text.contains("Its tasks ran in /elsewhere/repo, not in this workspace"));
    session.workspace = here.clone();
    let text = going_on(scratch.path(), &session);
    assert!(text.contains(&format!("Its tasks ran in this workspace, {here}.")));
}

#[test]
fn a_saved_session_resumed_goes_on_after_the_fresh_context() {
    let scratch = Scratch::new();
    let session = Session {
        id: "1-ab".into(),
        turns: vec![turn("fix the parser", "Fixed it.")],
        ..Session::default()
    };
    let fresh = gather(&environment(scratch.path())).now;
    let text = resumed(&fresh, &session, scratch.path());
    assert!(text.starts_with(&fresh) && text.contains("<previous_session"));
    let empty = Session::default();
    assert_eq!(resumed(&fresh, &empty, scratch.path()), fresh);
}

/// The context of a run that resumes `session`.
fn going_on(root: &Path, session: &Session) -> String {
    resumed(&gather(&environment(root)).now, session, root)
}

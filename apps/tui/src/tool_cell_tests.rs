use super::*;
use crate::style;
use crate::test_support::{done, label as said};

/// A call that ended with `report` for the model and `shown` for the person alone.
fn done_shown(report: &str, shown: &str) -> Outcome {
    Outcome::Done {
        report: report.into(),
        shown: shown.into(),
        pictures: vec![],
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "a test helper takes its arguments as the tests write them, by value"
)]
fn shown(name: &str, label: Label, state: State, width: usize) -> String {
    let lines = lines(name, &label, &state, width, Fold::Folded);
    lines
        .iter()
        .map(style::plain)
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn a_command_shows_the_ends_of_what_it_printed() {
    let printed: Vec<String> = (1..=12).map(|n| format!("line {n}")).collect();
    let report = format!(
        "Exit code: 0\nWall time: 0.4 seconds\nOutput:\n{}",
        printed.join("\n")
    );
    insta::assert_snapshot!([
        shown("bash", said("Running", "Ran", "seq 12 | sed 's/^/line /'"), State::Done(&done(&report)), 80),
        shown("bash", said("Running", "Ran", "touch a"), State::Done(&done("Exit code: 0\nWall time: 0.0 seconds\nOutput:")), 80),
    ].join("\n"), @r"
    • Ran seq 12 | sed 's/^/line /'
      └ line 1
        line 2
        … +7 lines (ctrl+o to open)
        line 10
        line 11
        line 12
    • Ran touch a
      └ (no output)
    ");
}

#[test]
fn a_long_command_wraps_under_a_rule_and_long_output_is_cut() {
    let report = format!(
        "Exit code: 0\nWall time: 1.0 seconds\nOutput:\n{}",
        "x".repeat(100)
    );
    insta::assert_snapshot!(shown("bash", said("Running", "Ran", "find . -maxdepth 3 -not -path '*/node_modules/*' -not -path '*/.git/*' -name '*.rs'"), State::Done(&done(&report)), 48), @r"
    • Ran find . -maxdepth 3 -not -path
      │ '*/node_modules/*' -not -path '*/.git/*'
      │ -name '*.rs'
      └ xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx…
    ");
}

#[test]
fn a_failing_command_ends_with_how_it_exited_in_red() {
    let outcome = done(
        "Exit code: 101\nWall time: 2.1 seconds\nOutput:\nerror[E0425]: cannot find value `x`",
    );
    let lines = lines(
        "bash",
        &said("Running", "Ran", "cargo build"),
        &State::Done(&outcome),
        80,
        Fold::Folded,
    );
    insta::assert_snapshot!(lines.iter().map(style::plain).collect::<Vec<_>>().join("\n"), @r"
    • Ran cargo build
      └ error[E0425]: cannot find value `x`
        Exit code: 101
    ");
    assert_eq!(lines[0].spans[0].style, style::failed());
    assert_eq!(lines[2].spans[1].style, style::failed());
}

#[test]
fn a_command_in_the_background_has_not_failed_and_says_so_in_a_few_words() {
    // `run_in_background`, and a command moved there at its wait: no exit code yet, no failure,
    // and the long lines meant for the model are not the person's.
    let started = done(
        "Running in the background: job `ticks` (job-2); its end comes back to you on its own as \
         a <background> message. Nothing more is needed to learn its end.\nWhole output: /t/1.log",
    );
    let moved = done(
        "Still running after: 120.0 seconds (moved to the background as job `cargo test` \
         (job-1); its end comes back to you on its own.)\nWhole output: /t/2.log\n\
         Output so far:\nrunning 12 tests",
    );
    let label = said("Running", "Ran", "cargo test");
    let started_lines = lines("bash", &label, &State::Done(&started), 80, Fold::Folded);
    let moved_lines = lines("bash", &label, &State::Done(&moved), 80, Fold::Folded);
    let plain = |lines: &[Line<'static>]| {
        lines
            .iter()
            .map(style::plain)
            .collect::<Vec<_>>()
            .join("\n")
    };
    insta::assert_snapshot!([plain(&started_lines), plain(&moved_lines)].join("\n"), @r"
    • Started cargo test
      └ Running in the background
    • Started cargo test
      └ running 12 tests
        Moved to the background after 120.0 s
    ");
    for lines in [&started_lines, &moved_lines] {
        assert_ne!(lines[0].spans[0].style, style::failed());
        assert!(
            lines
                .iter()
                .flat_map(|line| &line.spans)
                .all(|span| span.style != style::failed())
        );
    }
}

#[test]
fn a_running_call_has_a_dim_bullet_and_a_present_verb() {
    let lines = lines(
        "bash",
        &said("Running", "Ran", "cargo test"),
        &State::Running,
        80,
        Fold::Folded,
    );
    assert_eq!(style::plain(&lines[0]), "• Running cargo test");
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].spans[0].style, style::dim());
}

#[test]
fn files_say_what_changed() {
    let edited = done("Success. Updated the following files:\nM src/a.rs");
    let several = done("Success. Updated the following files:\nM src/a.rs\nD src/b.rs");
    insta::assert_snapshot!([
        shown("apply_patch", said("Patching", "Patched", "src/a.rs"), State::Done(&edited), 80),
        shown("apply_patch", said("Patching", "Patched", "src/a.rs, src/b.rs"), State::Done(&several), 80),
    ].join("\n"), @r"
    • Patched src/a.rs
      └ M src/a.rs
    • Patched src/a.rs, src/b.rs
      └ M src/a.rs
        D src/b.rs
    ");
}

#[test]
fn edits_show_numbered_coloured_diff_with_context_and_wrapped_code() {
    use ratatui::style::Color;

    let outcome = done_shown(
        "Success. Updated the following files:\nM a.rs",
        "Diff of a.rs:\n@@ -181,3 +181,3 @@\n target: 'bun',\n-throw: true,\n+throw: false,\n end",
    );
    let rendered = lines(
        "apply_patch",
        &said("Patching", "Patched", "a.rs"),
        &State::Done(&outcome),
        60,
        Fold::Folded,
    );
    let screen = rendered
        .iter()
        .map(style::plain)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(screen.contains("181 181   target: 'bun',"), "{screen}");
    assert!(screen.contains("182     - throw: true,"), "{screen}");
    assert!(screen.contains("    182 + throw: false,"), "{screen}");
    assert!(rendered.iter().any(|row| {
        row.spans
            .iter()
            .any(|span| span.content.contains("throw: true") && span.style.fg == Some(Color::Red))
    }));
    assert!(rendered.iter().any(|row| {
        row.spans.iter().any(|span| {
            span.content.contains("throw: false") && span.style.fg == Some(Color::Green)
        })
    }));
    let long = format!("Diff of x:\n@@ -0,0 +1,1 @@\n+    {}", "x".repeat(80));
    let rendered = lines(
        "apply_patch",
        &said("Patching", "Patched", "x"),
        &State::Done(&done_shown(
            "Success. Updated the following files:\nA f.rs",
            &long,
        )),
        30,
        Fold::Folded,
    );
    assert!(
        rendered
            .iter()
            .all(|row| super::super::wrap::line_width(row) <= 30)
    );
    assert_eq!(
        rendered
            .iter()
            .map(style::plain)
            .collect::<String>()
            .matches('x')
            .count(),
        81
    );
}

#[test]
fn a_diff_colours_its_signs_and_code_only_never_a_band_and_dims_its_numbers() {
    use ratatui::style::{Color, Modifier};

    let report = done_shown(
        "Success. Updated the following files:\nM x",
        "Diff of x:\n@@ -1,2 +1,2 @@\n context\n-old\n+abcdefghijklmnopqrstuvwxyz",
    );
    let rendered = lines(
        "apply_patch",
        &said("Patching", "Patched", "x"),
        &State::Done(&report),
        24,
        Fold::Folded,
    );
    let spans: Vec<_> = rendered.iter().flat_map(|row| row.spans.iter()).collect();
    assert!(rendered.iter().all(|row| row.style.bg.is_none()));
    assert!(spans.iter().all(|span| span.style.bg.is_none()));
    let span = |text: &str| {
        spans
            .iter()
            .find(|span| span.content.contains(text))
            .unwrap()
    };
    assert_eq!(span("old").style.fg, Some(Color::Red));
    assert_eq!(span("abcdef").style.fg, Some(Color::Green));
    assert!(span("  1 ").style.add_modifier.contains(Modifier::DIM));
}

#[test]
fn separated_diff_hunks_keep_their_line_numbers_and_a_visible_gap() {
    let report = done_shown(
        "Success. Updated the following files:\nM x",
        "Diff of x:\n@@ -1,1 +1,1 @@\n-a\n+b\n@@ -300,1 +300,1 @@\n-c\n+d",
    );
    let shown = shown(
        "apply_patch",
        said("Patching", "Patched", "x"),
        State::Done(&report),
        60,
    );
    assert!(shown.contains("    …\n"), "{shown}");
    assert!(shown.contains("300     - c"), "{shown}");
    assert!(shown.contains("    300 + d"), "{shown}");
}

#[test]
fn a_patch_of_several_files_shows_each_diff_under_its_name() {
    let report = done_shown(
        "Success. Updated the following files:\nM a.rs\nA b.rs",
        "Diff of a.rs:\n@@ -1,1 +1,1 @@\n-a\n+b\n\n\
         Diff of b.rs:\n@@ -0,0 +1,1 @@\n+new",
    );
    let shown = shown(
        "apply_patch",
        said("Patching", "Patched", "a.rs, b.rs"),
        State::Done(&report),
        60,
    );
    let (a, b) = (
        shown.find("    a.rs").unwrap(),
        shown.find("    b.rs").unwrap(),
    );
    assert!(a < shown.find("- a").unwrap(), "{shown}");
    assert!(
        b > shown.find("+ b").unwrap() && b < shown.find("+ new").unwrap(),
        "{shown}"
    );
}

#[test]
fn a_failed_call_shows_why() {
    let outcome = Outcome::Failed {
        why: "src/a.rs: the lines to change were not found".into(),
        pictures: vec![],
    };
    insta::assert_snapshot!(shown("apply_patch", said("Patching", "Patched", "src/a.rs"), State::Done(&outcome), 80), @r"
    • Patched src/a.rs
      └ src/a.rs: the lines to change were not found
    ");
}

#[test]
fn agents_jobs_and_questions() {
    insta::assert_snapshot!([
        shown("jobs", said("Starting", "Started", "python3 -q"), State::Running, 80),
        shown("agents", said("Asking", "Asked", "helper"), State::Done(&done("<agent_result agent=\"a1\">\nFound it\nin two files\n</agent_result>")), 80),
        shown("ask", said("Asking", "Asked", "2 questions"), State::Running, 80),
        shown("ask", said("Asking", "Asked", "1 question"), State::Done(&done("The person answered:\n- colour: Blue")), 80),
        shown("ask", said("Asking", "Asked", "1 question"), State::Done(&done_shown("The person answered:\n- colour: Blue", "Which colour? → Blue")), 80),
    ].join("\n"), @r"
    • Starting python3 -q
    • Asked helper
      └ Found it
        in two files
    • Asking 2 questions
    • Asked 1 question
      └ - colour: Blue
    • Asked 1 question
      └ Which colour? → Blue
    ");
}

#[test]
fn control_characters_cannot_reach_the_terminal() {
    let text = shown(
        "bash",
        said("Running", "Ran", "echo \u{1b}[2J"),
        State::Done(&done(
            "Exit code: 0\nWall time: 0.0 seconds\nOutput:\n\u{1b}[2Jhi",
        )),
        80,
    );
    assert!(!text.contains('\u{1b}'), "{text}");
}

#[test]
fn a_patch_of_one_file_does_not_name_it_twice_above_its_diff() {
    // The bug: `• Patched a.rs`, then `└ M a.rs`, then the diff.
    let outcome = done_shown(
        "Success. Updated the following files:\nM a.rs",
        "Diff of a.rs:\n@@ -1,1 +1,1 @@\n-a\n+b",
    );
    let shown = shown(
        "apply_patch",
        said("Patching", "Patched", "a.rs"),
        State::Done(&outcome),
        60,
    );
    assert_eq!(shown.matches("a.rs").count(), 1, "{shown}");
    assert!(shown.contains("- a") && shown.contains("+ b"), "{shown}");
}

#[test]
fn a_long_answer_to_a_question_is_wrapped_not_cut() {
    // The bug: the answer the person gave was cut at the row's end, `→ First seen in in…`.
    let outcome = done_shown(
        "The person answered:\n- tie: First seen in input",
        "When two values tie, how should it decide? → First seen in input",
    );
    insta::assert_snapshot!(shown("ask", said("Asking", "Asked", "1 question"), State::Done(&outcome), 40), @"
    • Asked 1 question
      └ When two values tie, how should it
        decide? → First seen in input
    ");
}

#[test]
fn what_a_tool_says_to_the_person_is_shown_instead_of_what_the_model_reads() {
    let outcome = done_shown(
        "Started `scout` (session 1-a): its answer comes to you by itself.",
        "Working in the background",
    );
    for name in ["agents", "jobs"] {
        let label = said("Spawning", "Spawned", "scout · look");
        assert_eq!(
            shown(name, label, State::Done(&outcome), 80),
            "• Spawned scout · look\n  └ Working in the background"
        );
    }
}

#[test]
fn a_new_file_says_so_under_its_name() {
    let one = done_shown(
        "Success. Updated the following files:\nA a.rs",
        "Diff of a.rs:\nNew file, 2 lines",
    );
    let label = said("Patching", "Patched", "a.rs");
    assert_eq!(
        shown("apply_patch", label, State::Done(&one), 80),
        "• Patched a.rs\n  └ New file, 2 lines"
    );
}

#[test]
fn a_program_shows_what_it_printed_and_the_calls_it_made() {
    let label = said("Running", "Ran", "print(await weather.lookup({q: 1}))");
    let printed: Vec<String> = (1..=9)
        .map(|day| format!("day {day}   {}°   ", 20 + day))
        .collect();
    let printed = printed.join("\n");
    let answer = done_shown(&printed, &format!("{printed}\nCalls: weather.lookup ×9"));
    let folded = shown("mcp", label.clone(), State::Done(&answer), 80);
    insta::assert_snapshot!(folded, @r"
    • Ran print(await weather.lookup({q: 1}))
      └ day 1   21°
        day 2   22°
        … +5 lines (ctrl+o to open)
        day 8   28°
        day 9   29°
        Calls: weather.lookup ×9
    ");
    // One that failed says why first, a row a line.
    let failed = Outcome::Failed {
        why: "The program failed: TypeError: x\n    at <eval> (program:2:7)\n\nIt had printed:\nday 1".into(),
        pictures: vec![] };
    insta::assert_snapshot!(shown("mcp", label.clone(), State::Done(&failed), 80), @r"
    • Ran print(await weather.lookup({q: 1}))
      └ The program failed: TypeError: x
            at <eval> (program:2:7)
        It had printed:
        day 1
    ");
    // Opened, a row too wide keeps its columns: it is broken where the screen ends.
    let table = done_shown("", "sunny   day   and   night   and");
    let opened = lines("mcp", &label, &State::Done(&table), 24, Fold::Open);
    let opened: Vec<String> = opened.iter().map(style::plain).collect();
    assert_eq!(
        opened[opened.len() - 2..],
        ["  └ sunny   day   and   ", "    night   and"]
    );
}

#[test]
fn what_the_person_said_in_an_answer_is_drawn_with_a_tab_as_one_space() {
    let asked = done_shown("", "How? → use\tmake");
    let asked = shown(
        "ask",
        said("Asking", "Asked", "1 question"),
        State::Done(&asked),
        80,
    );
    assert!(asked.ends_with("How? → use make"), "{asked}");
}

#[test]
fn a_tab_in_what_a_call_printed_or_changed_is_air_to_its_next_column() {
    // The bug: each was drawn as the two characters `\t`.
    let printed =
        done("Exit code: 0\nWall time: 0.1 seconds\nOutput:\nok\tpkg\t0.1s\n\tmodified: a.go");
    let changed = done_shown(
        "Success. Updated the following files:\nM a.go",
        "Diff of a.go:\n@@ -1,1 +1,1 @@\n-\treturn\n+\treturn 1\t// one",
    );
    insta::assert_snapshot!([
        shown("bash", said("Running", "Ran", "go test"), State::Done(&printed), 60),
        shown("apply_patch", said("Patching", "Patched", "a.go"), State::Done(&changed), 60),
    ].join("\n"), @r"
    • Ran go test
      └ ok  pkg 0.1s
            modified: a.go
    • Patched a.go
          1     -     return
              1 +     return 1    // one
    ");
}

#[test]
fn what_an_agent_said_opens_with_its_indents_and_wraps_by_words() {
    let said_back = done(
        "<agent_result agent=\"a1\">\n- src\n  - a.rs   the parser\n\
         It reads the whole file before it says anything\n</agent_result>",
    );
    let lines = lines(
        "agents",
        &said("Asking", "Asked", "helper"),
        &State::Done(&said_back),
        32,
        Fold::Open,
    );
    insta::assert_snapshot!(lines.iter().map(style::plain).collect::<Vec<_>>().join("\n"), @r"
    • Asked helper
      └ - src
          - a.rs   the parser
        It reads the whole file
        before it says anything
    ");
}

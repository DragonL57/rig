use std::path::Path;
use std::process::Command;

use super::*;
use crate::testing::Scratch;

#[expect(
    clippy::disallowed_methods,
    reason = "a test's fixture: the command ends by itself"
)]
fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        ok.status.success(),
        "{}",
        String::from_utf8_lossy(&ok.stderr)
    );
}

/// The workspace at `scratch`.
fn at(scratch: &Scratch) -> Workspace {
    Workspace::new(scratch.path()).unwrap()
}

/// Everything in `dir` committed.
fn commit(dir: &Path) {
    git(dir, &["add", "."]);
    git(
        dir,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            // A person's signing (a key agent that may be locked) has no part in the fixture.
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-qm",
            "a",
        ],
    );
}

#[test]
fn diff_shows_changes_since_the_commit_and_new_files() {
    let Some(scratch) = Scratch::outside_repository() else {
        return;
    };
    assert!(diff(&at(&scratch)).starts_with("Not a git repository"));
    git(scratch.path(), &["init", "-q"]);
    scratch.file("a.txt", "one\n");
    commit(scratch.path());
    assert_eq!(diff(&at(&scratch)), "No changes since the last commit.\n");
    scratch.file("a.txt", "two\n");
    scratch.file("b.txt", "new\n");
    let shown = diff(&at(&scratch));
    assert!(shown.contains("-one") && shown.contains("+two"), "{shown}");
    assert!(shown.contains("new file (untracked): b.txt"), "{shown}");
}

#[test]
fn diff_names_a_file_as_it_is_whatever_letters_are_in_it() {
    // git writes a name past ASCII as escapes in quotes unless it is told not to.
    let Some(scratch) = Scratch::outside_repository() else {
        return;
    };
    git(scratch.path(), &["init", "-q"]);
    scratch.file("αλφα.txt", "one\n");
    commit(scratch.path());
    scratch.file("αλφα.txt", "two\n");
    scratch.file("βητα.txt", "new\n");
    let shown = diff(&at(&scratch));
    assert!(shown.contains("+++ b/αλφα.txt"), "{shown}");
    assert!(shown.contains("new file (untracked): βητα.txt"), "{shown}");
}

/// With no commit yet, the diff is the working tree's against the index: still without the
/// colours a person's config asks for, which would reach the note as escapes.
#[test]
fn diff_before_the_first_commit_has_no_colours() {
    let Some(scratch) = Scratch::outside_repository() else {
        return;
    };
    git(scratch.path(), &["init", "-q"]);
    git(scratch.path(), &["config", "color.diff", "always"]);
    scratch.file("a.txt", "one\n");
    git(scratch.path(), &["add", "."]);
    scratch.file("a.txt", "two\n");
    let shown = diff(&at(&scratch));
    assert!(shown.contains("-one") && shown.contains("+two"), "{shown}");
    assert!(!shown.contains('\u{1b}'), "{shown:?}");
}

/// A repository git gives no answer about is still one: /diff says what git did.
#[test]
fn diff_in_a_repository_git_cannot_read_does_not_say_there_is_none() {
    let Some(scratch) = Scratch::outside_repository() else {
        return;
    };
    git(scratch.path(), &["init", "-q"]);
    scratch.file(".git/config", "[core\n");
    let shown = diff(&at(&scratch));
    assert_eq!(shown, "git exited 128: run git diff instead.\n");
}

/// A git that does not end (here a filter of its hangs, as a credential helper or a lock may) is
/// killed at the wait, and /diff says so instead of waiting with the person. Not on Windows: with
/// no sandbox, rig's own git runs no filter the repository names, so this one never hangs there.
#[cfg(unix)]
#[test]
fn diff_says_so_when_git_does_not_end() {
    let Some(scratch) = Scratch::outside_repository() else {
        return;
    };
    git(scratch.path(), &["init", "-q"]);
    scratch.file("a.txt", "one\n");
    commit(scratch.path());
    scratch.file("a.txt", "two\n");
    scratch.file(".gitattributes", "*.txt filter=slow\n");
    git(scratch.path(), &["config", "filter.slow.clean", "sleep 30"]);
    let started = std::time::Instant::now();
    let shown = compared(&at(&scratch), Duration::from_secs(1));
    assert_eq!(shown, "git did not end within 1 s: run git diff instead.\n");
    assert!(started.elapsed() < Duration::from_secs(10), "{shown}");
}

#[test]
fn copy_takes_the_last_answer_that_says_something() {
    let turn = |answer: &str| contracts::history::Turn {
        goal: "x".into(),
        answer: answer.into(),
        status: "done".into(),
        at: 0,
        steps: vec![],
    };
    // A failed or stopped task leaves no answer: the one before it is copied, never nothing.
    assert_eq!(
        last_answer(&[turn(" ok \n"), turn(""), turn("   ")]).as_deref(),
        Some("ok")
    );
    assert_eq!(last_answer(&[turn(""), turn("  ")]), None);
    assert_eq!(last_answer(&[]), None);
}

#[test]
fn usage_counts_tokens_with_thousands_separators_as_the_trace_does() {
    crate::testing::composed(crate::modes::built("default"), false, vec![], |rig| {
        rig.spent.calls = 4;
        rig.spent.input_tokens = 1_234_567;
        rig.spent.cached_tokens = 2_000;
        rig.spent.output_tokens = 1_080;
        let shown = usage(rig);
        assert!(
            shown.contains("4 turns · 1,234,567 in (2,000 cached) · 1,080 out"),
            "{shown}"
        );
        rig.spent.cached_tokens = 0;
        rig.spent.cost = 0.25;
        let shown = usage(rig);
        assert!(shown.contains("· 1,234,567 in · 1,080 out"), "{shown}");
        // The agent's cost is said once, the time on a line of its own.
        assert_eq!(shown.matches("$0.2500").count(), 1, "{shown}");
        assert!(shown.contains("\ntime       0 min\n"), "{shown}");
        // One of a thing is said as one.
        rig.spent.calls = 1;
        assert!(usage(rig).contains(" · 1 turn · "), "{}", usage(rig));
        0
    });
}

#[test]
fn usage_says_what_the_whole_session_spent_its_earlier_tasks_too() {
    crate::testing::composed(crate::modes::built("default"), false, vec![], |rig| {
        rig.output.spend(contracts::history::Spent {
            input_tokens: 24_100,
            cached_tokens: 21_000,
            output_tokens: 1_200,
            cost: 0.042,
            ..Default::default()
        });
        let shown = usage(rig);
        assert!(
            shown.contains("session    24,100 in (21,000 cached) · 1,200 out · $0.0420"),
            "{shown}"
        );
        0
    });
}

#[test]
fn usage_names_the_session_once() {
    let replies = vec![crate::testing::says("forty-two")];
    crate::testing::composed(crate::modes::built("default"), true, replies, |rig| {
        rig.task("the answer?");
        let shown = usage(rig);
        assert_eq!(shown.matches(&rig.session.id).count(), 1, "{shown}");
        0
    });
}

#[test]
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "a test picks out the variant it checks"
)]
fn copy_sends_the_last_answer_to_the_client_whose_clipboard_it_is() {
    use protocol::Event;
    let replies = vec![crate::testing::says("forty-two")];
    crate::testing::composed(crate::modes::built("default"), true, replies, |rig| {
        let (ui, frames) = crate::testing::fake_ui();
        rig.ui = Some(ui);
        assert_eq!(copy(rig), Some("No answer to copy yet.\n"));
        rig.task("the answer?");
        assert_eq!(copy(rig), None, "the client says what came of it");
        let copied: Vec<_> = (crate::testing::events(&frames).into_iter())
            .filter_map(|(_, event)| match event {
                Event::Copy(text) => Some(text),
                _ => None,
            })
            .collect();
        assert_eq!(copied, ["forty-two"]);
        0
    });
}

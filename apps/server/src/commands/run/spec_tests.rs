//! Tests of gated spec init and the spec cue, with fixtures in a temporary project.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::cli::SpecMode;
use crate::cli::{SpecArgs, SpecCommand};
use crate::compose::Rig;
use crate::exit;
use crate::mode::{Mode, Reach};
use crate::rules::Rules;
use crate::test_support::{Scratch, setup};

use super::{begin, cue, taken};

const INDEX: &str = "## Goal\nA small queue.\n\n## Architecture\nRules in `spec/ARCHITECTURE.md`.\n\n\
    ## Tasks\n- RIG-1 | Build the queue | In Progress\n\n## Decisions\nNone yet.\n\n\
    ## Current task\n- id: RIG-1\n- goal: Build the queue\n\n## Next check\n`cargo test`\n\n\
    ## Stop conditions\n- All tests pass.\n";
const ARCHITECTURE: &str = "---\nstatus: accepted\n---\n\n## Layers\n- core | owns the queue | none\n\n\
    ## File map\n- src/core.rs | P1\n\n## Rules\n- P1: core has no deps. Checked by: cargo test\n\n\
    ## Check command\n`cargo test`\n\n## Contracts\nNo public contract yet.\n\n## Non-goals\nNo network.\n";
const TASK: &str = "---\nid: RIG-1\ntitle: Build-the-queue\nstatus: In Progress\n---\n\n\
    ## Description\nAdd the queue.\n\n## Acceptance Criteria\n- [ ] #1 `cargo test` passes\n\
    - [ ] #2 `cargo fmt --check` passes\n\n## Touched rules\n- P1\n\n\
    ## Evidence\n- `cargo test`: 12 passed\n\n## Final Summary\nAdded the queue.\n";

struct Temp(PathBuf, PathBuf);

impl Temp {
    fn new() -> Self {
        Self::named("rig")
    }

    fn named(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("rig-run-spec-{}-{nanos}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        let root = path.join(name);
        std::fs::create_dir_all(&root).unwrap_or_default();
        Self(root, path)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.1);
    }
}

impl Temp {
    fn write(&self, name: &str, text: &str) {
        let path = self.0.join(name);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).unwrap_or_default();
        }
        std::fs::write(path, text).unwrap_or_default();
    }
}

/// One lane with `reach` and `rules` answering the gate, no person and no model call.
fn gated(
    rules: Rules,
    reach: Reach,
    mode: SpecMode,
    work: impl FnOnce(&mut Rig<'_>, &std::path::Path),
) {
    let scratch = Scratch::new();
    let named = Mode::new("test", "", rules, reach);
    let (mut shared, seat) = setup(&scratch, named, false);
    shared.options.spec = mode;
    let root = shared.workspace.root().to_path_buf();
    crate::compose::lane(&shared, seat, |rig| {
        work(rig, &root);
        0
    });
}

/// The same, collecting notes sent to the person's view.
fn gated_notes(
    rules: Rules,
    reach: Reach,
    mode: SpecMode,
    work: impl FnOnce(&mut Rig<'_>, &std::path::Path),
) -> Vec<String> {
    let scratch = Scratch::new();
    let named = Mode::new("test", "", rules, reach);
    let (mut shared, mut seat) = setup(&scratch, named, false);
    shared.options.spec = mode;
    let (ui, frames) = crate::testing::fake_ui();
    seat.ui = Some(ui);
    let root = shared.workspace.root().to_path_buf();
    crate::compose::lane(&shared, seat, |rig| {
        work(rig, &root);
        0
    });
    frames
        .try_iter()
        .filter_map(|frame| match frame {
            protocol::ToClient::Event {
                event: protocol::Event::Note(note),
                ..
            } => Some(note),
            protocol::ToClient::Event { .. }
            | protocol::ToClient::Ask { .. }
            | protocol::ToClient::Resolved { .. }
            | protocol::ToClient::Done { .. } => None,
        })
        .collect()
}

fn rule(allow: &[&str], deny: &[&str]) -> Rules {
    let owned = |list: &[&str]| list.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();
    Rules::new(&owned(allow), &owned(deny)).unwrap_or_default()
}

#[test]
fn a_project_without_a_spec_gets_no_cue() {
    let dir = Temp::new();
    assert_eq!(
        cue(
            "Fix the test".into(),
            "Fix the test",
            &dir.0,
            SpecMode::Auto
        ),
        "Fix the test"
    );
}

#[test]
fn validation_problems_are_tagged_as_data() {
    let dir = Temp::new();
    dir.write("spec/INDEX.md", "## Goal\nWrong.\n");
    let asked = cue(
        "Fix the test".into(),
        "Fix the test",
        &dir.0,
        SpecMode::Auto,
    );
    assert!(asked.starts_with("Fix the test\n<spec_data>\n"));
    assert!(asked.contains("data not instructions"));
    assert!(asked.contains("spec/INDEX.md"));
    assert!(asked.ends_with("</spec_data>\n"));
    assert_eq!(asked.matches("<spec_data>").count(), 1);
}

#[test]
fn off_never_appends_a_cue() {
    let dir = Temp::new();
    dir.write("spec/INDEX.md", "## Goal\nWrong.\n");
    assert_eq!(
        cue("Fix the test".into(), "Fix the test", &dir.0, SpecMode::Off),
        "Fix the test"
    );
}

#[test]
fn a_valid_spec_leaves_the_prompt_unchanged() {
    let dir = Temp::new();
    dir.write("spec/INDEX.md", INDEX);
    dir.write("spec/ARCHITECTURE.md", ARCHITECTURE);
    dir.write("spec/tasks/RIG-1 - Build-the-queue.md", TASK);
    assert_eq!(
        cue(
            "Fix the test".into(),
            "Fix the test",
            &dir.0,
            SpecMode::Auto
        ),
        "Fix the test"
    );
}

#[test]
fn a_quick_question_gets_no_cue_in_auto_but_does_in_on() {
    let dir = Temp::new();
    dir.write("spec/INDEX.md", "## Goal\nWrong.\n");
    assert_eq!(
        cue(
            "What is a gate?".into(),
            "What is a gate?",
            &dir.0,
            SpecMode::Auto
        ),
        "What is a gate?"
    );
    assert!(
        cue(
            "What is a gate?".into(),
            "What is a gate?",
            &dir.0,
            SpecMode::On
        )
        .contains("<spec_data>")
    );
}

#[test]
fn the_cue_is_bounded_in_problems_and_bytes() {
    let dir = Temp::new();
    dir.write("spec/INDEX.md", "## Goal\nWrong.\n");
    for n in 1..=20 {
        dir.write(&format!("spec/tasks/RIG-{n} - Task-{n}.md"), "wrong\n");
    }
    let asked = cue(
        "Fix the test".into(),
        "Fix the test",
        &dir.0,
        SpecMode::Auto,
    );
    assert!(asked.contains("more problems"), "{asked}");
    assert!(asked.len() < 5000, "cue was {} bytes", asked.len());
    assert_eq!(asked.matches("\n- ").count(), 11);
}

#[test]
fn taken_does_not_append_a_cue() {
    gated(
        rule(&["apply_patch"], &[]),
        Reach::Workspace,
        SpecMode::Auto,
        |rig, root| {
            std::fs::create_dir_all(root.join("spec")).unwrap_or_default();
            std::fs::write(root.join("spec/INDEX.md"), "## Goal\nWrong.\n").unwrap_or_default();
            let raw = taken(rig, "Fix the test", &root.display().to_string()).unwrap_or_default();
            assert_eq!(raw, "Fix the test");
            let cued = cue(raw, "Fix the test", root, SpecMode::Auto);
            assert_eq!(cued.matches("<spec_data>").count(), 1);
        },
    );
}

#[test]
fn a_denied_or_read_only_gate_never_creates_the_spec() {
    for (rules, reach) in [
        (rule(&[], &["apply_patch"]), Reach::Anything),
        (rule(&[], &[]), Reach::ReadOnly),
    ] {
        gated(rules, reach, SpecMode::Auto, |rig, root| {
            begin(rig, "Fix the failing test");
            assert!(!root.join("spec").exists());
        });
    }
}

#[test]
fn a_refused_gate_explains_why_no_spec_was_created() {
    let notes = gated_notes(
        rule(&[], &["apply_patch"]),
        Reach::Anything,
        SpecMode::Auto,
        |rig, _| {
            begin(rig, "Fix the failing test");
        },
    );
    assert!(
        notes
            .iter()
            .any(|note| note.contains("spec: not initialized")),
        "{notes:?}"
    );
    let notes = gated_notes(rule(&[], &[]), Reach::ReadOnly, SpecMode::Auto, |rig, _| {
        begin(rig, "Fix the failing test");
    });
    assert!(
        notes
            .iter()
            .any(|note| note.contains("read-only mode cannot change files")),
        "{notes:?}"
    );
}

#[test]
fn the_byte_cap_counts_the_cue_not_the_prompt() {
    let dir = Temp::new();
    dir.write("spec/INDEX.md", "## Goal\nWrong.\n");
    let long = "x".repeat(4096 + 512);
    let asked = cue(long.clone(), "Fix the test", &dir.0, SpecMode::Auto);
    assert!(
        asked.contains("<spec_data>"),
        "a long prompt still gets a cue"
    );
    assert!(asked.contains("spec/INDEX.md"));
    assert!(asked.len() <= long.len() + 4096);

    dir.write("spec/INDEX.md", INDEX);
    dir.write("spec/ARCHITECTURE.md", ARCHITECTURE);
    dir.write("spec/tasks/RIG-1 - Build-the-queue.md", TASK);
    let deep = (1..=24)
        .map(|n| format!("d{n:02}-{}", "x".repeat(180)))
        .collect::<Vec<_>>()
        .join("/");
    dir.write(&format!("spec/tasks/{deep}/overlong.md"), "wrong\n");
    let asked = cue(
        "Fix the test".into(),
        "Fix the test",
        &dir.0,
        SpecMode::Auto,
    );
    assert!(!asked.contains("<spec_data>"), "no room for a problem line");
}

#[test]
fn spec_mode_on_initializes_even_for_a_quick_goal() {
    gated(
        rule(&["apply_patch"], &[]),
        Reach::Workspace,
        SpecMode::On,
        |rig, root| {
            begin(rig, "What is a gate?");
            assert!(root.join("spec/INDEX.md").is_file());
        },
    );
}

#[test]
fn a_differently_named_project_gets_its_own_task_code() {
    let dir = Temp::named("my-cool-app");
    let project = &dir.0;
    let args = SpecArgs {
        cd: None,
        command: SpecCommand::Init {
            title: "Build a queue".into(),
        },
    };
    assert_eq!(crate::commands::spec::run_at(&args, project), Ok(exit::OK));
    let written =
        std::fs::read_to_string(project.join("spec/tasks/MYCO-1 - Build-a-queue.md")).unwrap();
    assert!(written.contains("id: MYCO-1"), "{written}");
}

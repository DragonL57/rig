//! Tests of the fixed spec templates (C5, K10).

use super::{ARCHITECTURE, DECISION, INDEX, RESEARCH, TASK, headings};

fn no_vague_words(text: &str) -> bool {
    !["TBD", "TODO", "FIXME", "???"]
        .iter()
        .any(|word| text.contains(word))
}

fn placeholders(text: &str) -> usize {
    text.matches('<').count().min(text.matches('>').count())
}

#[test]
fn index_template_has_its_headings_and_placeholders() {
    assert_eq!(
        headings(INDEX),
        [
            "Goal",
            "Architecture",
            "Tasks",
            "Decisions",
            "Current task",
            "Next check",
            "Stop conditions"
        ]
    );
    assert!(INDEX.contains("spec/ARCHITECTURE.md"));
    assert!(placeholders(INDEX) >= 6);
    assert!(no_vague_words(INDEX));
}

#[test]
fn architecture_template_fixes_layers_file_map_rules_check_and_contracts() {
    assert_eq!(
        headings(ARCHITECTURE),
        [
            "Layers",
            "File map",
            "Rules",
            "Check command",
            "Contracts",
            "Non-goals"
        ]
    );
    assert!(ARCHITECTURE.contains("- <layer-name> | <what it owns> | <layers it may depend on>"));
    assert!(ARCHITECTURE.contains("- <path> | <RULE-ID>"));
    assert!(ARCHITECTURE.contains("Checked by: <check-command>"));
    assert!(ARCHITECTURE.contains("Scope: <scope>. Provenance: <provenance>. Owner: <owner>"));
    assert!(ARCHITECTURE.contains("spec/decisions/"));
    assert!(placeholders(ARCHITECTURE) >= 5);
    assert!(no_vague_words(ARCHITECTURE));
}

#[test]
fn task_template_fixes_frontmatter_criteria_and_summary() {
    assert_eq!(
        headings(TASK),
        [
            "Description",
            "Acceptance Criteria",
            "Decisions",
            "Touched rules",
            "Evidence",
            "Final Summary"
        ]
    );
    assert!(TASK.contains("- [ ] #1 "));
    assert!(TASK.contains("- [ ] #2 "));
    assert!(TASK.contains("- #1 `<check command>`: <actual result>"));
    assert!(TASK.contains("spec/ARCHITECTURE.md"));
    assert!(placeholders(TASK) >= 8);
    assert!(no_vague_words(TASK));
}

#[test]
fn decision_template_fixes_context_choice_alternatives_and_consequences() {
    assert_eq!(
        headings(DECISION),
        [
            "Context",
            "Decision",
            "Alternatives",
            "Consequences",
            "Touched rules"
        ]
    );
    assert!(DECISION.lines().filter(|l| l.starts_with("- <")).count() >= 3);
    assert!(no_vague_words(DECISION));
}

#[test]
fn research_template_fixes_question_sources_findings_and_open_questions() {
    assert_eq!(
        headings(RESEARCH),
        ["Question", "Sources", "Findings", "Open questions"]
    );
    assert!(RESEARCH.contains("status: Open"));
    assert!(placeholders(RESEARCH) >= 5);
    assert!(no_vague_words(RESEARCH));
}

#[test]
fn every_template_is_short_and_uses_explicit_placeholders() {
    for (name, text) in [
        ("index", INDEX),
        ("architecture", ARCHITECTURE),
        ("task", TASK),
        ("decision", DECISION),
        ("research", RESEARCH),
    ] {
        assert!(
            text.lines().count() <= 40,
            "{name} is too long to be a skeleton"
        );
        assert!(
            placeholders(text) >= 3,
            "{name} has too few explicit placeholders"
        );
        assert!(no_vague_words(text), "{name} has a vague placeholder word");
        assert!(text.is_ascii(), "{name} must be English only");
    }
}

#[test]
fn headings_extracts_only_level_two_headings_in_order() {
    let text = "# Title\n\n## First\ntext\n### Sub\n\n## Second\n";
    assert_eq!(headings(text), ["First", "Second"]);
}

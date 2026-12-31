//! Tests of goal triage, the choice of whether a project gets a spec.

use super::Kind;
use super::triage;
#[test]
fn questions_and_lookups_are_quick() {
    for goal in [
        "how does the gate work?",
        "What is the difference between a mode and a gate",
        "explain the session journal",
        "show the last five commits",
        "where does rig keep its keys?",
        "compare the two plan commands",
        "what does `cargo build` do?",
        "what does the build do?",
        "`what` is this",
    ] {
        assert_eq!(triage(goal), Kind::Quick, "{goal}");
    }
}

#[test]
fn changes_and_unmarked_goals_get_a_spec() {
    for goal in [
        "fix the failing test in src/parse.rs",
        "add a spec command",
        "Implement the gate",
        "refactor the output module",
        "how do I fix the build?",
        "remove the old flag",
        "do the fix",
        "do the migration",
    ] {
        assert_eq!(triage(goal), Kind::Spec, "{goal}");
    }
}

#[test]
fn an_empty_goal_is_quick() {
    assert_eq!(triage("   "), Kind::Quick);
}

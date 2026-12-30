//! Tests of planning as data: parsing, validation, ready sets, milestone detail and replan.

use super::{Driver, Plan, Trigger, detail, parse, ready, replan, validate};

fn step(id: &str, tool: &str, needs: &[&str], done: &str) -> super::Step {
    super::Step {
        id: id.into(),
        milestone: "m1".into(),
        goal: format!("do {id}"),
        input: String::new(),
        tool: tool.into(),
        done: done.into(),
        needs: needs.iter().map(|s| (*s).to_string()).collect(),
    }
}

const JSON: &str = r#"{
  "milestones": [
    {"id": "m1", "goal": "find the files", "steps": [
      {"id": "s1", "goal": "search", "input": "goal", "tool": "bash",
       "done": "list of files saved", "needs": []},
      {"id": "s2", "goal": "edit checkout", "input": "s1", "tool": "apply_patch",
       "done": "checkout tests pass", "needs": ["s1"]},
      {"id": "s3", "goal": "edit refunds", "input": "s1", "tool": "apply_patch",
       "done": "refund tests pass", "needs": ["s1"]}
    ]},
    {"id": "m2", "goal": "verify", "steps": [
      {"id": "s4", "goal": "run all tests", "input": "s2, s3", "tool": "bash",
       "done": "zero failures", "needs": ["s2", "s3"]}
    ]}
  ]
}"#;

const MARKDOWN: &str = "\
## m1: find the files
- [ ] s1: search | input: goal | tool: bash | done: list saved | needs:
- [ ] s2: edit checkout | input: s1 | tool: apply_patch | done: checkout tests pass | needs: s1
## m2: verify
- [ ] s4: run all tests | input: s2 | tool: bash | done: zero failures | needs: s2
";

fn offered() -> Vec<String> {
    vec!["bash".into(), "apply_patch".into()]
}

#[test]
fn a_valid_json_graph_has_no_problems() {
    let plan = parse(JSON).expect("valid JSON plan");
    assert_eq!(plan.milestones.len(), 2);
    assert_eq!(plan.steps().len(), 4);
    assert!(validate(&plan, &offered()).is_empty());
}

#[test]
fn a_plan_can_be_written_as_markdown() {
    let plan = parse(MARKDOWN).expect("valid Markdown plan");
    assert_eq!(plan.milestones.len(), 2);
    assert_eq!(plan.steps().len(), 3);
    assert!(validate(&plan, &offered()).is_empty());
}

#[test]
fn all_validation_problems_come_back_at_once() {
    let plan = Plan {
        milestones: vec![super::Milestone {
            id: "m1".into(),
            goal: "work".into(),
            steps: vec![
                step("s1", "bash", &["s2"], "done"),
                step("s2", "send_email", &["missing"], ""),
                step("s2", "bash", &[], "done"),
                step("s3", "bash", &["s1", "s2"], ""),
            ],
        }],
    };
    let problems = validate(&plan, &offered());
    let has = |needle: &str| problems.iter().any(|p| p.why.contains(needle));
    assert!(has("later"), "forward dependency: {problems:?}");
    assert!(has("send_email"), "unknown tool: {problems:?}");
    assert!(has("missing"), "unknown dependency: {problems:?}");
    assert!(has("done condition"), "missing done: {problems:?}");
    assert!(has("twice"), "duplicate id: {problems:?}");
    assert!(problems.len() >= 5, "all problems: {problems:?}");
}

#[test]
fn a_cycle_is_reported_even_without_forward_references() {
    let plan = Plan {
        milestones: vec![super::Milestone {
            id: "m1".into(),
            goal: "work".into(),
            steps: vec![step("s1", "bash", &["s1"], "done")],
        }],
    };
    assert!(
        validate(&plan, &offered())
            .iter()
            .any(|p| p.why.contains("cycle"))
    );
}

#[test]
fn ready_steps_are_those_whose_dependencies_are_done() {
    let plan = parse(JSON).expect("valid JSON plan");
    let first = ready(&plan, &[]);
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].id, "s1");
    let second = ready(&plan, &["s1".into()]);
    let ids: Vec<&str> = second.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, vec!["s2", "s3"]);
    let third = ready(&plan, &["s1".into(), "s2".into(), "s3".into()]);
    assert_eq!(third.len(), 1);
    assert_eq!(third[0].id, "s4");
    assert!(ready(&plan, &["s1".into(), "s2".into(), "s3".into(), "s4".into()]).is_empty());
}

#[test]
fn detail_shows_only_the_active_milestone() {
    let plan = parse(JSON).expect("valid JSON plan");
    let steps = detail(&plan, "m2");
    assert_eq!(steps.len(), 1);
    assert_eq!(steps[0].id, "s4");
}

#[test]
fn replan_keeps_finished_steps_and_returns_only_the_remainder() {
    let plan = parse(JSON).expect("valid JSON plan");
    let done = vec!["s1".to_string()];
    let after_failure = replan(&plan, &done, &Trigger::FailedTwice { step: "s2".into() });
    let ids: Vec<&str> = after_failure.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, vec!["s2", "s4"], "s3 is independent, s1 is finished");
    let after_contradiction = replan(&plan, &done, &Trigger::Contradicted { step: "s1".into() });
    assert_eq!(after_contradiction.len(), 3);
    assert!(after_contradiction.iter().all(|s| s.id != "s1"));
    let after_goal_change = replan(&plan, &done, &Trigger::GoalChanged);
    assert_eq!(after_goal_change.len(), 3);
    assert!(after_goal_change.iter().all(|s| s.id != "s1"));
}

#[test]
fn a_problem_names_its_step() {
    let plan = Plan {
        milestones: vec![super::Milestone {
            id: "m1".into(),
            goal: "work".into(),
            steps: vec![step("s2", "send_email", &[], "done")],
        }],
    };
    let problems = validate(&plan, &offered());
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].step, "s2");
    assert!(problems[0].why.contains("send_email"));
}

#[test]
fn duplicate_or_empty_milestone_ids_are_refused() {
    let duplicate = "## m1: first\n- [ ] s1: a | tool: bash | done: ok\n## m1: second\n- [ ] s2: b | tool: bash | done: ok\n";
    let plan = parse(duplicate).expect("Markdown with two m1 milestones");
    let problems = validate(&plan, &offered());
    assert!(
        problems.iter().any(|p| p.why.contains("twice")),
        "{problems:?}"
    );
    let mut driver = Driver::default();
    assert!(driver.set_plan(duplicate, &offered()).is_err());
    assert!(driver.wave().is_empty());

    let empty = "## : nameless\n- [ ] s1: a | tool: bash | done: ok\n";
    let plan = parse(empty).expect("Markdown with an empty milestone id");
    assert!(
        validate(&plan, &offered())
            .iter()
            .any(|p| p.why.contains("needs an id"))
    );
    let mut driver = Driver::default();
    assert!(driver.set_plan(empty, &offered()).is_err());
}

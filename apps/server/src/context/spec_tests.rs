use crate::test_support::Scratch;
use std::fmt::Write as _;

use super::{BRIEF_LIMIT, brief};

#[test]
fn a_spec_brief_needs_the_index_and_is_capped() {
    let scratch = Scratch::new();
    assert_eq!(brief(scratch.path()), None);
    scratch.file(
        "spec/INDEX.md",
        &format!(
            "## Current task\n{}\n\n## Next check\n`cargo test`\n",
            "RIG-1 ".repeat(100)
        ),
    );
    scratch.file("spec/ARCHITECTURE.md", "## Rules\n- C-1: no cycles.\n");
    let text = brief(scratch.path()).unwrap();
    assert!(text.starts_with("<spec_data>\n"));
    assert!(text.ends_with("</spec_data>\n"));
    assert!(text.len() <= BRIEF_LIMIT, "{} bytes", text.len());
    assert!(text.contains("Current task:"));
    assert!(text.contains("Next check:"));
    assert!(text.contains("Rules:"));
    assert!(text.contains("C-1: no cycles."));
}

#[test]
fn a_spec_brief_shows_the_stop_conditions_when_the_index_has_them() {
    let scratch = Scratch::new();
    scratch.file(
        "spec/INDEX.md",
        "## Current task\nRIG-1\n\n## Next check\n`cargo test`\n\n## Stop conditions\nNo new tool, mode or prompt.\n",
    );
    scratch.file("spec/ARCHITECTURE.md", "## Rules\n- C-1: no cycles.\n");
    let text = brief(scratch.path()).unwrap();
    assert!(text.len() <= BRIEF_LIMIT, "{} bytes", text.len());
    assert!(text.contains("Stop conditions:"), "{text}");
    assert!(text.contains("No new tool, mode or prompt."), "{text}");
}

#[test]
fn a_real_sized_spec_brief_keeps_every_section_whole() {
    let scratch = Scratch::new();
    scratch.file(
        "spec/INDEX.md",
        &format!(
            "## Current task\n- id: RIG-9\n- goal: {}\n\n## Next check\n`scripts/check` proves the change.\n\n## Stop conditions\n- {}\n- Complex inline bash and first-use destructive deletes are refused with the specified remedies; the exact same delete command runs on the second call.\n- No new tool, mode, approval prompt, exit code or `--json` event; `scripts/check` and `rig spec validate` are green.\n",
            "Add specific workflow instructions and harden bash. ".repeat(2),
            "The workflow names the context and artifact of each stage, kept in lasting and out of lean runs."
        ),
    );
    scratch.file(
        "spec/ARCHITECTURE.md",
        &format!(
            "## Rules\n- L1-INPUT: {}\n- L2-STORAGE: {}\n- H6-STAGES: {}\n",
            "Pasted image bytes never enter the prompt as text. ".repeat(6),
            "Pasted images are stored under the rig-owned home folder. ".repeat(6),
            "The standing workflow directs the main agent's stage order. ".repeat(6)
        ),
    );
    let text = brief(scratch.path()).unwrap();
    assert!(text.len() <= BRIEF_LIMIT, "{} bytes", text.len());
    assert!(text.contains("Current task:"), "{text}");
    assert!(text.contains("Next check:"), "{text}");
    assert!(text.contains("Stop conditions:"), "{text}");
    assert!(
        text.contains("`scripts/check` and `rig spec validate` are green."),
        "{text}"
    );
    assert!(text.contains("H6-STAGES:"), "{text}");
    assert!(!text.contains("…"), "{text}");
}

#[test]
fn a_full_rules_section_with_seventeen_long_rules_is_not_truncated() {
    let scratch = Scratch::new();
    scratch.file(
        "spec/INDEX.md",
        "## Current task\n- id: RIG-12\n- goal: Revise rig's rules and workflow.\n\n\
         ## Next check\n`scripts/check --all` proves the change.\n\n\
         ## Stop conditions\n- Every rule has an owner.\n- `scripts/check` is green.\n",
    );
    let groups = [("L", 1..=5), ("M", 1..=3), ("H", 1..=9)];
    let mut rules = String::from("## Rules\n");
    let mut ids = Vec::new();
    for (prefix, range) in groups {
        for n in range {
            let id = format!("{prefix}{n}-RULE");
            let _ = writeln!(
                rules,
                "- {id}: A standing invariant that names the code and the behaviour it protects. \
                 Checked by: `cargo test -p rig-cli --test all suite::repo::architecture`. \
                 Scope: the owning module and its callers. \
                 Provenance: RIG-12, DECISION-8. Owner: owner of the module."
            );
            ids.push(id);
        }
    }
    scratch.file("spec/ARCHITECTURE.md", &rules);
    let text = brief(scratch.path()).unwrap();
    assert!(text.len() <= BRIEF_LIMIT, "{} bytes", text.len());
    for id in ids {
        assert!(text.contains(&id), "missing {id} in {text}");
    }
    assert!(text.contains("Owner: owner of the module."), "{text}");
    assert!(!text.contains("…"), "{text}");
}

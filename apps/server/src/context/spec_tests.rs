use crate::test_support::Scratch;

use super::{BRIEF_LIMIT, brief};

#[test]
fn a_spec_brief_needs_the_index_and_is_capped() {
    let scratch = Scratch::new();
    assert_eq!(brief(scratch.path()), None);
    scratch.file(
        "spec/INDEX.md",
        &format!(
            "## Current task\n{}\n\n## Next check\n`cargo test`\n",
            "TASK-1 ".repeat(100)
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

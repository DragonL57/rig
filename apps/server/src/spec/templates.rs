//! The fixed skeletons written when a project gets its spec (C5, K10).

pub(crate) const INDEX: &str = include_str!("told/index.md");
pub(crate) const ARCHITECTURE: &str = include_str!("told/architecture.md");
pub(crate) const TASK: &str = include_str!("told/task.md");
pub(crate) const DECISION: &str = include_str!("told/decision.md");
pub(crate) const RESEARCH: &str = include_str!("told/research.md");

/// The `## ` headings of `text`, in order.
#[must_use]
pub(crate) fn headings(text: &str) -> Vec<&str> {
    text.lines()
        .filter_map(|line| line.strip_prefix("## "))
        .collect()
}

#[cfg(test)]
#[path = "templates_tests.rs"]
mod tests;

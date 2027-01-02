//! Checking a project's spec against the fixed template shapes before a run acts on it (C5).

use std::path::Path;

use super::layout::{code, read_cap, spec_dir};

mod check;
mod folder;
mod lint;
mod substance;

/// Most problems reported from one spec, plus one summary of the rest (C10).
const PROBLEM_LIMIT: usize = 20;

const INDEX_HEADINGS: &[&str] = &[
    "Goal",
    "Architecture",
    "Tasks",
    "Decisions",
    "Current task",
    "Next check",
    "Stop conditions",
];
const ARCH_HEADINGS: &[&str] = &[
    "Layers",
    "File map",
    "Rules",
    "Check command",
    "Contracts",
    "Non-goals",
];
const TASK_HEADINGS: &[&str] = &[
    "Description",
    "Acceptance Criteria",
    "Decisions",
    "Touched rules",
    "Evidence",
    "Final Summary",
];
const DECISION_HEADINGS: &[&str] = &[
    "Context",
    "Decision",
    "Alternatives",
    "Consequences",
    "Touched rules",
];
const RESEARCH_HEADINGS: &[&str] = &["Question", "Sources", "Findings", "Open questions"];

/// One problem with a spec file, naming its path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Problem {
    pub path: String,
    pub why: String,
}

/// Every problem found in the spec under `root`.
#[must_use]
pub(crate) fn validate(root: &Path) -> Vec<Problem> {
    let dir = spec_dir(root);
    match std::fs::symlink_metadata(&dir) {
        Err(_) => return vec![],
        Ok(meta) if !meta.is_dir() => {
            return vec![problem(root, &dir, "is a link, not a real directory")];
        }
        Ok(_) => {}
    }
    let mut problems = vec![];
    let arch = load(root, &dir, "ARCHITECTURE.md", &mut problems);
    let index = load(root, &dir, "INDEX.md", &mut problems);
    if let Some(text) = index.as_deref() {
        let where_ = rel(root, &dir.join("INDEX.md"));
        check::headings(text, INDEX_HEADINGS, &where_, &mut problems);
        substance::index(text, &where_, &mut problems);
    }
    let rules = arch.as_deref().map_or_else(Vec::new, |text| {
        let where_ = rel(root, &dir.join("ARCHITECTURE.md"));
        check::headings(text, ARCH_HEADINGS, &where_, &mut problems);
        let ids = check::rule_ids(text, &where_, &mut problems);
        substance::architecture(text, &where_, &ids, &mut problems);
        ids
    });
    folder::each(
        root,
        &dir,
        "tasks",
        TASK_HEADINGS,
        &code(root),
        &rules,
        &mut problems,
    );
    folder::each(
        root,
        &dir,
        "decisions",
        DECISION_HEADINGS,
        "DECISION",
        &rules,
        &mut problems,
    );
    folder::each(
        root,
        &dir,
        "research",
        RESEARCH_HEADINGS,
        "RESEARCH",
        &rules,
        &mut problems,
    );
    lint::walk(root, &dir, &mut problems, PROBLEM_LIMIT);
    if problems.len() > PROBLEM_LIMIT {
        let left = problems.len() - PROBLEM_LIMIT;
        problems.truncate(PROBLEM_LIMIT);
        problems.push(problem(
            root,
            &dir,
            format!("and {left} more spec problems not listed"),
        ));
    }
    problems
}

/// One file's text as relative path, or a problem when it cannot be read (C5).
pub(super) fn load(
    root: &Path,
    dir: &Path,
    name: &str,
    problems: &mut Vec<Problem>,
) -> Option<String> {
    let path = dir.join(name);
    match read_cap(&path) {
        Some(text) => Some(text),
        None => {
            problems.push(problem(
                root,
                &path,
                "missing, a link, or too large; cannot be read",
            ));
            None
        }
    }
}

/// Path `path` as written from `root`, with `/` separators on every system (B11).
pub(super) fn rel(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace(std::path::is_separator, "/")
}

pub(super) fn problem(root: &Path, path: &Path, why: impl Into<String>) -> Problem {
    Problem {
        path: rel(root, path),
        why: why.into(),
    }
}

#[cfg(test)]
#[path = "validate_tests.rs"]
mod tests;

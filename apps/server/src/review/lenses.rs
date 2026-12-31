//! Three fresh-context lenses on the same finished work, merged into one grounded finding list
//! (C9, K10). Each lens runs on its own thread inside the existing review stage.

use super::{Finding, finding};

/// One lens: what a reviewer looks for and where its prompt says so.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Lens {
    Architecture,
    Correctness,
    Safety,
}

/// The lenses, in the order their answers are collected.
pub(super) const ALL: [Lens; 3] = [Lens::Architecture, Lens::Correctness, Lens::Safety];

/// Cap on findings one round returns after merging the lenses.
const LIMIT: usize = 20;

impl Lens {
    /// The marker that names this lens in its prompt (1-based, in `ALL` order).
    pub(super) fn index(self) -> usize {
        match self {
            Self::Architecture => 1,
            Self::Correctness => 2,
            Self::Safety => 3,
        }
    }

    /// What this lens is asked to look for, in one sentence.
    pub(super) fn focus(self) -> &'static str {
        match self {
            Self::Architecture => {
                "Look only for architecture and maintainability problems: broken layering, \
                 duplicated or misplaced code, drift from the project's rules, and changes that \
                 will not scale."
            }
            Self::Correctness => {
                "Look only for correctness and test problems: wrong behaviour, missing or weak \
                 checks, and gaps between the goal and what the tests prove."
            }
            Self::Safety => {
                "Look only for safety and gate problems: unchecked effects, secrets in output, \
                 paths outside the workspace, and limits that can be bypassed."
            }
        }
    }
}

/// Parse and merge the lenses' answers, dropping duplicate `(anchor, text)` pairs and capping
/// the list.
pub(super) fn merge(results: &[String], prior: &[Finding]) -> Vec<Finding> {
    let mut found: Vec<Finding> = vec![];
    for text in results {
        if found.len() >= LIMIT {
            break;
        }
        let mut seen = prior.to_vec();
        seen.extend(found.iter().cloned());
        for item in finding::parse(text, &seen) {
            found.push(item);
            if found.len() == LIMIT {
                break;
            }
        }
    }
    found
}

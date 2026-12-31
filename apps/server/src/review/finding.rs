//! Parsing a reviewer's answer into findings that point at something concrete.

use std::fmt::Write as _;

/// One grounded complaint about finished work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Finding {
    pub(crate) anchor: String,
    pub(crate) text: String,
}

/// Complaints that name no check, line or requirement (C9: every complaint has to point at
/// something, or the review never ends).
const VAGUE: &[&str] = &[
    "could be more robust",
    "maybe",
    "consider",
    "might want to",
    "in general",
    "cleaner",
    "polish",
    "should be improved",
    "better style",
];

/// The findings in `answer` whose anchor is concrete and whose `(anchor, text)` pair is not
/// already in `prior` or earlier in `answer`.
pub(crate) fn parse(answer: &str, prior: &[Finding]) -> Vec<Finding> {
    let mut found: Vec<Finding> = vec![];
    for line in answer.lines() {
        let line = line
            .trim()
            .trim_start_matches("- ")
            .trim_start_matches("* ");
        let Some((anchor, text)) = line.split_once(" | ") else {
            continue;
        };
        let anchor = anchor.trim();
        let text = text.trim();
        if anchor.is_empty()
            || text.is_empty()
            || anchor.len() > 160
            || text.len() > 400
            || !concrete(anchor)
            || vague(anchor)
            || vague(text)
        {
            continue;
        }
        let item = Finding {
            anchor: anchor.to_string(),
            text: text.to_string(),
        };
        if prior.contains(&item) || found.contains(&item) {
            continue;
        }
        found.push(item);
    }
    found
}

/// Whether `anchor` names a file, a line, a test or a requirement.
fn concrete(anchor: &str) -> bool {
    let low = anchor.to_ascii_lowercase();
    let file = ["rs", "ts", "py", "go", "js", "json", "toml", "md", "sh"]
        .iter()
        .any(|ext| low.contains(&format!(".{ext}")));
    file || low.starts_with("test ") || low.starts_with("requirement")
}

/// Whether `text` asks for a change without naming one.
fn vague(text: &str) -> bool {
    let low = text.to_ascii_lowercase();
    VAGUE.iter().any(|phrase| low.contains(phrase))
}

/// Findings already grounded, for the next round to look past them.
pub(crate) fn list(prior: &[Finding]) -> String {
    let mut out = String::new();
    for finding in prior {
        let _ = writeln!(out, "{} | {}", finding.anchor, finding.text);
    }
    out
}

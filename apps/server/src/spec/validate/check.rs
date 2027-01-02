//! Heading, frontmatter, rule and source checks on one spec file (C5).

use std::fmt::Write as _;

use crate::spec::templates;

use super::Problem;
use super::lint::without_code;

/// The part of `text` from `## name` to the next `## ` heading, CRLF-safe (B11).
pub(super) fn section<'a>(text: &'a str, name: &str) -> &'a str {
    let heading = format!("## {name}");
    let mut from: Option<usize> = None;
    let mut at = 0;
    for part in text.split_inclusive('\n') {
        let line = part.trim_end_matches(['\r', '\n']);
        if line == heading {
            from = Some(at + part.len());
        } else if from.is_some() && line.starts_with("## ") {
            return from.and_then(|from| text.get(from..at)).unwrap_or("");
        }
        at += part.len();
    }
    from.and_then(|from| text.get(from..)).unwrap_or("")
}

/// Report missing or extra `## ` headings against `want`.
pub(super) fn headings(text: &str, want: &[&str], path: &str, problems: &mut Vec<Problem>) {
    let found = templates::headings(text);
    let missing: Vec<&str> = want
        .iter()
        .copied()
        .filter(|h| !found.contains(h))
        .collect();
    let extra: Vec<&str> = found
        .iter()
        .copied()
        .filter(|h| !want.contains(h))
        .collect();
    let mut seen = std::collections::HashSet::new();
    let duplicates: Vec<&str> = found.iter().copied().filter(|h| !seen.insert(*h)).collect();
    if !missing.is_empty() || !extra.is_empty() || !duplicates.is_empty() {
        let mut why = String::from("headings do not match the template");
        if !missing.is_empty() {
            let _ = write!(why, "; missing {}", missing.join(", "));
        }
        if !extra.is_empty() {
            let _ = write!(why, "; extra {}", extra.join(", "));
        }
        if !duplicates.is_empty() {
            let _ = write!(why, "; duplicate {}", duplicates.join(", "));
        }
        problems.push(Problem {
            path: path.to_string(),
            why,
        });
    }
}

/// The rule ids declared in `ARCHITECTURE.md`, and problems with their check commands and owners.
pub(super) fn rule_ids(text: &str, path: &str, problems: &mut Vec<Problem>) -> Vec<String> {
    let mut ids = vec![];
    let mut last: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for line in section(text, "Rules").lines() {
        let Some(rest) = line.strip_prefix("- ") else {
            continue;
        };
        let Some((id, detail)) = rest.split_once(':') else {
            continue;
        };
        if !is_rule_id(id) {
            continue;
        }
        let Some((_, after)) = detail.split_once("Checked by:") else {
            problems.push(Problem {
                path: path.to_string(),
                why: format!("rule `{id}` has no check command"),
            });
            continue;
        };
        let (command, after) = split_field(after, ". Scope:");
        if command.is_empty() || super::lint::placeholder(&without_code(command)) {
            problems.push(Problem {
                path: path.to_string(),
                why: format!("rule `{id}` has no check command"),
            });
            continue;
        }
        let (scope, after) = split_field(after, ". Provenance:");
        let (provenance, after) = split_field(after, ". Owner:");
        let owner = after;
        if [scope, provenance, owner].iter().any(|field| {
            field.is_empty()
                || super::lint::placeholder(&without_code(field))
                || super::substance::hollow(field)
        }) {
            problems.push(Problem {
                path: path.to_string(),
                why: format!("rule `{id}` needs Checked by, Scope, Provenance and Owner"),
            });
            continue;
        }
        let digit = id.find(|c: char| c.is_ascii_digit());
        let group = digit.map_or(id, |at| id.get(..at).unwrap_or(id));
        let number = digit
            .and_then(|at| {
                id.get(at..)
                    .unwrap_or_default()
                    .chars()
                    .take_while(char::is_ascii_digit)
                    .collect::<String>()
                    .parse::<usize>()
                    .ok()
            })
            .unwrap_or_default();
        if last.get(group).is_some_and(|&previous| previous >= number) {
            problems.push(Problem {
                path: path.to_string(),
                why: format!("rule `{id}` is out of order within its prefix group"),
            });
            continue;
        }
        let _ = last.insert(group.to_string(), number);
        ids.push(id.to_string());
    }
    if ids.is_empty() && !problems.iter().any(|p| p.path == path) {
        problems.push(Problem {
            path: path.to_string(),
            why: "needs at least one rule with a check command".into(),
        });
    }
    ids
}

/// Split `text` at `marker`, returning the part before it and the part after it.
fn split_field<'a>(text: &'a str, marker: &str) -> (&'a str, &'a str) {
    match text.split_once(marker) {
        Some((before, after)) => (before.trim(), after.trim()),
        None => (text.trim(), ""),
    }
}

fn is_rule_id(word: &str) -> bool {
    let mut chars = word.chars();
    chars.next().is_some_and(|c| c.is_ascii_uppercase())
        && chars.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-')
        && word.contains(|c: char| c.is_ascii_digit())
}

/// The frontmatter `id` must match `<prefix>-<num>`.
pub(super) fn check_id(
    text: &str,
    prefix: &str,
    num: &str,
    path: &str,
    problems: &mut Vec<Problem>,
) {
    let expected = format!("{prefix}-{num}");
    let Some(front) = frontmatter(text) else {
        problems.push(Problem {
            path: path.to_string(),
            why: format!("needs frontmatter with id `{expected}`"),
        });
        return;
    };
    let found = front
        .lines()
        .find_map(|line| line.strip_prefix("id:"))
        .map(str::trim)
        .map(|id| id.trim_matches(['"', '\'']))
        .unwrap_or_default();
    if found != expected {
        problems.push(Problem {
            path: path.to_string(),
            why: format!("frontmatter id `{found}` does not match `{expected}`"),
        });
    }
}

/// The lines between the opening and closing `---` of a frontmatter block, if any.
fn frontmatter(text: &str) -> Option<&str> {
    let rest = text.strip_prefix("---")?;
    let rest = rest
        .strip_prefix("\r\n")
        .or_else(|| rest.strip_prefix('\n'))?;
    rest.split_once("\n---").map(|(block, _)| block)
}

/// At least one touched rule must be defined in `ARCHITECTURE.md`.
pub(super) fn check_touched(text: &str, rules: &[String], path: &str, problems: &mut Vec<Problem>) {
    let body = section(text, "Touched rules");
    let clean = without_code(body);
    let cited: Vec<&str> = clean
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '-')
        .filter(|word| is_rule_id(word))
        .collect();
    if cited.is_empty() {
        problems.push(Problem {
            path: path.to_string(),
            why: "## Touched rules needs at least one rule id".into(),
        });
        return;
    }
    for id in cited {
        if !rules.iter().any(|known| known == id) {
            problems.push(Problem {
                path: path.to_string(),
                why: format!("unknown rule `{id}`"),
            });
        }
    }
}

/// Whether `## Sources` names at least one path or command.
pub(super) fn has_source(text: &str) -> bool {
    let body = section(text, "Sources");
    body.lines().any(|line| {
        let line = line.trim();
        line.starts_with('`') || line.contains('/') || line.contains('\\')
    })
}

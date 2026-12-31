//! Substance checks on the sections the templates ask the agent to fill (C5).

use super::{Problem, check, lint};

/// Whether a section still has an unresolved `<...>` placeholder.
fn has_placeholder(body: &str) -> bool {
    lint::placeholder(body)
}

/// Run one section check, leaving sections with placeholders to the placeholder lint (C5).
fn need(
    body: &str,
    ok: impl FnOnce(&str) -> bool,
    path: &str,
    why: &str,
    problems: &mut Vec<Problem>,
) {
    if !has_placeholder(body) && !ok(body) {
        problems.push(Problem {
            path: path.to_string(),
            why: why.into(),
        });
    }
}

/// Hollow one-word fillers are not a real condition, criterion or check command.
fn hollow(line: &str) -> bool {
    let word = line
        .trim()
        .trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '/')
        .to_ascii_lowercase();
    matches!(
        word.as_str(),
        "" | "none" | "n/a" | "tbd" | "todo" | "fixme" | "pending" | "stuff" | "unknown"
    )
}

/// A named check: a backticked command with content, or a `segment/segment` path.
fn named_check(line: &str) -> bool {
    let code = line
        .split('`')
        .skip(1)
        .step_by(2)
        .any(|part| part.chars().any(char::is_alphanumeric));
    let path = line.split_whitespace().any(|word| {
        let parts: Vec<&str> = word.split(['/', '\\']).collect();
        parts.len() >= 2
            && parts
                .iter()
                .any(|part| part.chars().any(char::is_alphanumeric))
    });
    code || path
}

/// At least one line with real content, not just markup or a hollow filler.
fn filled(body: &str) -> bool {
    lint::without_code(body)
        .lines()
        .any(|line| !hollow(line.trim().trim_start_matches(['-', '*', ' '])))
}

/// At least one backticked command or a path, not a hollow filler.
fn command(body: &str) -> bool {
    body.lines().any(|line| {
        let line = line.trim();
        !hollow(line) && named_check(line)
    })
}

/// At least one `- field | field | ...` row with `min_fields` non-empty fields.
fn rows(body: &str, min_fields: usize) -> bool {
    body.lines().any(|line| {
        let Some(rest) = line.trim().strip_prefix("- ") else {
            return false;
        };
        let fields: Vec<&str> = rest.split('|').map(str::trim).collect();
        fields.len() >= min_fields
            && fields
                .iter()
                .all(|field| field.chars().filter(|c| c.is_alphanumeric()).count() >= 2)
    })
}

/// At least one `- <path> | <RULE-ID>` row naming a declared rule.
fn file_map(body: &str, rules: &[String]) -> bool {
    body.lines().any(|line| {
        let Some(rest) = line.trim().strip_prefix("- ") else {
            return false;
        };
        let Some((path, id)) = rest.split_once('|') else {
            return false;
        };
        !path.trim().is_empty() && rules.iter().any(|known| known == id.trim())
    })
}

/// At least two `- [ ]` or `- [x]` criteria naming a check.
fn criteria(body: &str) -> bool {
    body.lines()
        .filter(|line| {
            let check = line
                .trim()
                .strip_prefix("- [ ]")
                .or_else(|| line.trim().strip_prefix("- [x]"));
            check.is_some_and(|text| named_check(text) && !hollow(text))
        })
        .count()
        >= 2
}

/// At least one `- <command>: <result>` evidence line with a named command.
fn evidence(body: &str) -> bool {
    body.lines().any(|line| {
        let Some(rest) = line.trim().strip_prefix("- ") else {
            return false;
        };
        let Some((command, result)) = rest.split_once(':') else {
            return false;
        };
        !hollow(command)
            && named_check(command.trim())
            && !result.trim().is_empty()
            && !hollow(result)
    })
}

/// `INDEX.md`: concrete next check and stop conditions.
pub(super) fn index(text: &str, path: &str, problems: &mut Vec<Problem>) {
    need(
        check::section(text, "Next check"),
        command,
        path,
        "## Next check needs a real check command",
        problems,
    );
    need(
        check::section(text, "Stop conditions"),
        filled,
        path,
        "## Stop conditions needs a real condition",
        problems,
    );
}

/// `ARCHITECTURE.md`: real layers, a file map tied to declared rules, and a check command.
pub(super) fn architecture(text: &str, path: &str, rules: &[String], problems: &mut Vec<Problem>) {
    need(
        check::section(text, "Layers"),
        |body| rows(body, 3),
        path,
        "## Layers needs a `name | owns | allowed deps` row",
        problems,
    );
    need(
        check::section(text, "File map"),
        |body| file_map(body, rules),
        path,
        "## File map needs a `<path> | <RULE-ID>` row for a declared rule",
        problems,
    );
    need(
        check::section(text, "Check command"),
        command,
        path,
        "## Check command needs a real check command",
        problems,
    );
}

/// `task.md`: description, two named criteria, evidence and a summary.
pub(super) fn task(text: &str, path: &str, problems: &mut Vec<Problem>) {
    need(
        check::section(text, "Description"),
        filled,
        path,
        "## Description needs real content",
        problems,
    );
    need(
        check::section(text, "Acceptance Criteria"),
        criteria,
        path,
        "## Acceptance Criteria needs at least two `- [ ]` criteria with a named check",
        problems,
    );
    need(
        check::section(text, "Evidence"),
        evidence,
        path,
        "## Evidence needs a `- command: result` line",
        problems,
    );
    need(
        check::section(text, "Final Summary"),
        filled,
        path,
        "## Final Summary needs real content",
        problems,
    );
}

/// `decision.md`: a rejected alternative and its consequences.
pub(super) fn decision(text: &str, path: &str, problems: &mut Vec<Problem>) {
    need(
        check::section(text, "Alternatives"),
        filled,
        path,
        "## Alternatives needs a rejected option and why",
        problems,
    );
    need(
        check::section(text, "Consequences"),
        filled,
        path,
        "## Consequences needs real content",
        problems,
    );
}

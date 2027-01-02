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
pub(super) fn hollow(line: &str) -> bool {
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

/// A numbered `- [ ] #N` or `- [x] #N` criterion, as `(number, rest)`.
fn numbered_criterion(line: &str) -> Option<(&str, &str)> {
    let rest = line
        .trim()
        .strip_prefix("- [ ]")
        .or_else(|| line.trim().strip_prefix("- [x]"))?
        .trim_start();
    let digits = rest
        .strip_prefix('#')?
        .chars()
        .take_while(char::is_ascii_digit)
        .count();
    (digits > 0)
        .then(|| rest.get(..digits + 1).zip(rest.get(digits + 1..)))
        .flatten()
}

/// At least two numbered `- [ ] #N` or `- [x] #N` criteria naming a check.
fn criteria(body: &str) -> bool {
    body.lines()
        .filter(|line| {
            numbered_criterion(line).is_some_and(|(_, text)| named_check(text) && !hollow(text))
        })
        .count()
        >= 2
}

/// Distinct `#N` numbers used by the task's acceptance criteria.
fn criterion_numbers(body: &str) -> Vec<String> {
    let mut numbers: Vec<String> = body
        .lines()
        .filter_map(|line| numbered_criterion(line).map(|(number, _)| number.to_string()))
        .collect();
    numbers.sort_unstable();
    numbers.dedup();
    numbers
}

/// At least one `- topic: outcome | source` decision with a real outcome and source.
fn decisions(body: &str) -> bool {
    const OUTCOMES: &[&str] = &["decided", "accepted risk", "follow-up", "human call"];
    const SOURCES: &[&str] = &["user", "agent argument", "failed check"];
    body.lines().any(|line| {
        let Some(rest) = line.trim().strip_prefix("- ") else {
            return false;
        };
        let Some((left, source)) = rest.split_once('|') else {
            return false;
        };
        let Some((topic, outcome)) = left.rsplit_once(": ") else {
            return false;
        };
        let outcome = outcome.trim().to_ascii_lowercase();
        let source = source.trim().to_ascii_lowercase();
        !hollow(topic.trim())
            && OUTCOMES.contains(&outcome.as_str())
            && SOURCES.contains(&source.as_str())
    })
}

/// One `- #N command: result` evidence line for each numbered acceptance criterion.
fn evidence(body: &str, criterion_body: &str) -> bool {
    let numbers = criterion_numbers(criterion_body);
    !numbers.is_empty()
        && numbers.iter().all(|number| {
            let prefix = format!("- {number} ");
            body.lines().any(|line| {
                let Some(rest) = line.trim().strip_prefix(&prefix) else {
                    return false;
                };
                let Some((command, result)) = rest.split_once(": ") else {
                    return false;
                };
                !hollow(command)
                    && named_check(command.trim())
                    && !result.trim().is_empty()
                    && !hollow(result)
            })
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
    let criterion_body = check::section(text, "Acceptance Criteria");
    need(
        check::section(text, "Description"),
        filled,
        path,
        "## Description needs real content",
        problems,
    );
    need(
        criterion_body,
        criteria,
        path,
        "## Acceptance Criteria needs at least two `- [ ] #N` criteria with a named check",
        problems,
    );
    need(
        check::section(text, "Decisions"),
        decisions,
        path,
        "## Decisions needs a `- topic: outcome | source` line",
        problems,
    );
    need(
        check::section(text, "Evidence"),
        |body| evidence(body, criterion_body),
        path,
        "## Evidence needs a `- #N command: result` line for each criterion",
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

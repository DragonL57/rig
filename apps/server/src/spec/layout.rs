//! Where a project's spec lives, and how its numbered files are read (C5).

use std::path::{Path, PathBuf};
use std::time::Duration;

use tools::workspace::Workspace;

/// Bytes of one spec file at most: a huge file must not crowd out the context.
const FILE_LIMIT: usize = 64 * 1024;
/// How many commit subjects to scan for spec ids.
const SUBJECTS: &str = "200";
/// How many characters of a project's name its task code carries.
const CODE_LIMIT: usize = 4;
/// The prefixes of the other spec files' ids; a task's comes from the project's name.
const OTHER_PREFIXES: [&str; 2] = ["DECISION-", "RESEARCH-"];

/// The task code of the project at `root`: up to four ASCII alphanumeric characters, uppercased.
#[must_use]
pub(crate) fn code(root: &Path) -> String {
    // `-C .` has no file_name of its own; the canonical path does.
    let canonical = root.canonicalize();
    let name = canonical
        .as_deref()
        .unwrap_or(root)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_uppercase());
            if out.len() == CODE_LIMIT {
                break;
            }
        }
    }
    if out.is_empty() {
        String::from("SPEC")
    } else {
        out
    }
}

/// The prefixes a spec id carries in frontmatter or a commit subject.
fn prefixes(root: &Path) -> Vec<String> {
    let mut out = vec![format!("{}-", code(root))];
    out.extend(OTHER_PREFIXES.iter().map(|prefix| (*prefix).to_string()));
    out
}

#[must_use]
pub(crate) fn spec_dir(root: &Path) -> PathBuf {
    root.join("spec")
}

/// One spec file's text, or `None` when it is missing, a link, too large, or not UTF-8 (C5).
#[must_use]
pub(crate) fn read_cap(path: &Path) -> Option<String> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() > FILE_LIMIT as u64 {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

/// One above the largest number in the spec's files and the last 200 commit subjects.
#[must_use]
pub(crate) fn next_number(root: &Path) -> u64 {
    let spec = spec_dir(root);
    let mut max = 0_u64;
    let code = code(root);
    let prefixes = prefixes(root);
    // A symlinked `spec/` would let symlink_metadata on its children follow the link.
    if std::fs::symlink_metadata(&spec).is_ok_and(|meta| meta.is_dir()) {
        for folder in ["tasks", "decisions", "research"] {
            for path in files(&spec.join(folder)) {
                let name = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or_default();
                max = max.max(file_number(name, folder, &code).unwrap_or(0));
                if let Some(text) = read_cap(&path)
                    && let Some(id) = frontmatter_id(&text, &prefixes)
                {
                    max = max.max(id);
                }
            }
        }
    }
    for subject in subjects(root) {
        for prefix in &prefixes {
            if let Some(number) = anchored(&subject, prefix) {
                max = max.max(number);
            }
        }
    }
    max.saturating_add(1)
}

/// Regular Markdown files directly in `dir`, ignoring symlinked directories and entries.
fn files(dir: &Path) -> Vec<PathBuf> {
    let Ok(meta) = std::fs::symlink_metadata(dir) else {
        return vec![];
    };
    if !meta.is_dir() {
        return vec![];
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return vec![];
    };
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file())
                && path.extension().and_then(|ext| ext.to_str()) == Some("md")
        })
        .collect();
    found.sort_unstable();
    found
}

/// The number in `<code>-<n> - <title>.md` (tasks) or `<kind-singular>-<n> - <title>.md` (B11).
#[must_use]
pub(super) fn file_number(name: &str, kind: &str, code: &str) -> Option<u64> {
    let prefix = match kind {
        "tasks" => format!("{code}-"),
        _ => format!("{}-", kind.strip_suffix('s').unwrap_or(kind)),
    };
    let rest = name.strip_prefix(&prefix).unwrap_or(name);
    let count = rest.chars().take_while(|c| c.is_ascii_digit()).count();
    if count == 0
        || !rest
            .get(count..)
            .is_some_and(|tail| tail.starts_with(" - "))
    {
        return None;
    }
    rest.get(..count)?.parse().ok()
}

/// The `id: <PREFIX>-<n>` line in a file's frontmatter.
fn frontmatter_id(text: &str, prefixes: &[String]) -> Option<u64> {
    let rest = text.strip_prefix("---")?;
    let rest = rest
        .strip_prefix("\r\n")
        .or_else(|| rest.strip_prefix('\n'))?;
    let block = rest.split_once("\n---")?.0;
    for line in block.lines() {
        let Some(value) = line.strip_prefix("id:") else {
            continue;
        };
        for prefix in prefixes {
            if let Some(number) = anchored(value, prefix) {
                return Some(number);
            }
        }
    }
    None
}

/// The number after `prefix` in `text`, with a word boundary on either side.
fn anchored(text: &str, prefix: &str) -> Option<u64> {
    for (index, _) in text.match_indices(prefix) {
        if text
            .get(..index)
            .and_then(|before| before.chars().next_back())
            .is_some_and(word)
        {
            continue;
        }
        let rest = text.get(index + prefix.len()..)?;
        let count = rest.chars().take_while(|c| c.is_ascii_digit()).count();
        if count == 0
            || rest
                .get(count..)
                .and_then(|after| after.chars().next())
                .is_some_and(word)
        {
            continue;
        }
        if let Ok(number) = rest.get(..count)?.parse() {
            return Some(number);
        }
    }
    None
}

fn word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '-' || c == '_'
}

/// Recent commit subjects from `git log`, or no lines when git is absent or fails.
fn subjects(root: &Path) -> Vec<String> {
    let Ok(workspace) = Workspace::new(root) else {
        return vec![];
    };
    let command = format!("log --format=%s -n {SUBJECTS}");
    let Ok(out) = crate::context::repository::asked(&workspace, &command, Duration::from_secs(3))
    else {
        return vec![];
    };
    out.lines().map(str::to_string).collect()
}

#[cfg(test)]
#[path = "layout_tests.rs"]
mod tests;

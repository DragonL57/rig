//! Lint every spec file for unresolved placeholders and bare stall tokens (C5).

use std::path::Path;

use super::super::layout::read_cap;
use super::{Problem, problem, rel};

/// Whether `text` still holds an unresolved `<...>` placeholder outside code (C5).
pub(super) fn placeholder(text: &str) -> bool {
    without_code(text).split('<').skip(1).any(|rest| {
        rest.split_once('>').is_some_and(|(inside, _)| {
            !inside.trim().is_empty()
                && !inside.contains('\n')
                && !inside.contains("://")
                && !inside.contains('@')
        })
    })
}

/// A bare `TBD`, `TODO`, `FIXME` or `???` token outside code, if any.
pub(super) fn banned(text: &str) -> Option<&'static str> {
    let clean = without_code(text);
    if clean.contains("???") {
        return Some("???");
    }
    for word in clean.split(|c: char| !c.is_ascii_alphanumeric()) {
        match word {
            "TBD" => return Some("TBD"),
            "TODO" => return Some("TODO"),
            "FIXME" => return Some("FIXME"),
            _ => {}
        }
    }
    None
}

/// `text` with fenced code blocks and inline code spans taken out, line by line.
pub(super) fn without_code(text: &str) -> String {
    let mut out = String::new();
    let mut fence: Option<char> = None;
    for line in text.lines() {
        let trimmed = line.trim_start();
        if let Some(ch) = fence {
            let closing = if ch == '`' { "```" } else { "~~~" };
            if trimmed.starts_with(closing) {
                fence = None;
            }
            continue;
        }
        if trimmed.starts_with("```") {
            fence = Some('`');
            continue;
        }
        if trimmed.starts_with("~~~") {
            fence = Some('~');
            continue;
        }
        let mut in_span = false;
        for ch in line.chars() {
            if ch == '`' {
                in_span = !in_span;
            } else if !in_span {
                out.push(ch);
            }
        }
        out.push('\n');
    }
    out
}

/// Lint every file under `dir`, recursing into real directories only.
pub(super) fn walk(root: &Path, dir: &Path, problems: &mut Vec<Problem>, limit: usize) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if problems.len() >= limit {
            return;
        }
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            walk(root, &path, problems, limit);
            continue;
        }
        if path.extension().and_then(|ext| ext.to_str()) != Some("md") {
            continue;
        }
        if kind.is_symlink() {
            let where_ = rel(root, &path);
            if !problems.iter().any(|p| p.path == where_) {
                problems.push(problem(root, &path, "is a link, not a regular file"));
            }
            continue;
        }
        let Some(text) = read_cap(&path) else {
            problems.push(problem(root, &path, "cannot be read as a regular file"));
            continue;
        };
        let where_ = rel(root, &path);
        if placeholder(&text) {
            problems.push(Problem {
                path: where_.clone(),
                why: "has an unresolved `<...>` placeholder".into(),
            });
        }
        if let Some(word) = banned(&text) {
            problems.push(Problem {
                path: where_,
                why: format!("has a bare `{word}` outside code"),
            });
        }
    }
}

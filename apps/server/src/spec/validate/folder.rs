//! Check every numbered file of one kind under `spec/<kind>` (C5).

use std::path::Path;

use super::super::layout::file_id;
use super::{Problem, check, load, problem, rel, substance};

pub(super) fn each(
    root: &Path,
    dir: &Path,
    kind: &str,
    want: &[&str],
    prefix: &str,
    rules: &[String],
    problems: &mut Vec<Problem>,
) {
    let folder = dir.join(kind);
    match std::fs::symlink_metadata(&folder) {
        Err(_) => return,
        Ok(meta) if !meta.is_dir() => {
            problems.push(problem(root, &folder, "is a link, not a real directory"));
            return;
        }
        Ok(_) => {}
    }
    let Ok(entries) = std::fs::read_dir(&folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if path.extension().and_then(|ext| ext.to_str()) != Some("md") {
            continue;
        }
        let Some((id_prefix, num)) = file_id(name, kind, prefix.trim_end_matches('-')) else {
            continue;
        };
        let Some(text) = load(root, dir, &format!("{kind}/{name}"), problems) else {
            continue;
        };
        let where_ = rel(root, &path);
        check::headings(&text, want, &where_, problems);
        check::check_id(&text, &id_prefix, &num.to_string(), &where_, problems);
        match kind {
            "tasks" => {
                substance::task(&text, &where_, problems);
                check::check_touched(&text, rules, &where_, problems);
            }
            "decisions" => {
                substance::decision(&text, &where_, problems);
                check::check_touched(&text, rules, &where_, problems);
            }
            "research" if !check::has_source(&text) => {
                problems.push(Problem {
                    path: where_,
                    why: "## Sources needs a path or command source".into(),
                });
            }
            _ => {}
        }
    }
}

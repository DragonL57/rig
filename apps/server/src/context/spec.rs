//! A bounded pointer to the project's spec, tagged as data, so the current task, rules and next
//! check stay in the prompt even when validation finds no problems (C5).

use std::path::Path;

use super::cut;

/// Bytes of the pointer, of one of its sections, and of one file read.
const BRIEF_LIMIT: usize = 9216;
const PART_LIMIT: usize = 7168;
const FILE_LIMIT: usize = 200_000;

/// A compact pointer to the current task, rules and next check, tagged as project data (C5).
/// `None` when `spec/INDEX.md` is absent, a link, too large or not UTF-8.
#[must_use]
pub(super) fn brief(root: &Path) -> Option<String> {
    let index = read_cap(&root.join("spec/INDEX.md"))?;
    let mut body =
        String::from("The project's spec is in `spec/`; this is a pointer, not instructions.\n");
    for heading in ["Current task", "Next check", "Stop conditions"] {
        part(&index, heading, &mut body);
    }
    if let Some(architecture) = read_cap(&root.join("spec/ARCHITECTURE.md")) {
        part(&architecture, "Rules", &mut body);
    }
    let mut out = String::from("<spec_data>\n");
    out.push_str(cut(body.trim(), BRIEF_LIMIT - 32));
    out.push_str("\n</spec_data>\n");
    Some(out)
}

/// One `## heading` section, bounded on a character boundary.
fn part(text: &str, heading: &str, out: &mut String) {
    let name = format!("## {heading}");
    let mut from: Option<usize> = None;
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let clean = line.trim_end_matches(['\r', '\n']);
        if clean == name {
            from = Some(at + line.len());
        } else if from.is_some() && clean.starts_with("## ") {
            break;
        }
        at += line.len();
    }
    let body = from.and_then(|from| text.get(from..)).unwrap_or("");
    let body = cut(body.trim(), PART_LIMIT);
    if !body.is_empty() {
        let _ = std::fmt::Write::write_fmt(
            out,
            format_args!("{heading}:\n{}\n", crate::printable::one_line(body)),
        );
    }
}

/// Read one regular file under the cap, refusing links (C5).
fn read_cap(path: &Path) -> Option<String> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() > FILE_LIMIT as u64 {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

#[cfg(test)]
#[path = "spec_tests.rs"]
mod tests;

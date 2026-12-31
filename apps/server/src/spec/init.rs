//! Deterministic creation of a project's spec skeleton, with no model call (B5, K10).

use std::fmt::Write as _;
use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use super::layout::{code, next_number, spec_dir};
use super::templates::{ARCHITECTURE, DECISION, INDEX, RESEARCH, TASK};

/// Longest title kept in a task file's name.
const TITLE_LIMIT: usize = 80;
/// Seconds in a day, an hour and a minute.
const DAY: u64 = 86_400;
const HOUR: u64 = 3_600;
const MINUTE: u64 = 60;

/// Write the skeleton under `root`, returning the files created, or why it could not.
pub(crate) fn init(root: &Path, title: &str) -> Result<Vec<PathBuf>, String> {
    let spec = spec_dir(root);
    let dirs = [
        spec.clone(),
        spec.join("tasks"),
        spec.join("decisions"),
        spec.join("research"),
    ];
    let number = next_number(root);
    let code = code(root);
    let safe = safe_title(title);
    let date = utc_date();
    let task = format!("{code}-{number} - {safe}.md");
    let files = [
        (
            spec.join("INDEX.md"),
            fill(INDEX, &code, number, &safe, &date),
        ),
        (
            spec.join("ARCHITECTURE.md"),
            fill(ARCHITECTURE, &code, number, &safe, &date),
        ),
        (
            spec.join("tasks").join(task),
            fill(TASK, &code, number, &safe, &date),
        ),
    ];
    // Check every path before creating the first directory: a refusal leaves no half skeleton.
    for dir in &dirs {
        check_links(root, dir)?;
    }
    for (path, _) in &files {
        check_links(root, path)?;
        if std::fs::symlink_metadata(path).is_ok() {
            return Err(format!("{} already exists", path.display()));
        }
    }
    for dir in &dirs {
        std::fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    }
    let mut created = Vec::with_capacity(files.len());
    for (path, text) in files {
        create_new(&path, &text)?;
        created.push(path);
    }
    Ok(created)
}

/// Create the next decision or research file from its fixed template (C5, B5).
pub(crate) fn new_file(root: &Path, kind: &str, title: &str) -> Result<PathBuf, String> {
    let (template, folder) = match kind {
        "decision" => (DECISION, "decisions"),
        "research" => (RESEARCH, "research"),
        _ => {
            return Err(format!(
                "unknown spec kind `{kind}`; use decision or research"
            ));
        }
    };
    let spec = spec_dir(root);
    let dir = spec.join(folder);
    check_links(root, &spec)?;
    check_links(root, &dir)?;
    if !std::fs::symlink_metadata(spec.join("ARCHITECTURE.md")).is_ok_and(|meta| meta.is_file()) {
        return Err("spec/ is not initialized; run `rig spec init` first".into());
    }
    let number = next_number(root);
    let code = code(root);
    let safe = safe_title(title);
    let path = dir.join(format!("{number} - {safe}.md"));
    check_links(root, &path)?;
    if std::fs::symlink_metadata(&path).is_ok() {
        return Err(format!("{} already exists", path.display()));
    }
    if let Err(error) = std::fs::create_dir_all(&dir) {
        return Err(format!("{}: {error}", dir.display()));
    }
    let text = fill(template, &code, number, &safe, &utc_date());
    create_new(&path, &text)?;
    Ok(path)
}

/// Fill the derived values in one template, leaving the rest verbatim.
#[must_use]
pub(crate) fn fill(template: &str, code: &str, number: u64, title: &str, date: &str) -> String {
    template
        .replace("<CODE>", code)
        .replace("<n>", &number.to_string())
        .replace("<Title>", title)
        .replace("<date>", date)
}

/// A title reduced to safe filename characters, never empty.
#[must_use]
pub(crate) fn safe_title(title: &str) -> String {
    let mut out = String::new();
    for c in title.chars() {
        let c = if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
            c
        } else {
            '-'
        };
        if c == '-' && (out.is_empty() || out.ends_with('-')) {
            continue;
        }
        if out.len() >= TITLE_LIMIT {
            break;
        }
        out.push(c);
    }
    let out = out.trim_end_matches('-');
    if out.is_empty() {
        String::from("spec")
    } else {
        out.to_string()
    }
}

/// The current UTC instant as an ISO-8601 second, using only `std`.
#[must_use]
pub(crate) fn utc_date() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs());
    let (year, month, day) = civil_from_days(secs / DAY);
    let hour = (secs % DAY) / HOUR;
    let minute = (secs % HOUR) / MINUTE;
    let second = secs % MINUTE;
    let mut out = String::with_capacity(20);
    let _ = write!(
        out,
        "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z"
    );
    out
}

/// Howard Hinnant's civil date from days since 1970-01-01.
fn civil_from_days(days: u64) -> (u64, u32, u32) {
    let z = days.saturating_add(719_468);
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (
        if m <= 2 { y + 1 } else { y },
        u32::try_from(m).unwrap_or(1),
        u32::try_from(d).unwrap_or(1),
    )
}

/// Refuse any symlink from `root` down to `path`.
fn check_links(root: &Path, path: &Path) -> Result<(), String> {
    let relative = path
        .strip_prefix(root)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    let mut at = root.to_path_buf();
    let mut parts = vec![at.clone()];
    for part in relative.components() {
        at.push(part.as_os_str());
        parts.push(at.clone());
    }
    for place in &parts {
        if let Ok(meta) = std::fs::symlink_metadata(place)
            && meta.file_type().is_symlink()
        {
            return Err(format!("{} is a link", place.display()));
        }
    }
    Ok(())
}

/// Create `path` only when nothing is there yet, writing `text` whole.
fn create_new(path: &Path, text: &str) -> Result<(), String> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    file.write_all(text.as_bytes())
        .map_err(|error| format!("{}: {error}", path.display()))
}

#[cfg(test)]
#[path = "init_tests.rs"]
mod tests;

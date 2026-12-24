use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use time::{Date, Month, OffsetDateTime};
use toml::{Table, Value};

use crate::error::{RigError, Result};

pub const KINDS: &[&str] = &["correction", "gap", "blindspot"];
pub const STATUSES: &[&str] = &["open", "done", "declined", "superseded", "parked"];
pub const CLOSED: &[&str] = &["done", "declined", "superseded"];
const TARGET_TYPES: &[&str] = &["skill", "agent", "playbook", "contract", "tool"];
const HEADER_FIELDS: &[&str] = &[
    "version",
    "title",
    "date",
    "targets",
    "kind",
    "status",
    "task",
    "session",
    "commit",
    "resolution",
    "resolved",
    "parked_until",
];
const LOCAL_STORE: &str = "observations/local";
const DUE_COUNT: usize = 10;
const DUE_DAYS: i64 = 14;
const GIT_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, Default)]
pub struct NewArgs {
    pub title: String,
    pub targets: Vec<String>,
    pub kind: String,
    pub task: Option<String>,
    pub session: Option<String>,
    pub commit: Option<String>,
    pub local: bool,
    pub body: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ListRow {
    pub status: String,
    pub date: String,
    pub targets: String,
    pub title: String,
    pub path: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ListOutcome {
    pub rows: Vec<ListRow>,
    pub errors: Vec<String>,
    pub files: usize,
    pub readable: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Brief {
    pub open: usize,
    pub parked: usize,
    pub unreadable: usize,
    pub oldest_age_days: Option<i64>,
    pub due: bool,
    pub scan_broken: bool,
    pub errors: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CheckSummary {
    pub files: usize,
    pub problems: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct ResolveArgs {
    pub key: String,
    pub status: String,
    pub note: Option<String>,
    pub commit: Option<String>,
    pub until: Option<String>,
    pub archive: bool,
}

pub fn new_observation(project: &Path, home: &Path, args: &NewArgs) -> Result<PathBuf> {
    let now = OffsetDateTime::now_utc();
    let date = now.date();
    let title = args.title.trim();
    let mut data = Table::new();
    data.insert("version".to_string(), Value::Integer(1));
    data.insert("title".to_string(), Value::String(title.to_string()));
    data.insert("date".to_string(), local_date_value(date).map_err(RigError::Observe)?);
    data.insert(
        "targets".to_string(),
        Value::Array(args.targets.iter().cloned().map(Value::String).collect()),
    );
    data.insert("kind".to_string(), Value::String(args.kind.clone()));
    data.insert("status".to_string(), Value::String("open".to_string()));
    for (key, value) in [("task", &args.task), ("session", &args.session), ("commit", &args.commit)] {
        if let Some(text) = value {
            data.insert(key.to_string(), Value::String(text.clone()));
        }
    }

    let time = now.time();
    let timestamp = format!(
        "{:04}{:02}{:02}T{:02}{:02}{:02}Z",
        date.year(),
        u8::from(date.month()),
        date.day(),
        time.hour(),
        time.minute(),
        time.second()
    );
    let stem = format!("{timestamp}-{}", slug(title));
    let candidate = format!("{stem}.md");
    let problems = validate(project, home, &candidate, &data, &args.body)
        .map_err(RigError::Observe)?;
    if !problems.is_empty() {
        return Err(RigError::Observe(problems.join("; ")));
    }

    let base = if args.local {
        observations_dir(project).join("local")
    } else {
        observations_dir(project)
    };
    fs::create_dir_all(&base)
        .map_err(|e| RigError::Observe(format!("cannot create {}: {e}", relative_path(project, &base))))?;
    let header = header_text(&data).map_err(RigError::Observe)?;
    let text = format!("{header}\n\n{}\n", args.body.trim_end());

    for suffix in 0..100 {
        let name = if suffix == 0 {
            format!("{stem}.md")
        } else {
            format!("{stem}-{suffix}.md")
        };
        let path = base.join(&name);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                if let Err(error) = file.write_all(text.as_bytes()) {
                    let _ = fs::remove_file(&path);
                    return Err(RigError::Observe(format!(
                        "cannot write {}: {error}",
                        relative_path(project, &path)
                    )));
                }
                return Ok(path);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(RigError::Observe(format!(
                    "cannot create {}: {error}",
                    relative_path(project, &path)
                )));
            }
        }
    }
    Err(RigError::Observe(format!(
        "could not allocate a file name in {}",
        relative_path(project, &base)
    )))
}

pub fn list_outcome(project: &Path, open_only: bool, target: Option<&str>) -> Result<ListOutcome> {
    let files = observation_files(project).map_err(RigError::Observe)?;
    let mut rows = Vec::new();
    let mut errors = Vec::new();
    let mut readable = 0usize;
    for path in &files {
        let relative = relative_path(project, path);
        let (data, _body) = match parse_observation(path) {
            Ok(parsed) => parsed,
            Err(error) => {
                errors.push(format!("{relative}: {error}"));
                continue;
            }
        };
        let title = data.get("title").and_then(Value::as_str);
        let targets = data.get("targets").and_then(Value::as_array);
        let status = data.get("status").and_then(Value::as_str);
        let (Some(title), Some(targets), Some(status)) = (title, targets, status) else {
            errors.push(format!("{relative}: missing title, targets, or status"));
            continue;
        };
        readable += 1;
        if open_only && status != "open" {
            continue;
        }
        if let Some(needle) = target {
            if !targets.iter().any(|item| item.as_str() == Some(needle)) {
                continue;
            }
        }
        let target_list = targets
            .iter()
            .map(|item| match item {
                Value::String(text) => text.clone(),
                other => other.to_string(),
            })
            .collect::<Vec<_>>()
            .join(", ");
        let date = match data.get("date") {
            Some(Value::String(text)) => text.clone(),
            Some(other) => other.to_string(),
            None => String::new(),
        };
        rows.push(ListRow {
            status: status.to_string(),
            date,
            targets: target_list,
            title: title.to_string(),
            path: relative,
        });
    }
    Ok(ListOutcome {
        rows,
        errors,
        files: files.len(),
        readable,
    })
}

pub fn list_observations(project: &Path, open_only: bool, target: Option<&str>) -> Result<Vec<ListRow>> {
    let outcome = list_outcome(project, open_only, target)?;
    if let Some(error) = outcome.errors.into_iter().next() {
        return Err(RigError::Observe(error));
    }
    Ok(outcome.rows)
}

pub fn brief(project: &Path) -> Result<Brief> {
    let files = observation_files(project).map_err(RigError::Observe)?;
    let today = OffsetDateTime::now_utc().date();
    let mut open = 0usize;
    let mut parked = 0usize;
    let mut readable = 0usize;
    let mut errors = Vec::new();
    let mut oldest: Option<Date> = None;
    for path in &files {
        let relative = relative_path(project, path);
        let (data, _body) = match parse_observation(path) {
            Ok(parsed) => parsed,
            Err(error) => {
                errors.push(format!("{relative}: {error}"));
                continue;
            }
        };
        readable += 1;
        let Some(status) = data.get("status").and_then(Value::as_str) else {
            errors.push(format!("{relative}: missing status"));
            continue;
        };
        if !STATUSES.contains(&status) {
            errors.push(format!(
                "{relative}: status {status:?} is not one of {}",
                STATUSES.join(", ")
            ));
            continue;
        }
        let Some(day) = data.get("date").and_then(date_from_value) else {
            let reason = match data.get("date") {
                Some(value) => format!("date is not a YYYY-MM-DD date: {}", raw_value(value)),
                None => "date is not a YYYY-MM-DD date: missing".to_string(),
            };
            errors.push(format!("{relative}: {reason}"));
            continue;
        };
        match status {
            "open" => {
                open += 1;
                oldest = Some(match oldest {
                    Some(existing) => existing.min(day),
                    None => day,
                });
            }
            "parked" => parked += 1,
            _ => {}
        }
    }
    let oldest_age_days =
        oldest.map(|day| i64::from(today.to_julian_day()) - i64::from(day.to_julian_day()));
    let due = open >= DUE_COUNT || oldest_age_days.map_or(false, |days| days >= DUE_DAYS);
    let unreadable = errors.len();
    let scan_broken = !files.is_empty() && readable == 0;
    Ok(Brief {
        open,
        parked,
        unreadable,
        oldest_age_days,
        due,
        scan_broken,
        errors,
    })
}

pub fn brief_line(brief: &Brief) -> String {
    format!(
        "observations: {} open, {} parked, {} unreadable; review due: {}",
        brief.open,
        brief.parked,
        brief.unreadable,
        if brief.due { "yes" } else { "no" }
    )
}

pub fn check(project: &Path, home: &Path) -> Result<CheckSummary> {
    let base = observations_dir(project);
    if !base.is_dir() {
        return Err(RigError::Observe(format!(
            "no observations directory at {}",
            relative_path(project, &base)
        )));
    }
    let mut files = Vec::new();
    collect_markdown_recursive(&base, &mut files).map_err(RigError::Observe)?;
    files.sort();
    let sections = contract_sections(home);
    let mut problems = Vec::new();
    if let Err(error) = &sections {
        problems.push(error.clone());
    }
    for path in &files {
        let relative = relative_path(project, path);
        let name = path
            .file_name()
            .map(|part| part.to_string_lossy().to_string())
            .unwrap_or_default();
        match parse_observation(path) {
            Ok((data, body)) => {
                if let Ok(sections) = &sections {
                    for issue in validate_against(project, home, &name, &data, &body, sections) {
                        problems.push(format!("{relative}: {issue}"));
                    }
                }
            }
            Err(error) => problems.push(format!("{relative}: {error}")),
        }
    }
    match tracked_local(project) {
        Ok(paths) => {
            for path in paths {
                problems.push(format!(
                    "{path:?}: local entry is tracked or in HEAD; keep observations/local out of git"
                ));
            }
        }
        Err(error) => problems.push(error),
    }
    Ok(CheckSummary {
        files: files.len(),
        problems,
    })
}

pub fn resolve(project: &Path, home: &Path, args: &ResolveArgs) -> Result<PathBuf> {
    if !STATUSES.iter().any(|status| *status == args.status) {
        return Err(RigError::Observe(format!(
            "status must be one of {}",
            STATUSES.join(", ")
        )));
    }
    let base = observations_dir(project);
    let files = observation_files(project).map_err(RigError::Observe)?;
    let matches = files
        .iter()
        .filter(|path| observation_matches_key(project, path, &args.key))
        .collect::<Vec<_>>();
    if matches.is_empty() {
        return Err(RigError::Observe(format!(
            "no observation matches {:?}",
            args.key
        )));
    }
    if matches.len() > 1 {
        let names = matches
            .iter()
            .map(|path| relative_path(project, path))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(RigError::Observe(format!(
            "{:?} matches more than one observation: {names}",
            args.key
        )));
    }
    let path = matches[0].to_path_buf();
    let relative = relative_path(project, &path);
    let (mut data, body) = parse_observation(&path)
        .map_err(|error| RigError::Observe(format!("{relative}: {error}")))?;
    let current_status = data
        .get("status")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| RigError::Observe(format!("{relative} has no status")))?;
    if !matches!(current_status.as_str(), "open" | "parked") {
        return Err(RigError::Observe(format!(
            "{relative} is already {current_status:?}"
        )));
    }

    match args.status.as_str() {
        "open" => {
            if current_status != "parked" {
                return Err(RigError::Observe(
                    "only a parked observation reopens".to_string(),
                ));
            }
            if args.note.is_some() || args.commit.is_some() || args.until.is_some() || args.archive {
                return Err(RigError::Observe(
                    "reopening takes no note, commit, until, or archive".to_string(),
                ));
            }
            data.insert("status".to_string(), Value::String("open".to_string()));
            let _ = data.remove("parked_until");
            let _ = data.remove("resolution");
            let _ = data.remove("resolved");
        }
        "parked" => {
            let Some(until) = args.until.as_deref().filter(|value| !value.is_empty()) else {
                return Err(RigError::Observe(
                    "--status parked needs --until".to_string(),
                ));
            };
            if args.note.is_some() || args.commit.is_some() {
                return Err(RigError::Observe(
                    "--status parked takes --until, not --note or --commit".to_string(),
                ));
            }
            if args.archive {
                return Err(RigError::Observe(
                    "a parked observation stays in place; drop --archive".to_string(),
                ));
            }
            data.insert("status".to_string(), Value::String("parked".to_string()));
            data.insert(
                "parked_until".to_string(),
                Value::String(until.to_string()),
            );
            let _ = data.remove("resolution");
            let _ = data.remove("resolved");
        }
        new_status => {
            let Some(raw_note) = args.note.as_deref() else {
                return Err(RigError::Observe(format!(
                    "--status {new_status} needs --note"
                )));
            };
            if raw_note.is_empty() {
                return Err(RigError::Observe(format!(
                    "--status {new_status} needs --note"
                )));
            }
            if args.until.is_some() {
                return Err(RigError::Observe(
                    "--until belongs to --status parked".to_string(),
                ));
            }
            let note = raw_note.trim();
            if note.is_empty() {
                return Err(RigError::Observe(format!(
                    "--status {new_status} needs a non-empty --note"
                )));
            }
            let mut resolution = note.to_string();
            if let Some(commit) = args.commit.as_deref().filter(|value| !value.is_empty()) {
                resolution = format!("{resolution} (commit {commit})");
            }
            data.insert(
                "status".to_string(),
                Value::String(new_status.to_string()),
            );
            data.insert("resolution".to_string(), Value::String(resolution));
            data.insert(
                "resolved".to_string(),
                local_date_value(OffsetDateTime::now_utc().date()).map_err(RigError::Observe)?,
            );
            let _ = data.remove("parked_until");
        }
    }

    let name = path
        .file_name()
        .map(|part| part.to_string_lossy().to_string())
        .unwrap_or_default();
    let problems = validate(project, home, &name, &data, &body).map_err(RigError::Observe)?;
    if !problems.is_empty() {
        return Err(RigError::Observe(problems.join("; ")));
    }

    let destination = if args.archive {
        let archive_dir = if path.parent() == Some(base.as_path()) {
            base.join("archive")
        } else {
            base.join("local").join("archive")
        };
        let destination = archive_dir.join(&name);
        if destination.exists() {
            return Err(RigError::Observe(format!(
                "{} already exists",
                relative_path(project, &destination)
            )));
        }
        if !archive_dir.is_dir() {
            fs::create_dir_all(&archive_dir).map_err(|error| {
                RigError::Observe(format!(
                    "cannot create {}: {error}",
                    relative_path(project, &archive_dir)
                ))
            })?;
        }
        destination
    } else {
        path.clone()
    };

    let header = header_text(&data).map_err(RigError::Observe)?;
    let text = format!("{header}\n\n{}\n", body.trim_end());
    let parent = destination.parent().ok_or_else(|| {
        RigError::Observe(format!(
            "{} has no parent directory",
            destination.display()
        ))
    })?;
    let temporary = parent.join(format!(".{name}.tmp-{}", std::process::id()));
    fs::write(&temporary, text).map_err(|error| {
        RigError::Observe(format!(
            "cannot write {}: {error}",
            relative_path(project, &temporary)
        ))
    })?;
    if let Err(error) = fs::rename(&temporary, &destination) {
        let _ = fs::remove_file(&temporary);
        return Err(RigError::Observe(format!(
            "cannot move observation into place at {}: {error}",
            relative_path(project, &destination)
        )));
    }
    if destination != path {
        fs::remove_file(&path).map_err(|error| {
            RigError::Observe(format!("cannot remove original {relative}: {error}"))
        })?;
    }
    Ok(destination)
}

fn observations_dir(project: &Path) -> PathBuf {
    project.join("observations")
}

fn relative_path(project: &Path, path: &Path) -> String {
    let relative = path.strip_prefix(project).unwrap_or(path);
    relative
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

fn observation_files(project: &Path) -> std::result::Result<Vec<PathBuf>, String> {
    let base = observations_dir(project);
    if !base.is_dir() {
        return Err(format!(
            "no observations directory at {}",
            relative_path(project, &base)
        ));
    }
    let mut files = Vec::new();
    collect_markdown_direct(&base, &mut files)?;
    let local = base.join("local");
    if local.is_dir() {
        collect_markdown_direct(&local, &mut files)?;
    }
    files.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
    Ok(files)
}

fn collect_markdown_direct(dir: &Path, files: &mut Vec<PathBuf>) -> std::result::Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|error| format!("cannot read {}: {error}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("cannot read {}: {error}", dir.display()))?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if path.is_file() && name.ends_with(".md") && name.to_lowercase() != "readme.md" {
            files.push(path);
        }
    }
    Ok(())
}

fn collect_markdown_recursive(dir: &Path, files: &mut Vec<PathBuf>) -> std::result::Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|error| format!("cannot read {}: {error}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("cannot read {}: {error}", dir.display()))?;
        let path = entry.path();
        let file_type = entry
            .file_type()
            .map_err(|error| format!("cannot inspect {}: {error}", path.display()))?;
        if file_type.is_dir() {
            collect_markdown_recursive(&path, files)?;
        } else if file_type.is_file() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.ends_with(".md") && name.to_lowercase() != "readme.md" {
                files.push(path);
            }
        }
    }
    Ok(())
}

fn parse_observation(path: &Path) -> std::result::Result<(Table, String), String> {
    let bytes = fs::read(path).map_err(|error| format!("cannot read: {error}"))?;
    let text = String::from_utf8(bytes).map_err(|_| "is not valid UTF-8".to_string())?;
    if !text.starts_with("+++\n") {
        return Err("missing +++ header on line 1".to_string());
    }
    let Some(offset) = text[4..].find("\n+++\n") else {
        return Err("unterminated +++ header".to_string());
    };
    let end = 4 + offset;
    let header = &text[4..end];
    let data = header
        .parse::<Table>()
        .map_err(|error| format!("header: {error}"))?;
    require_version(&data)?;
    let body = text[end + 5..].trim_start_matches('\n').to_string();
    Ok((data, body))
}

fn require_version(data: &Table) -> std::result::Result<(), String> {
    match data.get("version") {
        Some(Value::Integer(1)) => Ok(()),
        Some(other) => Err(format!(
            "version must be the integer 1, got {}",
            raw_value(other)
        )),
        None => Err("version is missing; every observation header carries version = 1".to_string()),
    }
}

fn validate(
    project: &Path,
    home: &Path,
    file_name: &str,
    data: &Table,
    body: &str,
) -> std::result::Result<Vec<String>, String> {
    let sections = contract_sections(home)?;
    Ok(validate_against(project, home, file_name, data, body, &sections))
}

fn validate_against(
    project: &Path,
    home: &Path,
    file_name: &str,
    data: &Table,
    body: &str,
    sections: &BTreeSet<String>,
) -> Vec<String> {
    let mut problems = Vec::new();

    let mut unknown = data
        .keys()
        .filter(|key| !HEADER_FIELDS.contains(&key.as_str()))
        .cloned()
        .collect::<Vec<_>>();
    unknown.sort();
    if !unknown.is_empty() {
        problems.push(format!("unknown field(s): {}", unknown.join(", ")));
    }

    match data.get("title") {
        Some(Value::String(title)) if !title.trim().is_empty() => {
            if title.chars().count() > 200 {
                problems.push("title is longer than 200 characters".to_string());
            } else if title.chars().any(char::is_control) {
                problems.push("title holds a control character".to_string());
            }
        }
        _ => problems.push("title must be a non-empty string".to_string()),
    }

    let status = data.get("status").and_then(Value::as_str);
    let status_ok = status.map_or(false, |value| STATUSES.contains(&value));
    if !status_ok {
        problems.push(format!("status must be one of {}", STATUSES.join(", ")));
    }
    let historical = status_ok && status.map_or(false, |value| CLOSED.contains(&value));

    match data.get("targets") {
        Some(Value::Array(items)) if !items.is_empty() => {
            for item in items {
                match item {
                    Value::String(target) => {
                        if !historical {
                            if let Some(issue) = target_problem(project, home, target, sections) {
                                problems.push(issue);
                            }
                        }
                    }
                    other => problems.push(format!("target {} is not a string", raw_value(other))),
                }
            }
        }
        _ => problems.push("targets must be a non-empty list".to_string()),
    }

    match data.get("kind").and_then(Value::as_str) {
        Some(kind) if KINDS.contains(&kind) => {}
        _ => problems.push(format!("kind must be one of {}", KINDS.join(", "))),
    }

    let parsed_day = match data.get("date") {
        Some(value) => match date_from_value(value) {
            Some(day) => Some(day),
            None => {
                problems.push(format!("date is not a YYYY-MM-DD date: {}", raw_value(value)));
                None
            }
        },
        None => {
            problems.push("date is not a YYYY-MM-DD date: missing".to_string());
            None
        }
    };

    match filename_day(file_name) {
        Some(day) => {
            if let Some(parsed_day) = parsed_day {
                let expected = date_compact(parsed_day);
                if day != expected.as_str() {
                    problems.push(format!(
                        "file name day {day} does not match date {}",
                        date_iso(parsed_day)
                    ));
                }
            }
        }
        None => problems.push("file name is not YYYYMMDDTHHMMSSZ-slug.md".to_string()),
    }

    for key in ["task", "session", "commit", "parked_until"] {
        if let Some(value) = data.get(key) {
            if let Some(issue) = scalar_problem(key, value, false) {
                problems.push(issue);
            }
        }
    }
    if let Some(value) = data.get("resolution") {
        if let Some(issue) = scalar_problem("resolution", value, true) {
            problems.push(issue);
        }
    }
    if let Some(value) = data.get("resolved") {
        if date_from_value(value).is_none() {
            problems.push(format!(
                "resolved is not a YYYY-MM-DD date: {}",
                raw_value(value)
            ));
        }
    }

    if let Some(status) = status {
        if status_ok {
            if CLOSED.contains(&status) {
                let resolution_ok = data
                    .get("resolution")
                    .and_then(Value::as_str)
                    .map_or(false, |value| !value.trim().is_empty());
                if !resolution_ok {
                    problems.push(format!("status {status} needs resolution"));
                }
                if !data.contains_key("resolved") {
                    problems.push(format!("status {status} needs resolved"));
                }
            } else if status == "open" || status == "parked" {
                if data.contains_key("resolution") {
                    problems.push(format!("status {status} carries resolution"));
                }
                if data.contains_key("resolved") {
                    problems.push(format!("status {status} carries resolved"));
                }
            }
            if status == "parked" {
                let parked_ok = data
                    .get("parked_until")
                    .and_then(Value::as_str)
                    .map_or(false, |value| !value.trim().is_empty());
                if !parked_ok {
                    problems.push("status parked needs parked_until".to_string());
                }
            } else if data.contains_key("parked_until") {
                problems.push(format!("status {status} carries parked_until"));
            }
        }
    }

    if body.trim().is_empty() {
        problems.push("body is empty".to_string());
    }

    problems
}

fn scalar_problem(key: &str, value: &Value, multiline: bool) -> Option<String> {
    let Some(text) = value.as_str() else {
        return Some(format!("{key} must be a non-empty string"));
    };
    if text.trim().is_empty() {
        return Some(format!("{key} must be a non-empty string"));
    }
    if text
        .chars()
        .any(|character| character.is_control() && !(multiline && character == '\n'))
    {
        return Some(format!("{key} holds a control character"));
    }
    None
}

fn target_problem(
    project: &Path,
    home: &Path,
    target: &str,
    sections: &BTreeSet<String>,
) -> Option<String> {
    let Some((prefix, name)) = target.split_once(':') else {
        return Some(format!("{target:?} is not <type>:<name>"));
    };
    if name.is_empty() {
        return Some(format!("{target:?} is not <type>:<name>"));
    }
    if !TARGET_TYPES.contains(&prefix) {
        return Some(format!("unknown target type {prefix:?} in {target:?}"));
    }
    match prefix {
        "contract" => {
            if !slug_name_valid(name) {
                return Some(format!(
                    "contract target {target:?} needs a lowercase heading slug"
                ));
            }
            if !sections.contains(name) {
                return Some(format!(
                    "contract section {name:?} from target {target:?} is not a heading in {}",
                    home.join("contract.md").display()
                ));
            }
            None
        }
        "tool" => {
            if !tool_name_valid(name) {
                return Some(format!(
                    "tool target {target:?} needs a lowercase file name under src/"
                ));
            }
            let path = project.join("src").join(format!("{name}.rs"));
            if !path.is_file() {
                return Some(format!(
                    "target {target:?} does not resolve: {} is missing",
                    path.display()
                ));
            }
            None
        }
        "skill" => {
            if !slug_name_valid(name) {
                return Some(format!("target {target:?} needs a lowercase name"));
            }
            let path = home.join("skills").join(name).join("SKILL.md");
            if !path.is_file() {
                return Some(format!(
                    "target {target:?} does not resolve: {} is missing",
                    path.display()
                ));
            }
            None
        }
        "agent" => {
            if !slug_name_valid(name) {
                return Some(format!("target {target:?} needs a lowercase name"));
            }
            let path = home.join("agents").join(format!("{name}.md"));
            if !path.is_file() {
                return Some(format!(
                    "target {target:?} does not resolve: {} is missing",
                    path.display()
                ));
            }
            None
        }
        _ => {
            if !slug_name_valid(name) {
                return Some(format!("target {target:?} needs a lowercase name"));
            }
            let path = home.join("playbooks").join(format!("{name}.md"));
            if !path.is_file() {
                return Some(format!(
                    "target {target:?} does not resolve: {} is missing",
                    path.display()
                ));
            }
            None
        }
    }
}

fn slug_name_valid(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_lowercase() || first.is_ascii_digit()) {
        return false;
    }
    chars.all(|character| {
        character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-'
    })
}

fn tool_name_valid(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_lowercase() || first.is_ascii_digit()) {
        return false;
    }
    chars.all(|character| {
        character.is_ascii_lowercase() || character.is_ascii_digit() || character == '_'
    })
}

fn contract_sections(home: &Path) -> std::result::Result<BTreeSet<String>, String> {
    let path = home.join("contract.md");
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeSet::new()),
        Err(error) => return Err(format!("cannot read {}: {error}", path.display())),
    };
    let mut sections = BTreeSet::new();
    for line in text.lines() {
        let Some(heading) = heading_text(line) else {
            continue;
        };
        let lowered = heading.to_lowercase();
        let filtered = lowered
            .chars()
            .filter(|character| {
                character.is_ascii_lowercase()
                    || character.is_ascii_digit()
                    || *character == ' '
                    || *character == '-'
            })
            .collect::<String>();
        let slug = filtered
            .trim()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join("-");
        sections.insert(slug);
    }
    Ok(sections)
}

fn heading_text(line: &str) -> Option<&str> {
    let hashes = line.bytes().take_while(|byte| *byte == b'#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let rest = &line[hashes..];
    let first = rest.chars().next()?;
    if !first.is_whitespace() {
        return None;
    }
    let heading = rest.trim();
    if heading.is_empty() {
        None
    } else {
        Some(heading)
    }
}

fn slug(title: &str) -> String {
    let mut value = String::new();
    let mut separator = false;
    for character in title.to_lowercase().chars() {
        if character.is_ascii_lowercase() || character.is_ascii_digit() {
            if separator && !value.is_empty() {
                value.push('-');
            }
            separator = false;
            value.push(character);
        } else {
            separator = true;
        }
    }
    let truncated = value.chars().take(60).collect::<String>();
    let trimmed = truncated.trim_end_matches('-');
    if trimmed.is_empty() {
        "observation".to_string()
    } else {
        trimmed.to_string()
    }
}

fn toml_string(value: &str) -> std::result::Result<String, String> {
    serde_json::to_string(value)
        .map_err(|error| format!("cannot encode observation text as TOML: {error}"))
}

fn toml_value(value: &Value) -> std::result::Result<String, String> {
    match value {
        Value::String(text) => toml_string(text),
        Value::Datetime(datetime) => Ok(datetime.to_string()),
        other => Ok(other.to_string()),
    }
}

fn header_text(data: &Table) -> std::result::Result<String, String> {
    let title = data
        .get("title")
        .and_then(Value::as_str)
        .ok_or_else(|| "title must be a non-empty string".to_string())?;
    let date = data
        .get("date")
        .ok_or_else(|| "date is missing".to_string())?;
    let targets = data
        .get("targets")
        .and_then(Value::as_array)
        .ok_or_else(|| "targets must be a non-empty list".to_string())?;
    let mut quoted_targets = Vec::with_capacity(targets.len());
    for target in targets {
        let target = target
            .as_str()
            .ok_or_else(|| "targets must be strings".to_string())?;
        quoted_targets.push(toml_string(target)?);
    }
    let kind = data
        .get("kind")
        .and_then(Value::as_str)
        .ok_or_else(|| "kind is missing".to_string())?;
    let status = data
        .get("status")
        .and_then(Value::as_str)
        .ok_or_else(|| "status is missing".to_string())?;
    let mut lines = vec![
        "+++".to_string(),
        "version = 1".to_string(),
        format!("title = {}", toml_string(title)?),
        format!("date = {}", toml_value(date)?),
        format!("targets = [{}]", quoted_targets.join(", ")),
        format!("kind = {}", toml_string(kind)?),
        format!("status = {}", toml_string(status)?),
    ];
    for key in ["task", "session", "commit", "resolution", "resolved", "parked_until"] {
        if let Some(value) = data.get(key) {
            lines.push(format!("{key} = {}", toml_value(value)?));
        }
    }
    lines.push("+++".to_string());
    Ok(lines.join("\n"))
}

fn raw_value(value: &Value) -> String {
    match value {
        Value::String(text) => format!("{text:?}"),
        other => other.to_string(),
    }
}

fn date_from_value(value: &Value) -> Option<Date> {
    match value {
        Value::String(text) => date_from_text(text),
        Value::Datetime(datetime) => {
            if datetime.time.is_some() || datetime.offset.is_some() {
                return None;
            }
            let date = datetime.date?;
            let year = i32::from(date.year);
            if !(1..=9999).contains(&year) {
                return None;
            }
            let month = Month::try_from(date.month).ok()?;
            Date::from_calendar_date(year, month, date.day).ok()
        }
        _ => None,
    }
}

fn date_from_text(text: &str) -> Option<Date> {
    let bytes = text.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    if !bytes[..4].iter().all(|byte| byte.is_ascii_digit())
        || !bytes[5..7].iter().all(|byte| byte.is_ascii_digit())
        || !bytes[8..10].iter().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    let year = text[0..4].parse::<i32>().ok()?;
    if !(1..=9999).contains(&year) {
        return None;
    }
    let month = Month::try_from(text[5..7].parse::<u8>().ok()?).ok()?;
    let day = text[8..10].parse::<u8>().ok()?;
    Date::from_calendar_date(year, month, day).ok()
}

fn local_date_value(date: Date) -> std::result::Result<Value, String> {
    let year = u16::try_from(date.year())
        .ok()
        .filter(|value| (1..=9999).contains(value))
        .ok_or_else(|| format!("date {} is outside the TOML range", date_iso(date)))?;
    Ok(Value::Datetime(toml::value::Datetime {
        date: Some(toml::value::Date {
            year,
            month: u8::from(date.month()),
            day: date.day(),
        }),
        time: None,
        offset: None,
    }))
}

fn date_iso(date: Date) -> String {
    format!(
        "{:04}-{:02}-{:02}",
        date.year(),
        u8::from(date.month()),
        date.day()
    )
}

fn date_compact(date: Date) -> String {
    format!(
        "{:04}{:02}{:02}",
        date.year(),
        u8::from(date.month()),
        date.day()
    )
}

fn filename_day(name: &str) -> Option<&str> {
    let bytes = name.as_bytes();
    if bytes.len() < 21 {
        return None;
    }
    if !bytes[..8].iter().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    if bytes[8] != b'T' || !bytes[9..15].iter().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    if bytes[15] != b'Z' || bytes[16] != b'-' || &bytes[bytes.len() - 3..] != b".md" {
        return None;
    }
    let slug = &bytes[17..bytes.len() - 3];
    let Some(first) = slug.first() else {
        return None;
    };
    if !(first.is_ascii_lowercase() || first.is_ascii_digit()) {
        return None;
    }
    if !slug[1..].iter().all(|byte| {
        byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'-'
    }) {
        return None;
    }
    std::str::from_utf8(&bytes[..8]).ok()
}

fn observation_matches_key(project: &Path, path: &Path, key: &str) -> bool {
    let name = path
        .file_name()
        .map(|part| part.to_string_lossy().into_owned())
        .unwrap_or_default();
    if name.starts_with(key) || relative_path(project, path).starts_with(key) {
        return true;
    }
    let Some((_, slug_part)) = name.split_once('-') else {
        return false;
    };
    let slug = slug_part.strip_suffix(".md").unwrap_or(slug_part);
    slug == key || slug_part == key
}

struct GitOutput {
    status: std::process::ExitStatus,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

fn run_git(project: &Path, args: &[&str]) -> std::result::Result<GitOutput, String> {
    let mut child = Command::new("git")
        .arg("-C")
        .arg(project)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("cannot run git: {error}"))?;
    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();
    let stdout_reader = std::thread::spawn(move || {
        let mut buffer = Vec::new();
        if let Some(mut pipe) = stdout_pipe {
            pipe.read_to_end(&mut buffer)
                .map_err(|error| format!("cannot read git output: {error}"))?;
        }
        Ok::<Vec<u8>, String>(buffer)
    });
    let stderr_reader = std::thread::spawn(move || {
        let mut buffer = Vec::new();
        if let Some(mut pipe) = stderr_pipe {
            pipe.read_to_end(&mut buffer)
                .map_err(|error| format!("cannot read git output: {error}"))?;
        }
        Ok::<Vec<u8>, String>(buffer)
    });
    let deadline = Instant::now() + GIT_TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = stdout_reader.join();
                    let _ = stderr_reader.join();
                    return Err(format!(
                        "git {} timed out after {} s",
                        args.join(" "),
                        GIT_TIMEOUT.as_secs()
                    ));
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = stdout_reader.join();
                let _ = stderr_reader.join();
                return Err(format!("cannot run git: {error}"));
            }
        }
    };
    let stdout = stdout_reader
        .join()
        .map_err(|_| "git stdout reader panicked".to_string())??;
    let stderr = stderr_reader
        .join()
        .map_err(|_| "git stderr reader panicked".to_string())??;
    Ok(GitOutput {
        status,
        stdout,
        stderr,
    })
}

fn git_paths(project: &Path, args: &[&str]) -> std::result::Result<Vec<String>, String> {
    let output = run_git(project, args)?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let message = if stderr.is_empty() {
            "git failed".to_string()
        } else {
            stderr
        };
        return Err(format!("cannot list files: {message}"));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    Ok(stdout
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_string)
        .collect())
}

fn tracked_local(project: &Path) -> std::result::Result<Vec<String>, String> {
    let inside = run_git(project, &["rev-parse", "--is-inside-work-tree"])?;
    if !inside.status.success() || String::from_utf8_lossy(&inside.stdout).trim() != "true" {
        return Ok(Vec::new());
    }
    let mut paths = BTreeSet::new();
    for path in git_paths(project, &["ls-files", "-z"])? {
        paths.insert(path);
    }
    let head = run_git(project, &["rev-parse", "--verify", "--quiet", "HEAD"])?;
    if head.status.success() {
        for path in git_paths(project, &["ls-tree", "-r", "-z", "--name-only", "HEAD"])? {
            paths.insert(path);
        }
    }
    let folded = LOCAL_STORE.to_lowercase();
    let prefix = format!("{folded}/");
    Ok(paths
        .into_iter()
        .filter(|path| {
            let lower = path.to_lowercase();
            lower == folded || lower.starts_with(&prefix)
        })
        .collect())
}

use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};

use ring::digest::{digest, SHA256};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;

use crate::error::{RigError, Result};

pub const LINEAR_PHASES: [&str; 6] = [
    "plan",
    "plan-review",
    "build",
    "review",
    "verify",
    "commit",
];

const fn phase_table() -> [&'static str; 7] {
    let mut phases = [""; 7];
    let mut index = 0;
    while index < LINEAR_PHASES.len() {
        phases[index] = LINEAR_PHASES[index];
        index += 1;
    }
    phases[6] = "stop";
    phases
}

pub const PHASES: [&str; 7] = phase_table();
/// Phases that exist only in stored legacy nine-phase records; new marks reject them.
pub const LEGACY_PHASES: [&str; 4] = ["proceed", "invariants", "dispatch", "handoff"];
/// The legacy nine-phase chain; stored skip lists must follow its order.
pub const LEGACY_CHAIN: [&str; 9] = [
    "plan",
    "plan-review",
    "proceed",
    "invariants",
    "dispatch",
    "review",
    "verify",
    "handoff",
    "commit",
];
/// Phases a stored legacy skip list may name, in message order.
pub const LEGACY_SKIPPABLE: [&str; 4] = ["plan-review", "review", "invariants", "dispatch"];
/// Every phase a stored schema-1 record may name: current, legacy, and stop.
pub const LEDGER_PHASES: [&str; 11] = [
    "plan",
    "plan-review",
    "build",
    "review",
    "verify",
    "commit",
    "proceed",
    "invariants",
    "dispatch",
    "handoff",
    "stop",
];
pub const STATUSES: [&str; 2] = ["ok", "fail"];
pub const SKIPPABLE_PHASES: [&str; 2] = ["plan-review", "review"];
pub const STATUS_PHASES: [&str; 3] = ["plan-review", "review", "verify"];
const SCOPED_STATUS_PHASES: [&str; 4] = ["plan-review", "build", "review", "verify"];
pub const MAX_CORRECTIONS: usize = 2;
const AC_BEGIN: &str = "<!-- AC:BEGIN -->";
const AC_END: &str = "<!-- AC:END -->";
const AC_SEPARATOR: &str = "<!-- ACCEPTANCE CRITERIA -->\n";
const BUDGET_KEYS: [&str; 6] = ["mode", "children", "reviews", "corrections", "turns", "minutes"];
pub const OWNING_RETURNS: [(&str, &[&str]); 3] = [
    ("plan-review", &["plan"]),
    ("review", &["build"]),
    ("verify", &["plan", "build"]),
];
const PHASE_TITLES: [&str; 6] = [
    "Write the plan",
    "Review the plan",
    "Build units with tests first",
    "Review",
    "Verify and stop",
    "Hand off and commit once",
];

const ISOLATIONS: [&str; 3] = ["shared", "worktree", "workspace"];
const EXPECTED_KEYS: [&str; 5] = ["files", "waits", "check", "isolation", "turns"];
const LEDGER_KEYS: [&str; 12] = [
    "schema", "event", "ts", "phase", "task", "unit", "status", "note", "skipped", "scope",
    "resume", "terminal",
];
const NOTE_LIMIT: usize = 4096;
const VERIFY_BRANCHES: [&str; 2] = [
    "step 1 plan defect",
    "step 3 build defect",
];
const PLAN_BEGIN: &str = "<!-- SECTION:PLAN:BEGIN -->";
const PLAN_END: &str = "<!-- SECTION:PLAN:END -->";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct MarkRecord {
    pub schema: u32,
    pub event: String,
    pub ts: String,
    pub phase: String,
    pub task: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resume: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skipped: Option<Vec<String>>,
}

#[derive(Clone, Debug, Default)]
pub struct MarkRequest {
    pub task: String,
    pub phase: String,
    pub status: Option<String>,
    pub note: Option<String>,
    pub skip: Option<String>,
    pub lock_scope: bool,
    pub resume: bool,
    pub terminal: bool,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct NextPayload {
    pub task: String,
    pub state: String,
    pub step: u32,
    pub phase: String,
    pub title: String,
    pub mark: Option<String>,
    pub failed: bool,
    pub branches: Vec<String>,
    pub reason: String,
    pub note: String,
    pub problems: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scoped: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corrections: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resume: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub terminal: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LedgerCheck {
    pub records: usize,
    pub problems: Vec<String>,
}

/// `RIG_LEDGER` overrides `<cwd>/.rig/ledger.jsonl`.
pub fn ledger_path(cwd: &Path) -> PathBuf {
    match std::env::var("RIG_LEDGER").ok().filter(|v| !v.trim().is_empty()) {
        Some(raw) => {
            let path = PathBuf::from(raw);
            if path.is_absolute() {
                path
            } else {
                cwd.join(path)
            }
        }
        None => cwd.join(".rig").join("ledger.jsonl"),
    }
}

fn workflow_error(message: impl Into<String>) -> RigError {
    RigError::Workflow(message.into())
}

fn is_phase(phase: &str) -> bool {
    PHASES.contains(&phase)
}

fn is_ledger_phase(phase: &str) -> bool {
    LEDGER_PHASES.contains(&phase)
}

fn is_status(status: &str) -> bool {
    STATUSES.contains(&status)
}

fn is_status_phase(phase: &str) -> bool {
    STATUS_PHASES.contains(&phase)
}

fn is_scoped_status_phase(phase: &str) -> bool {
    SCOPED_STATUS_PHASES.contains(&phase)
}

fn is_scope_hex(raw: &str) -> bool {
    raw.len() == 64
        && raw
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

fn next_phase(phase: &str) -> Option<&'static str> {
    LINEAR_PHASES
        .windows(2)
        .find(|pair| pair[0] == phase)
        .map(|pair| pair[1])
}

/// Map a stored legacy tail phase to the current phase work resumes at.
fn legacy_next(phase: &str) -> Option<&'static str> {
    if !LEGACY_PHASES.contains(&phase) {
        return None;
    }
    match phase {
        "handoff" => Some("commit"),
        _ => Some("build"),
    }
}

fn owning_returns(phase: &str) -> Option<&'static [&'static str]> {
    OWNING_RETURNS
        .iter()
        .find(|(name, _)| *name == phase)
        .map(|(_, returns)| *returns)
}

fn workflow_node(phase: &str) -> Option<(u32, &'static str)> {
    let index = LINEAR_PHASES
        .iter()
        .position(|candidate| *candidate == phase)?;
    Some(((index + 1) as u32, PHASE_TITLES[index]))
}

fn is_task_id(raw: &str) -> bool {
    match raw.strip_prefix("TASK-") {
        Some(digits) => !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()),
        None => false,
    }
}

fn is_unit_id(raw: &str) -> bool {
    let mut bytes = raw.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    first.is_ascii_uppercase()
        && bytes.all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

fn parse_timestamp(raw: &str) -> Option<OffsetDateTime> {
    let text = raw.trim();
    if text.is_empty() || !(text.contains('T') || text.contains(' ')) {
        return None;
    }
    if let Ok(parsed) = OffsetDateTime::parse(text, &Rfc3339) {
        return Some(parsed);
    }
    let normalized = if text.contains(' ') {
        text.replacen(' ', "T", 1)
    } else {
        text.to_string()
    };
    if let Ok(parsed) = OffsetDateTime::parse(&normalized, &Rfc3339) {
        return Some(parsed);
    }
    if normalized.is_ascii() && normalized.len() > 10 {
        let suffix = &normalized[10..];
        if !suffix.contains('+')
            && !suffix.contains('-')
            && !suffix.ends_with('Z')
            && !suffix.ends_with('z')
        {
            if let Ok(parsed) = OffsetDateTime::parse(&format!("{normalized}Z"), &Rfc3339) {
                return Some(parsed);
            }
        }
    }
    None
}

pub fn now_utc_rfc3339() -> String {
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .expect("current UTC time formats as RFC 3339")
}
/// Sort task marks by parsed timestamp, earliest first; stable for equal timestamps.
/// An unparseable timestamp sorts first.
pub fn sort_task_marks(marks: &mut Vec<MarkRecord>) {
    marks.sort_by(|a, b| parse_timestamp(&a.ts).cmp(&parse_timestamp(&b.ts)));
}

fn display_value(value: &Value) -> String {
    match value {
        Value::String(text) => format!("'{text}'"),
        other => other.to_string(),
    }
}

fn skipped_problems(value: &Value) -> Vec<String> {
    let non_empty_list = format!(
        "skipped must be a non-empty list of phases drawn from {}",
        LEGACY_SKIPPABLE.join(", ")
    );
    let Some(items) = value.as_array() else {
        return vec![non_empty_list];
    };
    if items.is_empty() {
        return vec![non_empty_list];
    }
    let mut phases = Vec::new();
    for item in items {
        match item.as_str() {
            Some(phase) => phases.push(phase.to_string()),
            None => return vec!["skipped must contain only phase strings".to_string()],
        }
    }
    match skip_shape_problem(&phases, &LEGACY_SKIPPABLE, &LEGACY_CHAIN) {
        Some(problem) => vec![problem],
        None => Vec::new(),
    }
}

fn skip_shape_problem(phases: &[String], skippable: &[&str], chain: &[&str]) -> Option<String> {
    for phase in phases {
        if !skippable.contains(&phase.as_str()) {
            return Some(format!(
                "skipped phase '{phase}' is not skippable; skip only {}",
                skippable.join(", ")
            ));
        }
    }
    let unique: HashSet<&str> = phases.iter().map(String::as_str).collect();
    if unique.len() != phases.len() {
        return Some("skipped must list distinct phases; do not list a phase twice".to_string());
    }
    let ordered: Vec<&str> = chain
        .iter()
        .copied()
        .filter(|phase| phases.iter().any(|item| item == phase))
        .collect();
    let provided: Vec<&str> = phases.iter().map(String::as_str).collect();
    if provided != ordered {
        return Some(format!(
            "skipped must list phases in chain order: {}",
            ordered.join(",")
        ));
    }
    None
}

fn validate_record(record: &Value) -> Vec<String> {
    let Some(obj) = record.as_object() else {
        return vec!["expected one JSON object per line".to_string()];
    };
    let mut problems = Vec::new();
    let schema = match obj.get("schema") {
        Some(Value::Number(number)) if number.as_i64() == Some(1) || number.as_u64() == Some(1) => Some(1),
        Some(Value::Number(number)) if number.as_i64() == Some(2) || number.as_u64() == Some(2) => Some(2),
        Some(other) => {
            problems.push(format!("schema must be 1 or 2 (unknown schema {})", other));
            None
        }
        None => {
            problems.push("schema must be 1 or 2".to_string());
            None
        }
    };
    match obj.get("event") {
        Some(Value::String(event)) if event == "mark" => {}
        _ => problems.push("event must be \"mark\"".to_string()),
    }
    for key in ["ts", "phase", "task"] {
        if !obj.contains_key(key) {
            problems.push(format!("missing required field {key}"));
        }
    }
    if let Some(value) = obj.get("phase") {
        let valid = matches!(value, Value::String(phase) if is_ledger_phase(phase));
        if !valid {
            problems.push(format!(
                "phase {} is not one of {}; use a listed phase",
                display_value(value),
                LEDGER_PHASES.join(", ")
            ));
        }
    }
    if let Some(value) = obj.get("ts") {
        let valid = matches!(value, Value::String(ts) if parse_timestamp(ts).is_some());
        if !valid {
            problems.push(format!(
                "ts {} is not an ISO timestamp; write a UTC ISO-8601 value",
                display_value(value)
            ));
        }
    }
    if let Some(value) = obj.get("task") {
        match value {
            Value::String(task) if is_task_id(task.trim()) => {}
            Value::String(task) if task.trim().is_empty() => {
                problems.push("task must be a non-empty task id of the form TASK-N".to_string());
            }
            _ => problems.push(format!(
                "task {} is not a task id of the form TASK-N; write digits after TASK-",
                display_value(value)
            )),
        }
    }
    if let Some(value) = obj.get("unit") {
        let valid = matches!(value, Value::String(unit) if !unit.trim().is_empty());
        if !valid {
            problems.push("unit must be a non-empty string".to_string());
        }
    }
    if let Some(value) = obj.get("status") {
        let valid = matches!(value, Value::String(status) if is_status(status));
        if !valid {
            problems.push(format!(
                "status {} must be ok or fail",
                display_value(value)
            ));
        }
    }
    if let Some(value) = obj.get("note") {
        match value {
            Value::String(note) => {
                let len = note.chars().count();
                if len > NOTE_LIMIT {
                    problems.push(format!(
                        "note is {len} characters; keep it at {NOTE_LIMIT} or fewer"
                    ));
                }
            }
            _ => problems.push("note must be a string".to_string()),
        }
    }
    if let Some(value) = obj.get("skipped") {
        problems.extend(skipped_problems(value));
    }
    if schema == Some(2) {
        match obj.get("scope") {
            Some(Value::String(scope)) if is_scope_hex(scope) => {}
            _ => problems.push("schema 2 requires scope as 64 lowercase hex characters".to_string()),
        }
        for key in ["resume", "terminal"] {
            if let Some(value) = obj.get(key) {
                if value != &Value::Bool(true) {
                    problems.push(format!("{key} must be true when present"));
                }
            }
        }
    } else {
        for key in ["scope", "resume", "terminal"] {
            if obj.contains_key(key) {
                problems.push(format!("{key} requires schema 2"));
            }
        }
    }
    let mut extra: Vec<&str> = obj
        .keys()
        .map(String::as_str)
        .filter(|key| !LEDGER_KEYS.contains(key))
        .collect();
    if !extra.is_empty() {
        extra.sort();
        problems.push(format!(
            "unknown field {}; use only {}",
            extra.join(", "),
            LEDGER_KEYS.join(", ")
        ));
    }
    problems
}

fn record_from_value(value: &Value) -> Option<MarkRecord> {
    let obj = value.as_object()?;
    let string_field = |key: &str| obj.get(key).and_then(Value::as_str).map(str::to_string);
    let skipped = match obj.get("skipped") {
        Some(Value::Array(items)) => Some(
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect(),
        ),
        _ => None,
    };
    Some(MarkRecord {
        schema: match obj.get("schema")?.as_u64()? {
            1 => 1,
            2 => 2,
            _ => return None,
        },
        event: "mark".to_string(),
        ts: string_field("ts")?,
        phase: string_field("phase")?,
        task: string_field("task")?.trim().to_string(),
        scope: string_field("scope"),
        status: string_field("status"),
        note: string_field("note"),
        resume: obj.get("resume").and_then(Value::as_bool),
        terminal: obj.get("terminal").and_then(Value::as_bool),
        skipped,
    })
}

fn parse_ledger_text(text: &str) -> (Vec<MarkRecord>, Vec<String>) {
    let mut records = Vec::new();
    let mut problems = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let number = index + 1;
        if line.trim().is_empty() {
            problems.push(format!(
                "line {number}: empty line; write one JSON object per line"
            ));
            continue;
        }
        let value: Value = match serde_json::from_str(line) {
            Ok(value) => value,
            Err(error) => {
                problems.push(format!(
                    "line {number}: invalid JSON ({error}); write one JSON object per line"
                ));
                continue;
            }
        };
        let issues = validate_record(&value);
        if issues.is_empty() {
            if let Some(record) = record_from_value(&value) {
                records.push(record);
            }
        } else {
            for issue in issues {
                problems.push(format!("line {number}: {issue}"));
            }
        }
    }
    (records, problems)
}

fn read_ledger_text(path: &Path) -> Result<Option<String>> {
    let metadata = match fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(workflow_error(format!(
                "cannot read ledger {}: {error}; check permissions or set RIG_LEDGER",
                path.display()
            )))
        }
    };
    if !metadata.is_file() {
        return Err(workflow_error(format!(
            "ledger path is not a regular file: {}; fix RIG_LEDGER or remove the path",
            path.display()
        )));
    }
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(workflow_error(format!(
                "cannot read ledger {}: {error}; check permissions or set RIG_LEDGER",
                path.display()
            )))
        }
    };
    match String::from_utf8(bytes) {
        Ok(text) => Ok(Some(text)),
        Err(_) => Err(workflow_error(format!(
            "ledger is not UTF-8: {}; rewrite the ledger as UTF-8",
            path.display()
        ))),
    }
}

pub fn read_ledger(path: &Path) -> Result<Vec<MarkRecord>> {
    let Some(text) = read_ledger_text(path)? else {
        return Ok(Vec::new());
    };
    let (records, problems) = parse_ledger_text(&text);
    if let Some(first) = problems.into_iter().next() {
        return Err(workflow_error(format!(
            "{first}; run `rig ledger check` to list all ledger problems"
        )));
    }
    Ok(records)
}

pub fn check_ledger(path: &Path) -> Result<LedgerCheck> {
    let Some(text) = read_ledger_text(path)? else {
        return Ok(LedgerCheck {
            records: 0,
            problems: Vec::new(),
        });
    };
    let (records, problems) = parse_ledger_text(&text);
    Ok(LedgerCheck {
        records: records.len(),
        problems,
    })
}

fn split_trailing_stops(marks: &[MarkRecord]) -> (&[MarkRecord], bool) {
    let mut end = marks.len();
    while end > 0 && marks[end - 1].phase == "stop" {
        end -= 1;
    }
    (&marks[..end], end != marks.len())
}

fn is_fail(mark: &MarkRecord) -> bool {
    mark.status.as_deref() == Some("fail")
}

fn unresolved_fail_returns(marks: &[MarkRecord]) -> Vec<String> {
    let mut unresolved = [false; STATUS_PHASES.len()];
    for mark in marks {
        let Some(index) = STATUS_PHASES
            .iter()
            .position(|phase| *phase == mark.phase.as_str())
        else {
            continue;
        };
        unresolved[index] = is_fail(mark);
    }
    STATUS_PHASES
        .iter()
        .enumerate()
        .filter(|(index, _)| unresolved[*index])
        .map(|(_, phase)| (*phase).to_string())
        .collect()
}

pub fn scope_locked(marks: &[MarkRecord]) -> bool {
    marks
        .iter()
        .any(|mark| mark.schema == 2 && mark.scope.is_some())
}

fn latest_scope(marks: &[MarkRecord]) -> Result<String> {
    marks
        .iter()
        .rev()
        .find(|mark| mark.schema == 2 && mark.scope.is_some())
        .and_then(|mark| mark.scope.clone())
        .ok_or_else(|| workflow_error("scope-locked task has no scope hash; run `rig ledger check`"))
}

fn correction_count(marks: &[MarkRecord]) -> usize {
    marks
        .iter()
        .filter(|mark| SCOPED_STATUS_PHASES.contains(&mark.phase.as_str()) && is_fail(mark))
        .count()
}

fn correction_cap_reason(marks: &[MarkRecord]) -> String {
    format!(
        "global correction budget exhausted ({}/{}); start a new owner-requested task",
        correction_count(marks),
        MAX_CORRECTIONS
    )
}

fn scoped_return(phase: &str) -> Option<&'static str> {
    match phase {
        "build" | "review" | "verify" => Some("build"),
        _ => None,
    }
}

fn scoped_pending_phase(marks: &[MarkRecord]) -> Option<String> {
    let (base, _) = split_trailing_stops(marks);
    let Some(last) = base.last() else {
        return Some("plan".to_string());
    };
    if last.phase == "commit" {
        return None;
    }
    if is_fail(last) {
        return scoped_return(&last.phase).map(str::to_string);
    }
    next_phase(&last.phase)
        .or_else(|| legacy_next(&last.phase))
        .map(str::to_string)
}

fn scoped_allowed_next_text(marks: &[MarkRecord]) -> String {
    let (base, has_stop) = split_trailing_stops(marks);
    if base.last().map(|mark| mark.phase.as_str()) == Some("commit") {
        return "the task is done at commit; commit is terminal".to_string();
    }
    if has_stop {
        if marks.last().and_then(|mark| mark.terminal) == Some(true) {
            return "terminal stop; start a new owner-requested task".to_string();
        }
        if correction_count(marks) >= MAX_CORRECTIONS {
            return format!("no further marks; {}", correction_cap_reason(marks));
        }
        let pending = scoped_pending_phase(marks).unwrap_or_else(|| "unknown".to_string());
        return format!(
            "stopped; allowed next: mark {pending} --resume --note 'Owner resume: <reason>'"
        );
    }
    if correction_count(marks) >= MAX_CORRECTIONS {
        return format!("allowed next: stop; {}", correction_cap_reason(marks));
    }
    let pending = scoped_pending_phase(marks).unwrap_or_else(|| "unknown".to_string());
    format!("allowed next: {pending}, stop, or stop --terminal at an owner decision")
}

fn scoped_mark_rejection(task_id: &str, reason: impl Into<String>, marks: &[MarkRecord]) -> String {
    format!(
        "{}; {}; run `rig next --task {task_id}` to see the next node",
        reason.into(),
        scoped_allowed_next_text(marks)
    )
}

fn validate_scoped_mark(
    marks: &[MarkRecord],
    request: &MarkRequest,
) -> std::result::Result<(), String> {
    let task = request.task.trim();
    let (base, has_stop) = split_trailing_stops(marks);
    if base.last().map(|mark| mark.phase.as_str()) == Some("commit") {
        return Err(scoped_mark_rejection(
            task,
            "the task is done at commit; commit is terminal",
            marks,
        ));
    }
    if request.phase == "stop" {
        if has_stop {
            return Err(scoped_mark_rejection(
                task,
                "stop is not legal as a second consecutive stop",
                marks,
            ));
        }
        if request.skip.is_some() || request.resume {
            return Err(scoped_mark_rejection(
                task,
                "stop accepts neither --skip nor --resume",
                marks,
            ));
        }
        return Ok(());
    }
    if request.skip.is_some() {
        return Err(scoped_mark_rejection(
            task,
            "--skip is disabled after scope lock",
            marks,
        ));
    }
    if has_stop {
        if request.terminal {
            return Err(scoped_mark_rejection(
                task,
                "--terminal is accepted only on stop",
                marks,
            ));
        }
        if !request.resume {
            return Err(scoped_mark_rejection(
                task,
                "scope-locked stop requires explicit --resume; automatic read-through is disabled",
                marks,
            ));
        }
        if marks.last().and_then(|mark| mark.terminal) == Some(true) {
            return Err(scoped_mark_rejection(
                task,
                "terminal stop cannot resume; start a new owner-requested task",
                marks,
            ));
        }
        if correction_count(marks) >= MAX_CORRECTIONS {
            return Err(scoped_mark_rejection(task, correction_cap_reason(marks), marks));
        }
        let note = request.note.as_deref().unwrap_or("").trim();
        if !note.starts_with("Owner resume:") || note == "Owner resume:" {
            return Err(scoped_mark_rejection(
                task,
                "--resume requires a note of the form 'Owner resume: <reason>'",
                marks,
            ));
        }
        let pending = scoped_pending_phase(marks);
        if pending.as_deref() != Some(request.phase.as_str()) {
            return Err(scoped_mark_rejection(
                task,
                format!(
                    "resume must mark the pending phase {:?}, not {:?}",
                    pending,
                    request.phase
                ),
                marks,
            ));
        }
        return Ok(());
    }
    if request.resume || request.terminal {
        return Err(scoped_mark_rejection(
            task,
            "--resume requires a generic stop; --terminal requires a stop mark",
            marks,
        ));
    }
    let Some(last) = base.last() else {
        return Err(scoped_mark_rejection(
            task,
            "a scope lock requires a prior plan mark",
            marks,
        ));
    };
    if correction_count(marks) >= MAX_CORRECTIONS {
        return Err(scoped_mark_rejection(task, correction_cap_reason(marks), marks));
    }
    if is_fail(last) {
        let target = scoped_return(&last.phase);
        if target == Some(request.phase.as_str()) {
            return Ok(());
        }
        return Err(scoped_mark_rejection(
            task,
            format!(
                "phase '{}' is not an owning-node return after failed {}; allowed next: {}",
                request.phase,
                last.phase,
                target.unwrap_or("none")
            ),
            marks,
        ));
    }
    let target = next_phase(&last.phase).or_else(|| legacy_next(&last.phase));
    if target == Some(request.phase.as_str()) {
        return Ok(());
    }
    Err(scoped_mark_rejection(
        task,
        format!(
            "phase '{}' is not allowed after '{}'; allowed next: {}",
            request.phase,
            last.phase,
            target.unwrap_or("none")
        ),
        marks,
    ))
}

fn advance_choices(phase: &str) -> Vec<(String, Vec<String>)> {
    if let Some(target) = legacy_next(phase) {
        return vec![(target.to_string(), Vec::new())];
    }
    let Some(first_target) = next_phase(phase) else {
        return Vec::new();
    };
    let Some(mut index) = LINEAR_PHASES
        .iter()
        .position(|candidate| *candidate == first_target)
    else {
        return Vec::new();
    };
    let mut choices = vec![(first_target.to_string(), Vec::new())];
    let mut skipped: Vec<String> = Vec::new();
    while index < LINEAR_PHASES.len() && SKIPPABLE_PHASES.contains(&LINEAR_PHASES[index]) {
        skipped.push(LINEAR_PHASES[index].to_string());
        index += 1;
        if index < LINEAR_PHASES.len() {
            choices.push((LINEAR_PHASES[index].to_string(), skipped.clone()));
        }
    }
    choices
}

fn phrase_list(items: &[&str]) -> String {
    match items.len() {
        0 => String::new(),
        1 => items[0].to_string(),
        len => format!("{}, or {}", items[..len - 1].join(", "), items[len - 1]),
    }
}

fn choices_phrase(choices: &[(String, Vec<String>)]) -> String {
    let parts: Vec<String> = choices
        .iter()
        .map(|(target, skipped)| {
            if skipped.is_empty() {
                target.clone()
            } else {
                format!(
                    "{target} with --skip {} and a non-empty --note",
                    skipped.join(",")
                )
            }
        })
        .collect();
    let refs: Vec<&str> = parts.iter().map(String::as_str).collect();
    phrase_list(&refs)
}

fn skip_ban_reason(marks: &[MarkRecord]) -> Option<String> {
    if marks.last().map(|mark| mark.phase.as_str()) == Some("stop") {
        return Some("--skip is rejected from a stopped state".to_string());
    }
    let (base, _has_stop) = split_trailing_stops(marks);
    if base.is_empty() {
        return Some("--skip is rejected on a first mark".to_string());
    }
    let unresolved = unresolved_fail_returns(marks);
    if !unresolved.is_empty() {
        return Some(format!(
            "--skip is rejected while the fail return on {} is unresolved",
            unresolved.join(", ")
        ));
    }
    let last = base.last().expect("base is non-empty");
    if owning_returns(&last.phase).is_some() && is_fail(last) {
        return Some(format!(
            "--skip is rejected on a fail return after failed {}",
            last.phase
        ));
    }
    None
}

fn first_mark_text(has_stop: bool) -> String {
    let bootstrap: Vec<&str> = LINEAR_PHASES
        .iter()
        .copied()
        .filter(|phase| *phase != "plan")
        .collect();
    let allowed = if has_stop {
        vec!["plan"]
    } else {
        vec!["plan", "stop"]
    };
    let mut summary = format!(
        "allowed next: {}, or any other phase in the chain ({}) with a non-empty --note",
        allowed.join(" or "),
        bootstrap.join(", ")
    );
    if has_stop {
        summary.push_str(" (--skip is rejected from a stopped state)");
    }
    summary
}

fn allowed_advance_text(phase: &str, marks: &[MarkRecord], has_stop: bool) -> String {
    let mut choices = advance_choices(phase);
    let ban = skip_ban_reason(marks);
    if ban.is_some() {
        choices.retain(|(_, skipped)| skipped.is_empty());
    }
    let mut summary = format!("allowed next: {}", choices_phrase(&choices));
    if let Some(reason) = ban {
        summary.push_str(&format!(" ({reason})"));
    }
    if !has_stop {
        summary.push_str(", or stop at a stop condition");
    }
    summary
}

fn allowed_next_text(marks: &[MarkRecord]) -> String {
    let (base, has_stop) = split_trailing_stops(marks);
    let Some(last) = base.last() else {
        return first_mark_text(has_stop);
    };
    let phase = last.phase.as_str();
    if phase == "commit" {
        return "the task is done at commit; take no further mark".to_string();
    }
    if owning_returns(phase).is_some() && is_fail(last) {
        let returns = owning_returns(phase).unwrap_or(&[]);
        let ban = skip_ban_reason(marks).unwrap_or_default();
        let mut summary = format!("allowed next: {} ({ban})", phrase_list(returns));
        if !has_stop {
            summary.push_str(", or stop at a stop condition");
        }
        return summary;
    }
    allowed_advance_text(phase, marks, has_stop)
}

fn mark_rejection(task_id: &str, reason: impl Into<String>, marks: &[MarkRecord]) -> String {
    format!(
        "{}; {}; run `rig next --task {task_id}` to see the next node",
        reason.into(),
        allowed_next_text(marks)
    )
}

fn parse_skip_list(
    task_id: &str,
    raw: &str,
    marks: &[MarkRecord],
) -> std::result::Result<Vec<String>, String> {
    let pieces: Vec<String> = raw.split(',').map(|piece| piece.trim().to_string()).collect();
    if raw.trim().is_empty() || pieces.iter().any(|piece| piece.is_empty()) {
        return Err(mark_rejection(
            task_id,
            format!("--skip '{raw}' must list comma-separated phases such as plan-review"),
            marks,
        ));
    }
    if let Some(problem) = skip_shape_problem(&pieces, &SKIPPABLE_PHASES, &LINEAR_PHASES) {
        return Err(mark_rejection(
            task_id,
            format!("--skip '{raw}': {problem}"),
            marks,
        ));
    }
    Ok(pieces)
}

fn validate_stop(
    task_id: &str,
    skip_raw: Option<&str>,
    marks: &[MarkRecord],
) -> std::result::Result<Vec<String>, String> {
    if marks.last().map(|mark| mark.phase.as_str()) == Some("stop") {
        return Err(mark_rejection(
            task_id,
            "stop is not legal as a second consecutive stop",
            marks,
        ));
    }
    let (base, _has_stop) = split_trailing_stops(marks);
    if base.last().map(|mark| mark.phase.as_str()) == Some("commit") {
        return Err(mark_rejection(
            task_id,
            "stop is not allowed after commit; the task is done",
            marks,
        ));
    }
    if skip_raw.is_some() {
        return Err(mark_rejection(
            task_id,
            "stop is not a normal advance; --skip is rejected on stop",
            marks,
        ));
    }
    Ok(Vec::new())
}

fn check_skip_args(
    task_id: &str,
    skip_raw: Option<&str>,
    marks: &[MarkRecord],
) -> std::result::Result<Vec<String>, String> {
    let Some(raw) = skip_raw else {
        return Ok(Vec::new());
    };
    if let Some(ban) = skip_ban_reason(marks) {
        return Err(mark_rejection(task_id, ban, marks));
    }
    parse_skip_list(task_id, raw, marks)
}

fn validate_first_mark(
    task_id: &str,
    phase: &str,
    has_note: bool,
    marks: &[MarkRecord],
) -> std::result::Result<Vec<String>, String> {
    if phase == "plan" {
        return Ok(Vec::new());
    }
    if !has_note {
        return Err(mark_rejection(
            task_id,
            format!(
                "a first mark of '{phase}' requires a non-empty --note naming the task's recorded phase chain; only plan and stop need no --note"
            ),
            marks,
        ));
    }
    Ok(Vec::new())
}

fn validate_skip_gap(
    task_id: &str,
    phase: &str,
    last_phase: &str,
    requested_skip: &[String],
    has_note: bool,
    marks: &[MarkRecord],
) -> std::result::Result<Vec<String>, String> {
    for (target, skipped) in advance_choices(last_phase) {
        if target != phase || skipped.is_empty() {
            continue;
        }
        if requested_skip != skipped.as_slice() {
            let expected = skipped.join(",");
            let provided = if requested_skip.is_empty() {
                "(none)".to_string()
            } else {
                requested_skip.join(",")
            };
            return Err(mark_rejection(
                task_id,
                format!(
                    "phase '{phase}' after '{last_phase}' requires --skip {expected} with a non-empty --note; got --skip {provided}"
                ),
                marks,
            ));
        }
        if !has_note {
            return Err(mark_rejection(
                task_id,
                "--skip requires a non-empty --note",
                marks,
            ));
        }
        return Ok(skipped);
    }
    Err(mark_rejection(
        task_id,
        format!("phase '{phase}' is not allowed after '{last_phase}'"),
        marks,
    ))
}

fn validate_advance(
    task_id: &str,
    phase: &str,
    last: &MarkRecord,
    requested_skip: &[String],
    has_note: bool,
    marks: &[MarkRecord],
) -> std::result::Result<Vec<String>, String> {
    let last_phase = last.phase.as_str();
    if last_phase == "commit" {
        return Err(mark_rejection(
            task_id,
            format!("phase '{phase}' is not allowed after commit; the task is done"),
            marks,
        ));
    }
    if let Some(target) = legacy_next(last_phase) {
        if phase == target {
            if requested_skip.is_empty() {
                return Ok(Vec::new());
            }
            return Err(mark_rejection(
                task_id,
                format!(
                    "phase '{phase}' is the resume phase after '{last_phase}' and takes no --skip"
                ),
                marks,
            ));
        }
        return Err(mark_rejection(
            task_id,
            format!("phase '{phase}' is not allowed after '{last_phase}'"),
            marks,
        ));
    }
    if let Some(returns) = owning_returns(last_phase) {
        if is_fail(last) {
            if returns.contains(&phase) {
                return Ok(Vec::new());
            }
            return Err(mark_rejection(
                task_id,
                format!("phase '{phase}' is not an owning-node return after failed {last_phase}"),
                marks,
            ));
        }
    }
    if next_phase(last_phase) == Some(phase) {
        if !requested_skip.is_empty() {
            return Err(mark_rejection(
                task_id,
                format!(
                    "phase '{phase}' is the direct next phase after '{last_phase}' and takes no --skip"
                ),
                marks,
            ));
        }
        return Ok(Vec::new());
    }
    validate_skip_gap(task_id, phase, last_phase, requested_skip, has_note, marks)
}

fn shape_problem(request: &MarkRequest) -> Option<String> {
    if !is_phase(&request.phase) {
        return Some(format!(
            "unknown phase '{}'; use one of: {}",
            request.phase,
            PHASES.join(", ")
        ));
    }
    if let Some(status) = request.status.as_deref() {
        if !is_status(status) {
            return Some(format!(
                "unknown status '{status}'; use {}",
                STATUSES.join(", ")
            ));
        }
    }
    if let Some(note) = request.note.as_deref() {
        let len = note.chars().count();
        if len > NOTE_LIMIT {
            return Some(format!(
                "--note is {len} characters; keep it at {NOTE_LIMIT} or fewer"
            ));
        }
    }
    let task = request.task.trim();
    if !is_task_id(task) {
        return Some(format!(
            "--task '{}' is not a task id of the form TASK-N; pass digits after TASK-, for example TASK-60",
            request.task
        ));
    }
    None
}

fn status_phase_problem(marks: &[MarkRecord], request: &MarkRequest) -> Option<String> {
    let status = request.status.as_deref()?;
    let scoped = scope_locked(marks) || request.lock_scope;
    let valid = if scoped {
        is_scoped_status_phase(&request.phase)
    } else {
        is_status_phase(&request.phase)
    };
    if valid {
        return None;
    }
    let phases = if scoped {
        SCOPED_STATUS_PHASES.as_slice()
    } else {
        STATUS_PHASES.as_slice()
    };
    Some(format!(
        "--status '{status}' is accepted only on {}; omit --status on phase '{}'",
        phases.join(", "),
        request.phase
    ))
}

fn lock_scope_problem(marks: &[MarkRecord], request: &MarkRequest) -> Option<String> {
    if !request.lock_scope {
        return None;
    }
    if scope_locked(marks) {
        return Some("scope is already locked".to_string());
    }
    if request.phase != "plan-review" || request.status.as_deref() != Some("ok") {
        return Some("--lock-scope requires `mark plan-review --status ok`".to_string());
    }
    if request.resume || request.terminal || request.skip.is_some() {
        return Some("--lock-scope cannot combine with --resume, --terminal, or --skip".to_string());
    }
    if correction_count(marks) >= MAX_CORRECTIONS {
        return Some(correction_cap_reason(marks));
    }
    None
}

/// Validate one mark against the task's existing marks.
/// Ok returns the skipped phases recorded; Err names the reason and the allowed next move.
pub fn validate_mark(
    marks: &[MarkRecord],
    request: &MarkRequest,
) -> std::result::Result<Vec<String>, String> {
    if let Some(problem) = shape_problem(request) {
        return Err(problem);
    }
    if let Some(problem) = status_phase_problem(marks, request) {
        return Err(problem);
    }
    if let Some(problem) = lock_scope_problem(marks, request) {
        return Err(problem);
    }
    let locked = scope_locked(marks);
    if locked {
        if request.phase == "plan-review" && request.status.as_deref() == Some("fail") {
            return Err(
                "post-lock plan defects require `mark stop --terminal`; plan cannot reopen"
                    .to_string(),
            );
        }
        return validate_scoped_mark(marks, request).map(|()| Vec::new());
    }
    if request.resume || request.terminal {
        return Err("--resume and --terminal require a schema-2 scope lock".to_string());
    }
    let task = request.task.trim();
    if request.phase == "stop" {
        return validate_stop(task, request.skip.as_deref(), marks);
    }
    let (base, _has_stop) = split_trailing_stops(marks);
    let has_note = request
        .note
        .as_deref()
        .map(|note| !note.trim().is_empty())
        .unwrap_or(false);
    let requested_skip = check_skip_args(task, request.skip.as_deref(), marks)?;
    if base.is_empty() {
        return validate_first_mark(task, &request.phase, has_note, marks);
    }
    let last = base.last().expect("base is non-empty");
    validate_advance(task, &request.phase, last, &requested_skip, has_note, marks)
}

fn lock_exclusive(file: &std::fs::File, ledger: &Path) -> Result<()> {
    let fd = file.as_raw_fd();
    loop {
        let rc = unsafe { libc::flock(fd, libc::LOCK_EX) };
        if rc == 0 {
            return Ok(());
        }
        let error = std::io::Error::last_os_error();
        if error.kind() == std::io::ErrorKind::Interrupted {
            continue;
        }
        return Err(workflow_error(format!(
            "cannot lock ledger {}: {error}",
            ledger.display()
        )));
    }
}

/// Locked read-validate-append of one mark against the project ledger.
pub fn mark(cwd: &Path, request: &MarkRequest) -> Result<MarkRecord> {
    mark_at_inner(&ledger_path(cwd), Some(cwd), request)
}

/// Locked read-validate-append against an explicit ledger path.
pub fn mark_at(ledger: &Path, request: &MarkRequest) -> Result<MarkRecord> {
    mark_at_inner(ledger, None, request)
}

fn mark_at_inner(
    ledger: &Path,
    cwd: Option<&Path>,
    request: &MarkRequest,
) -> Result<MarkRecord> {
    if let Some(problem) = shape_problem(request) {
        return Err(workflow_error(problem));
    }
    if let Err(error) = fs::metadata(ledger) {
        if error.kind() == std::io::ErrorKind::NotFound {
            validate_mark(&[], request).map_err(workflow_error)?;
        }
    }
    if let Some(parent) = ledger.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|error| {
                workflow_error(format!(
                    "cannot create ledger directory {}: {error}",
                    parent.display()
                ))
            })?;
        }
    }
    let mut file = OpenOptions::new()
        .read(true)
        .append(true)
        .create(true)
        .open(ledger)
        .map_err(|error| {
            workflow_error(format!(
                "cannot open ledger {}: {error}; check permissions",
                ledger.display()
            ))
        })?;
    let metadata = file.metadata().map_err(|error| {
        workflow_error(format!(
            "cannot inspect ledger {}: {error}",
            ledger.display()
        ))
    })?;
    if !metadata.is_file() {
        return Err(workflow_error(format!(
            "ledger path is not a regular file: {}; remove the path or set RIG_LEDGER to a file",
            ledger.display()
        )));
    }
    lock_exclusive(&file, ledger)?;
    file.seek(SeekFrom::Start(0)).map_err(|error| {
        workflow_error(format!(
            "cannot read ledger {}: {error}; check permissions",
            ledger.display()
        ))
    })?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).map_err(|error| {
        workflow_error(format!(
            "cannot read ledger {}: {error}; check permissions",
            ledger.display()
        ))
    })?;
    let contents = String::from_utf8(bytes).map_err(|_| {
        workflow_error(format!(
            "ledger is not UTF-8: {}; rewrite the ledger as UTF-8",
            ledger.display()
        ))
    })?;
    let (records, problems) = parse_ledger_text(&contents);
    if let Some(first) = problems.first() {
        if let Some(problem) = status_phase_problem(&[], request) {
            return Err(workflow_error(problem));
        }
        return Err(workflow_error(format!(
            "{first}; run `rig ledger check` to list all ledger problems"
        )));
    }
    let task = request.task.trim().to_string();
    let mut task_marks: Vec<MarkRecord> = records
        .into_iter()
        .filter(|record| record.task == task)
        .collect();
    sort_task_marks(&mut task_marks);
    if let Some(problem) = lock_scope_problem(&task_marks, request) {
        return Err(workflow_error(problem));
    }
    let locked = scope_locked(&task_marks);
    let locking = request.lock_scope;
    let mut scope = None;
    let skipped = if locking {
        let cwd = cwd.ok_or_else(|| {
            workflow_error("scope locking requires the project cwd; run `rig mark` from the project root")
        })?;
        let (_, task_text) = load_task_file(cwd, &task)?;
        let problems = check_plan(&task, &task_text);
        if let Some(first) = problems.first() {
            return Err(workflow_error(format!(
                "{task}: plan gate fails: {first}; rerun check-plan"
            )));
        }
        scope = Some(compute_scope_hash(&task_text)?);
        validate_mark(&task_marks, request).map_err(workflow_error)?
    } else if locked {
        scope = Some(latest_scope(&task_marks)?);
        if !(request.phase == "stop" && request.terminal) {
            let cwd = cwd.ok_or_else(|| {
                workflow_error("scope verification requires the project cwd; run `rig mark` from the project root")
            })?;
            let (_, task_text) = load_task_file(cwd, &task)?;
            verify_task_scope(&task, &task_text, &task_marks)?;
        }
        validate_mark(&task_marks, request).map_err(workflow_error)?
    } else {
        validate_mark(&task_marks, request).map_err(workflow_error)?
    };
    let record = MarkRecord {
        schema: if locked || locking { 2 } else { 1 },
        event: "mark".to_string(),
        ts: now_utc_rfc3339(),
        phase: request.phase.clone(),
        task,
        scope,
        status: request.status.clone(),
        note: request.note.clone(),
        resume: if request.resume { Some(true) } else { None },
        terminal: if request.terminal { Some(true) } else { None },
        skipped: if skipped.is_empty() { None } else { Some(skipped) },
    };
    let line = serde_json::to_string(&record)
        .map_err(|error| workflow_error(format!("cannot serialize mark record: {error}")))?;
    let prefix = if !contents.is_empty() && !contents.ends_with('\n') {
        "\n"
    } else {
        ""
    };
    let payload = format!("{prefix}{line}\n");
    file.write_all(payload.as_bytes()).map_err(|error| {
        workflow_error(format!(
            "cannot append to ledger {}: {error}; check permissions",
            ledger.display()
        ))
    })?;
    file.flush().map_err(|error| {
        workflow_error(format!(
            "cannot append to ledger {}: {error}; check permissions",
            ledger.display()
        ))
    })?;
    Ok(record)
}

fn node_payload(task_id: &str, phase: &str) -> Result<NextPayload> {
    let Some((step, title)) = workflow_node(phase) else {
        return Err(workflow_error(format!(
            "phase '{phase}' is not a workflow node"
        )));
    };
    Ok(NextPayload {
        task: task_id.to_string(),
        state: "next".to_string(),
        step,
        phase: phase.to_string(),
        title: title.to_string(),
        mark: Some(phase.to_string()),
        failed: false,
        branches: Vec::new(),
        reason: String::new(),
        note: String::new(),
        problems: Vec::new(),
        scoped: None,
        corrections: None,
        resume: None,
        terminal: None,
    })
}

fn stopped_payload(task_id: &str, phase: &str, reason: &str) -> Result<NextPayload> {
    let mut payload = node_payload(task_id, phase)?;
    payload.state = "stopped".to_string();
    payload.mark = None;
    payload.reason = reason.to_string();
    Ok(payload)
}

fn base_next_state(task_id: &str, marks: &[MarkRecord]) -> Result<NextPayload> {
    let Some(last) = marks.last() else {
        return node_payload(task_id, "plan");
    };
    let phase = last.phase.as_str();
    if let Some(target) = legacy_next(phase) {
        return node_payload(task_id, target);
    }
    let fail_count = marks
        .iter()
        .filter(|mark| mark.phase == phase && is_fail(mark))
        .count();
    if phase == "plan-review" && is_fail(last) {
        if fail_count >= 2 {
            return stopped_payload(task_id, "plan-review", "plan-review must-fix cap reached");
        }
        return node_payload(task_id, "plan");
    }
    if phase == "review" && is_fail(last) {
        if fail_count >= 2 {
            return stopped_payload(task_id, "review", "review must-fix cap reached");
        }
        return node_payload(task_id, "build");
    }
    if phase == "verify" && is_fail(last) {
        let mut payload = node_payload(task_id, "verify")?;
        payload.failed = true;
        payload.mark = None;
        payload.branches = VERIFY_BRANCHES
            .iter()
            .map(|branch| (*branch).to_string())
            .collect();
        return Ok(payload);
    }
    if phase == "commit" {
        let mut payload = node_payload(task_id, "commit")?;
        payload.state = "done".to_string();
        payload.mark = None;
        return Ok(payload);
    }
    let Some(target) = next_phase(phase) else {
        return Err(workflow_error(format!(
            "task mark phase '{phase}' has no next workflow node; run `rig ledger check` to inspect the ledger"
        )));
    };
    node_payload(task_id, target)
}

fn scoped_next_state(task_id: &str, marks: &[MarkRecord]) -> Result<NextPayload> {
    let (base, has_stop) = split_trailing_stops(marks);
    let Some(last) = base.last() else {
        return node_payload(task_id, "plan");
    };
    let count = correction_count(marks);
    let capped = count >= MAX_CORRECTIONS;
    let pending = scoped_pending_phase(marks);
    let mut payload = if last.phase == "commit" {
        let mut payload = node_payload(task_id, "commit")?;
        payload.state = "done".to_string();
        payload.mark = None;
        payload
    } else if capped && is_fail(last) {
        stopped_payload(task_id, &last.phase, &correction_cap_reason(marks))?
    } else if is_fail(last) && pending.is_some() {
        let mut payload = node_payload(task_id, pending.as_deref().unwrap_or("build"))?;
        payload.failed = true;
        payload.mark = None;
        payload.branches = vec!["step 3 build defect".to_string()];
        payload.scoped = Some(true);
        payload.corrections = Some(count as u32);
        payload
    } else if let Some(pending) = pending.clone() {
        node_payload(task_id, &pending)?
    } else {
        return Err(workflow_error(format!(
            "task mark phase '{}' has no scoped successor",
            last.phase
        )));
    };
    if !has_stop {
        return Ok(payload);
    }
    payload.note = marks
        .last()
        .and_then(|mark| mark.note.clone())
        .unwrap_or_default();
    if payload.state == "done" {
        return Ok(payload);
    }
    payload.state = "stopped".to_string();
    payload.mark = None;
    if marks.last().and_then(|mark| mark.terminal) == Some(true) {
        payload.reason = "terminal stop; start a new owner-requested task".to_string();
        payload.terminal = Some(true);
    } else if capped {
        payload.reason = correction_cap_reason(marks);
    } else {
        payload.reason = "stop condition reached; explicit owner resume required".to_string();
        payload.resume = pending;
        payload.scoped = Some(true);
    }
    Ok(payload)
}

pub fn next_state(marks: &[MarkRecord], task_id: &str) -> Result<NextPayload> {
    let mut sorted = marks.to_vec();
    sort_task_marks(&mut sorted);
    if scope_locked(&sorted) {
        return scoped_next_state(task_id, &sorted);
    }
    let (base, has_stop) = split_trailing_stops(&sorted);
    let mut payload = base_next_state(task_id, base)?;
    if !has_stop {
        return Ok(payload);
    }
    let note = sorted
        .last()
        .and_then(|mark| mark.note.clone())
        .unwrap_or_default();
    if payload.state == "stopped" {
        payload.note = note;
        return Ok(payload);
    }
    if payload.state == "done" {
        return Ok(payload);
    }
    payload.state = "stopped".to_string();
    payload.reason = "stop condition reached".to_string();
    payload.note = note;
    Ok(payload)
}

fn frontmatter_id(text: &str) -> Option<String> {
    let mut lines = text.lines();
    let first = lines.next()?;
    if first.trim() != "---" {
        return None;
    }
    for line in lines {
        if line.trim() == "---" {
            return None;
        }
        let Some(rest) = line.strip_prefix("id:") else {
            continue;
        };
        if rest.is_empty() {
            continue;
        }
        let mut value = rest.trim().to_string();
        let chars: Vec<char> = value.chars().collect();
        if chars.len() >= 2 {
            let first_char = chars[0];
            let last_char = chars[chars.len() - 1];
            if first_char == last_char && (first_char == '\'' || first_char == '"') {
                let start = first_char.len_utf8();
                value = value[start..value.len() - last_char.len_utf8()].to_string();
            }
        }
        return Some(value);
    }
    None
}

/// Locate the Backlog task file by front matter id; read-only.
pub fn load_task_file(cwd: &Path, task_id: &str) -> Result<(PathBuf, String)> {
    let wanted = task_id.trim();
    if !is_task_id(wanted) {
        return Err(workflow_error(format!(
            "task id '{}' is not of the form TASK-N; pass digits after TASK-, for example TASK-60",
            task_id
        )));
    }
    let tasks = cwd.join("backlog").join("tasks");
    let metadata = match fs::metadata(&tasks) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(workflow_error(format!(
                "no backlog/tasks directory at {}; run from a repository root with backlog/tasks",
                tasks.display()
            )));
        }
        Err(error) => {
            return Err(workflow_error(format!(
                "cannot read backlog/tasks directory {}: {error}; check permissions",
                tasks.display()
            )));
        }
    };
    if !metadata.is_dir() {
        return Err(workflow_error(format!(
            "backlog/tasks is not a directory at {}; run from a repository root with backlog/tasks",
            tasks.display()
        )));
    }
    let entries = fs::read_dir(&tasks).map_err(|error| {
        workflow_error(format!(
            "cannot list task directory {}: {error}; check permissions",
            tasks.display()
        ))
    })?;
    let mut paths = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| {
            workflow_error(format!(
                "cannot list task directory {}: {error}; check permissions",
                tasks.display()
            ))
        })?;
        paths.push(entry.path());
    }
    paths.sort();
    for path in paths {
        if path.extension().and_then(|ext| ext.to_str()) != Some("md") {
            continue;
        }
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::InvalidData => {
                return Err(workflow_error(format!(
                    "task file is not UTF-8: {}; rewrite it as UTF-8",
                    path.display()
                )));
            }
            Err(error) => {
                return Err(workflow_error(format!(
                    "cannot read task file {}: {error}; check permissions and that it is a regular file",
                    path.display()
                )));
            }
        };
        if frontmatter_id(&text).as_deref() == Some(wanted) {
            return Ok((path, text));
        }
    }
    Err(workflow_error(format!(
        "no task under {} has frontmatter id {wanted}; pass an existing TASK-N",
        tasks.display()
    )))
}

fn is_graph_heading(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("###") else {
        return false;
    };
    rest.chars()
        .next()
        .map(char::is_whitespace)
        .unwrap_or(false)
        && rest.trim() == "Graph"
}

fn is_graph_section_end(line: &str) -> bool {
    let hashes = line.bytes().take_while(|b| *b == b'#').count();
    if !(1..=3).contains(&hashes) {
        return false;
    }
    line[hashes..]
        .chars()
        .next()
        .map(char::is_whitespace)
        .unwrap_or(false)
}

fn is_plan_heading(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("##") else {
        return false;
    };
    rest.chars()
        .next()
        .map(char::is_whitespace)
        .unwrap_or(false)
        && rest.trim() == "Implementation Plan"
}

fn is_plan_section_end(line: &str) -> bool {
    line.starts_with("##")
        && line
            .chars()
            .nth(2)
            .map(char::is_whitespace)
            .unwrap_or(false)
}

fn plan_section(text: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().collect();
    let mut begin = None;
    let mut end = None;
    for (index, line) in lines.iter().enumerate() {
        let stripped = line.trim();
        if stripped == PLAN_BEGIN && begin.is_none() {
            begin = Some(index);
        }
        if stripped == PLAN_END && begin.is_some() {
            end = Some(index);
            break;
        }
    }
    if let (Some(begin), Some(end)) = (begin, end) {
        return Some(lines[begin + 1..end].join("\n"));
    }
    let start = lines.iter().position(|line| is_plan_heading(line))?;
    let mut stop = lines.len();
    for index in start + 1..lines.len() {
        if is_plan_section_end(lines[index]) {
            stop = index;
            break;
        }
    }
    Some(lines[start + 1..stop].join("\n"))
}

fn canonical_scope_text(text: &str) -> String {
    let mut lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    while lines.last().is_some_and(|line| line.is_empty()) {
        lines.pop();
    }
    lines.join("\n") + "\n"
}

fn parse_ac_line(line: &str) -> Option<(String, String)> {
    let mut rest = line.trim_start().strip_prefix('-')?;
    if !rest.chars().next().is_some_and(char::is_whitespace) {
        return None;
    }
    rest = rest.trim_start().strip_prefix('[')?;
    let mut chars = rest.chars();
    if !matches!(chars.next(), Some(' ' | 'x' | 'X')) || chars.next() != Some(']') {
        return None;
    }
    rest = chars.as_str();
    if !rest.chars().next().is_some_and(char::is_whitespace) {
        return None;
    }
    rest = rest.trim_start().strip_prefix('#')?;
    let digit_end = rest
        .find(|character: char| !character.is_ascii_digit())
        .unwrap_or(rest.len());
    if digit_end == 0 {
        return None;
    }
    let number = &rest[..digit_end];
    rest = &rest[digit_end..];
    if !rest.chars().next().is_some_and(char::is_whitespace) {
        return None;
    }
    Some((number.to_string(), rest.trim().to_string()))
}

/// Hash the canonical Implementation Plan and AC numbers/text with SHA-256.
pub fn compute_scope_hash(task_text: &str) -> Result<String> {
    let section = plan_section(task_text)
        .ok_or_else(|| workflow_error("cannot lock scope: missing ## Implementation Plan"))?;
    let required = [
        "Goal:",
        "Scope:",
        "Requirements:",
        "Files:",
        "Units and waits:",
        "Checks:",
    ];
    let missing: Vec<&str> = required
        .into_iter()
        .filter(|field| {
            !section
                .lines()
                .any(|line| line.trim().starts_with(field))
        })
        .collect();
    if !missing.is_empty() {
        return Err(workflow_error(format!(
            "cannot lock scope: readiness card missing {}",
            missing.join(", ")
        )));
    }
    let lines: Vec<&str> = task_text.lines().collect();
    let begins: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.trim() == AC_BEGIN)
        .map(|(index, _)| index)
        .collect();
    let ends: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.trim() == AC_END)
        .map(|(index, _)| index)
        .collect();
    if begins.len() != 1 || ends.len() != 1 || begins[0] >= ends[0] {
        return Err(workflow_error(
            "cannot lock scope: expected one AC:BEGIN/AC:END region",
        ));
    }
    let mut criteria = Vec::new();
    let mut seen = HashSet::new();
    for line in &lines[begins[0] + 1..ends[0]] {
        if line.trim().is_empty() {
            continue;
        }
        let Some((number, criterion)) = parse_ac_line(line) else {
            return Err(workflow_error(format!(
                "cannot lock scope: malformed acceptance criterion {line:?}"
            )));
        };
        if !seen.insert(number.clone()) {
            return Err(workflow_error(format!(
                "cannot lock scope: duplicate acceptance criterion #{number}"
            )));
        }
        criteria.push(format!("#{number} {criterion}"));
    }
    if criteria.is_empty() {
        return Err(workflow_error(
            "cannot lock scope: acceptance criteria are empty",
        ));
    }
    let material = canonical_scope_text(&section)
        + AC_SEPARATOR
        + &canonical_scope_text(&criteria.join("\n"));
    let bytes = digest(&SHA256, material.as_bytes());
    let mut hex = String::with_capacity(64);
    for byte in bytes.as_ref() {
        hex.push_str(&format!("{byte:02x}"));
    }
    Ok(hex)
}

pub fn verify_task_scope(task_id: &str, task_text: &str, marks: &[MarkRecord]) -> Result<()> {
    if compute_scope_hash(task_text)? == latest_scope(marks)? {
        return Ok(());
    }
    Err(workflow_error(format!(
        "{task_id}: scope lock mismatch; restore the locked plan and AC text, or record `mark stop --terminal` and start a new owner-requested task"
    )))
}

fn find_graph_block(text: &str) -> (bool, Option<Vec<String>>, Option<&'static str>) {
    let lines: Vec<&str> = text.lines().collect();
    let Some(start) = lines.iter().position(|line| is_graph_heading(line)) else {
        return (false, None, None);
    };
    let mut end = lines.len();
    for index in start + 1..lines.len() {
        if is_graph_section_end(lines[index]) {
            end = index;
            break;
        }
    }
    let section = &lines[start + 1..end];
    let Some(open_index) = section
        .iter()
        .position(|line| line.trim() == "```rig-graph")
    else {
        return (true, None, Some("no fenced rig-graph block"));
    };
    let mut body = Vec::new();
    for line in &section[open_index + 1..] {
        if line.trim() == "```" {
            return (true, Some(body), None);
        }
        body.push((*line).to_string());
    }
    (true, None, Some("unterminated rig-graph block"))
}

fn leading_fence(stripped: &str) -> Option<(char, usize)> {
    let first = stripped.chars().next()?;
    if first != '`' && first != '~' {
        return None;
    }
    let count = stripped.chars().take_while(|ch| *ch == first).count();
    if count >= 3 {
        Some((first, count))
    } else {
        None
    }
}

fn unfenced_lines(section: &str) -> Vec<String> {
    let mut kept = Vec::new();
    let mut fence_char = '\0';
    let mut fence_length = 0usize;
    for line in section.lines() {
        let stripped = line.trim_start();
        if fence_char == '\0' {
            if let Some((ch, length)) = leading_fence(stripped) {
                fence_char = ch;
                fence_length = length;
                continue;
            }
            kept.push(line.to_string());
            continue;
        }
        if let Some((ch, length)) = leading_fence(stripped) {
            let rest = &stripped[length..];
            if ch == fence_char
                && length >= fence_length
                && rest.chars().all(char::is_whitespace)
            {
                fence_char = '\0';
                fence_length = 0;
            }
        }
    }
    kept
}

fn strip_inline_code(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'`' {
            let mut open_end = index;
            while open_end < bytes.len() && bytes[open_end] == b'`' {
                open_end += 1;
            }
            let mut next_run = None;
            let mut cursor = open_end;
            while cursor < bytes.len() && bytes[cursor] != b'\n' {
                if bytes[cursor] == b'`' {
                    let mut close_end = cursor;
                    while close_end < bytes.len() && bytes[close_end] == b'`' {
                        close_end += 1;
                    }
                    next_run = Some(close_end);
                    break;
                }
                cursor += 1;
            }
            if let Some(close_end) = next_run {
                index = close_end;
                continue;
            }
            if open_end - index >= 2 {
                index = open_end;
                continue;
            }
            out.push('`');
            index += 1;
            continue;
        }
        let ch = text[index..]
            .chars()
            .next()
            .expect("index is inside the text");
        out.push(ch);
        index += ch.len_utf8();
    }
    out
}

fn is_word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn placeholder_tokens(scanned: &str) -> Vec<String> {
    let bytes = scanned.as_bytes();
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        let mut matched: Option<&'static str> = None;
        for token in ["TBD", "TODO", "FIXME"] {
            let token_bytes = token.as_bytes();
            if bytes[index..].starts_with(token_bytes) {
                let end = index + token_bytes.len();
                let before_ok = index == 0 || !is_word_byte(bytes[index - 1]);
                let after_ok = end == bytes.len() || !is_word_byte(bytes[end]);
                if before_ok && after_ok {
                    matched = Some(token);
                    break;
                }
            }
        }
        if matched.is_none() && bytes[index..].starts_with(b"???") {
            let end = index + 3;
            let before_ok = index == 0 || {
                let previous = bytes[index - 1];
                !is_word_byte(previous) && previous != b'?'
            };
            let after_ok = end == bytes.len() || {
                let next = bytes[end];
                !is_word_byte(next) && next != b'?'
            };
            if before_ok && after_ok {
                matched = Some("???");
            }
        }
        if let Some(token) = matched {
            if seen.insert(token) {
                found.push(token.to_string());
            }
            index += token.len();
        } else {
            index += 1;
        }
    }
    found
}

fn done_when_value(line: &str) -> Option<String> {
    let trimmed = line.trim_start();
    let rest = trimmed.strip_prefix("Done when:")?;
    Some(rest.trim().to_string())
}

fn is_lone_angle_placeholder(value: &str) -> bool {
    if value.len() < 2 || !value.starts_with('<') || !value.ends_with('>') {
        return false;
    }
    let inner = &value[1..value.len() - 1];
    !inner.contains('<') && !inner.contains('>')
}

fn done_when_problems(task_id: &str, section: &str) -> Vec<String> {
    let value = unfenced_lines(section)
        .iter()
        .find_map(|line| done_when_value(line));
    let Some(mut value) = value else {
        return vec![format!(
            "{task_id}: plan is missing a Done when: line; add one under ## Implementation Plan"
        )];
    };
    if value.chars().count() >= 2 && value.starts_with('`') && value.ends_with('`') {
        let inner = &value[1..value.len() - 1];
        if !inner.contains('`') {
            value = inner.trim().to_string();
        }
    }
    if value.is_empty() {
        return vec![format!(
            "{task_id}: Done when: is empty; write the command or read-back that proves the task is done"
        )];
    }
    if is_lone_angle_placeholder(&value) {
        return vec![format!(
            "{task_id}: Done when: value '{value}' is a placeholder; write the real exit command or read-back"
        )];
    }
    Vec::new()
}

fn placeholder_problems(task_id: &str, section: &str) -> Vec<String> {
    let scanned = strip_inline_code(&unfenced_lines(section).join("\n"));
    placeholder_tokens(&scanned)
        .into_iter()
        .map(|token| {
            format!(
                "{task_id}: plan section contains placeholder token \"{token}\"; replace it with the real value or quote it in backticks"
            )
        })
        .collect()
}

struct Unit {
    id: String,
    files: Vec<String>,
    waits: Vec<String>,
    turns: String,
    unique: bool,
}

fn reject_segment(
    prefix: &str,
    key: &str,
    pos: usize,
    segment: &str,
    rest: &[&str],
    problems: &mut Vec<String>,
) {
    let marker = format!("{key}=");
    if rest[pos..].iter().any(|item| item.starts_with(&marker)) {
        let found = segment.split_once('=').map(|(head, _)| head).unwrap_or(segment);
        problems.push(format!(
            "{prefix}: keys must appear in fixed order files, waits, check, isolation, turns; found {found}= where {key}= belongs; reorder the fields"
        ));
    } else {
        problems.push(format!(
            "{prefix}: expected {key}= at field {} in fixed order; write files, waits, check, isolation, turns",
            pos + 2
        ));
    }
}

fn parse_unit_line(line: &str) -> (String, HashMap<String, String>, Vec<String>) {
    let parts: Vec<&str> = line.split(" | ").collect();
    let label_part = parts.first().map(|part| part.trim()).unwrap_or("");
    let label = if label_part.is_empty() {
        "(missing id)".to_string()
    } else {
        label_part.to_string()
    };
    let prefix = format!("unit {label}");
    let mut fields = HashMap::new();
    let mut problems = Vec::new();
    let rest: Vec<&str> = parts.iter().skip(1).map(|part| part.trim()).collect();
    let mut index = 0usize;
    for (pos, key) in EXPECTED_KEYS.iter().enumerate() {
        if index >= rest.len() {
            problems.push(format!(
                "{prefix}: missing {key}= field; write all five fields in fixed order files, waits, check, isolation, turns"
            ));
            return (label, fields, problems);
        }
        let segment = rest[index];
        let marker = format!("{key}=");
        if *key == "check" {
            if !segment.starts_with(&marker) {
                reject_segment(&prefix, key, pos, segment, &rest, &mut problems);
                return (label, fields, problems);
            }
            let mut check_parts: Vec<&str> = Vec::new();
            while index < rest.len() && !rest[index].starts_with("isolation=") {
                let candidate = rest[index];
                if EXPECTED_KEYS.iter().any(|name| {
                    *name != "check" && candidate.starts_with(&format!("{name}="))
                }) {
                    reject_segment(&prefix, "isolation", pos + 1, candidate, &rest, &mut problems);
                    return (label, fields, problems);
                }
                check_parts.push(candidate);
                index += 1;
            }
            if check_parts.len() > 1 {
                problems.push(format!(
                    "{prefix}: check must not contain ' | '; use a command without ' | '"
                ));
                return (label, fields, problems);
            }
            if let Some(command) = check_parts.first() {
                fields.insert("check".to_string(), command[marker.len()..].to_string());
            }
            continue;
        }
        if !segment.starts_with(&marker) {
            reject_segment(&prefix, key, pos, segment, &rest, &mut problems);
            return (label, fields, problems);
        }
        fields.insert((*key).to_string(), segment[marker.len()..].to_string());
        index += 1;
    }
    if index < rest.len() {
        problems.push(format!(
            "{prefix}: unexpected extra field '{}'; keep exactly files, waits, check, isolation, turns",
            rest[index]
        ));
    }
    (label, fields, problems)
}

fn is_positive_int(value: &str) -> bool {
    !value.is_empty()
        && value.bytes().all(|byte| byte.is_ascii_digit())
        && value.bytes().any(|byte| byte != b'0')
}

fn canonical_positive_int(value: &str) -> Option<String> {
    is_positive_int(value).then(|| value.trim_start_matches('0').to_string())
}

fn decimal_cmp(left: &str, right: &str) -> std::cmp::Ordering {
    left.len()
        .cmp(&right.len())
        .then_with(|| left.cmp(right))
}

fn decimal_add(left: &str, right: &str) -> String {
    let mut left = left.bytes().rev();
    let mut right = right.bytes().rev();
    let mut carry = 0u8;
    let mut digits = Vec::new();
    loop {
        let a = left.next();
        let b = right.next();
        if a.is_none() && b.is_none() && carry == 0 {
            break;
        }
        let sum = carry
            + a.map_or(0, |byte| byte - b'0')
            + b.map_or(0, |byte| byte - b'0');
        digits.push(b'0' + sum % 10);
        carry = sum / 10;
    }
    digits.reverse();
    String::from_utf8(digits).expect("decimal addition emits ASCII digits")
}

fn parse_unit_fields(label: &str, fields: &HashMap<String, String>) -> (Unit, Vec<String>) {
    let prefix = format!("unit {label}");
    let mut problems = Vec::new();
    let files_value = fields.get("files").map(String::as_str).unwrap_or("");
    let mut files = Vec::new();
    if files_value.trim().is_empty() {
        problems.push(format!(
            "{prefix}: files is empty; list at least one comma-separated path"
        ));
    } else {
        let pieces: Vec<String> = files_value
            .split(',')
            .map(|piece| piece.trim().to_string())
            .collect();
        if pieces.iter().any(|piece| piece.is_empty()) {
            problems.push(format!(
                "{prefix}: files has an empty path; list comma-separated paths without gaps"
            ));
        }
        files = pieces
            .into_iter()
            .filter(|piece| !piece.is_empty())
            .collect();
    }
    let waits_value = fields.get("waits").map(|value| value.trim()).unwrap_or("");
    let mut waits = Vec::new();
    if !waits_value.is_empty() && waits_value != "none" {
        let pieces: Vec<String> = waits_value
            .split(',')
            .map(|piece| piece.trim().to_string())
            .collect();
        if pieces.iter().any(|piece| piece.is_empty()) {
            problems.push(format!(
                "{prefix}: waits has an empty unit id; list comma-separated unit IDs or none"
            ));
        }
        waits = pieces
            .into_iter()
            .filter(|piece| !piece.is_empty())
            .collect();
    } else if waits_value.is_empty() {
        problems.push(format!(
            "{prefix}: waits is empty; use none or comma-separated unit IDs"
        ));
    }
    let check_value = fields.get("check").map(|value| value.trim()).unwrap_or("");
    if check_value.is_empty() {
        problems.push(format!(
            "{prefix}: check is empty; name the command that verifies the unit"
        ));
    }
    let isolation_value = fields
        .get("isolation")
        .map(|value| value.trim())
        .unwrap_or("");
    if !ISOLATIONS.contains(&isolation_value) {
        let shown = if isolation_value.is_empty() {
            "(empty)"
        } else {
            isolation_value
        };
        problems.push(format!(
            "{prefix}: isolation '{shown}' must be shared, worktree, or workspace; pick one"
        ));
    }
    let turns_value = fields.get("turns").map(|value| value.trim()).unwrap_or("");
    let turns = canonical_positive_int(turns_value).unwrap_or_else(|| "0".to_string());
    if turns == "0" {
        problems.push(format!(
            "{prefix}: turns '{turns_value}' must be a positive integer; set turns to a number above 0"
        ));
    }
    (
        Unit {
            id: label.to_string(),
            files,
            waits,
            turns,
            unique: false,
        },
        problems,
    )
}

fn build_units(
    task_id: &str,
    block: &[String],
) -> (Vec<Unit>, HashSet<String>, Vec<String>) {
    let raw_lines: Vec<&str> = block
        .iter()
        .map(String::as_str)
        .filter(|line| !line.trim().is_empty())
        .collect();
    if raw_lines.is_empty() {
        return (
            Vec::new(),
            HashSet::new(),
            vec![format!(
                "{task_id}: the rig-graph block has no units; add at least one unit line in the five-field format"
            )],
        );
    }
    let mut problems = Vec::new();
    let mut entries: Vec<(String, HashMap<String, String>)> = Vec::new();
    for raw in raw_lines {
        let (label, fields, mut issues) = parse_unit_line(raw);
        if !issues.is_empty() {
            problems.append(&mut issues);
            continue;
        }
        entries.push((label, fields));
    }
    let mut units = Vec::new();
    let mut seen = HashSet::new();
    for (label, fields) in entries {
        let mut unique = false;
        if !is_unit_id(&label) {
            problems.push(format!(
                "unit {label}: id must match [A-Z][A-Z0-9]* (one uppercase letter, then uppercase letters or digits); rename the unit"
            ));
        } else if seen.contains(&label) {
            problems.push(format!(
                "unit {label}: duplicate unit id; give each unit a unique ID"
            ));
        } else {
            unique = true;
        }
        let (mut unit, field_problems) = parse_unit_fields(&label, &fields);
        problems.extend(field_problems);
        unit.unique = unique;
        if unique {
            seen.insert(label.clone());
        }
        units.push(unit);
    }
    (units, seen, problems)
}

fn check_waits(units: &[Unit], seen: &HashSet<String>) -> Vec<String> {
    let mut problems = Vec::new();
    for unit in units {
        if !unit.unique {
            continue;
        }
        for wait in &unit.waits {
            if wait == &unit.id {
                problems.push(format!(
                    "unit {}: waits on itself; remove {} from waits or set waits=none",
                    unit.id, unit.id
                ));
            } else if !seen.contains(wait) {
                problems.push(format!(
                    "unit {}: waits on unknown unit {wait}; name only defined units or none",
                    unit.id
                ));
            }
        }
    }
    problems
}

fn check_file_owners(units: &[Unit]) -> Vec<String> {
    let mut owners: HashMap<String, String> = HashMap::new();
    let mut problems = Vec::new();
    for unit in units {
        if !unit.unique {
            continue;
        }
        for path in &unit.files {
            match owners.get(path) {
                None => {
                    owners.insert(path.clone(), unit.id.clone());
                }
                Some(owner) if owner != &unit.id => {
                    problems.push(format!(
                        "unit {}: file {path} is already owned by unit {owner}; give each unit disjoint files",
                        unit.id
                    ));
                }
                Some(_) => {}
            }
        }
    }
    problems
}

fn wait_edges(units: &[Unit], seen: &HashSet<String>) -> HashMap<String, Vec<String>> {
    let mut edges: HashMap<String, Vec<String>> = seen
        .iter()
        .map(|label| (label.clone(), Vec::new()))
        .collect();
    for unit in units {
        if !unit.unique {
            continue;
        }
        for wait in &unit.waits {
            if seen.contains(wait) && wait != &unit.id {
                edges
                    .entry(unit.id.clone())
                    .or_default()
                    .push(wait.clone());
            }
        }
    }
    edges
}

fn find_cycles(edges: &HashMap<String, Vec<String>>) -> Vec<Vec<String>> {
    let mut color: HashMap<String, u8> = edges
        .keys()
        .map(|label| (label.clone(), 0u8))
        .collect();
    let mut path: Vec<String> = Vec::new();
    let mut cycles = Vec::new();
    let mut starts: Vec<String> = edges.keys().cloned().collect();
    starts.sort();
    for start in starts {
        if color.get(&start).copied().unwrap_or(0) != 0 {
            continue;
        }
        color.insert(start.clone(), 1);
        path.push(start.clone());
        let mut stack: Vec<(String, usize)> = vec![(start, 0)];
        while let Some((node, index)) = stack.last().cloned() {
            let neighbors = edges.get(&node).cloned().unwrap_or_default();
            if index >= neighbors.len() {
                stack.pop();
                path.pop();
                color.insert(node, 2);
                continue;
            }
            let neighbor = neighbors[index].clone();
            if let Some(top) = stack.last_mut() {
                top.1 += 1;
            }
            let Some(&neighbor_color) = color.get(&neighbor) else {
                continue;
            };
            if neighbor_color == 0 {
                color.insert(neighbor.clone(), 1);
                stack.push((neighbor.clone(), 0));
                path.push(neighbor);
            } else if neighbor_color == 1 {
                if let Some(start_index) = path.iter().position(|label| label == &neighbor) {
                    let mut cycle: Vec<String> = path[start_index..].to_vec();
                    cycle.push(neighbor);
                    cycles.push(cycle);
                }
            }
        }
    }
    cycles
}

fn check_cycles(units: &[Unit], seen: &HashSet<String>) -> Vec<String> {
    let edges = wait_edges(units, seen);
    let mut reported: HashSet<Vec<String>> = HashSet::new();
    let mut problems = Vec::new();
    for cycle in find_cycles(&edges) {
        let mut key = cycle[..cycle.len().saturating_sub(1)].to_vec();
        key.sort();
        if !reported.insert(key) {
            continue;
        }
        let names = cycle[..cycle.len().saturating_sub(1)].join(", unit ");
        let path = cycle.join(" -> ");
        problems.push(format!(
            "unit {names}: waits form a cycle {path}; remove one wait edge to break the cycle"
        ));
    }
    problems
}

fn find_fanout(text: &str) -> (bool, String) {
    let mut found = false;
    let mut value = String::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("Fan-out:") {
            found = true;
            value = rest.trim_start().to_string();
        }
    }
    (found, value)
}

fn is_single_unit_fanout(text: &str) -> bool {
    let text = text.trim();
    let Some(rest) = text.strip_prefix("one unit,") else {
        return false;
    };
    let rest = rest.trim_start();
    let Some(after) = rest.strip_prefix("because") else {
        return false;
    };
    let starts_whitespace = after
        .chars()
        .next()
        .map(char::is_whitespace)
        .unwrap_or(false);
    starts_whitespace && !after.trim_start().is_empty()
}

fn single_unit_fanout_applies(
    units: &[Unit],
    seen: &HashSet<String>,
    text: &str,
) -> bool {
    if !is_single_unit_fanout(text) {
        return false;
    }
    if units.len() != 1 || seen.len() != 1 {
        return false;
    }
    units[0].waits.is_empty()
}

fn is_ascii_alnum(byte: u8) -> bool {
    byte.is_ascii_alphanumeric()
}

fn fanout_ids(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut ids = Vec::new();
    let mut index = 0usize;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte.is_ascii_uppercase() {
            let start = index;
            let mut end = index + 1;
            while end < bytes.len()
                && (bytes[end].is_ascii_uppercase() || bytes[end].is_ascii_digit())
            {
                end += 1;
            }
            let before_ok = start == 0 || !is_ascii_alnum(bytes[start - 1]);
            let after_ok = end == bytes.len() || !is_ascii_alnum(bytes[end]);
            if before_ok && after_ok {
                ids.push(text[start..end].to_string());
            }
            index = end;
        } else {
            index += 1;
        }
    }
    ids
}

fn check_fanout(
    task_id: &str,
    units: &[Unit],
    seen: &HashSet<String>,
    text: &str,
) -> Vec<String> {
    let (has_fanout, fanout_text) = find_fanout(text);
    if !has_fanout {
        return vec![format!(
            "{task_id}: missing Fan-out: line; add a line starting with \"Fan-out: \" listing every unit ID in wait order"
        )];
    }
    if single_unit_fanout_applies(units, seen, &fanout_text) {
        return Vec::new();
    }
    let mut first: HashMap<String, usize> = HashMap::new();
    for (position, token) in fanout_ids(&fanout_text).into_iter().enumerate() {
        first.entry(token).or_insert(position);
    }
    let mut problems = Vec::new();
    for unit in units {
        if !unit.unique {
            continue;
        }
        if !first.contains_key(&unit.id) {
            problems.push(format!(
                "unit {}: missing from the Fan-out: line; add it in wait-consistent order",
                unit.id
            ));
        }
    }
    for unit in units {
        if !unit.unique {
            continue;
        }
        let Some(&label_position) = first.get(&unit.id) else {
            continue;
        };
        for wait in &unit.waits {
            if !seen.contains(wait) || wait == &unit.id {
                continue;
            }
            let Some(&wait_position) = first.get(wait) else {
                continue;
            };
            if wait_position >= label_position {
                problems.push(format!(
                    "unit {}: appears before waited-on unit {wait} in the Fan-out: line; list {wait} before {}",
                    unit.id, unit.id
                ));
            }
        }
    }
    problems
}

fn parse_plan_graph(task_id: &str, text: &str) -> (Vec<Unit>, Vec<String>) {
    let (found, block, block_error) = find_graph_block(text);
    if !found {
        return (
            Vec::new(),
            vec![format!(
                "{task_id}: missing ### Graph heading; add a ### Graph section with a fenced rig-graph block"
            )],
        );
    }
    if let Some(error) = block_error {
        return (
            Vec::new(),
            vec![format!(
                "{task_id}: {error}; add one fenced rig-graph block under ### Graph"
            )],
        );
    }
    let block = block.unwrap_or_default();
    let (units, seen, mut problems) = build_units(task_id, &block);
    problems.extend(check_waits(&units, &seen));
    problems.extend(check_file_owners(&units));
    problems.extend(check_cycles(&units, &seen));
    problems.extend(check_fanout(task_id, &units, &seen, text));
    (units, problems)
}

#[derive(Debug)]
struct Budget {
    mode: String,
    children: String,
    reviews: String,
    corrections: String,
    turns: String,
    minutes: String,
}

fn opening_readiness_card(section: &str) -> Option<(usize, usize)> {
    let lines: Vec<&str> = section.lines().collect();
    for start in 0..lines.len() {
        if lines[start].trim() != "```text" {
            continue;
        }
        for end in start + 1..lines.len() {
            if lines[end].trim() != "```" {
                continue;
            }
            if lines[start + 1..end]
                .iter()
                .any(|line| line.starts_with("Goal:"))
            {
                return Some((start, end));
            }
            break;
        }
    }
    None
}

fn budget_declaration(line: &str) -> Option<(&'static str, &str)> {
    for key in ["Host", "Budget"] {
        if let Some(value) = line.strip_prefix(key).and_then(|rest| rest.strip_prefix(':')) {
            return Some((key, value.trim()));
        }
    }
    None
}

fn parse_budget_value(task_id: &str, value: &str) -> (Option<Budget>, Vec<String>) {
    let mut pairs = Vec::new();
    for part in value.split(',').map(str::trim) {
        if part.matches('=').count() != 1 {
            return (
                None,
                vec![format!("{task_id}: malformed Budget field {part:?}")],
            );
        }
        let (key, value) = part.split_once('=').expect("one equals sign");
        pairs.push((key, value));
    }
    let keys: Vec<&str> = pairs.iter().map(|(key, _)| *key).collect();
    let unique: HashSet<&str> = keys.iter().copied().collect();
    let mut problems = Vec::new();
    if unique.len() != keys.len() {
        problems.push(format!("{task_id}: duplicate Budget key"));
    }
    if pairs.len() != BUDGET_KEYS.len() {
        problems.push(format!(
            "{task_id}: Budget requires six fields: {}",
            BUDGET_KEYS.join(", ")
        ));
    }
    if keys.iter().any(|key| !BUDGET_KEYS.contains(key)) {
        problems.push(format!(
            "{task_id}: unknown or missing Budget keys; use {}",
            BUDGET_KEYS.join(", ")
        ));
    }
    if keys.as_slice() != BUDGET_KEYS.as_slice() {
        problems.push(format!(
            "{task_id}: Budget keys must use fixed order {}",
            BUDGET_KEYS.join(", ")
        ));
    }
    let raw: HashMap<&str, &str> = pairs.into_iter().collect();
    let mode = raw.get("mode").copied().unwrap_or("").to_string();
    if mode != "standard" && mode != "focused" {
        problems.push(format!("{task_id}: Budget mode must be standard or focused"));
    }
    let mut numbers = HashMap::new();
    for key in &BUDGET_KEYS[1..] {
        let value = raw.get(key).copied().unwrap_or("");
        match canonical_positive_int(value) {
            Some(parsed) => {
                numbers.insert(*key, parsed);
            }
            None => problems.push(format!("{task_id}: Budget {key} must be a positive integer")),
        }
    }
    if !problems.is_empty() {
        return (None, problems);
    }
    (
        Some(Budget {
            mode,
            children: numbers["children"].clone(),
            reviews: numbers["reviews"].clone(),
            corrections: numbers["corrections"].clone(),
            turns: numbers["turns"].clone(),
            minutes: numbers["minutes"].clone(),
        }),
        problems,
    )
}

fn parse_budget_declaration(task_id: &str, section: &str) -> (Option<Budget>, Vec<String>) {
    let card = opening_readiness_card(section);
    let mut declarations = Vec::new();
    let mut problems = Vec::new();
    for (index, line) in section.lines().enumerate() {
        let Some((key, value)) = budget_declaration(line) else {
            continue;
        };
        if card.is_some_and(|(start, end)| start < index && index < end) {
            declarations.push((key, value));
        } else {
            problems.push(format!(
                "{task_id}: {key}: must be inside the opening plan-readiness card"
            ));
        }
    }
    if declarations.is_empty() {
        return (None, problems);
    }
    let mut values = HashMap::new();
    for key in ["Host", "Budget"] {
        let found: Vec<&str> = declarations
            .iter()
            .filter(|(name, _)| *name == key)
            .map(|(_, value)| *value)
            .collect();
        if found.len() != 1 {
            problems.push(format!(
                "{task_id}: {key}: must appear exactly once in the opening plan-readiness card"
            ));
        } else {
            values.insert(key, found[0]);
        }
    }
    if !problems.is_empty() {
        return (None, problems);
    }
    if values["Host"] != "rig" {
        problems.push(format!("{task_id}: Host must be rig"));
    }
    let (budget, budget_problems) = parse_budget_value(task_id, values["Budget"]);
    problems.extend(budget_problems);
    if problems.is_empty() {
        (budget, problems)
    } else {
        (None, problems)
    }
}

fn normalize_project_path(raw: &str) -> std::result::Result<String, String> {
    if raw.is_empty() {
        return Err("path is empty".to_string());
    }
    if raw.starts_with('/') {
        return Err("absolute paths are not allowed".to_string());
    }
    let mut parts = Vec::new();
    for segment in raw.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return Err("path escapes the project root".to_string());
                }
            }
            _ => parts.push(segment),
        }
    }
    if parts.is_empty() {
        return Err("path is empty".to_string());
    }
    Ok(parts.join("/"))
}

#[derive(Debug, PartialEq)]
struct SensitivePath {
    path: String,
    directory: bool,
}

fn sensitive_paths_from_text(text: &str) -> std::result::Result<Vec<SensitivePath>, String> {
    let mut in_section = false;
    let mut found_heading = false;
    let mut entries = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed == "## Sensitive paths" {
            if found_heading {
                return Err("duplicate ## Sensitive paths heading".to_string());
            }
            found_heading = true;
            in_section = true;
            continue;
        }
        if in_section && trimmed.starts_with("## ") {
            break;
        }
        if !in_section || !trimmed.starts_with("- `") {
            continue;
        }
        let rest = &trimmed[3..];
        let Some(end) = rest.find('`') else {
            return Err(format!("malformed sensitive entry {trimmed:?}"));
        };
        let raw = &rest[..end];
        let remainder = &rest[end + 1..];
        if raw.is_empty() || !(remainder.is_empty() || remainder.starts_with(':')) {
            return Err(format!("malformed sensitive entry {trimmed:?}"));
        }
        let directory = raw.ends_with('/');
        let path = normalize_project_path(raw)?;
        entries.push(SensitivePath { path, directory });
    }
    if !found_heading {
        return Err("missing ## Sensitive paths".to_string());
    }
    if entries.is_empty() {
        return Err("sensitive-path list is empty".to_string());
    }
    Ok(entries)
}

fn load_sensitive_paths() -> std::result::Result<Vec<SensitivePath>, String> {
    let home = crate::harness::resolve_home_from_env()
        .map_err(|error| format!("cannot resolve harness home for sensitive paths: {error}"))?;
    let path = home.join("HARNESS.md");
    let text = fs::read_to_string(&path)
        .map_err(|error| format!("cannot read sensitive paths from {}: {error}", path.display()))?;
    sensitive_paths_from_text(&text).map_err(|error| format!("{}: {error}", path.display()))
}

fn budget_problems(
    task_id: &str,
    section: &str,
    units: &[Unit],
    allow_sensitive_load: bool,
) -> Vec<String> {
    let (budget, problems) = parse_budget_declaration(task_id, section);
    let Some(budget) = budget else {
        return problems;
    };
    let mut problems = problems;
    let mut graph_turns = "0".to_string();
    for unit in units {
        graph_turns = decimal_add(&graph_turns, &unit.turns);
    }
    if decimal_cmp(&graph_turns, &budget.turns) == std::cmp::Ordering::Greater {
        problems.push(format!(
            "{task_id}: graph turns {graph_turns} exceed Budget turns {}",
            budget.turns
        ));
    }
    let required_children = decimal_add(&budget.reviews, &budget.corrections);
    if decimal_cmp(&budget.children, &required_children) == std::cmp::Ordering::Less {
        problems.push(format!(
            "{task_id}: Budget children must be at least reviews plus corrections"
        ));
    }
    if budget.mode == "standard" {
        return problems;
    }
    if units.len() != 1 {
        problems.push(format!("{task_id}: focused mode requires exactly one graph unit"));
    }
    for (key, value, limit) in [
        ("children", budget.children.as_str(), "4"),
        ("turns", budget.turns.as_str(), "40"),
        ("minutes", budget.minutes.as_str(), "30"),
        ("corrections", budget.corrections.as_str(), "1"),
    ] {
        if decimal_cmp(value, limit) == std::cmp::Ordering::Greater {
            problems.push(format!("{task_id}: focused {key}={value} exceeds {limit}"));
        }
    }
    if budget.reviews != "2" {
        problems.push(format!(
            "{task_id}: focused reviews must be 2 (plan and diff)"
        ));
    }
    if !problems.is_empty() || !allow_sensitive_load {
        return problems;
    }
    let sensitive = match load_sensitive_paths() {
        Ok(paths) => paths,
        Err(error) => {
            problems.push(format!("{task_id}: {error}"));
            return problems;
        }
    };
    for unit in units {
        for file in &unit.files {
            let normalized = match normalize_project_path(file) {
                Ok(path) => path,
                Err(error) => {
                    problems.push(format!(
                        "{task_id}: focused mode refuses invalid file {file}: {error}"
                    ));
                    continue;
                }
            };
            let refused = sensitive.iter().any(|entry| {
                normalized == entry.path
                    || (entry.directory && normalized.starts_with(&format!("{}/", entry.path)))
            });
            if refused {
                problems.push(format!(
                    "{task_id}: focused mode refuses sensitive file {file}; use standard mode"
                ));
            }
        }
    }
    problems
}

/// Plan-graph and plan-section lint over the task file text.
pub fn check_plan(task_id: &str, task_text: &str) -> Vec<String> {
    let (units, mut problems) = parse_plan_graph(task_id, task_text);
    let Some(section) = plan_section(task_text) else {
        problems.push(format!(
            "{task_id}: missing ## Implementation Plan section; add the plan and its Done when: line"
        ));
        return problems;
    };
    problems.extend(done_when_problems(task_id, &section));
    problems.extend(placeholder_problems(task_id, &section));
    let allow_sensitive_load = problems.is_empty();
    problems.extend(budget_problems(
        task_id,
        &section,
        &units,
        allow_sensitive_load,
    ));
    problems
}

fn mermaid_id(phase: &str) -> String {
    phase.replace('-', "_")
}

pub fn graph_payload(marks: &[MarkRecord], task_id: &str) -> serde_json::Value {
    let mut sorted = marks.to_vec();
    sort_task_marks(&mut sorted);
    let nodes: Vec<Value> = LINEAR_PHASES
        .iter()
        .enumerate()
        .map(|(index, phase)| {
            let step = (index + 1) as u32;
            let title = workflow_node(phase)
                .map(|(_, title)| title)
                .unwrap_or("");
            let reached = sorted
                .iter()
                .any(|mark| mark.phase.as_str() == *phase);
            let status = sorted
                .iter()
                .rev()
                .find(|mark| mark.phase.as_str() == *phase)
                .and_then(|mark| mark.status.clone());
            json!({
                "phase": phase,
                "step": step,
                "title": title,
                "reached": reached,
                "status": status,
            })
        })
        .collect();
    let edges: Vec<Value> = LINEAR_PHASES
        .windows(2)
        .map(|pair| json!({"from": pair[0], "to": pair[1]}))
        .collect();
    let mermaid = graph_mermaid(&sorted, task_id);
    json!({
        "task": task_id,
        "nodes": nodes,
        "edges": edges,
        "mermaid": mermaid,
    })
}

pub fn graph_mermaid(marks: &[MarkRecord], task_id: &str) -> String {
    let mut sorted = marks.to_vec();
    sort_task_marks(&mut sorted);
    let mut lines = vec![
        "flowchart LR".to_string(),
        format!("  %% task {task_id}"),
    ];
    for phase in LINEAR_PHASES.iter().copied() {
        let id = mermaid_id(phase);
        let title = workflow_node(phase).map(|(_, title)| title).unwrap_or("");
        lines.push(format!("  {id}[\"{phase}: {title}\"]"));
    }
    for pair in LINEAR_PHASES.windows(2) {
        lines.push(format!(
            "  {} --> {}",
            mermaid_id(pair[0]),
            mermaid_id(pair[1])
        ));
    }
    lines.push("  classDef reached fill:#d7f5d7,stroke:#2e7d32".to_string());
    let reached: Vec<String> = LINEAR_PHASES
        .iter()
        .filter(|phase| sorted.iter().any(|mark| mark.phase.as_str() == **phase))
        .map(|phase| mermaid_id(phase))
        .collect();
    if !reached.is_empty() {
        lines.push(format!("  class {} reached", reached.join(",")));
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_sensitive_path_list_reads_back_all_ten_entries() {
        let entries = sensitive_paths_from_text(include_str!("../harness/HARNESS.md"))
            .expect("real sensitive-path section parses");
        let expected = vec![
            SensitivePath { path: "harness/contract.md".into(), directory: false },
            SensitivePath { path: "harness/HARNESS.md".into(), directory: false },
            SensitivePath { path: "harness/agents".into(), directory: true },
            SensitivePath { path: "harness/playbooks".into(), directory: true },
            SensitivePath { path: "harness/skills".into(), directory: true },
            SensitivePath { path: "harness/templates/task.md".into(), directory: false },
            SensitivePath { path: "src/cli.rs".into(), directory: false },
            SensitivePath { path: "src/roles.rs".into(), directory: false },
            SensitivePath { path: "docs/design.md".into(), directory: false },
            SensitivePath { path: "docs/harness-engineering.md".into(), directory: false },
        ];
        assert_eq!(entries, expected);
        for entry in entries {
            assert!(
                Path::new(env!("CARGO_MANIFEST_DIR")).join(&entry.path).exists(),
                "sensitive path exists: {}",
                entry.path
            );
        }
    }

    #[test]
    fn sensitive_path_grammar_is_section_local_and_fail_closed() {
        let text = "Prose outside `not/a/path`.\n## Sensitive paths\n- `src/cli.rs`\n- `harness/agents/`: owner read\n## Settled\n- `docs/ignored.md`\n";
        assert_eq!(
            sensitive_paths_from_text(text).expect("section-local entries"),
            vec![
                SensitivePath { path: "src/cli.rs".into(), directory: false },
                SensitivePath { path: "harness/agents".into(), directory: true },
            ]
        );
        for malformed in [
            "- `src/cli.rs`\n",
            "## Sensitive paths\n## Settled\n",
            "## Sensitive paths\n- ``\n",
            "## Sensitive paths\n- `src/cli.rs` trailing\n",
            "## Sensitive paths\n- `src/cli.rs\n",
            "## Sensitive paths\n- `/src/cli.rs`\n",
            "## Sensitive paths\n- `../src/cli.rs`\n",
            "## Sensitive paths\n- `src/cli.rs`\n## Sensitive paths\n- `src/roles.rs`\n",
        ] {
            assert!(
                sensitive_paths_from_text(malformed).is_err(),
                "malformed list rejected: {malformed:?}"
            );
        }
    }

    #[test]
    fn focused_path_normalization_is_lexical_and_root_confined() {
        for alias in [
            "src/cli.rs",
            "./src/cli.rs",
            "src//cli.rs",
            "src/./cli.rs",
            "src/../src/cli.rs",
            "src/cli.rs/",
        ] {
            assert_eq!(
                normalize_project_path(alias).as_deref(),
                Ok("src/cli.rs"),
                "alias: {alias}"
            );
        }
        for invalid in ["", "/", "/src/cli.rs", "../src/cli.rs", "src/../../cli.rs", ".", "src/.."] {
            assert!(
                normalize_project_path(invalid).is_err(),
                "invalid project path rejected: {invalid:?}"
            );
        }
    }

    #[test]
    fn decimal_budget_math_has_no_fixed_width_overflow() {
        assert_eq!(canonical_positive_int("00020").as_deref(), Some("20"));
        assert_eq!(canonical_positive_int("000"), None);
        assert_eq!(
            decimal_add("18446744073709551615", "1"),
            "18446744073709551616"
        );
        assert_eq!(
            decimal_add("99999999999999999999", "1"),
            "100000000000000000000"
        );
        assert_eq!(
            decimal_cmp("100000000000000000000", "99999999999999999999"),
            std::cmp::Ordering::Greater
        );
    }
}

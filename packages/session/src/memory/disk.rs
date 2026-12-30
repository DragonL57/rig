//! The JSON Lines file a memory store appends to, and its errors.

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::entry::Entry;

/// A line in the store's file: old lines are never changed (K8's habit).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum Line {
    /// A memory, new or replacing one with the same key.
    Entry(Entry),
    /// A memory read at `at`, which keeps it from expiring.
    Use { key: String, at: u64 },
    /// A memory retired at `at`, with why.
    Retire { key: String, at: u64, why: String },
}

/// What reading or writing the store came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// The folder or file could not be read.
    Unreadable(String),
    /// A line could not be appended.
    Unwritable(String),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unreadable(why) => write!(f, "memory could not be read: {why}"),
            Self::Unwritable(why) => write!(f, "memory could not be written: {why}"),
        }
    }
}

impl std::error::Error for Failure {}

/// Where the store's one file lives.
pub(crate) fn file(dir: &Path) -> std::path::PathBuf {
    dir.join("memory.jsonl")
}

/// Read every whole line, leaving one a crash cut short out (as the session journal does, K8).
pub(crate) fn read(dir: &Path) -> Result<Vec<Line>, Failure> {
    let path = file(dir);
    let opened = match File::open(&path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
        Err(error) => return Err(Failure::Unreadable(error.to_string())),
    };
    let mut lines = vec![];
    for line in BufReader::new(opened).lines() {
        let Ok(line) = line else { continue };
        if let Ok(decoded) = serde_json::from_str::<Line>(&line) {
            lines.push(decoded);
        }
    }
    Ok(lines)
}

/// Append one line, creating the folder as needed.
pub(crate) fn append(dir: &Path, line: &Line) -> Result<(), Failure> {
    fs::create_dir_all(dir).map_err(|error| Failure::Unwritable(error.to_string()))?;
    let mut text =
        serde_json::to_string(line).map_err(|error| Failure::Unwritable(error.to_string()))?;
    text.push('\n');
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
        .open(file(dir))
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .map_err(|error| Failure::Unwritable(error.to_string()))
}

/// Fold all lines into the live entries, by key, and when each was last used.
pub(crate) fn live(lines: &[Line]) -> (Vec<Entry>, std::collections::HashMap<String, u64>) {
    let mut entries: std::collections::HashMap<String, Entry> = std::collections::HashMap::new();
    let mut used: std::collections::HashMap<String, u64> = std::collections::HashMap::new();
    let mut retired: std::collections::HashSet<String> = std::collections::HashSet::new();
    for line in lines {
        match line {
            Line::Entry(entry) => {
                retired.remove(&entry.key);
                used.entry(entry.key.clone())
                    .and_modify(|at| *at = (*at).max(entry.last_used))
                    .or_insert(entry.last_used);
                entries.insert(entry.key.clone(), entry.clone());
            }
            Line::Use { key, at } => {
                used.entry(key.clone())
                    .and_modify(|was| *was = (*was).max(*at))
                    .or_insert(*at);
            }
            Line::Retire { key, .. } => {
                retired.insert(key.clone());
                entries.remove(key);
            }
        }
    }
    let mut out: Vec<Entry> = entries.into_values().collect();
    for entry in &mut out {
        if let Some(at) = used.get(&entry.key) {
            entry.last_used = *at;
        }
    }
    (out, used)
}

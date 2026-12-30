//! What one memory line holds, and how a scope decides who may see it.

use serde::{Deserialize, Serialize};

/// What a line is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Something true about the world.
    Fact,
    /// A rule the team follows.
    Rule,
    /// How to do something.
    Skill,
}

impl Kind {
    /// Weight when nothing in a query distinguishes two entries.
    pub(crate) fn weight(self) -> u8 {
        match self {
            Self::Rule => 3,
            Self::Skill => 2,
            Self::Fact => 1,
        }
    }
}

/// Who the line came from: only the person's own may become a rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    /// The person said it.
    Person,
    /// Observed in a finished job.
    Observed,
    /// Read from outside: web, files, another agent (C5).
    External,
}

/// Who the line is valid for: a permission filter before any search (C5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    /// Everyone.
    Global,
    /// One repository or directory.
    Workspace(String),
    /// One session.
    Session(String),
}

impl Scope {
    /// Whether a memory held in `self` is a candidate for a run in `asked`.
    pub(crate) fn allows(&self, asked: &Self) -> bool {
        match (&self, asked) {
            (Self::Global, _) => true,
            (Self::Workspace(a), Self::Workspace(b)) => a == b,
            (Self::Session(a), Self::Session(b)) => a == b,
            _ => false,
        }
    }
}

/// One line the parent supplies at the end of a job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lesson {
    /// Stable key, by which a later line replaces this one.
    pub key: String,
    pub kind: Kind,
    pub text: String,
    pub source: String,
    pub origin: Origin,
}

/// One stored memory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub key: String,
    pub kind: Kind,
    pub text: String,
    pub source: String,
    pub date: u64,
    pub scope: Scope,
    pub origin: Origin,
    /// When it was last read or written, for expiry.
    pub last_used: u64,
    /// Importance within its kind.
    pub importance: u8,
}

impl Entry {
    /// Build one from a lesson at `date` in `scope`.
    pub(crate) fn of(lesson: Lesson, scope: &Scope, date: u64) -> Self {
        let importance = lesson.kind.weight();
        Self {
            key: lesson.key,
            kind: lesson.kind,
            text: lesson.text,
            source: lesson.source,
            date,
            scope: scope.clone(),
            origin: lesson.origin,
            last_used: date,
            importance,
        }
    }

    /// How well `query` matches this line, by whole words in its text and source.
    pub(crate) fn relevance(&self, query: &str) -> usize {
        let hay = format!("{} {}", self.text, self.source).to_lowercase();
        query
            .split_whitespace()
            .map(str::to_lowercase)
            .filter(|word| !word.is_empty() && hay.contains(word))
            .count()
    }
}

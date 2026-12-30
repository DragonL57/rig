//! Cross-run memory as plain files with a source, a date and a scope.

mod disk;
mod entry;
mod maintain;

pub use disk::Failure;
pub use entry::{Entry, Kind, Lesson, Origin, Scope};

use std::path::PathBuf;

use disk::Line;

/// How many lines one end-of-job step writes (one or two learned lines).
const MAX_LESSONS: usize = 2;

/// What a write or a maintenance pass came to.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Keys written.
    pub written: Vec<String>,
    /// Keys refused or retired, with why.
    pub changed: Vec<String>,
}

/// A plain-file store under a folder of the person's own.
pub struct Store {
    dir: PathBuf,
}

impl Store {
    /// Use `dir` as the store's folder; a test gives its own temporary one (C2).
    pub fn at(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// The rules in force for `scope`, loaded before the first step (C4).
    pub fn rules_for(&self, scope: &Scope) -> Vec<Entry> {
        let Ok(lines) = disk::read(&self.dir) else {
            return vec![];
        };
        let (live, _) = disk::live(&lines);
        let mut rules: Vec<Entry> = live
            .into_iter()
            .filter(|entry| entry.kind == Kind::Rule && entry.scope.allows(scope))
            .collect();
        rules.sort_unstable_by(|a, b| b.date.cmp(&a.date).then_with(|| a.key.cmp(&b.key)));
        let at = now();
        for entry in &rules {
            let _ = self.touch(&entry.key, at);
        }
        rules
    }

    /// Entries a search in `scope` may read, in relevance, importance and recency order.
    pub fn search(&self, scope: &Scope, query: &str) -> Vec<Entry> {
        let Ok(lines) = disk::read(&self.dir) else {
            return vec![];
        };
        let (mut live, _) = disk::live(&lines);
        live.retain(|entry| entry.scope.allows(scope));
        if !query.trim().is_empty() {
            live.retain(|entry| entry.relevance(query) > 0);
        }
        live.sort_unstable_by(|a, b| {
            b.relevance(query)
                .cmp(&a.relevance(query))
                .then_with(|| b.importance.cmp(&a.importance))
                .then_with(|| b.date.cmp(&a.date))
                .then_with(|| a.key.cmp(&b.key))
        });
        let at = now();
        for entry in &live {
            let _ = self.touch(&entry.key, at);
        }
        live
    }

    /// Write one or two lessons that would have saved time, with their source and scope.
    pub fn write_once(
        &self,
        scope: &Scope,
        date: u64,
        lessons: &[Lesson],
    ) -> Result<Report, Failure> {
        let mut report = Report::default();
        for lesson in lessons.iter().take(MAX_LESSONS) {
            if lesson.kind == Kind::Rule && lesson.origin == Origin::External {
                report.changed.push(format!(
                    "{}: external content cannot become a rule",
                    lesson.key
                ));
                continue;
            }
            disk::append(
                &self.dir,
                &Line::Entry(Entry::of(lesson.clone(), scope, date)),
            )?;
            report.written.push(lesson.key.clone());
        }
        Ok(report)
    }

    /// Retire unused entries past `max_age` and consolidate `consolidate` into one entry.
    pub fn maintain(
        &self,
        now: u64,
        max_age: u64,
        scope: &Scope,
        consolidate: &[String],
    ) -> Result<Report, Failure> {
        maintain::run(&self.dir, now, max_age, Some(scope), consolidate)
    }

    /// Maintain every scope: expiry and consolidation are maintenance, not a read (F4).
    pub fn maintain_all(
        &self,
        now: u64,
        max_age: u64,
        consolidate: &[String],
    ) -> Result<Report, Failure> {
        maintain::run(&self.dir, now, max_age, None, consolidate)
    }

    /// Record a read at `at`, so maintenance does not expire an entry that is still in use.
    pub fn touch(&self, key: &str, at: u64) -> Result<(), Failure> {
        disk::append(
            &self.dir,
            &Line::Use {
                key: key.to_owned(),
                at,
            },
        )
    }
}

/// Unix seconds, for a read's timestamp; no clock is a reason to fail a memory read.
fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[cfg(test)]
#[path = "memory_tests.rs"]
mod tests;

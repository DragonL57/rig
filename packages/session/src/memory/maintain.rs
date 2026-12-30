//! Maintenance: retiring unused entries and turning similar ones into one rule.

use std::path::Path;

use super::Failure;
use super::Report;
use super::disk::{self, Line};
use super::entry::{Entry, Kind, Origin, Scope};

/// Retire entries in `scope` (or every scope when `None`) unused for more than `max_age` seconds,
/// and consolidate the entries named by `consolidate` into one line with today's date.
pub(crate) fn run(
    dir: &Path,
    now: u64,
    max_age: u64,
    scope: Option<&Scope>,
    consolidate: &[String],
) -> Result<Report, Failure> {
    let lines = disk::read(dir)?;
    let (live, _) = disk::live(&lines);
    let mut report = Report::default();
    for entry in &live {
        if !included(entry, scope) {
            continue;
        }
        if now.saturating_sub(entry.last_used) > max_age {
            let why = "unused past its expiry".to_owned();
            disk::append(
                dir,
                &Line::Retire {
                    key: entry.key.clone(),
                    at: now,
                    why,
                },
            )?;
            report.changed.push(format!("{}: retired", entry.key));
        }
    }
    let mut group: Vec<&Entry> = live
        .iter()
        .filter(|entry| consolidate.contains(&entry.key) && included(entry, scope))
        .collect();
    group.sort_unstable_by(|a, b| a.key.cmp(&b.key));
    if group.len() > 1 {
        if group.iter().any(|entry| entry.origin == Origin::External) {
            report
                .changed
                .push("external content cannot be consolidated".into());
        } else if !group.iter().all(|entry| entry.scope == group[0].scope) {
            report
                .changed
                .push("entries from different scopes cannot be consolidated".into());
        } else {
            let merged = consolidate_entry(&group, now);
            disk::append(dir, &Line::Entry(merged.clone()))?;
            report.written.push(merged.key);
            for entry in &group {
                disk::append(
                    dir,
                    &Line::Retire {
                        key: entry.key.clone(),
                        at: now,
                        why: "consolidated".to_owned(),
                    },
                )?;
                report.changed.push(format!("{}: consolidated", entry.key));
            }
        }
    }
    Ok(report)
}

/// Whether `entry` falls under the maintenance scope, when one is given.
fn included(entry: &Entry, scope: Option<&Scope>) -> bool {
    scope.is_none_or(|scope| entry.scope.allows(scope))
}

/// Turn a group of similar entries into one line with their sources and today's date. Observed
/// material stays a fact; only a group the person themselves supplied becomes a rule (C5).
fn consolidate_entry(group: &[&Entry], now: u64) -> Entry {
    let key = format!("consolidated:{}", group[0].key);
    let text = group
        .iter()
        .map(|entry| entry.text.as_str())
        .collect::<Vec<_>>()
        .join("; ");
    let source = group
        .iter()
        .map(|entry| entry.source.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let (kind, origin) = if group.iter().all(|entry| entry.origin == Origin::Person) {
        (Kind::Rule, Origin::Person)
    } else {
        (Kind::Fact, Origin::Observed)
    };
    Entry {
        key,
        kind,
        text,
        source,
        date: now,
        scope: group[0].scope.clone(),
        origin,
        last_used: now,
        importance: kind.weight(),
    }
}

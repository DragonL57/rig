//! `rig memory`: plain-file cross-run memory, reached through `bash` without a new tool (A6, B1).

use std::fmt::Write as _;

use session::memory::{Kind, Origin, Scope, Store};

use crate::cli::{MemoryArgs, MemoryCommand};
use crate::error::{self, Failure};
use crate::exit;

/// Run the memory command, returning its exit code.
pub(crate) fn run(args: &MemoryArgs) -> Result<i32, Failure> {
    let dir = provider_kit::store::path(crate::app::APP, "memory")
        .ok_or_else(|| Failure::Environment("no config folder for memory".into()))?;
    let store = Store::at(dir);
    match &args.command {
        MemoryCommand::Rules { workspace } => {
            let scope = scope(workspace.as_deref(), None);
            let mut out = String::new();
            for entry in store.rules_for(&scope) {
                let _ = writeln!(out, "{}: {}", entry.key, entry.text);
            }
            error::print(&out)?;
        }
        MemoryCommand::Search {
            query,
            workspace,
            session,
        } => {
            let scope = scope(workspace.as_deref(), session.as_deref());
            let mut out = String::new();
            for entry in store.search(&scope, query) {
                let _ = writeln!(
                    out,
                    "{} ({:?}, {}): {}",
                    entry.key, entry.kind, entry.source, entry.text
                );
            }
            error::print(&out)?;
        }
        MemoryCommand::Write {
            key,
            text,
            kind,
            origin,
            source,
            workspace,
            session,
        } => {
            let kind = match kind.as_str() {
                "fact" => Kind::Fact,
                "rule" => Kind::Rule,
                "skill" => Kind::Skill,
                other => return Err(Failure::Usage(format!("unknown memory kind `{other}`"))),
            };
            let origin = match origin.as_str() {
                "person" => Origin::Person,
                "observed" => Origin::Observed,
                "external" => Origin::External,
                other => return Err(Failure::Usage(format!("unknown memory origin `{other}`"))),
            };
            let report = store
                .write_once(
                    &scope(workspace.as_deref(), session.as_deref()),
                    crate::clock::now(),
                    &[session::memory::Lesson {
                        key: key.clone(),
                        kind,
                        text: text.clone(),
                        source: source.clone(),
                        origin,
                    }],
                )
                .map_err(|error| Failure::Environment(error.to_string()))?;
            if report.written.is_empty() {
                return Err(Failure::Usage(report.changed.join("; ")));
            }
            error::print(&format!("saved {key}\n"))?;
        }
        MemoryCommand::Maintain { max_age } => {
            let report = store
                .maintain_all(crate::clock::now(), *max_age, &[])
                .map_err(|error| Failure::Environment(error.to_string()))?;
            let mut out = String::new();
            for line in report.changed {
                let _ = writeln!(out, "{line}");
            }
            error::print(&out)?;
        }
    }
    Ok(exit::OK)
}

/// The scope a search or rules read is allowed in (never another workspace's or session's).
fn scope(workspace: Option<&str>, session: Option<&str>) -> Scope {
    match (workspace, session) {
        (Some(workspace), _) => Scope::Workspace(workspace.to_string()),
        (None, Some(session)) => Scope::Session(session.to_string()),
        (None, None) => Scope::Global,
    }
}

#[cfg(test)]
#[path = "memory_tests.rs"]
mod tests;

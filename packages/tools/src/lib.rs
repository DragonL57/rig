//! The tools, one module each. A tool implements the agent's tool protocol
//! (`contracts::tool::Tool`); it knows nothing of the agent or the models. A tool with
//! an effect outside the conversation (a changed file, a command) asks a `contracts::gate::Gate`
//! first.
//! - [`workspace`]: the directory the tools work in: where paths resolve, where files may
//!   change.
//! - [`fs`]: files changed, with `apply_patch`.
//! - [`shell`]: `bash`: a command run in the workspace, its exit code and its output; the model
//!   reads, searches and runs the checks with it. The app starts its own commands the same way (a
//!   monitor's, a short query).
//! - [`mcp`]: the session's MCP servers (an editor's, a plugin's), reached through an action of
//!   `bash`.
//! - [`private`]: a folder that is the person's alone, for what the tools and the app keep.
//! - [`shelf`]: long texts kept for the model to read again, for a day.
//! - [`seen`]: what a model sees of what the others give it: pictures and PDFs, known by their bytes.
//! - [`ask`]: questions to the person (`contracts::person::Person`), who answers in the app.
//! - [`websearch`]: `web_search`, `web_fetch` and `find_similar`, Exa tools through the web port
//!   and gate (B1a).

use contracts::tool::ToolError;

pub mod ask;
pub mod fs;
pub mod mcp;
pub mod private;
pub mod seen;
pub mod shelf;
pub mod shell;
pub mod websearch;
pub mod workspace;

#[cfg(test)]
mod testing;

/// The person's home directory: `HOME`, or `USERPROFILE`, which Windows sets instead.
pub fn home() -> Option<std::path::PathBuf> {
    let set = |name| std::env::var_os(name).filter(|home| !home.is_empty());
    set("HOME").or_else(|| set("USERPROFILE")).map(Into::into)
}

/// A gate's refusal, as the model reads it, so it can try another way.
fn refused(reason: &str) -> ToolError {
    ToolError::Failed(format!("not allowed: {reason}"))
}

/// `mutex`, locked even if a holder panicked: what it guards is plain data, still usable, and a
/// tool fails its call rather than the process.
fn lock<T>(mutex: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

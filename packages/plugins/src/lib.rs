//! Agent Plugins, version 1.1.0, as rig is a client of them (ARCHITECTURE.md G1-G7): a plugin
//! folder read and checked ([`load`]), what it brings (its skills, its MCP servers, stdio
//! and Streamable HTTP, its hooks' handlers), the input each hook event is given ([`input`]) and what a handler's output
//! comes to ([`answer`]). It runs nothing: the app starts the servers and the handlers, as it
//! starts every process (R10), and checks JSON against the specification's schemas through
//! [`Check`], with the library it names (P8).
//!
//! A plugin that fails its manifest is rejected whole; a component type, a server, a handler or a
//! skill that fails is skipped alone; each is reported ([`Problem`]) and the rest loads (G7).

// S5: this crate calls no operating system, so the compiler holds it to no `unsafe`.
#![forbid(unsafe_code)]

pub mod answer;
mod check;
mod expand;
mod hooks;
pub mod input;
mod manifest;
mod mcp;
mod place;
mod skills;

use std::path::{Path, PathBuf};

pub use check::{Check, Definition, HANDLER, HOOKS, MANIFEST, MCP, SERVER};
pub use hooks::{Event, Handler};
pub use mcp::{Server, Transport};
pub use place::Program;
pub use skills::Skill;

/// A plugin that loaded, and what of it did.
#[derive(Debug, Clone)]
pub struct Plugin {
    /// Its name, from `plugin.json`.
    pub name: String,
    /// Its folder, filesystem-resolved: `PLUGIN_ROOT`.
    pub root: PathBuf,
    /// The folder of its own that rig keeps across its updates, made: `PLUGIN_DATA`.
    pub data: PathBuf,
    pub skills: Vec<Skill>,
    /// Its MCP servers, stdio and Streamable HTTP, each under its key in `mcpServers`.
    pub servers: Vec<Server>,
    /// Its hook handlers, each with the event it runs on, in the order `hooks.json` lists them.
    pub handlers: Vec<(Event, Handler)>,
}

/// Something of a plugin that did not load, or was ignored: where, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub path: PathBuf,
    pub what: String,
}

/// The plugins in `dirs`, in that order, each with a data folder under `data_home` (made there),
/// checked with `check`; and every problem found.
pub fn load(dirs: &[PathBuf], data_home: &Path, check: &dyn Check) -> (Vec<Plugin>, Vec<Problem>) {
    let mut problems = vec![];
    let mut plugins: Vec<Plugin> = vec![];
    for dir in dirs {
        let mut report = |path: &Path, what: String| {
            problems.push(Problem {
                path: path.to_path_buf(),
                what,
            });
        };
        let Some(plugin) = one(dir, data_home, check, &mut report) else {
            continue;
        };
        if plugins.iter().any(|loaded| loaded.root == plugin.root) {
            continue;
        }
        plugins.push(plugin);
    }
    (plugins, problems)
}

/// The data folder's name of the plugin `name` installed at `root`: one per installed instance
/// (§9.1), so two plugins of one name never share it, and the same while it stays where it is.
fn instance(name: &str, root: &Path) -> String {
    // FNV-1a: a hash that stays the same from one build of rig to the next.
    let hash = (root.as_os_str().as_encoded_bytes().iter())
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
        });
    format!("{name}-{hash:016x}")
}

/// The plugin at `dir`, or `None` when it is rejected, said to `report`.
fn one(
    dir: &Path,
    data_home: &Path,
    check: &dyn Check,
    report: &mut dyn FnMut(&Path, String),
) -> Option<Plugin> {
    let root = match dunce::canonicalize(dir) {
        Ok(root) if root.is_dir() => root,
        Ok(_) => {
            report(dir, "not loaded: it is not a folder".into());
            return None;
        }
        Err(error) => {
            report(dir, format!("not loaded: {error}"));
            return None;
        }
    };
    let mut notes = vec![];
    let name = match manifest::read(&root, check, &mut notes) {
        Ok(name) => name,
        Err(why) => {
            // What the manifest had beside the violation is said too (§5.2).
            for note in notes {
                report(&root, note);
            }
            report(&root, format!("not loaded: {why}"));
            return None;
        }
    };
    let data = data_home.join(instance(&name, &root));
    // Its stdio servers and hooks are given the data folder (§9.1): without one they are not
    // loaded, while its skills and remote servers, which run nothing, are (§11.3).
    let made = std::fs::create_dir_all(&data);
    let data = dunce::canonicalize(&data).unwrap_or(data);
    let mut say = |what: String| notes.push(what);
    let skills = skills::read(&root, report);
    let (servers, handlers) = match made {
        Ok(()) => (
            mcp::read(&root, &data, check, &mut say),
            hooks::read(&root, &data, check, &mut say),
        ),
        Err(error) => {
            say(format!(
                "its stdio MCP servers and hooks are not loaded: its data folder cannot be made: {error}"
            ));
            // A remote server runs nothing of the plugin's: it needs no data folder.
            let remote = (mcp::read(&root, &data, check, &mut say).into_iter())
                .filter(|server| matches!(server.transport, Transport::Http { .. }))
                .collect();
            (remote, vec![])
        }
    };
    for note in notes {
        report(&root, note);
    }
    Some(Plugin {
        name,
        root,
        data,
        skills,
        servers,
        handlers,
    })
}

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;

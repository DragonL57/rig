//! `mcp`: a program of the model's over the session's MCP servers, in JavaScript, each server an
//! object there and each of its tools a function (B1). The model is told what each function takes
//! and gives from its first turn, so it writes the whole job as one program, where a call of its own
//! for each step is a turn, and everything a server gives goes through the conversation.

use std::path::Path;
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::AtomicUsize;

use contracts::hooks::Hooks;
use contracts::tool::{Input, Tool, ToolError, ToolOutput, ToolSpec};
use serde_json::Value;

use super::engine::ENGINE;
use super::program::{Ahead, Engine, Places, Program};
use super::{Failure, Servers};
use crate::shell::{self, BashTool, Held, Quiet, Scope};
use crate::workspace::written;

pub(super) const NAME: &str = "mcp";

pub struct Mcp<'a> {
    pub(super) servers: Servers<'a>,
    /// What runs a program's commands, each to its end.
    pub(super) shell: &'a BashTool<'a>,
    /// Around each call a program makes, as around the model's own (G5): all of one program's have
    /// one id, which no other's have.
    pub(super) calls: &'a dyn Hooks,
    /// rig itself, which the engine is.
    pub(super) rig: &'a Path,
    /// Whether the person is being asked something: a program's time does not run then.
    pub(super) asking: &'a (dyn Fn() -> bool + Sync),
    /// The engine of the session's programs, from the first of them on.
    pub(super) engine: Mutex<Option<Engine>>,
    /// The lists its servers gave, and what is called ahead of a program that goes down one.
    pub(super) ahead: Mutex<Ahead>,
    /// Which of the files an answer held each of them is.
    pub(super) places: Mutex<Places>,
    /// How many of them there were.
    pub(super) programs: AtomicUsize,
}

impl<'a> Mcp<'a> {
    #[must_use]
    pub fn new(
        servers: Servers<'a>,
        shell: &'a BashTool<'a>,
        calls: &'a dyn Hooks,
        rig: &'a Path,
        asking: &'a (dyn Fn() -> bool + Sync),
    ) -> Self {
        Self {
            servers,
            shell,
            calls,
            rig,
            asking,
            engine: Mutex::default(),
            ahead: Mutex::default(),
            places: Mutex::default(),
            programs: AtomicUsize::new(0),
        }
    }

    pub const fn servers(&self) -> &Servers<'a> {
        &self.servers
    }
}

/// What the tool is, each sentence measured over several jobs (CLI-036, CLI-040). With the types of
/// what tools give told, a job of 74 calls takes two turns, where finding them out took six. A
/// model that is not told what a program costs spends one on each step: 6 turns, and 3 told so with
/// all that goes into one. A small model awaits its calls one by one: rig makes the next ahead
/// (`ahead`), and a model told never to calls them together. Of the totals a model added up by
/// itself a quarter were wrong. How the sample is written is how programs are: a tight one keeps
/// them short. No server is named here that is not one: a small model called `server.tool` as
/// written.
const TOLD: &str = include_str!("told.md");

impl Tool for Mcp<'_> {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: NAME.into(),
            description: format!("{TOLD}{}", self.servers.pool.told().trim_end()),
            // Any text: a program is read by the engine, which says what is wrong with it.
            input: Input::Text("start: /(.|\\n)+/".into()),
        }
    }

    fn call(&self, arguments: &Value) -> Result<ToolOutput, ToolError> {
        let program = arguments
            .as_str()
            .filter(|program| !program.trim().is_empty());
        let program = program.ok_or_else(|| super::failed("write the program as text"))?;
        Program::new(self).run(program)
    }
}

impl Mcp<'_> {
    /// The engine's process, made and not started: confined as a command that only reads is, where
    /// the system can. Where it cannot the engine runs all the same: the language it runs has no way
    /// to the system in it, and the sandbox is a second wall.
    pub(super) fn launched(&self) -> Result<(Command, Held), Failure> {
        if cfg!(windows) {
            let mut engine = Command::new(self.rig);
            engine.arg(ENGINE);
            return Ok((engine, Held::default()));
        }
        // What keeps it from starting, or breaks it, comes where its own words do.
        let engine = shell::argv(&written(self.rig), &[ENGINE.to_owned()]);
        let script = format!("exec {engine} 2>&1");
        let scope = match shell::confines() {
            true => Scope::ReadOnly,
            false => Scope::Open,
        };
        let (workspace, hidden) = (self.servers.workspace, (self.servers.hidden)());
        shell::scoped_writing(&script, scope, workspace, &hidden, Quiet::Off, &[])
            .map_err(|_private| Failure::Broken("the program's engine could not be confined"))
    }
}

#[cfg(test)]
#[path = "tool_tests.rs"]
mod tests;

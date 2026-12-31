//! What a program asks for, done: a call of a server's tool, a command, what is known of the tools.

use std::fmt::Write as _;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;

use contracts::chat::ToolCall;
use contracts::gate::{Effect, Gate, Verdict};
use contracts::tool::{ToolError, ToolOutput};
use serde_json::{Map, Value, json};

use super::ahead::{Noted, Read, Slot};
use super::data::{data, fault, numbered};
use super::{Program, What};
use crate::mcp::Servers;
use crate::mcp::known::Known;
use crate::mcp::pool::{Entry, ROOM};
use crate::mcp::reply::MARK;
use crate::mcp::tool::NAME;
use crate::shell::{self, Undone};

/// The gate as a call made ahead meets it: what a person would be asked about is refused.
struct Unasked<'g>(&'g dyn Gate);

impl Gate for Unasked<'_> {
    fn check(&self, effect: Effect) -> Verdict {
        let settled = self.0.settled(effect);
        settled.unwrap_or_else(|| Verdict::Deny("the person would be asked".into()))
    }
}

impl Program<'_> {
    /// What the program asks for, `what`, as a call that only reads: none where it may do more, and
    /// then nothing called ahead is of use any longer.
    pub(super) fn noted(&self, what: &What, alone: bool) -> Option<(Read, Noted)> {
        let read = match what {
            What::Types(_) => return None,
            What::Sh { .. } | What::Read { .. } => None,
            What::Call {
                server,
                tool,
                arguments,
            } => self.mcp.servers.pool.called(server).and_then(|entry| {
                let reads = |tool: &str| entry.known(|known| known.reads(tool));
                let tool = entry.known(|known| known.tool(tool).map(str::to_owned));
                Some(Read {
                    server: server.clone(),
                    tool: tool.filter(|tool| reads(tool))?,
                    arguments: arguments.as_object()?.clone(),
                })
            }),
        };
        let mut ahead = crate::lock(&self.mcp.ahead);
        let Some(read) = read else {
            ahead.changed();
            return None;
        };
        let noted = ahead.asked(&read, alone);
        Some((read, noted))
    }

    /// `read` called before the program asks for it, its answer put in `slot`: as one it asks for is,
    /// but that nobody is asked about it, and that it is given up as the program ends.
    pub(super) fn ahead(&self, read: &Read, slot: &Slot) {
        if !slot.begin() {
            return;
        }
        let gate = Unasked(self.mcp.servers.gate);
        let over = || (self.mcp.servers.stopped)() || self.todo.closed();
        let servers = Servers {
            gate: &gate,
            stopped: &over,
            ..self.mcp.servers
        };
        let arguments = Value::Object(read.arguments.clone());
        let call = || {
            let gave = self.call(&servers, &read.server, &read.tool, arguments);
            gave.inspect(|data| self.gave(read, slot.turn, data))
        };
        // Whatever becomes of it, who waits for it is told (W8).
        let gave = match catch_unwind(AssertUnwindSafe(call)) {
            Ok(Ok(data)) => Some(data),
            // The tool says why to the program itself, if it comes to ask for it.
            Ok(Err(Undone::Failed(_))) => None,
            Ok(Err(Undone::Refused(_) | Undone::Unknown(_))) | Err(_) => {
                crate::lock(&self.mcp.ahead).halt();
                None
            }
        };
        slot.fill(gave);
    }

    /// `read`, the call of `turn`, gave `data`, which may lead to more.
    fn gave(&self, read: &Read, turn: u64, data: &Value) {
        crate::lock(&self.mcp.ahead).gave(read, turn, data);
        self.further();
    }

    /// `what` done; one that only reads is `noted`, and may have been called already.
    pub(super) fn answer(
        &self,
        what: What,
        noted: Option<&(Read, Noted)>,
    ) -> Result<Value, String> {
        let (called, asked, answer) = match what {
            What::Types(of) => {
                let types = self.types(&of).map(Value::from);
                return types.map_err(|why| why.to_string());
            }
            What::Call {
                server,
                tool,
                arguments,
            } => {
                let asked = arguments.to_string();
                let made = noted.and_then(|(_, noted)| noted.made.as_ref());
                let made = made.and_then(|slot| slot.wait(&|| self.todo.closed()));
                let answer = match made {
                    Some(data) => Ok(data),
                    None => {
                        let gave = self.call(&self.mcp.servers, &server, &tool, arguments);
                        if let (Ok(data), Some((read, noted))) = (&gave, noted) {
                            self.gave(read, noted.turn, data);
                        }
                        gave
                    }
                };
                (format!("{server}.{tool}"), asked, answer)
            }
            What::Read { server, uri } => {
                let answer = self.read(&server, &uri);
                (format!("read of {server}"), uri, answer)
            }
            What::Sh {
                command,
                input,
                network,
            } => {
                let answer = self.sh(&command, input.as_deref(), network);
                ("sh".to_owned(), command, answer)
            }
        };
        let mut made = crate::lock(&self.made);
        match &answer {
            Ok(_) => made.done(called),
            Err(Undone::Unknown(_)) => made.unknown(&called, &asked),
            Err(Undone::Refused(_) | Undone::Failed(_)) => {}
        }
        drop(made);
        answer.map_err(|why| why.to_string())
    }

    fn call(
        &self,
        servers: &Servers<'_>,
        alias: &str,
        called: &str,
        arguments: Value,
    ) -> Result<Value, Undone> {
        let failed = |why: String| Undone::Failed(why);
        let entry =
            (servers.pool.called(alias)).ok_or_else(|| failed("there is no such server".into()))?;
        let Value::Object(mut arguments) = arguments else {
            let takes = "takes its arguments as one object";
            return Err(failed(format!("{alias}.{called} {takes}")));
        };
        let tool = self.tool(servers, &entry, called)?;
        entry.known(|known| numbered(&mut arguments, known.takes(&tool)));
        let result = self.asks(servers, &entry, &tool, &arguments)?;
        if result.to_string().contains(MARK) {
            crate::lock(&self.made).redacted();
        }
        crate::lock(&self.mcp.places).came(&format!("{alias}.{called}"), &result);
        let data = data(result);
        entry.gave(&tool, &data);
        Ok(data)
    }

    /// What the server a program calls `alias` has at `uri`, a link it gave.
    fn read(&self, alias: &str, uri: &str) -> Result<Value, Undone> {
        let servers = &self.mcp.servers;
        let gone = || Undone::Failed("there is no such server".into());
        let entry = servers.pool.called(alias).ok_or_else(gone)?;
        let call = json!({"server": entry.server.name, "resource": uri});
        self.hooked(NAME, call, &|| servers.read(&entry, uri), &Value::to_string)
    }

    /// What `tool` of `entry`'s server answers; one that says it failed says why in its own words.
    fn asks(
        &self,
        servers: &Servers<'_>,
        entry: &Entry,
        tool: &str,
        arguments: &Map<String, Value>,
    ) -> Result<Value, Undone> {
        let call = json!({"server": entry.server.name, "tool": tool, "arguments": arguments});
        let run = || servers.ask(entry, tool, arguments);
        let answer = self.hooked(NAME, call, &run, &Value::to_string);
        answer.map_err(|why| match why {
            Undone::Failed(why) => Undone::Failed(match serde_json::from_str::<Value>(&why) {
                Ok(result) if result.is_object() => fault(result),
                Ok(_) | Err(_) => why,
            }),
            other @ (Undone::Refused(_) | Undone::Unknown(_)) => other,
        })
    }

    /// The tool of `entry`'s server a program calls `called`. One not known may be new, or a name the
    /// model made up: the server says, and one that does not list its tools is called by it all the
    /// same.
    fn tool(&self, servers: &Servers<'_>, entry: &Entry, called: &str) -> Result<String, Undone> {
        let named = || entry.known(|known| known.tool(called).map(str::to_owned));
        if let Some(tool) = named() {
            return Ok(tool);
        }
        match self.list(servers, entry) {
            Ok(()) => {}
            Err(why @ Undone::Refused(_)) => return Err(why),
            Err(Undone::Failed(_) | Undone::Unknown(_)) => return Ok(called.to_owned()),
        }
        let alias = &entry.alias;
        named().ok_or_else(|| {
            let tools = entry.known(|known| known.told(alias, ROOM));
            Undone::Failed(format!("{alias} has no tool {called}. It has:\n{tools}"))
        })
    }

    fn sh(&self, command: &str, input: Option<&str>, network: bool) -> Result<Value, Undone> {
        let mut call = json!({"command": shell::whole(command, input)});
        if network {
            call["network"] = json!(true);
        }
        let run = || self.mcp.shell.ran(command, input, network);
        let ran = self.hooked("bash", call, &run, &|ran| ran.report())?;
        // One that failed is thrown with all it said; the program is not told of the rest.
        if ran.code == 0 {
            crate::lock(&self.made).aside(command, &ran.err);
        }
        Ok(json!({"code": ran.code, "stdout": ran.out, "stderr": ran.err}))
    }

    /// The tools of the server `of` names as they are now, every server's for none; or all there is
    /// on the one tool it names (`server.tool`), which may be known without asking.
    fn types(&self, of: &str) -> Result<String, Undone> {
        let (alias, tool) = match of.split_once('.') {
            Some((alias, tool)) => (alias, Some(tool)),
            None => (of, None),
        };
        let entries = self.mcp.servers.pool.entries();
        if let (Some(entry), Some(tool)) = (entries.iter().find(|it| it.alias == alias), tool) {
            let named = match entry.known(|known| known.explained(alias, tool)) {
                Some(known) => return Ok(known),
                None => self.tool(&self.mcp.servers, entry, tool)?,
            };
            let known = entry.known(|known| known.explained(alias, &named));
            return known.ok_or_else(|| Undone::Failed(format!("nothing is known of {of}")));
        }
        let asked: Vec<_> = (entries.iter())
            .filter(|entry| alias.is_empty() || entry.alias == alias)
            .collect();
        if asked.is_empty() {
            let there: Vec<&str> = entries.iter().map(|entry| entry.alias.as_str()).collect();
            let there = there.join(", ");
            let why = format!("there is no server {alias}: there are {there}");
            return Err(Undone::Failed(why));
        }
        let one = asked.len() == 1;
        let mut said = String::new();
        for entry in asked {
            let alias = &entry.alias;
            let known = !entry.known(Known::is_empty);
            match self.list(&self.mcp.servers, entry) {
                Ok(()) => {}
                Err(why) if one && !known => return Err(why),
                Err(why) if known => {
                    let _ = writeln!(said, "({alias} could not be asked now: {why}. As it was:)");
                }
                Err(why) => {
                    let _ = writeln!(said, "({alias} could not be asked: {why})");
                    continue;
                }
            }
            said.push_str(&entry.known(|known| known.told(alias, usize::MAX)));
        }
        Ok(said)
    }

    /// `entry`'s server asked for its tools, which may start it: a call of its own to the hooks.
    fn list(&self, servers: &Servers<'_>, entry: &Entry) -> Result<(), Undone> {
        let run = || servers.list(entry);
        let call = json!({"server": entry.server.name});
        self.hooked(NAME, call, &run, &Value::to_string).map(drop)
    }

    /// `run` done through the hooks, as the call of `name` with `arguments` that it is (G5): what it
    /// gave, told them by `report`; what they add for the model is kept for the end of the program.
    fn hooked<T>(
        &self,
        name: &str,
        arguments: Value,
        run: &dyn Fn() -> Result<T, Undone>,
        report: &dyn Fn(&T) -> String,
    ) -> Result<T, Undone> {
        let call = ToolCall {
            id: self.id.clone(),
            name: name.to_owned(),
            arguments,
        };
        // What came of it, and how that was told: the rest of what comes back is the hooks'.
        let came = Mutex::new(None);
        let outcome = self.mcp.calls.call(&call, &|| {
            let ran = run();
            let told = match &ran {
                Ok(got) => report(got),
                Err(why) => why.to_string(),
            };
            let outcome = match ran {
                Ok(_) => Ok(ToolOutput::from(told.clone())),
                Err(_) => Err(ToolError::Failed(told.clone())),
            };
            *crate::lock(&came) = Some((ran, told));
            outcome
        });
        let said = match outcome {
            Ok(output) => output.report,
            Err(why) => why.to_string(),
        };
        let came = crate::lock(&came).take();
        // Never run: the hooks refused it.
        let Some((ran, told)) = came else {
            return Err(Undone::Refused(said));
        };
        let added = said.strip_prefix(&told).unwrap_or_default();
        crate::lock(&self.made).added(added);
        ran
    }
}

#[cfg(test)]
#[path = "calls_tests.rs"]
mod tests;

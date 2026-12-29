//! The tools a lane's agent is offered, task by task: its own, with `mcp` among them while its
//! session has servers (B1), which a client may give it, or take away, between two tasks.

use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, TryLockError};

use agent::agent::Rules;
use contracts::chat::ToolCall;
use contracts::hooks::{Hooks, Outcome};
use contracts::tool::{Tool, ToolError, ToolSpec};
use tools::mcp::{Mcp, Pool, Servers};

use super::{Base, Lane};
use crate::gate::Refusal;
use crate::lean::Brief;
use crate::output::{Output, logged};
use crate::sync::lock;

pub(crate) struct Offer<'a> {
    mcp: Option<&'a Mcp<'a>>,
    /// The tools of a conversation asked in full, and of a lean one (K10), `mcp` the last of each.
    full: &'a [&'a dyn Tool],
    lean: &'a [&'a dyn Tool],
    /// What was offered last: the agents the session starts are offered the same.
    main: &'a Mutex<Vec<ToolSpec>>,
}

/// What a lane's tools are offered from.
pub(super) struct Offers<'a> {
    base: &'a Base<'a>,
    lane: &'a Lane<'a>,
    pool: Arc<Pool>,
    /// The plugins' hooks around the main agent's calls.
    hooks: Option<&'a dyn Hooks>,
}

impl<'a> Offers<'a> {
    /// With the session's servers `pool`, or the plugins' alone.
    pub(super) fn new(
        base: &'a Base<'a>,
        lane: &'a Lane<'a>,
        pool: Option<Arc<Pool>>,
        hooks: Option<&'a dyn Hooks>,
    ) -> Self {
        Self {
            base,
            lane,
            pool: pool.unwrap_or_else(|| Arc::new(base.shared.plugins.pool())),
            hooks,
        }
    }

    /// `work` done with the lane's `own` tools and the `rest` of the main agent's, which every session
    /// has, in their order; then `ask`, where someone answers, and `mcp`, which each server makes
    /// another: every session reads the prompt up to them from one cache (C4).
    pub(super) fn with<T>(
        &self,
        [own, rest]: [&[&dyn Tool]; 2],
        work: impl FnOnce(Offer<'_>) -> T,
    ) -> T {
        let (base, lane) = (self.base, self.lane);
        let hidden = || lock(lane.hidden).clone();
        let calls = Calls::new(base.output, self.hooks);
        let rig = itself().inspect_err(|why| {
            // Said where it is missed: most sessions have no server.
            if !self.pool.is_empty() {
                let said = "rig: MCP servers cannot be used, as rig does not find its own program";
                base.output.note(&format!("{said}: {why}\n"));
            }
        });
        let asking = || matches!(base.shared.asking.try_lock(), Err(TryLockError::WouldBlock));
        let mcp = rig.as_deref().ok().map(|rig| {
            let servers = Servers {
                pool: &self.pool,
                workspace: &base.shared.workspace,
                gate: base.gate,
                web: &base.shared.web,
                hidden: &hidden,
                stopped: base.stopped,
            };
            Mcp::new(servers, lane.tools.shell(), &calls, rig, &asking)
        });
        let ask = base.shared.asks.then_some(base.ask as &dyn Tool);
        let served = mcp.as_ref().map(|mcp| mcp as &dyn Tool);
        let full = own.iter().chain(rest).copied().chain(ask).chain(served);
        // Without jobs `bash` is an agent's: a command past its time is killed (B9).
        lane.tools.with(|alone| {
            let brief: Vec<Brief> = alone.iter().copied().chain(ask).map(Brief).collect();
            let lean = brief.iter().map(|tool| tool as &dyn Tool).chain(served);
            work(Offer {
                mcp: mcp.as_ref(),
                full: &full.collect::<Vec<_>>(),
                lean: &lean.collect::<Vec<_>>(),
                main: &lane.kit.main,
            })
        })
    }
}

impl<'a> Offer<'a> {
    /// The tools without `mcp`, for a conversation asked by `rules`.
    pub(super) fn own(&self, rules: Rules) -> &'a [&'a dyn Tool] {
        let all = self.all(rules);
        let served = self.mcp.and_then(|_| all.split_last());
        served.map_or(all, |(_, own)| own)
    }

    fn all(&self, rules: Rules) -> &'a [&'a dyn Tool] {
        match rules {
            Rules::Full => self.full,
            Rules::Lean => self.lean,
        }
    }

    /// The tools of the task that starts, the session's local servers started before them, so what
    /// the model is told of their tools is what they have now.
    pub(crate) fn now(&self, rules: Rules) -> &'a [&'a dyn Tool] {
        let served = self.mcp.map(Mcp::servers);
        let tools = match served.filter(|servers| !servers.pool.is_empty()) {
            Some(servers) => {
                servers.prepare();
                self.all(rules)
            }
            None => self.own(rules),
        };
        *lock(self.main) = tools.iter().map(|tool| tool.spec()).collect();
        tools
    }
}

/// Each call a program makes, as one of the model's own: kept in the log, and shown to the plugins'
/// hooks (G5).
pub(crate) struct Calls<'a> {
    output: &'a Output,
    hooks: Option<&'a dyn Hooks>,
    /// The program that makes them, by the id it gives each, and the person's no to it.
    program: Mutex<(String, Refusal)>,
}

impl<'a> Calls<'a> {
    pub(crate) fn new(output: &'a Output, hooks: Option<&'a dyn Hooks>) -> Self {
        Self {
            output,
            hooks,
            program: Mutex::default(),
        }
    }
}

impl Hooks for Calls<'_> {
    fn call(&self, call: &ToolCall, run: &dyn Fn() -> Outcome) -> Outcome {
        let refusal = {
            let mut program = lock(&self.program);
            if program.0 != call.id {
                *program = (call.id.clone(), Refusal::default());
            }
            program.1.clone()
        };
        if let Some(why) = refusal.given() {
            return Err(ToolError::Failed(format!("not made: {why}")));
        }
        let who = self.output.who();
        logged::call(&who, call);
        let outcome = refusal.over(|| match self.hooks {
            Some(hooks) => hooks.call(call, run),
            None => run(),
        });
        logged::result(&who, call, &outcome);
        outcome
    }

    /// A program ends when it does: only an agent's answer is asked of them.
    fn stop(&self, _continuing: bool) -> Vec<String> {
        vec![]
    }
}

/// rig's own program, which runs the model's too (`tools::mcp::ENGINE`): the one in its place now,
/// where an update has replaced it since this process began.
fn itself() -> io::Result<PathBuf> {
    let path = std::env::current_exe()?;
    // What Linux adds to the name of a program whose file is gone.
    let replaced = path
        .to_str()
        .and_then(|path| path.strip_suffix(" (deleted)"));
    Ok(replaced.map(PathBuf::from).unwrap_or(path))
}

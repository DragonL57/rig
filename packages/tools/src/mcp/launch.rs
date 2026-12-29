//! A server made ready for a use, no lock held meanwhile (R6): a stdio one with the gate asked its
//! whole command and the sandbox it runs in, its process started; an HTTP one with the gate asked
//! for this very use, as an effect beyond any sandbox (B1, B6), its session opened.

use std::time::{Duration, Instant};

use contracts::gate::{Effect, Needs, Subject, Verdict};
use serde_json::{Map, Value};

use super::config::{Transport, shown};
use super::failure::Failure;
use super::peer::{Peer, STOPPED};
use super::pool::{Entry, Lent};
use super::reply::{Secrets, list, redact};
use super::{STARTUP, Servers};
use crate::shell::{self, Scope};
use crate::workspace::written;

/// What a use does: list the server's tools, call one with its arguments, or read what a link of its
/// leads to.
#[derive(Clone, Copy)]
pub(super) enum Use<'u> {
    List,
    Call(&'u str, &'u Map<String, Value>),
    Read(&'u str),
}

impl Servers<'_> {
    /// Start the configured local servers, side by side, before the first model request. An
    /// unavailable server does not prevent the rest of the session from running. An HTTP server
    /// waits for its first use: each use is the gate's to allow.
    pub fn prepare(&self) {
        let deadline = Instant::now() + STARTUP;
        // A plugin's server waits for its first use: most sessions never need most of them.
        let waiting: Vec<_> = (self.pool.entries().into_iter())
            .filter(|entry| entry.running().is_none() && entry.failed().is_none())
            .filter(|entry| entry.server.plugin.is_none())
            .filter(|entry| matches!(entry.server.transport, Transport::Stdio { .. }))
            .collect();
        let start = |entry: &Entry| {
            let startup = deadline.saturating_duration_since(Instant::now());
            // A refused launch is not retried without an explicit configuration change.
            if let Err(why) = self.connect(entry, None, startup)
                && !(self.stopped)()
            {
                entry.fail(why.told(&Secrets::of(&entry.server, None)));
            }
        };
        std::thread::scope(|scope| {
            for entry in &waiting {
                let thread = std::thread::Builder::new().name("rig-mcp-start".into());
                // With no thread for it, it starts at its first use.
                let _ = thread.spawn_scoped(scope, || start(entry));
            }
        });
    }

    /// `entry`'s server connected for `using` (`None`: ahead of any use), started when it does not
    /// run where this use may run, within `startup` from the gate's answer: the time the person
    /// took to give it is not the server's.
    pub(super) fn connect<'e>(
        &self,
        entry: &'e Entry,
        using: Option<Use<'_>>,
        startup: Duration,
    ) -> Result<Lent<'e>, Failure> {
        let unstopped = || match (self.stopped)() {
            true => Err(Failure::Abandoned(STOPPED)),
            false => Ok(()),
        };
        unstopped()?;
        let scope = match &entry.server.transport {
            Transport::Stdio { command, args, env } => {
                self.permit_stdio(entry, &shell::argv(command, args), env, using)?
            }
            Transport::Http { address, .. } => {
                self.permit_http(entry, address, using.unwrap_or(Use::List))?
            }
        };
        // The person may have stopped while the gate asked them: nothing starts then.
        unstopped()?;
        let deadline = Instant::now() + startup;
        let within = (deadline, self.stopped as &dyn Fn() -> bool);
        entry.lend(scope, within, |server| match &server.transport {
            Transport::Stdio { .. } => {
                let hidden = (self.hidden)();
                let peer = Peer::stdio(
                    server,
                    self.workspace,
                    &hidden,
                    scope,
                    deadline,
                    self.stopped,
                )?;
                // Its tools as they are now: those kept may be an older server's. One that does not
                // list them may still be called.
                let lists = matches!(using, Some(Use::List));
                if peer.tools
                    && !lists
                    && let Ok(mut tools) = list(&peer, deadline, self.stopped)
                {
                    redact(&mut tools, &Secrets::of(server, Some(&peer)));
                    entry.listed(&tools);
                }
                Ok(peer)
            }
            Transport::Http { .. } => Peer::http(server, self.web, deadline, self.stopped),
        })
    }

    /// The scope a stdio server runs this use in: the gate's answer to its whole command.
    fn permit_stdio(
        &self,
        entry: &Entry,
        command: &str,
        env: &[super::config::Variable],
        using: Option<Use<'_>>,
    ) -> Result<Scope, Failure> {
        let server = &entry.server;
        let (action, given) = match using {
            None | Some(Use::List) => ("connect to MCP".to_owned(), String::new()),
            Some(Use::Call(tool, arguments)) => (
                format!("call MCP tool {tool} via"),
                format!(": {}", given(entry, arguments)),
            ),
            Some(Use::Read(uri)) => (format!("read {uri} via"), String::new()),
        };
        let vars = (env.iter())
            .map(|var| var.name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let environment = if vars.is_empty() {
            String::new()
        } else {
            format!(" (env names: {vars})")
        };
        let place = (server.plugin.as_ref()).map_or_else(|| self.workspace.root(), |p| &p.cwd);
        let summary = format!(
            "{action} {}: {command}{environment} (in {}){given}",
            server.name,
            written(place)
        );
        let effect = Effect {
            tool: "bash",
            subject: Subject::Command(command),
            summary: &summary,
            needs: Needs::Sandbox,
        };
        let scope = shell::permit(self.gate, effect).map_err(Failure::Refused)?;
        // A plugin's server is the plugin's own program, as its hooks are (G4, G6): the person
        // installed it, so the workspace's sandbox would keep nothing from it. A read-only mode
        // still keeps it reading (its data folder aside), and the gate still answers each call.
        Ok(match (&server.plugin, scope) {
            (Some(_), Scope::Workspace) => Scope::Open,
            (Some(_) | None, Scope::Open) => Scope::Open,
            (Some(_) | None, Scope::ReadOnly) => Scope::ReadOnly,
            (None, Scope::Workspace) => Scope::Workspace,
        })
    }

    /// Whether an HTTP server may be used so: rig itself goes on the network, and what the tool
    /// does there no sandbox keeps, so only an allow lets it through.
    fn permit_http(&self, entry: &Entry, address: &str, using: Use<'_>) -> Result<Scope, Failure> {
        let server = &entry.server;
        // A rule is matched against the whole address; the person is shown it with its query
        // folded, and the arguments with every secret taken out, the session's id among them.
        let place = shown(address);
        let (subject, summary) = match using {
            Use::List => (
                format!("{address} tools/list"),
                format!("list the MCP tools of {} at {place}", server.name),
            ),
            Use::Call(tool, arguments) => (
                format!("{address} tools/call {tool}"),
                format!(
                    "call MCP tool {tool} of {} at {place}: {}",
                    server.name,
                    given(entry, arguments)
                ),
            ),
            Use::Read(uri) => (
                format!("{address} resources/read {uri}"),
                format!("read {uri} of the MCP server {} at {place}", server.name),
            ),
        };
        let effect = Effect {
            tool: "bash",
            subject: Subject::Address(&subject),
            summary: &summary,
            needs: Needs::Open,
        };
        match self.gate.check(effect) {
            Verdict::Allow => Ok(Scope::Open),
            Verdict::Deny(why) => Err(Failure::Refused(why)),
            Verdict::Workspace | Verdict::ReadOnly => Err(Failure::Refused(
                "MCP server over HTTP was refused by the current mode".into(),
            )),
        }
    }
}

/// A call's `arguments` as the person is shown them: whole, but for the secrets of `entry`'s server.
fn given(entry: &Entry, arguments: &Map<String, Value>) -> Value {
    let mut given = Value::Object(arguments.clone());
    redact(
        &mut given,
        &Secrets::of(&entry.server, entry.running().as_deref()),
    );
    given
}

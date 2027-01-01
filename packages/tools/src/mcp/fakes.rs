//! A scripted network for the MCP client's tests: each request kept as it was sent, and answered
//! in the parts an HTTP server's answer comes in, so the Streamable HTTP transport is tested with
//! no socket (S3).

use std::path::{Path, PathBuf};
use std::sync::mpsc::sync_channel;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use contracts::chat::ToolCall;
use contracts::gate::{Gate, Open};
use contracts::hooks::{Hooks, Outcome};
use contracts::tool::ToolError;
use contracts::web::{Method, Part, Request, Web, WebError};
use serde_json::{Value, json};

use super::failure::Failure;
use super::peer::Peer;
use super::spec::Ask;
use super::{Mcp, Pool, Servers, parse};
use crate::shell::{BashTool, Confirmations};
use crate::testing::{Recorder, Scratch};
use crate::workspace::Workspace;

pub(crate) const SOON: Duration = Duration::from_secs(10);
pub(crate) const STREAM: (&str, &str) = ("Content-Type", "text/event-stream");
pub(crate) const JSON: (&str, &str) = ("Content-Type", "application/json");

/// One request as the server saw it.
#[derive(Debug, Clone)]
pub(crate) struct Sent {
    pub(crate) method: Method,
    pub(crate) address: String,
    pub(crate) headers: Vec<(String, String)>,
    /// Its body read as JSON; null for none.
    pub(crate) body: Value,
    pub(crate) at: Instant,
}

impl Sent {
    pub(crate) fn header(&self, name: &str) -> Option<&str> {
        (self.headers.iter())
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    /// The JSON-RPC method it carries; empty for none.
    pub(crate) fn rpc(&self) -> &str {
        self.body["method"].as_str().unwrap_or_default()
    }
}

/// A part of a scripted answer.
#[derive(Debug, Clone)]
pub(crate) enum Says {
    /// The request went out whole: the server has it.
    Sent,
    Head(u16, Vec<(String, String)>),
    Body(String),
    Event(String),
    Closed(Option<String>, Option<u64>),
    /// Nothing more until the request's deadline: a server that holds the connection open.
    Hang,
    /// Nothing for a while, then the rest: a server slow to answer.
    Pause(Duration),
    Fail(WebError),
}

/// How a scripted server answers a request.
type Answer = Box<dyn Fn(&Sent) -> Vec<Says> + Send + Sync>;
/// How long a request takes to reach the server.
type Travel = Box<dyn Fn(&Sent) -> Duration + Send + Sync>;

/// A web whose answers `answer` scripts from each request.
pub(crate) struct Scripted {
    pub(crate) seen: Mutex<Vec<Sent>>,
    answer: Answer,
    travel: Travel,
}

impl Scripted {
    pub(crate) fn new(answer: impl Fn(&Sent) -> Vec<Says> + Send + Sync + 'static) -> Self {
        Self {
            seen: Mutex::default(),
            answer: Box::new(answer),
            travel: Box::new(|_| Duration::ZERO),
        }
    }

    /// Each request reaching the server `travel` after it was sent (it is seen then).
    pub(crate) fn travelling(
        mut self,
        travel: impl Fn(&Sent) -> Duration + Send + Sync + 'static,
    ) -> Self {
        self.travel = Box::new(travel);
        self
    }

    /// What was sent, in order.
    pub(crate) fn sent(&self) -> Vec<Sent> {
        self.seen.lock().unwrap().clone()
    }
}

impl Web for Scripted {
    fn exchange(
        &self,
        request: &Request<'_>,
        sink: &mut dyn FnMut(Part<'_>) -> bool,
    ) -> Result<(), WebError> {
        let mut sent = Sent {
            method: request.method,
            address: request.address.to_owned(),
            headers: (request.headers.iter())
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                .collect(),
            body: serde_json::from_slice(request.body).unwrap_or(Value::Null),
            at: Instant::now(),
        };
        pause((self.travel)(&sent));
        sent.at = Instant::now();
        (self.seen.lock().unwrap_or_else(PoisonError::into_inner)).push(sent.clone());
        for says in (self.answer)(&sent) {
            let reading = match says {
                Says::Sent => sink(Part::Sent),
                Says::Head(status, headers) => sink(Part::Head {
                    status,
                    headers: &headers,
                }),
                Says::Body(text) => sink(Part::Body(text.as_bytes())),
                Says::Event(text) => sink(Part::Event(&text)),
                Says::Closed(last_id, retry_ms) => sink(Part::Closed {
                    last_id: last_id.as_deref(),
                    retry_ms,
                }),
                Says::Hang => {
                    let (_held, never) = sync_channel::<()>(0);
                    let left = request.deadline.saturating_duration_since(Instant::now());
                    let _ = never.recv_timeout(left);
                    return Err(WebError::Unanswered("timed out".into()));
                }
                Says::Pause(wait) => {
                    pause(wait);
                    true
                }
                Says::Fail(error) => return Err(error),
            };
            if !reading {
                return Ok(());
            }
        }
        Ok(())
    }
}

/// A head of `status` with `headers` (names as a server writes them).
pub(crate) fn head(status: u16, headers: &[(&str, &str)]) -> Says {
    let headers = (headers.iter())
        .map(|(name, value)| (name.to_ascii_lowercase(), (*value).to_owned()))
        .collect();
    Says::Head(status, headers)
}

/// A JSON answer whose body is the result `result` for the request `sent`.
pub(crate) fn json_result(sent: &Sent, result: &Value) -> Vec<Says> {
    let body = json!({"jsonrpc":"2.0","id":sent.body["id"],"result":result});
    vec![
        head(200, &[("Content-Type", "application/json")]),
        Says::Body(body.to_string()),
    ]
}

/// The result of a handshake that offers tools.
pub(crate) fn initialized() -> Value {
    json!({"protocolVersion":"2025-11-25","capabilities":{"tools":{}},
        "serverInfo":{"name":"scripted","version":"1"}})
}

/// The answer to a handshake that opens the session `s-1`.
pub(crate) fn opened(sent: &Sent) -> Vec<Says> {
    let mut answer = json_result(sent, &initialized());
    answer[0] = head(200, &[JSON, ("Mcp-Session-Id", "s-1")]);
    answer
}

/// A server that opens a session `s-1` at the handshake, takes every notification and answer of
/// rig's, and answers any other message with `rest`.
pub(crate) fn serving(rest: impl Fn(&Sent) -> Vec<Says> + Send + Sync + 'static) -> Arc<Scripted> {
    Arc::new(Scripted::new(move |sent| match sent.rpc() {
        "initialize" => opened(sent),
        method if method.starts_with("notifications/") => vec![head(202, &[])],
        _ if sent.body.get("result").is_some() => vec![head(202, &[])],
        _ => rest(sent),
    }))
}

/// A peer of the server `web` scripts, at an address the editor gave a bearer token for.
pub(crate) fn connect(web: &Arc<Scripted>) -> Result<Peer, Failure> {
    let configured = parse(
        vec![
            json!({"type":"http","name":"window","url":"http://mcp.test/mcp",
            "headers":[{"name":"Authorization","value":"Bearer t0k3n"}]}),
        ],
        true,
    )
    .map_err(Failure::Broken)?;
    let web: Arc<dyn Web> = Arc::<Scripted>::clone(web);
    Peer::http(&configured[0], &web, Instant::now() + SOON, &never)
}

pub(crate) const fn never() -> bool {
    false
}

pub(crate) const fn list() -> Ask {
    Ask::ListTools { cursor: None }
}

pub(crate) fn tools() -> Value {
    json!({"tools":[{"name":"add","inputSchema":{"type":"object"}}]})
}

/// Nothing for `wait`: a receive nothing ever sends to (a test's pause, waited on an event, R9).
pub(crate) fn pause(wait: Duration) {
    let (_held, never) = sync_channel::<()>(0);
    let _ = never.recv_timeout(wait);
}

/// A session with the server `shop` over a scripted network, and what a program over it is made of.
pub(crate) struct Shop {
    pub(crate) seen: Arc<Scripted>,
    web: Arc<dyn Web>,
    pub(crate) pool: Pool,
    workspace: Workspace,
    _dir: Scratch,
}

impl Shop {
    /// Its tools: `get-order` gives one as JSON, `cancel` says why it cannot, and `lose` breaks off.
    /// What is learnt of them is kept in `kept`.
    pub(crate) fn new(kept: Option<PathBuf>) -> Self {
        let seen = serving(|sent| {
            let text = |text: &str| json!({"content": [{"type": "text", "text": text}]});
            let result = match (sent.rpc(), sent.body["params"]["name"].as_str()) {
                ("tools/list", _) => json!({"tools": [
                    {"name": "get-order", "description": "One order.", "inputSchema": {"type": "object",
                        "properties": {"id": {"type": "string"}}, "required": ["id"]},
                        "annotations": {"readOnlyHint": true}},
                    {"name": "cancel", "inputSchema": {"type": "object", "properties": {}}},
                    {"name": "lose", "inputSchema": {"type": "object", "properties": {}}}]}),
                (_, Some("lose")) => {
                    let lost = "the connection was reset".into();
                    return vec![Says::Sent, Says::Fail(WebError::Unanswered(lost))];
                }
                (_, Some("get-order")) => text(r#"{"id":"o1","cents":250}"#),
                (_, _) => {
                    let mut refused = text("it is on its way");
                    refused["isError"] = true.into();
                    refused
                }
            };
            json_result(sent, &result)
        });
        let server = json!({"type":"http","name":"shop","url":"http://shop.test/mcp","headers":[]});
        let dir = Scratch::new();
        Self {
            web: Arc::<Scripted>::clone(&seen),
            seen,
            pool: Pool::new(parse(vec![server], true).unwrap(), kept),
            workspace: Workspace::new(dir.path()).unwrap(),
            _dir: dir,
        }
    }

    /// `work` done with the tool over it, `hooks` around each call of a program.
    pub(crate) fn with<T>(&self, hooks: &dyn Hooks, work: impl FnOnce(&Mcp<'_>) -> T) -> T {
        self.gated(&Open, hooks, work)
    }

    /// The same, `asks` the gate of its servers.
    pub(crate) fn gated<T>(
        &self,
        asks: &dyn Gate,
        hooks: &dyn Hooks,
        work: impl FnOnce(&Mcp<'_>) -> T,
    ) -> T {
        self.gated_shell(asks, &Recorder::default(), hooks, work)
    }

    /// The same, with `shell_asks` asked of the program's commands.
    pub(crate) fn gated_shell<T>(
        &self,
        asks: &dyn Gate,
        shell_asks: &dyn Gate,
        hooks: &dyn Hooks,
        work: impl FnOnce(&Mcp<'_>) -> T,
    ) -> T {
        let shell = BashTool {
            workspace: &self.workspace,
            gate: shell_asks,
            hidden: &Vec::new,
            stop: &never,
            sight: &crate::testing::sharp,
            background: None,
            confirmations: Confirmations::default(),
        };
        let servers = Servers {
            pool: &self.pool,
            workspace: &self.workspace,
            gate: asks,
            web: &self.web,
            hidden: &Vec::new,
            stopped: &never,
        };
        let rig = Path::new("/nowhere/rig");
        work(&Mcp::new(servers, &shell, hooks, rig, &never))
    }

    /// The JSON-RPC methods it was asked, in order.
    pub(crate) fn asked(&self) -> Vec<String> {
        (self.seen.sent().iter())
            .map(|sent| sent.rpc().to_owned())
            .collect()
    }
}

/// Hooks that keep each call they are shown, refuse those of the tool `refuses`, or every one when
/// `away`, and add `adds` to what every other gave.
#[derive(Default)]
pub(crate) struct Watching {
    pub(crate) shown: Mutex<Vec<ToolCall>>,
    pub(crate) refuses: &'static str,
    pub(crate) away: bool,
    pub(crate) adds: &'static str,
}

impl Hooks for Watching {
    fn call(&self, call: &ToolCall, run: &dyn Fn() -> Outcome) -> Outcome {
        crate::lock(&self.shown).push(call.clone());
        let refused = !self.refuses.is_empty() && call.arguments["tool"] == self.refuses;
        if refused || self.away {
            return Err(ToolError::Failed("not today".into()));
        }
        match run() {
            Ok(mut output) => {
                output.report.push_str(self.adds);
                Ok(output)
            }
            Err(why) => Err(ToolError::Failed(format!("{why}{}", self.adds))),
        }
    }

    fn stop(&self, _continuing: bool) -> Vec<String> {
        vec![]
    }
}

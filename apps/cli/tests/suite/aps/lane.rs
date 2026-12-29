//! `rig acp` driven as an ACP v1 client drives it, for the cases that need a lane with sessions
//! of its own: several sessions in one process, a session resumed, follow-up prompts, and the
//! permission requests a client is sent.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Stdio};
use std::sync::mpsc::{Receiver, sync_channel};
use std::time::Duration;

use serde_json::{Value, json};

use super::kit::{Lab, Plugin};
use crate::common::home::detach;
use crate::common::model::Model;

/// What one prompt came to: every message the agent sent until its response, the response, and
/// how many permission requests it sent (each answered `cancelled`).
pub(crate) struct Prompted {
    pub(crate) seen: Vec<Value>,
    pub(crate) response: Value,
    pub(crate) permissions: usize,
}

/// `rig acp` on its pipes.
pub(crate) struct Acp {
    child: Child,
    input: Option<ChildStdin>,
    output: Receiver<Value>,
    next: u64,
    cwd: String,
}

impl Acp {
    /// `rig acp`, each plugin given by `--plugin-dir`, then `extra`; initialized (v1).
    pub(crate) fn start(lab: &Lab, model: &Model, plugins: &[&Plugin], extra: &[&str]) -> Self {
        let mut args = vec!["acp"];
        for plugin in plugins {
            args.extend(["--plugin-dir", plugin.path()]);
        }
        args.extend(extra);
        let mut command = lab.home.with_model(model, &args);
        detach(&mut command);
        let mut child = command
            .current_dir(&lab.root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let (send, output) = sync_channel(1024);
        let stdout = child.stdout.take().unwrap();
        std::thread::Builder::new()
            .name("aps-acp-reader".into())
            .spawn(move || {
                for line in BufReader::new(stdout).lines() {
                    let Ok(line) = line else { break };
                    let Ok(message) = serde_json::from_str(&line) else {
                        continue;
                    };
                    if send.send(message).is_err() {
                        break;
                    }
                }
            })
            .unwrap();
        let input = child.stdin.take();
        let mut acp = Self {
            child,
            input,
            output,
            next: 1,
            cwd: lab.work().into(),
        };
        let init = json!({"protocolVersion": 1, "info": {"name": "aps", "version": "1"}});
        let (answer, _) = acp.request("initialize", &init);
        assert!(answer.get("result").is_some(), "{answer}");
        acp
    }

    fn send(&mut self, message: &Value) {
        let input = self.input.as_mut().unwrap();
        writeln!(input, "{message}").unwrap();
    }

    /// `method` with `params`: its response, and every message before it. A permission request
    /// on the way is answered `cancelled`.
    fn request(&mut self, method: &str, params: &Value) -> (Value, Vec<Value>) {
        let id = self.next;
        self.next += 1;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        let mut seen = vec![];
        loop {
            let message = self
                .output
                .recv_timeout(Duration::from_secs(60))
                .unwrap_or_else(|_| panic!("no response to {method}; saw {seen:?}"));
            if message["method"] == "session/request_permission" {
                let reply = json!({"jsonrpc": "2.0", "id": message["id"],
                    "result": {"outcome": {"outcome": "cancelled"}}});
                self.send(&reply);
            }
            if message["id"] == id && message.get("method").is_none() {
                return (message, seen);
            }
            seen.push(message);
        }
    }

    /// A new session in the lab's workspace: its id.
    pub(crate) fn new_session(&mut self) -> String {
        let params = json!({"cwd": self.cwd, "mcpServers": []});
        let (answer, _) = self.request("session/new", &params);
        answer["result"]["sessionId"]
            .as_str()
            .unwrap_or_else(|| panic!("session/new: {answer}"))
            .to_string()
    }

    /// `session` resumed in this process.
    pub(crate) fn resume(&mut self, session: &str) {
        let params = json!({"cwd": self.cwd, "mcpServers": [], "sessionId": session});
        let (answer, _) = self.request("session/resume", &params);
        assert!(answer.get("error").is_none(), "{answer}");
    }

    /// `text` prompted in `session`, waited for.
    pub(crate) fn prompt(&mut self, session: &str, text: &str) -> Prompted {
        let key = format!("k{}", self.next);
        let params = json!({"sessionId": session, "prompt": [{"type": "text", "text": text}],
            "idempotencyKey": key});
        let (response, seen) = self.request("session/prompt", &params);
        let permissions = (seen.iter())
            .filter(|message| message["method"] == "session/request_permission")
            .count();
        Prompted {
            seen,
            response,
            permissions,
        }
    }

    /// `text` prompted in `session`, then cancelled once `started` says: its response, and how
    /// long it took to come after the cancel.
    #[expect(
        clippy::disallowed_methods,
        reason = "a backoff: the hook is another process, which says it started only by a file"
    )]
    pub(crate) fn prompt_cancelled(
        &mut self,
        session: &str,
        text: &str,
        started: impl Fn() -> bool,
    ) -> (Value, Duration) {
        let id = self.next;
        self.next += 1;
        self.send(
            &json!({"jsonrpc": "2.0", "id": id, "method": "session/prompt", "params": {
            "sessionId": session, "prompt": [{"type": "text", "text": text}],
            "idempotencyKey": format!("k{id}")}}),
        );
        let until = std::time::Instant::now() + Duration::from_secs(30);
        while !started() {
            assert!(
                std::time::Instant::now() < until,
                "the prompt's hook never started"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        self.send(&json!({"jsonrpc": "2.0", "method": "session/cancel",
            "params": {"sessionId": session}}));
        let cancelled = std::time::Instant::now();
        loop {
            let message = self
                .output
                .recv_timeout(Duration::from_secs(90))
                .unwrap_or_else(|_| panic!("no response to the cancelled prompt"));
            if message["id"] == id && message.get("method").is_none() {
                return (message, cancelled.elapsed());
            }
        }
    }

    /// Its stdin closed, it ends by itself.
    pub(crate) fn finish(mut self) {
        drop(self.input.take());
        let _ = self.child.wait();
    }
}

impl Drop for Acp {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

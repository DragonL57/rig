//! Negotiation and outgoing wire shapes. The journal keeps one full-fidelity history for both
//! versions; v1 projects each retained message into chunks and has no foreground state updates.

use serde_json::{Value, json};

use super::Served;
use super::rpc::{self, Error};
use super::transport::Pipe;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Version {
    V1,
    V2,
}

#[derive(Clone, Copy)]
pub(super) struct Client {
    pub(super) version: Version,
    pub(super) form: bool,
    /// Whether the client opens an address it is given (`elicitation.url`): a browser sign-in's.
    pub(super) url: bool,
    /// Whether the client shows child sessions: v1 says so with `subagents`; v2 always does.
    pub(super) subagents: bool,
}

impl Client {
    pub(super) fn negotiate(params: &Value) -> rpc::Result<(Self, Value)> {
        let requested = params["protocolVersion"]
            .as_u64()
            .and_then(|v| u16::try_from(v).ok())
            .ok_or_else(|| Error::params("protocolVersion must be an integer from 0 to 65535"))?;
        let version = match requested {
            0 => {
                return Err(Error::new(-32022, "Unsupported protocol version")
                    .data(json!({"requested":requested,"supported":[1,2]})));
            }
            1 => Version::V1,
            _ => Version::V2,
        };
        let (info, capabilities) = match version {
            Version::V1 => (&params["clientInfo"], &params["clientCapabilities"]),
            Version::V2 => (&params["info"], &params["capabilities"]),
        };
        let form = &capabilities["elicitation"]["form"];
        let valid_info = info["name"].is_string() && info["version"].is_string();
        if requested <= 2
            && (!(valid_info || version == Version::V1 && info.is_null())
                || !(capabilities.is_null() || capabilities.is_object())
                || !(form.is_null() || form.is_object()))
        {
            return Err(Error::params(
                "Invalid ACP implementation information or capabilities",
            ));
        }
        let agent = json!({"name":"rig","title":"Rig CLI","version":env!("CARGO_PKG_VERSION")});
        let methods = super::auth::methods(version, super::auth::terminal(version, capabilities));
        let response = match version {
            Version::V1 => json!({
                "protocolVersion":1,
                "agentInfo":agent,
                "agentCapabilities":{
                    "loadSession":true,
                    "promptCapabilities":{"image":true,"embeddedContext":true},
                    "mcpCapabilities":{"http":true},
                    "sessionCapabilities":{"list":{},"resume":{},"close":{}},
                    "auth":{"logout":{}}
                },
                "authMethods":methods
            }),
            Version::V2 => json!({
                "protocolVersion":2,
                "info":agent,
                "capabilities":{"session":{"prompt":{"image":{},"embeddedContext":{}},"mcp":{"stdio":{},"http":{}},"options":{}},
                    "auth":{"status":{}},"providers":{}},
                "authMethods":methods
            }),
        };
        Ok((
            Self {
                version,
                form: form.is_object(),
                url: capabilities["elicitation"]["url"].is_object(),
                subagents: version == Version::V2 || capabilities["subagents"].is_object(),
            },
            response,
        ))
    }
}

impl Version {
    pub(super) fn update(self, pipe: &mut Pipe, session: &str, update: &Value) -> Served {
        match self {
            Self::V1 => v1_update(pipe, session, update),
            Self::V2 => pipe.write(&rpc::update(session, update)),
        }
    }
}

fn v1_update(pipe: &mut Pipe, session: &str, update: &Value) -> Served {
    match update["sessionUpdate"].as_str() {
        Some("user_message" | "agent_message") => {
            let kind = if update["sessionUpdate"] == "user_message" {
                "user_message_chunk"
            } else {
                "agent_message_chunk"
            };
            if let Some(content) = update["content"].as_array() {
                for block in content {
                    pipe.write(&rpc::update(
                        session,
                        &json!({"sessionUpdate":kind,
                        "messageId":update["messageId"],"content":block}),
                    ))?;
                }
            }
        }
        Some("tool_call_update") => {
            let mut update = update.clone();
            // v1 announces a call with `tool_call`; one that ended was announced already.
            let ended = ["completed", "failed", "cancelled"].map(|status| json!(status));
            if update.get("title").is_some() && !ended.contains(&update["status"]) {
                update["sessionUpdate"] = json!("tool_call");
            }
            if update["status"] == "cancelled" {
                update["status"] = json!("failed");
            }
            pipe.write(&rpc::update(session, &update))?;
        }
        Some(
            "session_info_update"
            | "current_mode_update"
            | "config_option_update"
            | "available_commands_update"
            | "subagent_update"
            | "session_message",
        ) => pipe.write(&rpc::update(session, update))?,
        _ => {}
    }
    Ok(())
}

//! MCP's messages as the specification types them, revision 2025-11-25: the types flowapi makes at
//! build time from its own `schema.json` (build.rs). Every request, notification and answer rig
//! sends is built from them, so it follows the specification. A server's answers are read as JSON
//! where they are used, which costs the binary nothing; the tests hold that reading to the same
//! types (CLI-020).

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use self::types::{
    CallToolRequest, CallToolRequestJsonrpc, CallToolRequestMethod, CallToolRequestParams,
    CallToolRequestParamsArguments, CancelledNotification, CancelledNotificationJsonrpc,
    CancelledNotificationMethod, CancelledNotificationParams, ClientCapabilities, Error,
    Implementation, InitializeRequest, InitializeRequestJsonrpc, InitializeRequestMethod,
    InitializeRequestParams, InitializedNotification, InitializedNotificationJsonrpc,
    InitializedNotificationMethod, JSONRPCErrorResponse, JSONRPCErrorResponseJsonrpc,
    JSONRPCResultResponse, JSONRPCResultResponseJsonrpc, ListToolsRequest, ListToolsRequestJsonrpc,
    ListToolsRequestMethod, PaginatedRequestParams, PingRequest, PingRequestJsonrpc,
    PingRequestMethod, ReadResourceRequest, ReadResourceRequestJsonrpc, ReadResourceRequestMethod,
    ReadResourceRequestParams, RequestId, Result2,
};
use super::failure::Failure;
use super::process::frame;

/// The types, as flowapi prints them for every definition of the schema: rig builds a few.
#[expect(
    dead_code,
    unreachable_pub,
    clippy::enum_variant_names,
    clippy::large_enum_variant,
    clippy::cast_possible_truncation,
    clippy::lossy_float_literal,
    reason = "flowapi's output for the whole schema, of which rig builds a few types: its unions \
              named and sized as the specification has them, and its `Integer` casting an `f64` \
              only inside the range it checks first"
)]
pub(super) mod types {
    include!(concat!(env!("OUT_DIR"), "/mcp_2025_11_25.rs"));
}

/// The revisions rig accepts in a server's answer to its handshake, the one it asks for first.
pub(super) const VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// What rig asks a server.
pub(super) enum Ask {
    Initialize,
    ListTools {
        cursor: Option<String>,
    },
    CallTool {
        name: String,
        arguments: Map<String, Value>,
    },
    ReadResource {
        uri: String,
    },
    Ping,
}

/// The request `ask`, numbered `id`, as a line of the wire.
pub(super) fn request(ask: Ask, id: u64) -> Result<Vec<u8>, Failure> {
    let id = RequestId::Integer(id.into());
    let extra = BTreeMap::new;
    match ask {
        Ask::Initialize => frame(&InitializeRequest {
            id,
            jsonrpc: InitializeRequestJsonrpc::V20,
            method: InitializeRequestMethod::Initialize,
            params: InitializeRequestParams {
                meta: None,
                capabilities: ClientCapabilities {
                    elicitation: None,
                    experimental: None,
                    roots: None,
                    sampling: None,
                    tasks: None,
                    extra: extra(),
                },
                client_info: Implementation {
                    description: None,
                    icons: None,
                    name: "rig".into(),
                    title: None,
                    version: env!("CARGO_PKG_VERSION").into(),
                    website_url: None,
                    extra: extra(),
                },
                protocol_version: VERSIONS[0].into(),
                extra: extra(),
            },
            extra: extra(),
        }),
        Ask::ListTools { cursor } => frame(&ListToolsRequest {
            id,
            jsonrpc: ListToolsRequestJsonrpc::V20,
            method: ListToolsRequestMethod::ToolsList,
            params: Some(PaginatedRequestParams {
                meta: None,
                cursor,
                extra: extra(),
            }),
            extra: extra(),
        }),
        Ask::CallTool { name, arguments } => frame(&CallToolRequest {
            id,
            jsonrpc: CallToolRequestJsonrpc::V20,
            method: CallToolRequestMethod::ToolsCall,
            params: CallToolRequestParams {
                meta: None,
                arguments: Some(CallToolRequestParamsArguments {
                    extra: arguments.into_iter().collect(),
                }),
                name,
                task: None,
                extra: extra(),
            },
            extra: extra(),
        }),
        Ask::ReadResource { uri } => frame(&ReadResourceRequest {
            id,
            jsonrpc: ReadResourceRequestJsonrpc::V20,
            method: ReadResourceRequestMethod::ResourcesRead,
            params: ReadResourceRequestParams {
                meta: None,
                uri,
                extra: extra(),
            },
            extra: extra(),
        }),
        Ask::Ping => frame(&PingRequest {
            id,
            jsonrpc: PingRequestJsonrpc::V20,
            method: PingRequestMethod::Ping,
            params: None,
            extra: extra(),
        }),
    }
}

/// The notification that the handshake is done.
pub(super) fn initialized() -> Result<Vec<u8>, Failure> {
    frame(&InitializedNotification {
        jsonrpc: InitializedNotificationJsonrpc::V20,
        method: InitializedNotificationMethod::NotificationsInitialized,
        params: None,
        extra: BTreeMap::new(),
    })
}

/// The notification that request `id` is given up, and why.
pub(super) fn cancelled(id: u64, reason: &str) -> Result<Vec<u8>, Failure> {
    frame(&CancelledNotification {
        jsonrpc: CancelledNotificationJsonrpc::V20,
        method: CancelledNotificationMethod::NotificationsCancelled,
        params: CancelledNotificationParams {
            meta: None,
            reason: Some(reason.into()),
            request_id: Some(RequestId::Integer(id.into())),
            extra: BTreeMap::new(),
        },
        extra: BTreeMap::new(),
    })
}

/// The answer to the server's request `method` numbered `id`: a ping's empty result, and for
/// anything else that this client offers no such method. None for an id JSON-RPC does not allow.
pub(super) fn reply(method: &Value, id: &Value) -> Option<Vec<u8>> {
    let id = match id {
        Value::String(id) => RequestId::String(id.clone()),
        Value::Number(n) => RequestId::Integer(match n.as_i64() {
            Some(n) => n.into(),
            None => n.as_u64()?.into(),
        }),
        Value::Null | Value::Bool(_) | Value::Array(_) | Value::Object(_) => return None,
    };
    let answer = if method.as_str() == Some("ping") {
        frame(&JSONRPCResultResponse {
            id,
            jsonrpc: JSONRPCResultResponseJsonrpc::V20,
            result: Result2 {
                meta: None,
                extra: BTreeMap::new(),
            },
            extra: BTreeMap::new(),
        })
    } else {
        frame(&JSONRPCErrorResponse {
            error: Error {
                code: (-32601_i64).into(),
                data: None,
                message: "MCP client method not supported".into(),
                extra: BTreeMap::new(),
            },
            id: Some(id),
            jsonrpc: JSONRPCErrorResponseJsonrpc::V20,
            extra: BTreeMap::new(),
        })
    };
    answer.ok()
}

/// A response's result, or the error the server answered with; JSON-RPC allows exactly one of
/// the two, and any other answer breaks the peer.
pub(super) fn answer(message: &mut Value) -> Result<Value, Failure> {
    let result = message.get_mut("result").map(Value::take);
    match (result, message.get_mut("error").map(Value::take)) {
        (Some(result), None) => Ok(result),
        (None, Some(error)) => Err(Failure::Rejected(error)),
        (Some(_), Some(_)) | (None, None) => Err(Failure::Broken(
            "MCP server answered with both or neither of a result and an error",
        )),
    }
}

/// What rig reads of a server's answer to its handshake: whether it has tools, when the answer is
/// one rig can work with (a revision it speaks, capabilities and the server's description as
/// objects). It reads no more than it uses: a field it does not use is never checked.
pub(super) fn handshake(init: &Value) -> Option<bool> {
    let speaks = init["protocolVersion"]
        .as_str()
        .is_some_and(|v| VERSIONS.contains(&v));
    (speaks && init["capabilities"].is_object() && init["serverInfo"].is_object())
        .then(|| init["capabilities"]["tools"].is_object())
}

/// A page of `tools/list`: its tools, taken out, and the cursor of the next page if there is one;
/// none when a field rig uses is not what the specification allows (a null is no cursor, as the
/// types read it).
pub(super) fn page(page: &mut Value) -> Option<(Vec<Value>, Option<String>)> {
    let next = match page.get("nextCursor") {
        None | Some(Value::Null) => None,
        Some(Value::String(cursor)) => Some(cursor.clone()),
        Some(Value::Bool(_) | Value::Number(_) | Value::Array(_) | Value::Object(_)) => {
            return None;
        }
    };
    // `get_mut`, not an index: a page that is not an object must not panic here.
    let tools = std::mem::take(page.get_mut("tools")?.as_array_mut()?);
    Some((tools, next))
}

/// Whether a tool's result says the tool failed; none when its flag is not a boolean (a null is
/// none said, as the types read it).
pub(super) fn is_error(result: &Value) -> Option<bool> {
    match result.get("isError") {
        None | Some(Value::Null) => Some(false),
        Some(Value::Bool(failed)) => Some(*failed),
        Some(Value::Number(_) | Value::String(_) | Value::Array(_) | Value::Object(_)) => None,
    }
}

#[cfg(test)]
#[path = "spec_tests.rs"]
mod tests;

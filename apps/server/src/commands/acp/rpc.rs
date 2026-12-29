//! JSON-RPC envelopes and ACP error codes. Unknown fields are ignored; batches are not ACP.

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

pub(super) enum Incoming {
    Request {
        id: Value,
        method: String,
        params: Value,
    },
    Notice {
        method: String,
        params: Value,
    },
    Reply {
        id: Value,
        result: Value,
    },
    Invalid {
        id: Value,
        error: Error,
    },
    Ignore,
}

pub(super) fn decode(line: &[u8]) -> Incoming {
    let Ok(mut parsed) = serde_json::from_slice::<Value>(line) else {
        return Incoming::Invalid {
            id: Value::Null,
            error: Error::new(-32700, "Parse error"),
        };
    };
    let Some(fields) = parsed.as_object_mut() else {
        return invalid(Value::Null);
    };
    let id = fields.remove("id");
    let usable_id = id
        .as_ref()
        .filter(|id| id.is_string() || id.is_i64() || id.is_u64());
    if fields.get("jsonrpc").and_then(Value::as_str) != Some("2.0")
        || (id.is_some() && usable_id.is_none())
    {
        return invalid(usable_id.cloned().unwrap_or_default());
    }
    match fields.remove("method") {
        Some(Value::String(method))
            if !fields.contains_key("result") && !fields.contains_key("error") =>
        {
            let params = fields.remove("params").unwrap_or_default();
            match id {
                Some(id) => Incoming::Request { id, method, params },
                None => Incoming::Notice { method, params },
            }
        }
        None if fields.contains_key("result") || fields.contains_key("error") => match id {
            Some(id) => Incoming::Reply {
                id,
                // A malformed response, including one with both fields, can never approve.
                result: if fields.contains_key("error") {
                    Value::Null
                } else {
                    fields.remove("result").unwrap_or_default()
                },
            },
            None => Incoming::Ignore,
        },
        Some(_) | None => invalid(id.unwrap_or_default()),
    }
}

fn invalid(id: Value) -> Incoming {
    Incoming::Invalid {
        id,
        error: Error::new(-32600, "Invalid request"),
    }
}

pub(super) type Result<T = Value> = std::result::Result<T, Error>;

pub(super) struct Error(Value);

impl Error {
    pub(super) fn new(code: i32, message: impl Into<Value>) -> Self {
        Self(json!({"code":code,"message":message.into()}))
    }

    pub(super) fn data(mut self, data: Value) -> Self {
        self.0["data"] = data;
        self
    }

    pub(super) fn params(reason: impl Into<Value>) -> Self {
        Self::new(-32602, reason)
    }

    pub(super) fn missing(session_id: &str) -> Self {
        Self::new(-32002, "Session not found").data(json!({"sessionId":session_id}))
    }

    pub(super) fn cancelled() -> Self {
        Self::new(-32800, "Request cancelled")
    }

    pub(super) fn internal(why: impl std::fmt::Display) -> Self {
        Self::new(-32603, why.to_string())
    }

    pub(super) fn into_value(self) -> Value {
        self.0
    }
}

pub(super) fn params<T: DeserializeOwned>(value: Value) -> Result<T> {
    serde_json::from_value(value).map_err(|why| Error::params(why.to_string()))
}

pub(super) fn response(id: &Value, result: Result) -> Value {
    let (key, value) = match result {
        Ok(result) => ("result", result),
        Err(error) => ("error", error.into_value()),
    };
    let mut message = json!({"jsonrpc":"2.0","id":id});
    message[key] = value;
    message
}

/// A request rig makes of the client, answered under `id`.
pub(super) fn request(id: &Value, method: &str, params: &Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":method,"params":params})
}

pub(super) fn notice(method: &str, params: &Value) -> Value {
    json!({"jsonrpc":"2.0","method":method,"params":params})
}

/// A `session/update`, borrowed: every word and tool output goes out in one, only to be written.
#[derive(Serialize)]
pub(super) struct Update<'a> {
    jsonrpc: &'static str,
    method: &'static str,
    params: Updated<'a>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Updated<'a> {
    session_id: &'a str,
    update: &'a Value,
}

pub(super) fn update<'a>(session: &'a str, update: &'a Value) -> Update<'a> {
    Update {
        jsonrpc: "2.0",
        method: "session/update",
        params: Updated {
            session_id: session,
            update,
        },
    }
}

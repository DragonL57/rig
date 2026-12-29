//! Every message `rig acp` sends, checked against the official ACP schema of the negotiated
//! version (`packages/acp/schema`, the files ACP's types are made from): a response by the
//! method it answers, a request or notification by its own method. A method with no definition
//! fails the test, so new wire traffic cannot go unchecked.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, OnceLock};

use flowschema::Schema;
use serde_json::{Value, json};

/// The v2 draft's methods not yet stable, held to its unstable schema: a schema of its own.
const UNSTABLE: u16 = 3;

/// The schema files as they were published.
fn root(version: u16) -> &'static Value {
    static V1: OnceLock<Value> = OnceLock::new();
    static V2: OnceLock<Value> = OnceLock::new();
    static V2_UNSTABLE: OnceLock<Value> = OnceLock::new();
    let (cell, text) = match version {
        1 => (
            &V1,
            include_str!("../../../../../packages/acp/schema/v1/schema.json"),
        ),
        UNSTABLE => (
            &V2_UNSTABLE,
            include_str!("../../../../../packages/acp/schema/v2/schema.unstable.json"),
        ),
        _ => (
            &V2,
            include_str!("../../../../../packages/acp/schema/v2/schema.json"),
        ),
    };
    cell.get_or_init(|| serde_json::from_str(text).unwrap())
}

/// What a v1 agent answers each method with, and what each method it sends carries
/// (`schema/v1/meta.json` names the methods; v1 has no `x-methods` table).
const V1: &[(&str, &str, &str)] = &[
    ("initialize", "result", "InitializeResponse"),
    ("authenticate", "result", "AuthenticateResponse"),
    ("logout", "result", "LogoutResponse"),
    ("session/new", "result", "NewSessionResponse"),
    ("session/load", "result", "LoadSessionResponse"),
    ("session/set_mode", "result", "SetSessionModeResponse"),
    (
        "session/set_config_option",
        "result",
        "SetSessionConfigOptionResponse",
    ),
    ("session/prompt", "result", "PromptResponse"),
    ("session/list", "result", "ListSessionsResponse"),
    ("session/delete", "result", "DeleteSessionResponse"),
    ("session/resume", "result", "ResumeSessionResponse"),
    ("session/close", "result", "CloseSessionResponse"),
    (
        "session/request_permission",
        "request",
        "RequestPermissionRequest",
    ),
    ("session/update", "notification", "SessionNotification"),
    ("elicitation/create", "request", "CreateElicitationRequest"),
    (
        "elicitation/complete",
        "notification",
        "CompleteElicitationNotification",
    ),
    (
        "$/cancel_request",
        "notification",
        "CancelRequestNotification",
    ),
];

/// The schema and the definition `method` names for `part` (`result`, `request` or
/// `notification`): v2's stable one, else its unstable draft's.
fn definition(version: u16, method: &str, part: &str) -> (u16, String) {
    if version == 1 {
        let found = V1
            .iter()
            .find(|(name, kind, _)| *name == method && *kind == part);
        let name = found.unwrap_or_else(|| panic!("no ACP v1 schema for {part} of {method}"));
        return (1, name.2.to_string());
    }
    let side = if part == "result" { "agent" } else { "client" };
    let found = [2, UNSTABLE].into_iter().find_map(|schema| {
        let methods = &root(schema)["x-methods"];
        [side, "protocol"]
            .iter()
            .find_map(|side| methods[side][method][part].as_str())
            .map(|reference| (schema, reference))
    });
    let (schema, reference) =
        found.unwrap_or_else(|| panic!("no ACP v2 schema for {part} of {method}"));
    (schema, reference.trim_start_matches("#/$defs/").to_string())
}

/// Each definition compiled once for the whole run: the tests share it across threads.
type Compiled = HashMap<(u16, String), Arc<Schema>>;

static COMPILED: LazyLock<Mutex<Compiled>> = LazyLock::new(Mutex::default);

/// What keeps `value` from being definition `name` of the version's schema.
fn mismatches(version: u16, name: &str, value: &Value) -> Vec<String> {
    let schema = {
        let mut cache = COMPILED.lock().unwrap();
        let key = (version, name.to_string());
        Arc::clone(cache.entry(key).or_insert_with(|| {
            let mut schema = root(version).clone();
            let object = schema.as_object_mut().unwrap();
            object.remove("anyOf");
            object.remove("allOf");
            assert!(object.contains_key("$defs") && object["$defs"].get(name).is_some());
            object.insert("$ref".into(), json!(format!("#/$defs/{name}")));
            let compiled = Schema::new(&schema);
            let unchecked = compiled.unchecked();
            assert!(
                unchecked.is_empty(),
                "ACP v{version} {name}: unchecked {unchecked:?}"
            );
            Arc::new(compiled)
        }))
    };
    schema.mismatches(value)
}

/// `value` held to definition `name` of the version's schema.
fn conform(version: u16, name: &str, value: &Value, message: &Value) {
    let mismatches = mismatches(version, name, value);
    assert!(
        mismatches.is_empty(),
        "rig sent a message that is not ACP v{version} {name}: {mismatches:?}\n{message}"
    );
}

/// What the test client has asked, to know what each response answers, and the version.
#[derive(Default)]
pub(super) struct Wire {
    asked: Mutex<HashMap<String, String>>,
    version: Mutex<Option<u16>>,
}

impl Wire {
    /// A request the client sends: its response is checked by its method.
    pub(super) fn sent(&self, message: &Value) {
        if let (Some(method), Some(id)) = (message["method"].as_str(), message.get("id")) {
            self.asked
                .lock()
                .unwrap()
                .insert(id.to_string(), method.to_string());
        }
    }

    /// A message the agent sent, held to its definition.
    pub(super) fn received(&self, message: &Value) {
        assert_eq!(message["jsonrpc"], "2.0", "not JSON-RPC 2.0: {message}");
        let asked = message
            .get("id")
            .and_then(|id| self.asked.lock().unwrap().get(&id.to_string()).cloned());
        if asked.as_deref() == Some("initialize")
            && let Some(version) = message["result"]["protocolVersion"].as_u64()
        {
            *self.version.lock().unwrap() = Some(u16::try_from(version).unwrap());
        }
        let version = self.version.lock().unwrap().unwrap_or(2);
        match (
            message.get("method").and_then(Value::as_str),
            message.get("id"),
        ) {
            (Some(method), Some(_)) => {
                let (schema, name) = definition(version, method, "request");
                conform(schema, &name, &message["params"], message);
            }
            (Some(method), None) => {
                let (schema, name) = definition(version, method, "notification");
                conform(schema, &name, &message["params"], message);
            }
            (None, _) if message.get("error").is_some() => {
                conform(version, "Error", &message["error"], message);
            }
            (None, _) => {
                let method = asked.unwrap_or_else(|| panic!("a response nothing asked: {message}"));
                let (schema, name) = definition(version, &method, "result");
                conform(schema, &name, &message["result"], message);
            }
        }
    }
}

#[test]
fn every_method_rig_answers_or_sends_has_a_definition_in_both_schemas() {
    for (method, part, _) in V1 {
        let (_, name) = definition(1, method, part);
        assert!(root(1)["$defs"].get(&name).is_some(), "v1 {name}");
    }
    let methods = root(2)["x-methods"].as_object().unwrap();
    for (side, table) in methods {
        for (method, parts) in table.as_object().unwrap() {
            for (part, reference) in parts.as_object().unwrap() {
                let name = reference.as_str().unwrap().trim_start_matches("#/$defs/");
                assert!(
                    root(2)["$defs"].get(name).is_some(),
                    "v2 {side} {method} {part}"
                );
            }
        }
    }
    for (method, part) in [
        ("initialize", "result"),
        ("session/new", "result"),
        ("session/resume", "result"),
        ("session/prompt", "result"),
        ("session/close", "result"),
        ("session/update", "notification"),
        ("session/request_permission", "request"),
        ("elicitation/create", "request"),
        ("auth/status", "result"),
        ("auth/status_update", "notification"),
    ] {
        assert_eq!(definition(2, method, part).0, 2, "{method}");
    }
    for (method, part) in [
        ("providers/list", "result"),
        ("providers/set", "result"),
        ("providers/disable", "result"),
    ] {
        let (schema, name) = definition(2, method, part);
        assert_eq!(schema, UNSTABLE, "{method}");
        assert!(root(UNSTABLE)["$defs"].get(&name).is_some(), "{method}");
    }
}

#[test]
fn the_schemas_reject_messages_a_client_could_not_read() {
    for version in [1, 2] {
        let (_, prompt) = definition(version, "session/prompt", "result");
        let (_, update) = definition(version, "session/update", "notification");
        let (_, permission) = definition(version, "session/request_permission", "request");
        if version == 1 {
            assert!(mismatches(1, &prompt, &json!({"stopReason":"end_turn"})).is_empty());
        }
        assert!(!mismatches(version, &prompt, &json!({"stopReason":7})).is_empty());
        assert!(!mismatches(version, &update, &json!({"update":{}})).is_empty());
        assert!(!mismatches(version, &permission, &json!({"sessionId":"s"})).is_empty());
        assert!(!mismatches(version, "Error", &json!({"message":"no code"})).is_empty());
    }
    let v1_update = json!({"sessionId":"s","update":{"sessionUpdate":"agent_message_chunk",
        "content":{"type":"text","text":"hi"}}});
    assert!(mismatches(1, "SessionNotification", &v1_update).is_empty());
    let unknown = json!({"sessionId":"s","update":{"sessionUpdate":"no_such_update"}});
    assert!(!mismatches(1, "SessionNotification", &unknown).is_empty());
}

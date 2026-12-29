//! What a sign-in asks the client through `elicitation/create`, built as ACP's own types (L11):
//! a form for a provider's API key, or the browser sign-in's address for the client to open
//! (so it opens where the person is, which may not be the machine rig runs on). Each is scoped
//! to the `auth/login` request it serves, and goes out under an id of its own, `rig-sign-in-<n>`,
//! by which its answer comes back. `elicitation/complete` tells the client a link's sign-in ended.

use std::collections::BTreeMap;

use acp::v2::{
    CompleteElicitationNotification, ElicitationPropertySchema, ElicitationPropertySchemaAllOf,
    ElicitationPropertySchemaAllOfType, ElicitationSchema, ElicitationSchemaProperties,
    ElicitationSchemaType, Integer, RequestId,
};
use acp::{
    CreateElicitationRequest, CreateElicitationResponse, ElicitationContentValue, ElicitationMode,
    ElicitationScope,
};
use serde_json::Value;

use crate::providers::Provider;

/// The form's one field.
const FIELD: &str = "key";

/// The id a sign-in's `elicitation/create` goes out under.
pub(in super::super) fn wire_id(number: u64) -> String {
    format!("rig-sign-in-{number}")
}

/// The sign-in an answer's id names, when it names one.
pub(in super::super) fn number(id: &Value) -> Option<u64> {
    let id = id.as_str()?;
    let parsed = id.strip_prefix("rig-sign-in-")?.parse().ok()?;
    (wire_id(parsed) == id).then_some(parsed)
}

/// The scope of an elicitation serving the client's request `id`. JSON-RPC ids reach here as a
/// string or an integer (`rpc::decode`); anything else has no request to name.
fn serving(id: &Value) -> Option<ElicitationScope> {
    let request_id = match id {
        Value::String(id) => RequestId::String(id.clone()),
        Value::Number(id) => RequestId::Integer(Integer::from(id.as_i64()?)),
        Value::Null | Value::Bool(_) | Value::Array(_) | Value::Object(_) => return None,
    };
    Some(ElicitationScope::Request { request_id })
}

/// A form asking for `provider`'s API key, for the client's request `id`.
pub(in super::super) fn key_form(provider: &Provider, id: &Value) -> Option<Value> {
    let name = provider.name();
    let field = ElicitationPropertySchemaAllOf {
        meta: None,
        default: None,
        description: Some(Some("Kept in rig's config on this machine.".to_string())),
        r#enum: None,
        format: None,
        max_length: None,
        min_length: Some(Some(Integer::from(1))),
        one_of: None,
        title: Some(Some(format!("{name} API key"))),
        r#type: ElicitationPropertySchemaAllOfType::String,
        extra: BTreeMap::new(),
    };
    let requested_schema = ElicitationSchema {
        meta: None,
        description: None,
        properties: ElicitationSchemaProperties {
            extra: BTreeMap::from([(FIELD.into(), ElicitationPropertySchema::AllOf(field))]),
        },
        required: Some(Some(vec![FIELD.into()])),
        title: None,
        r#type: ElicitationSchemaType::Object,
        extra: BTreeMap::new(),
    };
    let scope = serving(id)?;
    request(
        format!("Sign in to {name} with an API key"),
        ElicitationMode::Form {
            requested_schema,
            scope,
        },
    )
}

/// The browser sign-in `number`'s `address`, for the client to open, for its request `id`.
pub(in super::super) fn link(
    number: u64,
    address: &str,
    provider: &Provider,
    id: &Value,
) -> Option<Value> {
    let mode = ElicitationMode::Url {
        elicitation_id: wire_id(number),
        url: address.into(),
        scope: serving(id)?,
    };
    request(
        format!("Sign in to {} in your browser", provider.name()),
        mode,
    )
}

fn request(message: String, mode: ElicitationMode) -> Option<Value> {
    serde_json::to_value(CreateElicitationRequest { message, mode }).ok()
}

/// `elicitation/complete`'s params: the link of sign-in `number` has done its part.
pub(in super::super) fn complete(number: u64) -> Option<Value> {
    serde_json::to_value(CompleteElicitationNotification {
        meta: None,
        elicitation_id: wire_id(number),
        extra: BTreeMap::new(),
    })
    .ok()
}

/// What the person did with what was asked.
#[derive(Debug, PartialEq, Eq)]
pub(in super::super) enum Answer {
    /// Accepted, with the key when it was a form.
    Accepted(Option<String>),
    /// Declined, cancelled, or an answer that is not the schema's (an error reply included).
    Refused,
}

/// The client's answer to `elicitation/create`.
pub(in super::super) fn answer(result: &Value) -> Answer {
    match serde_json::from_value::<CreateElicitationResponse>(result.clone()) {
        Ok(CreateElicitationResponse::Accept { content }) => {
            let key = content.and_then(|mut fields| match fields.remove(FIELD) {
                Some(ElicitationContentValue::String(key)) => Some(key.trim().to_string()),
                Some(_) | None => None,
            });
            Answer::Accepted(key.filter(|key| !key.is_empty()))
        }
        Ok(CreateElicitationResponse::Decline | CreateElicitationResponse::Cancel) | Err(_) => {
            Answer::Refused
        }
    }
}

#[cfg(test)]
#[path = "asking_tests.rs"]
mod tests;

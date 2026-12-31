//! The shared Exa HTTP exchange on the web and gate ports: no network stack of its own (A7),
//! every address gated before it leaves the machine (B1a), every answer untrusted data (C5).

use std::time::{Duration, Instant};

use contracts::gate::{Effect, Gate, Needs, Subject, Verdict};
use contracts::tool::{ToolError, ToolOutput};
use contracts::web::{Method, Part, Request};
use serde_json::Value;

use super::{format, request};

const ERROR_BODY_LIMIT: usize = 2000;

/// Where and under what name an Exa request goes out.
pub(super) struct Target<'a> {
    pub(super) tool: &'a str,
    pub(super) label: &'a str,
    pub(super) address: &'a str,
    pub(super) subject: &'a str,
}

/// Send `body` to `address`, gate it as `subject`, and render the JSON answer with `render`.
pub(super) fn run(
    web: &dyn contracts::web::Web,
    gate: &dyn Gate,
    key: &Result<String, String>,
    target: &Target<'_>,
    body: &[u8],
    render: impl FnOnce(&Value, &str) -> Result<String, String>,
) -> Result<ToolOutput, ToolError> {
    let effect = Effect {
        tool: target.tool,
        subject: Subject::Address(target.subject),
        summary: target.subject,
        needs: Needs::ReadOnlyNetwork,
    };
    match gate.check(effect) {
        Verdict::Allow => {}
        Verdict::Deny(why) => return Err(crate::refused(&why)),
        Verdict::Workspace | Verdict::ReadOnly => {
            return Err(crate::refused(
                "Exa must reach the network outside the sandbox",
            ));
        }
    }
    let key = key.clone().map_err(ToolError::Failed)?;
    let auth = format!("Bearer {key}");
    let headers: [(&str, &str); 2] = [
        ("authorization", &auth),
        ("content-type", "application/json"),
    ];
    let deadline = Instant::now() + Duration::from_secs(request::DEADLINE_SECS);
    let exchange = Request {
        method: Method::Post,
        address: target.address,
        headers: &headers,
        body,
        deadline,
        limit: request::RESPONSE_LIMIT,
    };
    let mut status = None;
    let mut collected = Vec::new();
    let mut overflow = false;
    let result = web.exchange(&exchange, &mut |part| match part {
        Part::Sent | Part::Closed { .. } => true,
        Part::Head { status: code, .. } => {
            status = Some(code);
            true
        }
        Part::Body(bytes) => take(&mut collected, bytes, status, &mut overflow),
        Part::Event(text) => take(&mut collected, text.as_bytes(), status, &mut overflow),
    });
    if overflow {
        return Err(ToolError::Failed(format!(
            "{} failed: response too large",
            target.label
        )));
    }
    if let Err(error) = result {
        return Err(ToolError::Failed(format::safe(
            &format!("{} failed: {error}", target.label),
            &key,
        )));
    }
    let Some(code) = status else {
        return Err(ToolError::Failed(format!(
            "{} failed: no response",
            target.label
        )));
    };
    if !(200..300).contains(&code) {
        let detail = format::plain(&String::from_utf8_lossy(&collected), 300);
        let why = if detail.is_empty() {
            "no detail".to_owned()
        } else {
            detail
        };
        return Err(ToolError::Failed(format::safe(
            &format!("{} failed (HTTP {code}): {why}", target.label),
            &key,
        )));
    }
    let data: Value = serde_json::from_slice(&collected).map_err(|error| {
        ToolError::Failed(format::safe(
            &format!(
                "{} failed: response was not valid JSON: {error}",
                target.label
            ),
            &key,
        ))
    })?;
    render(&data, &key)
        .map_err(|why| {
            ToolError::Failed(format::safe(
                &format!("{} failed: {why}", target.label),
                &key,
            ))
        })
        .map(ToolOutput::from)
}

fn take(collected: &mut Vec<u8>, chunk: &[u8], status: Option<u16>, overflow: &mut bool) -> bool {
    let ok = status.is_some_and(|code| (200..300).contains(&code));
    let limit = if ok {
        request::RESPONSE_LIMIT
    } else {
        ERROR_BODY_LIMIT
    };
    if collected.len().saturating_add(chunk.len()) > limit {
        if ok {
            *overflow = true;
        }
        return false;
    }
    collected.extend_from_slice(chunk);
    true
}

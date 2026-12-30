//! The web_search tool on the web and gate ports: no network stack of its own (A7), every query
//! gated before it leaves the machine (B1a, B6), every answer treated as untrusted data (C5).

use std::time::{Duration, Instant};

use contracts::gate::{Effect, Needs, Subject, Verdict};
use contracts::tool::{Tool, ToolError, ToolOutput, ToolSpec};
use contracts::web::{Method, Part, Request};
use serde_json::Value;

use super::{WebSearchTool, format, request, validate};

const ERROR_BODY_LIMIT: usize = 2000;

impl Tool for WebSearchTool<'_> {
    fn spec(&self) -> ToolSpec {
        super::spec::of()
    }

    fn brief(&self) -> ToolSpec {
        ToolSpec {
            name: super::NAME.to_owned(),
            description: include_str!("brief.md").trim_ascii_end().to_owned(),
            input: self.spec().input,
        }
    }

    fn call(&self, arguments: &Value) -> Result<ToolOutput, ToolError> {
        let args = validate::Args::parse(arguments).map_err(ToolError::Failed)?;
        let subject = request::summary(&args);
        let effect = Effect {
            tool: "bash",
            subject: Subject::Address(&subject),
            summary: &subject,
            needs: Needs::ReadOnlyNetwork,
        };
        match self.gate.check(effect) {
            Verdict::Allow => {}
            Verdict::Deny(why) => return Err(crate::refused(&why)),
            Verdict::Workspace | Verdict::ReadOnly => {
                return Err(crate::refused(
                    "web search must reach the network outside the sandbox",
                ));
            }
        }
        let key = self.key.clone().map_err(ToolError::Failed)?;
        let auth = format!("Bearer {key}");
        let headers: [(&str, &str); 2] = [
            ("authorization", &auth),
            ("content-type", "application/json"),
        ];
        let body = request::body(&args).map_err(ToolError::Failed)?;
        let deadline = Instant::now() + Duration::from_secs(request::DEADLINE_SECS);
        let exchange = Request {
            method: Method::Post,
            address: request::ADDRESS,
            headers: &headers,
            body: &body,
            deadline,
            limit: request::RESPONSE_LIMIT,
        };

        let mut status = None;
        let mut collected = Vec::new();
        let mut overflow = false;
        let result = self.web.exchange(&exchange, &mut |part| match part {
            Part::Sent | Part::Closed { .. } => true,
            Part::Head { status: code, .. } => {
                status = Some(code);
                true
            }
            Part::Body(bytes) => take(&mut collected, bytes, status, &mut overflow),
            Part::Event(text) => take(&mut collected, text.as_bytes(), status, &mut overflow),
        });
        if overflow {
            return Err(ToolError::Failed(
                "Exa search failed: response too large".to_owned(),
            ));
        }
        if let Err(error) = result {
            return Err(ToolError::Failed(format::safe(
                &format!("Exa search failed: {error}"),
                &key,
            )));
        }
        let Some(code) = status else {
            return Err(ToolError::Failed(
                "Exa search failed: no response".to_owned(),
            ));
        };
        if !(200..300).contains(&code) {
            let detail = format::plain(&String::from_utf8_lossy(&collected), 300);
            let why = if detail.is_empty() {
                "no detail".to_owned()
            } else {
                detail
            };
            return Err(ToolError::Failed(format::safe(
                &format!("Exa search failed (HTTP {code}): {why}"),
                &key,
            )));
        }
        let data: Value = serde_json::from_slice(&collected).map_err(|error| {
            ToolError::Failed(format::safe(
                &format!("Exa search failed: response was not valid JSON: {error}"),
                &key,
            ))
        })?;
        let Some(results) = data.get("results").and_then(Value::as_array) else {
            return Err(ToolError::Failed(
                "Exa search failed: response has no results array".to_owned(),
            ));
        };
        Ok(format::results(
            results,
            &args.query,
            &key,
            args.highlights.unwrap_or(true),
            args.max_characters,
        )
        .into())
    }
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

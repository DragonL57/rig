//! `web_fetch`: page text through Exa's `/contents` endpoint (B1a, C5).

use contracts::gate::Gate;
use contracts::tool::{Tool, ToolError, ToolOutput, ToolSpec};
use contracts::web::Web;
use serde_json::Value;

use super::{exchange, format, key, request, spec, validate};

const NAME: &str = "web_fetch";

pub struct WebFetchTool<'a> {
    web: &'a dyn Web,
    gate: &'a dyn Gate,
    key: Result<String, String>,
}

impl<'a> WebFetchTool<'a> {
    #[must_use]
    pub fn new(web: &'a dyn Web, gate: &'a dyn Gate) -> Self {
        Self::with(web, gate, key::read())
    }

    #[must_use]
    pub(crate) fn with(web: &'a dyn Web, gate: &'a dyn Gate, key: Result<String, String>) -> Self {
        Self { web, gate, key }
    }
}

impl Tool for WebFetchTool<'_> {
    fn spec(&self) -> ToolSpec {
        spec::of(
            NAME,
            include_str!("web_fetch/told.md"),
            include_str!("web_fetch/arguments.json"),
        )
    }

    fn brief(&self) -> ToolSpec {
        ToolSpec {
            name: NAME.to_owned(),
            description: include_str!("web_fetch/brief.md")
                .trim_ascii_end()
                .to_owned(),
            input: self.spec().input,
        }
    }

    fn call(&self, arguments: &Value) -> Result<ToolOutput, ToolError> {
        let args = validate::FetchArgs::parse(arguments).map_err(ToolError::Failed)?;
        let subject = request::fetch_summary(&args);
        let body = request::fetch_body(&args).map_err(ToolError::Failed)?;
        exchange::run(
            self.web,
            self.gate,
            &self.key,
            &exchange::Target {
                tool: "web_fetch",
                label: "Exa fetch",
                address: request::FETCH_ADDRESS,
                subject: &subject,
            },
            &body,
            |data, key| {
                let Some(results) = data.get("results").and_then(Value::as_array) else {
                    return Err("response has no results array".to_owned());
                };
                Ok(format::contents(results, key))
            },
        )
    }
}

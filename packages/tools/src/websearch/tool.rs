//! The web_search tool on the shared Exa exchange (B1a, C5).

use contracts::tool::{Tool, ToolError, ToolOutput, ToolSpec};
use serde_json::Value;

use super::{WebSearchTool, exchange, format, request, validate};

impl Tool for WebSearchTool<'_> {
    fn spec(&self) -> ToolSpec {
        super::spec::of(
            super::NAME,
            include_str!("told.md"),
            include_str!("arguments.json"),
        )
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
        let body = request::body(&args).map_err(ToolError::Failed)?;
        let highlights = args.highlights.unwrap_or(true);
        let max_characters = args.max_characters;
        let query = args.query;
        exchange::run(
            self.web,
            self.gate,
            &self.key,
            &exchange::Target {
                tool: "web_search",
                label: "Exa search",
                address: request::ADDRESS,
                subject: &subject,
            },
            &body,
            |data, key| {
                let Some(results) = data.get("results").and_then(Value::as_array) else {
                    return Err("response has no results array".to_owned());
                };
                Ok(format::results(
                    results,
                    &query,
                    key,
                    highlights,
                    max_characters,
                ))
            },
        )
    }
}

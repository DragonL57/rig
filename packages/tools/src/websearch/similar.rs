//! `find_similar`: similar pages through Exa's `/find_similar` endpoint (B1a, C5).

use contracts::gate::Gate;
use contracts::tool::{Tool, ToolError, ToolOutput, ToolSpec};
use contracts::web::Web;
use serde_json::Value;

use super::{exchange, format, key, request, spec, validate};

const NAME: &str = "find_similar";

pub struct FindSimilarTool<'a> {
    web: &'a dyn Web,
    gate: &'a dyn Gate,
    key: Result<String, String>,
}

impl<'a> FindSimilarTool<'a> {
    #[must_use]
    pub fn new(web: &'a dyn Web, gate: &'a dyn Gate) -> Self {
        Self::with(web, gate, key::read())
    }

    #[must_use]
    pub(crate) fn with(web: &'a dyn Web, gate: &'a dyn Gate, key: Result<String, String>) -> Self {
        Self { web, gate, key }
    }
}

impl Tool for FindSimilarTool<'_> {
    fn spec(&self) -> ToolSpec {
        spec::of(
            NAME,
            include_str!("find_similar/told.md"),
            include_str!("find_similar/arguments.json"),
        )
    }

    fn brief(&self) -> ToolSpec {
        ToolSpec {
            name: NAME.to_owned(),
            description: include_str!("find_similar/brief.md")
                .trim_ascii_end()
                .to_owned(),
            input: self.spec().input,
        }
    }

    fn call(&self, arguments: &Value) -> Result<ToolOutput, ToolError> {
        let args = validate::SimilarArgs::parse(arguments).map_err(ToolError::Failed)?;
        let subject = request::similar_summary(&args);
        let body = request::similar_body(&args).map_err(ToolError::Failed)?;
        let max_characters = args.max_characters;
        exchange::run(
            self.web,
            self.gate,
            &self.key,
            &exchange::Target {
                tool: "find_similar",
                label: "Exa find_similar",
                address: request::SIMILAR_ADDRESS,
                subject: &subject,
            },
            &body,
            |data, key| {
                let Some(results) = data.get("results").and_then(Value::as_array) else {
                    return Err("response has no results array".to_owned());
                };
                Ok(format::results(
                    results,
                    "similar pages",
                    key,
                    false,
                    max_characters,
                ))
            },
        )
    }
}

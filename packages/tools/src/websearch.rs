//! A web search tool on the Exa Search API, through the web and gate ports (ARCHITECTURE.md B1a,
//! B6): it holds no network stack (A7), asks before sending a query off the machine, and treats
//! every returned page as untrusted data (C5).

use contracts::gate::Gate;
use contracts::web::Web;

const NAME: &str = "web_search";

/// Web search through the web port, gated like any other call past the sandbox.
pub struct WebSearchTool<'a> {
    web: &'a dyn Web,
    gate: &'a dyn Gate,
    key: Result<String, String>,
}

impl<'a> WebSearchTool<'a> {
    #[must_use]
    pub fn new(web: &'a dyn Web, gate: &'a dyn Gate) -> Self {
        Self {
            web,
            gate,
            key: key::read(),
        }
    }
}

mod format;
mod key;
mod request;
mod spec;
mod tool;
mod validate;

#[cfg(test)]
#[path = "websearch_tests.rs"]
mod tests;

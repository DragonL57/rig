//! Exa tools (`web_search`, `web_fetch`, `find_similar`) on the web and gate ports
//! (ARCHITECTURE.md B1a): they hold no network stack (A7) and treat every returned page as
//! untrusted data (C5).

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

mod exchange;
mod fetch;
mod format;
mod key;
mod request;
mod similar;
mod spec;
mod tool;
mod validate;

pub use self::fetch::WebFetchTool;
pub use self::similar::FindSimilarTool;

#[cfg(test)]
#[path = "websearch_tests.rs"]
mod tests;

//! The Exa search request, built as one bounded HTTP exchange on the web port.

use serde_json::{Map, Value, json};

use super::validate::Args;

pub(super) const ADDRESS: &str = "https://api.exa.ai/search";
pub(super) const SUBJECT: &str = "https://api.exa.ai/search POST";
pub(super) const DEADLINE_SECS: u64 = 20;
pub(super) const RESPONSE_LIMIT: usize = 1_000_000;
pub(super) const MAX_OUTPUT_CHARS: usize = 12_000;

pub(super) fn body(args: &Args) -> Result<Vec<u8>, String> {
    let mut fields = Map::new();
    fields.insert("query".to_owned(), Value::String(args.query.clone()));
    if let Some(kind) = &args.r#type {
        fields.insert("type".to_owned(), Value::String(kind.clone()));
    }
    if let Some(n) = args.num_results {
        fields.insert("numResults".to_owned(), json!(n));
    }
    if let Some(domains) = &args.include_domains {
        fields.insert("includeDomains".to_owned(), json!(domains));
    }
    if let Some(domains) = &args.exclude_domains {
        fields.insert("excludeDomains".to_owned(), json!(domains));
    }
    if let Some(code) = &args.user_location {
        fields.insert("userLocation".to_owned(), Value::String(code.clone()));
    }
    let mut contents = Map::new();
    contents.insert(
        "highlights".to_owned(),
        json!(args.highlights.unwrap_or(true)),
    );
    if let Some(chars) = args.max_characters {
        contents.insert("text".to_owned(), json!({"maxCharacters": chars}));
    }
    if let Some(hours) = args.max_age_hours {
        contents.insert("maxAgeHours".to_owned(), json!(hours));
    }
    fields.insert("contents".to_owned(), Value::Object(contents));
    serde_json::to_vec(&Value::Object(fields))
        .map_err(|error| format!("cannot encode request: {error}"))
}

pub(super) fn summary(args: &Args) -> String {
    format!(
        "{} query={}",
        SUBJECT,
        super::format::plain(&args.query, super::validate::MAX_QUERY_CHARS)
    )
}

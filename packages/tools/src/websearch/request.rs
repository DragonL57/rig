//! The Exa search request, built as one bounded HTTP exchange on the web port.

use std::fmt::Write as _;

use serde_json::{Map, Value, json};

use super::validate::Args;

pub(super) const ADDRESS: &str = "https://api.exa.ai/search";
pub(super) const SUBJECT: &str = "https://api.exa.ai/search POST";
pub(super) const FETCH_ADDRESS: &str = "https://api.exa.ai/contents";
pub(super) const FETCH_SUBJECT: &str = "https://api.exa.ai/contents POST";
pub(super) const SIMILAR_ADDRESS: &str = "https://api.exa.ai/find_similar";
pub(super) const SIMILAR_SUBJECT: &str = "https://api.exa.ai/find_similar POST";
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

pub(super) fn fetch_body(args: &super::validate::FetchArgs) -> Result<Vec<u8>, String> {
    let mut fields = Map::new();
    fields.insert("urls".to_owned(), json!(args.urls));
    if let Some(text) = args.text {
        fields.insert("text".to_owned(), json!(text));
    }
    if let Some(highlights) = args.highlights {
        fields.insert("highlights".to_owned(), json!(highlights));
    }
    if let Some(summary) = args.summary {
        fields.insert("summary".to_owned(), json!(summary));
    }
    if let Some(chars) = args.max_characters {
        fields.insert("maxCharacters".to_owned(), json!(chars));
    }
    serde_json::to_vec(&Value::Object(fields))
        .map_err(|error| format!("cannot encode request: {error}"))
}

pub(super) fn fetch_summary(args: &super::validate::FetchArgs) -> String {
    let urls = args
        .urls
        .iter()
        .map(|url| super::format::plain(url, MAX_URL_SUMMARY))
        .collect::<Vec<_>>()
        .join(", ");
    format!("{} urls={urls} count={}", FETCH_SUBJECT, args.urls.len())
}

pub(super) fn similar_body(args: &super::validate::SimilarArgs) -> Result<Vec<u8>, String> {
    let mut fields = Map::new();
    if let Some(url) = &args.url {
        fields.insert("url".to_owned(), Value::String(url.clone()));
    }
    if let Some(id) = &args.document_id {
        fields.insert("documentId".to_owned(), Value::String(id.clone()));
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
    if let Some(chars) = args.max_characters {
        fields.insert(
            "contents".to_owned(),
            json!({"text": {"maxCharacters": chars}}),
        );
    }
    serde_json::to_vec(&Value::Object(fields))
        .map_err(|error| format!("cannot encode request: {error}"))
}

pub(super) fn similar_summary(args: &super::validate::SimilarArgs) -> String {
    let subject = args
        .url
        .as_deref()
        .or(args.document_id.as_deref())
        .unwrap_or_default();
    let mut summary = format!(
        "{} from={}",
        SIMILAR_SUBJECT,
        super::format::plain(subject, MAX_URL_SUMMARY)
    );
    if let Some(domains) = &args.include_domains {
        let _ = write!(summary, " includeDomains={}", join(domains));
    }
    if let Some(domains) = &args.exclude_domains {
        let _ = write!(summary, " excludeDomains={}", join(domains));
    }
    summary
}

fn join(values: &[String]) -> String {
    values
        .iter()
        .map(|value| super::format::plain(value, MAX_URL_SUMMARY))
        .collect::<Vec<_>>()
        .join(", ")
}

/// URLs are validated to at most 2048 bytes, so a summary leaves none of them out (A1).
const MAX_URL_SUMMARY: usize = 2048;

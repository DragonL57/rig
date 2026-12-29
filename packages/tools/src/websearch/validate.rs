//! Strict web_search argument validation; schema keyword limits live in `apps/cli/tests/suite/exec.rs`.

use serde_json::Value;

pub(super) const MAX_QUERY_CHARS: usize = 2000;
const MAX_DOMAINS: usize = 1200;
const MAX_DOMAIN_CHARS: usize = 253;
const SEARCH_TYPES: [&str; 4] = ["auto", "lite", "deep-lite", "deep"];

pub(super) struct Args {
    pub(super) query: String,
    pub(super) r#type: Option<String>,
    pub(super) num_results: Option<u64>,
    pub(super) include_domains: Option<Vec<String>>,
    pub(super) exclude_domains: Option<Vec<String>>,
    pub(super) user_location: Option<String>,
    pub(super) highlights: Option<bool>,
    pub(super) max_characters: Option<usize>,
    pub(super) max_age_hours: Option<i64>,
}

impl Args {
    pub(super) fn parse(arguments: &Value) -> Result<Self, String> {
        let object = arguments.as_object().ok_or("arguments must be an object")?;
        const FIELDS: [&str; 9] = [
            "query",
            "type",
            "numResults",
            "includeDomains",
            "excludeDomains",
            "userLocation",
            "highlights",
            "maxCharacters",
            "maxAgeHours",
        ];
        if let Some(key) = object.keys().find(|name| !FIELDS.contains(&name.as_str())) {
            return Err(format!("unknown argument: {key}"));
        }
        let query = object
            .get("query")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default();
        if query.is_empty() || query.chars().count() > MAX_QUERY_CHARS {
            return Err(format!(
                "query must be a non-empty string of at most {MAX_QUERY_CHARS} characters"
            ));
        }
        let r#type = match object.get("type") {
            None | Some(Value::Null) => None,
            Some(value) => {
                let kind = value.as_str().ok_or("type must be a string")?;
                if !SEARCH_TYPES.contains(&kind) {
                    return Err(format!("type must be one of {}", SEARCH_TYPES.join(", ")));
                }
                Some(kind.to_owned())
            }
        };
        let num_results = optional_u64(object, "numResults", 1, 100)?;
        let include_domains = optional_domains(object, "includeDomains")?;
        let exclude_domains = optional_domains(object, "excludeDomains")?;
        let user_location = match object.get("userLocation") {
            None | Some(Value::Null) => None,
            Some(value) => {
                let code = value.as_str().ok_or("userLocation must be a string")?;
                if code.len() != 2 || !code.bytes().all(|b| b.is_ascii_alphabetic()) {
                    return Err(
                        "userLocation must be a two-letter ISO 3166-1 country code".to_owned()
                    );
                }
                Some(code.to_ascii_uppercase())
            }
        };
        let highlights = match object.get("highlights") {
            None | Some(Value::Null) => None,
            Some(value) => Some(value.as_bool().ok_or("highlights must be a boolean")?),
        };
        let max_characters = optional_u64(object, "maxCharacters", 100, 10_000)?
            .and_then(|n| usize::try_from(n).ok());
        let max_age_hours = match object.get("maxAgeHours") {
            None | Some(Value::Null) => None,
            Some(value) => {
                let hours = value.as_i64().ok_or("maxAgeHours must be an integer")?;
                if !(-1..=720).contains(&hours) {
                    return Err("maxAgeHours must be between -1 and 720".to_owned());
                }
                Some(hours)
            }
        };
        Ok(Self {
            query: query.to_owned(),
            r#type,
            num_results,
            include_domains,
            exclude_domains,
            user_location,
            highlights,
            max_characters,
            max_age_hours,
        })
    }
}

fn optional_u64(
    object: &serde_json::Map<String, Value>,
    name: &str,
    low: u64,
    high: u64,
) -> Result<Option<u64>, String> {
    match object.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => match value.as_u64() {
            Some(n) if (low..=high).contains(&n) => Ok(Some(n)),
            _ => Err(format!(
                "{name} must be an integer between {low} and {high}"
            )),
        },
    }
}

fn optional_domains(
    object: &serde_json::Map<String, Value>,
    name: &str,
) -> Result<Option<Vec<String>>, String> {
    match object.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Array(items)) => {
            if items.len() > MAX_DOMAINS {
                return Err(format!("{name} must hold at most {MAX_DOMAINS} domains"));
            }
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                let domain = item.as_str().unwrap_or_default().trim();
                if domain.is_empty() || domain.chars().count() > MAX_DOMAIN_CHARS {
                    return Err(format!(
                        "{name} holds a domain that is empty or past {MAX_DOMAIN_CHARS} characters"
                    ));
                }
                out.push(domain.to_owned());
            }
            Ok(Some(out))
        }
        Some(_) => Err(format!("{name} must be an array of strings")),
    }
}

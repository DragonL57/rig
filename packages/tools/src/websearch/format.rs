//! Cleaning and formatting of Exa's answer (C5): control and bidi characters are stripped to
//! spaces, non-http(s) URLs are dropped, the key is redacted and output is bounded.

use serde_json::Value;

use super::request::MAX_OUTPUT_CHARS;

const MAX_HIGHLIGHTS: usize = 2;
const MAX_HIGHLIGHT_CHARS: usize = 400;
const MAX_TITLE_CHARS: usize = 140;
const MAX_URL_CHARS: usize = 2048;
const MAX_DATE_CHARS: usize = 24;
const MAX_TEXT_CHARS: usize = 800;
const MAX_TEXT_LIMIT: usize = 10_000;
const MAX_CONTENTS_CHARS: usize = 10_000;

pub(super) fn clean(value: &Value, limit: usize) -> String {
    let Some(text) = value.as_str() else {
        return String::new();
    };
    plain(text, limit)
}

pub(super) fn plain(text: &str, limit: usize) -> String {
    let cleaned: String = text
        .chars()
        .map(|ch| if is_unsafe(ch) { ' ' } else { ch })
        .collect();
    cleaned
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(limit)
        .collect()
}

/// Redact the key and strip unsafe characters while keeping the formatter's line breaks.
pub(super) fn safe(text: &str, key: &str) -> String {
    let hidden = if key.is_empty() {
        text.to_owned()
    } else {
        text.replace(key, "[redacted]")
    };
    hidden
        .chars()
        .map(|ch| if is_unsafe(ch) { ' ' } else { ch })
        .take(MAX_OUTPUT_CHARS)
        .collect()
}

pub(super) fn is_unsafe(ch: char) -> bool {
    matches!(ch as u32,
        0x0000..=0x0008 | 0x000b..=0x000d | 0x000e..=0x001f |
        0x007f..=0x009f | 0x00ad | 0x034f | 0x061c | 0x115f..=0x1160 |
        0x180e | 0x200b..=0x200f | 0x2028..=0x202e | 0x2060..=0x2069 |
        0x3164 | 0xfeff | 0xffa0 | 0xe0001 | 0xe0020..=0xe007f)
}

fn usable(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    (lower.starts_with("https://") || lower.starts_with("http://"))
        && !url.chars().any(char::is_whitespace)
}

pub(super) fn results(
    results: &[Value],
    query: &str,
    key: &str,
    highlights: bool,
    max_characters: Option<usize>,
) -> String {
    if results.is_empty() {
        return format!("No results for \"{}\".", plain(query, 200));
    }
    let mut out = String::new();
    let mut count = 0;
    for item in results {
        let url = clean(item.get("url").unwrap_or(&Value::Null), MAX_URL_CHARS);
        if !usable(&url) {
            continue;
        }
        count += 1;
        let title = clean(item.get("title").unwrap_or(&Value::Null), MAX_TITLE_CHARS);
        let title = if title.is_empty() {
            "Untitled".to_owned()
        } else {
            title
        };
        let date = clean(
            item.get("publishedDate").unwrap_or(&Value::Null),
            MAX_DATE_CHARS,
        );
        let heading = if date.is_empty() {
            format!("{count}. {title} - {url}")
        } else {
            format!("{count}. {title} - {url} ({date})")
        };
        let excerpt = excerpt(item, highlights, max_characters);
        let entry = if excerpt.is_empty() {
            heading
        } else {
            format!("{heading}\n{excerpt}")
        };
        if out.len() + entry.len() > MAX_OUTPUT_CHARS {
            break;
        }
        out.push_str(&entry);
        out.push('\n');
    }
    if out.is_empty() {
        "No usable results.".to_owned()
    } else {
        safe(out.trim_end(), key)
    }
}

fn excerpt(item: &Value, highlights: bool, max_characters: Option<usize>) -> String {
    if highlights {
        let excerpt = highlighted(item);
        if !excerpt.is_empty() {
            return excerpt;
        }
    }
    text_excerpt(item, max_characters)
}

fn highlighted(item: &Value) -> String {
    let Some(items) = item.get("highlights").and_then(Value::as_array) else {
        return String::new();
    };
    items
        .iter()
        .filter_map(|value| {
            let line = clean(value, MAX_HIGHLIGHT_CHARS);
            (!line.is_empty()).then_some(line)
        })
        .take(MAX_HIGHLIGHTS)
        .collect::<Vec<_>>()
        .join(" ... ")
}

fn text_excerpt(item: &Value, max_characters: Option<usize>) -> String {
    let limit = max_characters.unwrap_or(MAX_TEXT_CHARS).min(MAX_TEXT_LIMIT);
    clean(item.get("text").unwrap_or(&Value::Null), limit)
}

/// Format `/contents` results: only http(s) pages, cleaned and key-redacted.
pub(super) fn contents(results: &[Value], key: &str) -> String {
    let mut out = String::new();
    let mut count = 0;
    for item in results {
        let url = clean(item.get("url").unwrap_or(&Value::Null), MAX_URL_CHARS);
        if !usable(&url) {
            continue;
        }
        count += 1;
        let title = clean(item.get("title").unwrap_or(&Value::Null), MAX_TITLE_CHARS);
        let heading = if title.is_empty() {
            format!("{count}. {url}")
        } else {
            format!("{count}. {title} - {url}")
        };
        let body = [
            item.get("text").map(|v| clean(v, MAX_CONTENTS_CHARS)),
            item.get("summary").map(|v| clean(v, MAX_CONTENTS_CHARS)),
            Some(highlighted(item)),
        ]
        .into_iter()
        .flatten()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
        let entry = if body.is_empty() {
            heading
        } else {
            format!("{heading}\n{body}")
        };
        if out.len() + entry.len() > MAX_OUTPUT_CHARS {
            break;
        }
        out.push_str(&entry);
        out.push('\n');
    }
    if out.is_empty() {
        "No usable page content.".to_owned()
    } else {
        safe(out.trim_end(), key)
    }
}

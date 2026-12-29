//! The headers a provider's request goes out with, including OpenCode Go's required session id.

use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

/// `request` with `headers`, each as it is given, plus OpenCode Go's required session id where
/// `address` is its inference gateway and the caller set none.
pub(crate) fn with<B>(
    request: ureq::RequestBuilder<B>,
    address: &str,
    headers: &[(&str, &str)],
) -> ureq::RequestBuilder<B> {
    let request = (headers.iter()).fold(request, |request, (name, value)| {
        request.header(*name, *value)
    });
    match session_header(address, headers) {
        Some((name, value)) => request.header(name, value),
        None => request,
    }
}

/// OpenCode Go returns 400 MissingSessionID without a stable session id, even for models that
/// speak Responses, Messages or chat completions; one id per process keeps a conversation's
/// requests on the same route.
fn session_header(address: &str, headers: &[(&str, &str)]) -> Option<(&'static str, &'static str)> {
    let go = [
        "https://opencode.ai/inference/go",
        "https://opencode.ai/zen/go",
    ]
    .iter()
    .any(|base| {
        address
            .strip_prefix(base)
            .is_some_and(|tail| tail.is_empty() || matches!(tail.as_bytes()[0], b'/' | b'?' | b'#'))
    });
    if !go
        || headers
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case("x-opencode-session"))
    {
        return None;
    }
    static SESSION: OnceLock<String> = OnceLock::new();
    let value = SESSION.get_or_init(|| {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        format!("llx-{}-{now}", std::process::id())
    });
    Some(("x-opencode-session", value.as_str()))
}

#[cfg(test)]
#[path = "headers_tests.rs"]
mod tests;

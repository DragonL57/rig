//! A host's failure as the providers that speak JSON over HTTP report it: why there is no
//! answer ([`ApiError`]), what a refusal is worth ([`refused`]), and what an error in a reply says.

use std::fmt;
use std::time::Duration;

use serde_json::Value;

use crate::retry::Attempt;
use crate::window::too_long;

/// Statuses a moment's wait may mend on any host: a timeout, a rate limit, an upstream gone or
/// overloaded.
const TRANSIENT: [u16; 7] = [408, 429, 500, 502, 503, 504, 529];

/// A router's name for a refusal of a conversation longer than the model takes.
const LONG: &str = "context_length_exceeded";

/// Why a request to a host came to no answer.
#[derive(Debug, PartialEq, Eq)]
pub enum ApiError {
    /// The key was refused: `/login` again, or fix the key's variable.
    Auth(String),
    /// The host or the model answered with an error.
    Http(u16, String),
    /// No answer: offline, DNS, timeout.
    Network(String),
    /// An answer that does not have the expected shape.
    Invalid(String),
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Auth(message) => write!(
                f,
                "refused the key: {message}; type /login, or check the key's variable"
            ),
            Self::Http(status, message) => write!(f, "answered {status}: {message}"),
            Self::Network(message) => write!(f, "unreachable: {message}"),
            Self::Invalid(message) => write!(f, "unexpected answer: {message}"),
        }
    }
}

impl ApiError {
    /// Whether the host refused a conversation longer than its model takes: a shorter one may be
    /// asked again.
    #[must_use]
    pub fn too_long(&self) -> bool {
        matches!(self, Self::Http(status, message) if too_long(*status, message))
    }

    /// Whether it refused the request for what is in it, a picture it does not take say.
    #[must_use]
    pub fn of_content(&self) -> bool {
        matches!(self, Self::Http(400 | 404 | 413 | 415 | 422, _))
    }
}

/// What a refusal with `status` that says `message` is worth, from a host called with a key:
/// asked again, after the wait it `asked` for where it named one, or said at once. An account with
/// nothing left, and a request larger than a minute's tokens, answer as a rate limit does, and no
/// wait mends them.
pub fn refused<T>(status: u16, message: String, asked: Option<Duration>) -> Attempt<T, ApiError> {
    let lasting = spent(&message) || too_long(status, &message);
    // A 402 with a wait is OpenRouter's in-flight budget, of a moment; one with none, the
    // account's credits.
    let of_a_moment = transient(status) || (status == 402 && asked.is_some());
    let error = ApiError::Http(status, message);
    match (of_a_moment && !lasting, asked) {
        (true, Some(wait)) => Attempt::After(error, wait),
        (true, None) => Attempt::Again(error),
        (false, _) => Attempt::Done(Err(error)),
    }
}

/// Whether a wait may mend `status`.
pub(crate) fn transient(status: u16) -> bool {
    TRANSIENT.contains(&status)
}

/// Whether a failure's `message` says the account has nothing left to spend: hosts answer it
/// with a rate limit's 429 (Moonshot, Z.AI, OpenAI's `insufficient_quota`), and no wait mends it.
/// Gemini words its limit of a minute as an empty account, then names the metric: that one ends.
fn spent(message: &str) -> bool {
    let message = message.to_ascii_lowercase();
    if message.contains("quota exceeded for metric") {
        return false;
    }
    [
        "insufficient balance",
        "insufficient_quota",
        "recharge",
        "exceeded your current quota",
    ]
    .iter()
    .any(|said| message.contains(said))
}

/// The error a reply reports, where it reports one: an `error` that is `null` is none, as a
/// compatible host may send it beside a completion that went well. Gemini's endpoint of chat
/// completions sends its errors in a list of one.
pub(crate) fn reported(reply: &Value) -> Option<&Value> {
    let reply = reply.get(0).unwrap_or(reply);
    reply.get("error").filter(|error| !error.is_null())
}

/// The status an error inside a reply stands for: its own `code`, else what its `type` names; any
/// other is a failure of the host.
pub(crate) fn code_of(error: &Value) -> u16 {
    let own = error["code"]
        .as_u64()
        .and_then(|code| u16::try_from(code).ok());
    own.unwrap_or_else(|| match error["type"].as_str() {
        Some("overloaded_error") => 529,
        Some("rate_limit_error") => 429,
        _ => 502,
    })
}

/// What `error` says, its first 400 characters. A router says only that the host behind it refused;
/// that host's own words, which say why, come after (OpenRouter's `metadata`: the host's answer as it
/// came, or the kind of failure where that is a conversation too long).
pub(crate) fn message_of(error: &Value) -> String {
    let own = error["message"].as_str().unwrap_or("no message");
    let behind = &error["metadata"];
    let answer = behind["raw"].as_str().map_or_else(
        || said(&behind["raw"]),
        |raw| {
            let read: Option<Value> = serde_json::from_str(raw).ok();
            read.as_ref()
                .and_then(said)
                .or_else(|| Some(raw.to_string()))
        },
    );
    let long = || behind["error_type"].as_str().filter(|kind| *kind == LONG);
    let why = answer.or_else(|| long().map(str::to_string));
    let why = why.filter(|why| !own.contains(why.as_str()));
    let message = why.map_or_else(|| own.to_string(), |why| format!("{own}: {why}"));
    message.chars().take(400).collect()
}

/// The words of a host's answer that is an error.
fn said(answer: &Value) -> Option<String> {
    let error = &answer["error"];
    let words = [&error["message"], &answer["message"], error];
    words
        .into_iter()
        .find_map(Value::as_str)
        .map(str::to_string)
}

#[cfg(test)]
#[path = "failure_tests.rs"]
mod tests;

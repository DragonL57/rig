//! Test-only: an `Http` that answers from a script and keeps what it was sent, and the pieces a
//! request is built from.

use std::fmt::Write as _;
use std::sync::{Arc, Mutex};

use contracts::catalog::{Effort, ModelEntry, Selection};
use provider_kit::http::{Http, HttpError, Reply};
use provider_kit::waiting::Wait;
use serde_json::Value;

/// What one request carried: its address, its headers and its body.
pub(crate) struct Sent {
    pub(crate) address: String,
    pub(crate) headers: Vec<(String, String)>,
    pub(crate) body: Value,
}

/// An `Http` that gives each request the next of its answers, and keeps every request.
pub(crate) struct Scripted {
    answers: Mutex<Vec<Result<Reply, HttpError>>>,
    pub(crate) sent: Arc<Mutex<Vec<Sent>>>,
}

impl Http for Scripted {
    #[expect(
        clippy::unwrap_in_result,
        reason = "a test's fake: a poisoned lock fails the test"
    )]
    fn post(
        &self,
        address: &str,
        headers: &[(&str, &str)],
        body: &str,
        _: Wait<'_>,
    ) -> Result<Reply, HttpError> {
        self.sent.lock().unwrap().push(Sent {
            address: address.into(),
            headers: (headers.iter())
                .map(|(name, value)| ((*name).to_string(), (*value).to_string()))
                .collect(),
            body: serde_json::from_str(body).unwrap_or(Value::Null),
        });
        let next = self.answers.lock().unwrap().pop();
        next.unwrap_or_else(|| Err(HttpError::Unanswered("nothing scripted".into())))
    }
}

/// A scripted `Http` answering `answers` (a status and a body each) in order; what it was sent.
pub(crate) fn scripted(answers: Vec<(u16, String)>) -> (Box<dyn Http>, Arc<Mutex<Vec<Sent>>>) {
    let replies = (answers.into_iter())
        .map(|(status, body)| Reply {
            status,
            headers: vec![],
            body,
        })
        .collect();
    replying(replies)
}

/// The same, with whole replies: their headers too.
pub(crate) fn replying(replies: Vec<Reply>) -> (Box<dyn Http>, Arc<Mutex<Vec<Sent>>>) {
    let answers = replies.into_iter().rev().map(Ok).collect();
    let sent = Arc::new(Mutex::new(vec![]));
    let http = Scripted {
        answers: Mutex::new(answers),
        sent: Arc::clone(&sent),
    };
    (Box::new(http), sent)
}

/// A model that takes `efforts`, at `effort`.
pub(crate) fn selection(id: &str, efforts: Vec<Effort>, effort: Effort) -> Selection {
    let entry = ModelEntry {
        id: id.into(),
        name: id.into(),
        efforts,
        default: effort,
        context: 1_000_000,
        output: 128_000,
        marks: true,
        sight: None,
        price: contracts::catalog::Price::Even,
    };
    Selection::new(entry)
}

/// A stream of `events`, as the API sends it.
pub(crate) fn stream(events: &[Value]) -> String {
    let mut body = String::new();
    for event in events {
        let kind = event["type"].as_str().unwrap_or("event");
        let _ = write!(body, "event: {kind}\ndata: {event}\n\n");
    }
    body
}

/// Words as a request's reader takes them: `+text` for more, `!` for again.
#[derive(Default)]
pub(crate) struct Heard(pub(crate) Mutex<Vec<String>>);

impl contracts::chat::Words for Heard {
    fn more(&self, text: &str) {
        self.0.lock().unwrap().push(format!("+{text}"));
    }

    fn thought(&self, text: &str) {
        self.0.lock().unwrap().push(format!("~{text}"));
    }

    fn again(&self) {
        self.0.lock().unwrap().push("!".into());
    }
}

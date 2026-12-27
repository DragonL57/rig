//! The chat port over the Responses API: the ChatGPT backend's, signed in with ChatGPT, or
//! OpenAI's own with a key. Every reply is streamed and nothing is stored (`stream`,
//! `store: false`), so each request carries the whole conversation, its sealed reasoning with it;
//! the standing instructions go first as a developer message. A sign-in's access token is
//! refreshed before it lapses, and once more when a request is refused, within the request's
//! deadline (`signin.rs`).

use std::time::{Duration, Instant};

use contracts::catalog::Selection;
use contracts::chat::{Chat, ChatError, Completion, Request};
use provider_kit::App;
use provider_kit::failure::{ApiError, refused};
use provider_kit::http::{Http, HttpError, Reply, SILENCE, Web};
use provider_kit::reading::{Piece, Reading};
use provider_kit::retry::{Attempt, PAUSE, RESENDS, after, retried};
use provider_kit::waiting::Wait;
use serde_json::Value;

use crate::auth::{self, NoTokens};
use crate::tokens::{Keep, Saved, Tokens};
use signin::Renew;

mod offer;
mod reply;
mod request;
mod route;
mod signin;
pub use offer::Texts;
use reply::{broken, read, text};
use request::body;

const BASE: &str = "https://chatgpt.com/backend-api/codex";

/// How the requests are signed.
enum Access {
    /// A ChatGPT sign-in: the backend, billed to the plan.
    SignIn(signin::SignIn),
    /// An API key: OpenAI's own API, billed per token.
    Key(String),
}

/// OpenAI's models over the Responses API: the ChatGPT backend's with a sign-in, the API's with a
/// key (where chat completions refuse function tools with a level for the newest models, and keep
/// no reasoning between turns).
pub struct ChatModel {
    http: Box<dyn Http>,
    access: Access,
    /// Where the Responses API is: the backend's, or the API's the catalog gives.
    base: String,
    app: App,
    selection: Selection,
    /// How a tool of free text (a patch) is offered.
    texts: Texts,
    /// Each task's machine, as the backend named it.
    routes: route::Routes,
    /// The first pause before a request is asked again (C2: a test's is zero).
    pause: Duration,
    /// Headers laid over its own on every request: what a client set for the provider.
    over: Vec<(String, String)>,
}

impl ChatModel {
    /// The backend for `app`, signed in with `tokens`, refreshed ones saved in its tokens file;
    /// tools of free text offered as `texts` says (`custom` ones for a model that takes those).
    pub fn new(app: App, tokens: Tokens, selection: Selection, texts: Texts) -> Self {
        let http = Box::new(Web::streaming(app, Some(SILENCE)));
        let issuer = Box::new(auth::issuer(app));
        let model = Self::on(http, issuer, Box::new(Saved(app)), app, tokens, selection);
        Self { texts, ..model }
    }

    /// This model with `headers` laid over its own on every request (`http::over`).
    #[must_use]
    pub fn with_headers(self, headers: Vec<(String, String)>) -> Self {
        Self {
            over: headers,
            ..self
        }
    }

    /// OpenAI's API at `base` (the catalog's address), called with `key`.
    pub fn with_key(app: App, key: String, base: &str, selection: Selection, texts: Texts) -> Self {
        let http = Box::new(Web::streaming(app, Some(SILENCE)));
        Self::keyed(http, app, key, base, selection, texts)
    }

    pub(crate) fn keyed(
        http: Box<dyn Http>,
        app: App,
        key: String,
        base: &str,
        selection: Selection,
        texts: Texts,
    ) -> Self {
        Self {
            http,
            access: Access::Key(key),
            base: base.trim_end_matches('/').to_string(),
            app,
            selection,
            texts,
            routes: route::Routes::default(),
            pause: PAUSE,
            over: vec![],
        }
    }

    /// The backend over `http`, its tokens refreshed at `issuer` and kept in `keep`.
    pub(crate) fn on(
        http: Box<dyn Http>,
        issuer: Box<dyn Http>,
        keep: Box<dyn Keep>,
        app: App,
        tokens: Tokens,
        selection: Selection,
    ) -> Self {
        Self {
            http,
            access: Access::SignIn(signin::SignIn::new(issuer, keep, tokens)),
            base: BASE.to_string(),
            app,
            selection,
            texts: Texts::Functions,
            routes: route::Routes::default(),
            pause: PAUSE,
            over: vec![],
        }
    }

    /// Who answers, for what is said of a failure.
    fn host(&self) -> &'static str {
        match self.access {
            Access::SignIn(_) => "ChatGPT",
            Access::Key(_) => "OpenAI",
        }
    }

    /// What a refusal comes to: a key's as any host's ([`refused`], and a 401 the key itself
    /// refused); with a sign-in a 429 is the plan's usage limit, hours away, not worth a second try.
    fn refused(&self, reply: &Reply) -> Attempt<Completion, ChatError> {
        let (status, message) = (reply.status, rejected(&reply.body));
        let keyed = matches!(self.access, Access::Key(_));
        let worth = match (keyed, status) {
            (true, 401) => Attempt::Done(Err(ApiError::Auth(message))),
            // The plan's own limit lasts for hours; any other of the backend's is of a moment, as
            // when several sessions ask it at once.
            (false, 429) if spent(&reply.body) => {
                Attempt::Done(Err(ApiError::Http(status, message)))
            }
            _ => refused(status, message, after(reply.header("retry-after"))),
        };
        worth.map_err(|error| {
            if error.too_long() {
                return ChatError::TooLong(format!("{} {error}", self.host()));
            }
            let said = match keyed {
                true => format!("{} {error}", self.host()),
                false => refusal(status, &reply.body),
            };
            match error.of_content() {
                true => ChatError::Refused(said),
                false => ChatError::Unavailable(said),
            }
        })
    }
}

impl Chat for ChatModel {
    fn complete(&self, request: Request) -> Result<Completion, ChatError> {
        let session = route::session(request.conversation);
        let name = route::name(&request);
        let task = (session.clone(), request.task);
        let offer = offer::Offer::new(request.tools, self.texts, request.conversation);
        let body = body(&self.selection, request, &offer, &name).to_string();
        let address = format!("{}/responses", self.base);
        let host = self.host();
        let started = Instant::now();
        let mut renewed = false;
        let shown = |piece: Piece<'_>| match piece {
            Piece::More(text) => request.words.more(text),
            Piece::Thought(text) => request.words.thought(text),
            // The API says none.
            Piece::Pace(_) => {}
            Piece::Again => request.words.again(),
        };
        let mut reading = Reading::new(text, &shown);
        let unwanted = || request.words.unwanted();
        let pausing = |why: &str, pause| request.words.waits(why, pause);
        let wait = Wait {
            until: request.deadline,
            unwanted: Some(&unwanted),
            pausing: Some(&pausing),
        };
        // Of a stream cut or timed out nothing was acted on, and the backend stores nothing of it.
        retried(self.pause, wait, RESENDS, || {
            let (bearer, account) = match &self.access {
                Access::SignIn(signin) => match signin.tokens(Renew::IfStale, request.deadline) {
                    Ok(tokens) => (format!("Bearer {}", tokens.access), Some(tokens.account)),
                    Err(error) => return unsigned(error),
                },
                Access::Key(key) => (format!("Bearer {key}"), None),
            };
            let mut headers = vec![
                ("Authorization", bearer.as_str()),
                ("Content-Type", "application/json"),
                ("Accept", "text/event-stream"),
            ];
            // The backend's own: the account, who calls, where the cache is, and the machine a
            // task's first reply named (sticky routing).
            let routed = account.as_ref().and_then(|_| self.routes.token(&task));
            if let Some(account) = &account {
                headers.extend([
                    ("chatgpt-account-id", account.as_str()),
                    ("originator", self.app.slug),
                    ("session-id", name.as_str()),
                ]);
            }
            if let Some(token) = &routed {
                headers.push((route::HEADER, token));
            }
            let headers = provider_kit::http::over(&headers, &self.over);
            reading.attempt();
            let arrived = &mut |piece: &[u8]| reading.arrived(piece);
            let posted = (self.http).post_reading(&address, &headers, &body, wait, arrived);
            reading.ended();
            let reply = match posted {
                Ok(reply) => reply,
                Err(HttpError::Unsent(why)) => {
                    return Attempt::Again(ChatError::Unavailable(format!(
                        "{host} is unreachable: {why}"
                    )));
                }
                Err(HttpError::Unanswered(why)) => {
                    let error = ChatError::Unavailable(format!("{host} did not answer: {why}"));
                    return Attempt::Unanswered(error);
                }
            };
            if reply.status == 200
                && let Some(again) = broken(&reply.body, host)
            {
                return again;
            }
            if let (401, false, Access::SignIn(signin)) = (reply.status, renewed, &self.access) {
                renewed = true;
                return match signin.tokens(Renew::Now, request.deadline) {
                    Ok(_) => Attempt::Again(ChatError::Unavailable(refusal(401, &reply.body))),
                    Err(error) => unsigned(error),
                };
            }
            match reply.status {
                200 => Attempt::Done({
                    route::trace(&session, routed.as_deref(), &reply);
                    self.routes.keep(&task, &reply);
                    read(&reply.body, self.selection.model().id.as_str(), host).map(
                        |mut completion| {
                            completion.calls = (completion.calls.into_iter())
                                .map(|call| offer.incoming(call))
                                .collect();
                            completion.usage.millis =
                                u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
                            completion.usage.clocked(reading.clock(), 0);
                            completion
                        },
                    )
                }),
                _ => self.refused(&reply),
            }
        })
    }
}

/// What of `kept`, a value a turn carried back, may go once the turn is old (the history's
/// `Shed`): a sealed reasoning, whole (the value left null), as the API drops it itself once the
/// person speaks again; nothing is stored, so no item names it. A message with its phase stays,
/// and a value of another provider's is not this one's to change.
pub fn shed(kept: &mut Value) -> bool {
    let reasoning = kept
        .get("item")
        .is_some_and(|item| item["type"] == "reasoning");
    if reasoning {
        *kept = Value::Null;
    }
    reasoning
}

/// What a sign-in with no fresh tokens comes to: asked again where its issuer was not reached (a
/// laptop just awake, its network not up yet), as any request is.
fn unsigned(error: NoTokens) -> Attempt<Completion, ChatError> {
    match error {
        NoTokens::Unreached(why) => Attempt::Again(ChatError::Unavailable(why)),
        NoTokens::Refused(why) => Attempt::Done(Err(ChatError::Unavailable(why))),
    }
}

/// The host's own words for a refusal, where it sent some.
fn rejected(body: &str) -> String {
    let value: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    value
        .pointer("/error/message")
        .or_else(|| value.get("detail"))
        .and_then(Value::as_str)
        .map_or_else(|| body.chars().take(300).collect(), str::to_string)
}

/// Whether a refusal is of the plan: what it holds is used up, or never held it.
fn spent(body: &str) -> bool {
    let kinds = ["usage_limit_reached", "usage_not_included"];
    kinds.iter().any(|kind| body.contains(kind))
}

/// Why the backend refused, in words: its own message where it sent one.
fn refusal(status: u16, body: &str) -> String {
    let message = rejected(body);
    match status {
        429 if spent(body) => format!("the ChatGPT plan's usage limit is reached: {message}"),
        401 | 403 => format!("ChatGPT refused the sign-in ({status}): {message}; /login again"),
        _ => format!("ChatGPT answered {status}: {message}"),
    }
}

#[cfg(test)]
#[path = "responses_tests.rs"]
mod tests;

//! The HTTP client to OpenRouter, and to any endpoint that speaks OpenAI's chat completions at
//! another address (DeepSeek, xAI, Groq, Mistral…: the catalog gives the address), over the
//! kit's [`Http`], which keeps its connections from one request to the next, so a decision costs a
//! request, not a handshake.

use std::collections::HashSet;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use provider_kit::App;
use provider_kit::asking::Asking;
use provider_kit::failure::ApiError;
use provider_kit::http::{Http, SILENCE, Web};
use provider_kit::reading::Reading;
use provider_kit::retry::{PAUSE, RESENDS};
use provider_kit::waiting::Wait;
use serde_json::Value;

use crate::mend::Mend;

pub const BASE_URL: &str = "https://openrouter.ai/api/v1";
/// OpenAI's own API: it takes a prompt cache key, and its own name for the output limit.
const OPENAI_HOST: &str = "api.openai.com";
/// How long the stream of a host other than OpenRouter may stay silent: it may send nothing while
/// its model thinks (no comment, and a reasoning it keeps to itself), or hold a request in a queue
/// before its first word.
const QUIET: Duration = Duration::from_secs(600);
/// A decision is short and cheap: one that hangs is given up on sooner, and asked once more.
const DECIDING: Duration = Duration::from_secs(90);

/// Which fields a host's chat completions take beside the common ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wire {
    /// OpenRouter: its `reasoning` object, its usage report, its sessions and cache marks on the
    /// messages.
    OpenRouter,
    /// OpenAI itself: `reasoning_effort`, `max_completion_tokens`, and the prompt cache's key.
    OpenAi,
    /// Any other host: `reasoning_effort` or the host's own toggle, the usage asked for in the
    /// stream, and cache marks for a model that takes them; a field it refuses is left out
    /// (`mend`).
    Plain,
    /// A server on the person's own machine (llama.cpp's, Ollama, LM Studio): the plain fields
    /// without the marks, and a reply waited for as long as such a host takes to read a long prompt.
    Local,
}

/// A client of OpenRouter's API, or of another host's chat completions, with its key.
pub struct OpenRouter {
    http: Box<dyn Http>,
    key: String,
    base: String,
    app: App,
    /// Which fields its requests take: OpenRouter's wherever OpenRouter is reached, OpenAI's own,
    /// or the plain ones any host that speaks the wire takes.
    wire: Wire,
    /// Who it calls, for errors: `OpenRouter`, `DeepSeek`.
    pub(crate) name: String,
    /// What this host refused of earlier requests: the next ones go out mended at once.
    refused: Mutex<Vec<Mend>>,
    /// The signed reasoning a host refused as the conversation before it changed: never sent again.
    unbound: Mutex<HashSet<String>>,
    /// How often a request sent and not answered is sent again.
    resends: u32,
    /// The first pause before a request is asked again (C2: a test's is zero).
    pause: Duration,
    /// Headers laid over its own on every request: what a client set for the provider.
    over: Vec<(String, String)>,
}

impl OpenRouter {
    /// OpenRouter itself, called with `key`.
    pub fn new(key: String, app: App) -> Self {
        Self::standing_in(BASE_URL, key, app)
    }

    /// OpenRouter at `base` (one standing in for it): it takes OpenRouter's fields wherever it is.
    pub fn standing_in(base: &str, key: String, app: App) -> Self {
        Self {
            wire: Wire::OpenRouter,
            http: Box::new(Web::streaming(app, Some(SILENCE))),
            ..Self::at(base, key, app, crate::NAME)
        }
    }

    /// A server on the person's own machine at `base`, called `name`; `key` empty when it asks
    /// for none. Its silence is no sign of death: it reads a long prompt, at a few hundred tokens a
    /// second, before it streams.
    pub fn local(base: &str, key: String, app: App, name: &str) -> Self {
        Self {
            wire: Wire::Local,
            http: Box::new(Web::streaming(app, None)),
            ..Self::at(base, key, app, name)
        }
    }

    /// This client for decisions: a decision is short and cheap, so one that hangs
    /// is given up on sooner and asked once more.
    #[must_use]
    pub fn deciding(self) -> Self {
        Self {
            http: Box::new(Web::new(self.app, DECIDING)),
            resends: 1,
            ..self
        }
    }

    /// A client of the chat completions at `base`, called `name`.
    pub fn at(base: &str, key: String, app: App, name: &str) -> Self {
        let base = base.trim_end_matches('/').to_string();
        let host = (base.split("://").nth(1)).and_then(|rest| rest.split('/').next());
        let wire = if host == Some(OPENAI_HOST) {
            Wire::OpenAi
        } else {
            Wire::Plain
        };
        Self {
            http: Box::new(Web::streaming(app, Some(QUIET))),
            key,
            base,
            app,
            wire,
            name: name.to_string(),
            refused: Mutex::new(vec![]),
            unbound: Mutex::default(),
            resends: RESENDS,
            pause: PAUSE,
            over: vec![],
        }
    }

    /// This client with `headers` laid over its own on every request (`http::over`).
    #[must_use]
    pub fn with_headers(self, headers: Vec<(String, String)>) -> Self {
        Self {
            over: headers,
            ..self
        }
    }

    pub(crate) fn wire(&self) -> Wire {
        self.wire
    }

    /// What goes with every request: the key where there is one (a local host asks for none),
    /// and OpenRouter's attribution: its logs and rankings name the app; the title alone makes
    /// no app page, only beside the referer.
    fn headers(&self) -> Vec<(&'static str, String)> {
        let mut headers = vec![("Content-Type", "application/json".to_string())];
        if !self.key.is_empty() {
            headers.insert(0, ("Authorization", format!("Bearer {}", self.key)));
        }
        if self.wire == Wire::OpenRouter {
            headers.extend([
                ("HTTP-Referer", self.app.site.to_string()),
                ("X-OpenRouter-Title", self.app.name.to_string()),
            ]);
        }
        headers
    }

    /// [`OpenRouter::post`] for a host that may not take every field: one it refuses by name is
    /// left out (the reply's limit renamed) and the request asked again, and its later requests
    /// go out so. OpenRouter's own fields are its own, and nothing is taken out of them.
    pub(crate) fn asked(
        &self,
        path: &str,
        mut body: Value,
        wait: Wait<'_>,
        reading: &mut Reading<'_>,
    ) -> Result<(Value, u64), ApiError> {
        if !matches!(self.wire, Wire::Plain | Wire::Local) {
            let unbound = || self.unbound.lock().unwrap_or_else(PoisonError::into_inner);
            crate::bound::without(&mut body, &unbound());
            // The text alone is held while the reply is waited for: the tree is let go here.
            let text = body.to_string();
            drop(body);
            let answer = self.post_reading(path, &text, wait, reading);
            if !matches!(&answer, Err(ApiError::Http(400, why)) if crate::bound::refused(why)) {
                return answer;
            }
            let mut body: Value = serde_json::from_str(&text).unwrap_or_default();
            log::info!("{} refused earlier reasoning, sent without it", self.name);
            unbound().extend(crate::bound::sent(&body));
            crate::bound::without(&mut body, &unbound());
            return self.post_reading(path, &body.to_string(), wait, reading);
        }
        let refused = || self.refused.lock().unwrap_or_else(PoisonError::into_inner);
        refused().iter().for_each(|mend| mend.apply(&mut body));
        loop {
            let answer = self.post_reading(path, &body.to_string(), wait, reading);
            let mend = match &answer {
                Err(ApiError::Http(400 | 422, message)) => Mend::of(&body, message),
                Ok(_) | Err(_) => None,
            };
            // Each mend takes a field out or renames the limit once: the loop ends.
            let Some(mend) = mend else {
                return answer;
            };
            log::info!("{} refused a field: asked again with {mend:?}", self.name);
            mend.apply(&mut body);
            refused().push(mend);
        }
    }

    /// POST `body` to `path`, asked again on an answer a moment's wait may mend.
    pub(crate) fn post(
        &self,
        path: &str,
        body: &Value,
        deadline: Option<Instant>,
    ) -> Result<(Value, u64), ApiError> {
        self.post_reading(
            path,
            &body.to_string(),
            Wait::until(deadline),
            &mut Reading::none(),
        )
    }

    /// The same, a streamed reply's text handed to `reading` as it arrives.
    fn post_reading(
        &self,
        path: &str,
        body: &str,
        wait: Wait<'_>,
        reading: &mut Reading<'_>,
    ) -> Result<(Value, u64), ApiError> {
        let address = format!("{}{path}", self.base);
        let headers = self.headers();
        let headers: Vec<(&str, &str)> = (headers.iter())
            .map(|(name, value)| (*name, value.as_str()))
            .collect();
        let asking = Asking {
            http: self.http.as_ref(),
            address: &address,
            headers: &provider_kit::http::over(&headers, &self.over),
            assembled: crate::stream::assembled,
            patient: self.wire != Wire::Local,
            resends: self.resends,
            pause: self.pause,
        };
        asking.answer(body, wait, reading)
    }
}

#[cfg(test)]
#[path = "client_tests.rs"]
mod tests;

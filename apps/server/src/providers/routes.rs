//! Where a provider's requests go when an ACP client says so (`providers/set`,
//! `providers/disable`): the protocol, the address and the headers it gave, for this process
//! alone. Nothing of it is written down: its headers may carry a key, and they stay the client's.

use std::collections::BTreeMap;
use std::sync::Mutex;

use contracts::catalog::Selection;
use contracts::chat::Chat;
use models::CHAT_COMPLETIONS;

use super::{MESSAGES_HOSTS, Provider, Vars, catalog};
use crate::app::APP;
use crate::sync::lock;

/// The wire a route speaks, by the name ACP gives it (`LlmProtocol`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Api {
    /// OpenAI's: the Responses API for OpenAI's own models, chat completions for the rest.
    OpenAi,
    /// Anthropic's Messages API.
    Anthropic,
}

impl Api {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::OpenAi => "openai",
            Self::Anthropic => "anthropic",
        }
    }

    pub(crate) fn named(name: &str) -> Option<Self> {
        [Self::OpenAi, Self::Anthropic]
            .into_iter()
            .find(|api| api.name() == name)
    }
}

/// Where a client sent a provider's requests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Route {
    pub api: Api,
    pub base: String,
    pub headers: Vec<(String, String)>,
}

/// What a client said of a provider: its route, or that it is not to be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Routing {
    To(Route),
    Off,
}

static ROUTES: Mutex<BTreeMap<String, Routing>> = Mutex::new(BTreeMap::new());

impl Provider {
    /// What a client said of this provider in this process, if anything.
    pub(crate) fn routing(&self) -> Option<Routing> {
        lock(&ROUTES).get(&self.0).cloned()
    }

    /// Send this provider's requests as `routing` says, from now on in this process.
    pub(crate) fn route(&self, routing: Routing) {
        lock(&ROUTES).insert(self.0.clone(), routing);
    }

    /// The wires rig calls this provider over: Messages for the hosts it is built for, OpenAI's
    /// for every other.
    pub(crate) fn supported(&self) -> Api {
        match MESSAGES_HOSTS.contains(&self.0.as_str()) {
            true => Api::Anthropic,
            false => Api::OpenAi,
        }
    }

    /// Where its requests go now, and over what: a client's route, else the provider's own
    /// address; `None` when a client turned it off, or it has no address rig knows.
    pub(crate) fn current(&self) -> Option<(Api, String)> {
        match self.routing() {
            Some(Routing::Off) => return None,
            Some(Routing::To(route)) => return Some((route.api, route.base)),
            None => {}
        }
        if self.0 == "openrouter" {
            let base = super::var(None, "OPENROUTER_BASE_URL");
            let base = base.unwrap_or_else(|| openrouter::client::BASE_URL.to_string());
            return Some((Api::OpenAi, base));
        }
        let id = self.default_model();
        let own = (self.messages_address(&id)).or_else(|| self.responses_address(&id));
        let address = own.or_else(|| {
            let catalog = catalog();
            let mut models = catalog.provider(&self.0)?.models();
            models.find_map(|(_, m)| m.address(CHAT_COMPLETIONS).map(str::to_string))
        })?;
        Some((self.supported(), address))
    }

    /// The chat model for `selection` over `route`: the key rig holds for the provider, if any,
    /// under the route's headers, which replace it where they name it.
    pub(super) fn routed(&self, route: &Route, selection: Selection, vars: Vars) -> Box<dyn Chat> {
        let key = self.key_in(vars).map(|(key, _)| key).unwrap_or_default();
        let (id, headers) = (selection.model().id.clone(), route.headers.clone());
        let name = self.name();
        if route.api == Api::Anthropic {
            let client = anthropic::client::Messages::new(&route.base, key, APP, &name);
            return Box::new(self.messages_model(client.with_headers(headers), selection));
        }
        if self.responses_address(&id).is_some() {
            let texts = self.texts(&id);
            let model =
                openai::responses::ChatModel::with_key(APP, key, &route.base, selection, texts);
            return Box::new(model.with_headers(headers));
        }
        let client = match self.0.as_str() {
            "openrouter" => openrouter::client::OpenRouter::standing_in(&route.base, key, APP),
            _ => openrouter::client::OpenRouter::at(&route.base, key, APP, &name),
        };
        Box::new(openrouter::chat::ChatModel {
            client: client.with_headers(headers),
            switch: catalog().switch(&self.0, &id),
            selection,
            routing: (self.0 == "openrouter")
                .then(super::openrouter_routing)
                .flatten(),
        })
    }
}

#[cfg(test)]
#[path = "routes_tests.rs"]
mod tests;

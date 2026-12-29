//! The ways a client can sign rig in, and the ACP methods `initialize` offers for them, built as
//! the schema's own types (`acp::v1::AuthMethod`, `acp::v2::AuthMethod`; L11). A browser sign-in
//! keeps the id it was given (`chatgpt`, `openrouter`); a key is `<provider>:key` for any
//! provider rig knows, offered for the popular ones and taken for all; the terminal sign-in is
//! `terminal`, offered when the client can run it.

use std::collections::BTreeMap;

use acp::{v1, v2};
use serde_json::Value;

use super::super::wire::Version;
use crate::providers::Provider;

/// The terminal method's id: the client runs `rig acp --login` in a terminal of its own.
pub(in super::super) const TERMINAL: &str = "terminal";

/// What follows a provider's id in its key method's.
const KEY: &str = ":key";

/// A browser sign-in: its method's id, what the client shows, and the provider's id.
#[derive(Debug, PartialEq)]
pub(in super::super) struct InBrowser {
    id: &'static str,
    name: &'static str,
    description: &'static str,
    provider: &'static str,
}

/// The browser sign-ins offered.
const BROWSER: &[InBrowser] = &[
    InBrowser {
        id: "chatgpt",
        name: "Sign in with ChatGPT",
        description: "Opens ChatGPT in your browser; rig uses your ChatGPT plan.",
        provider: "openai",
    },
    InBrowser {
        id: "openrouter",
        name: "Sign in to OpenRouter",
        description: "Opens OpenRouter in your browser and saves the key it issues.",
        provider: "openrouter",
    },
];

impl InBrowser {
    fn way(&'static self) -> Option<Way> {
        Provider::named(self.provider).map(|provider| Way::Browser(self, provider))
    }
}

/// How a method signs in.
#[derive(Debug, PartialEq)]
pub(in super::super) enum Way {
    /// The client ran `rig acp --login`; the login only checks it took.
    Terminal,
    /// OAuth in a browser, back to a local callback.
    Browser(&'static InBrowser, Provider),
    /// A key the person types into the client's form.
    Key(Provider),
}

impl Way {
    /// The way the method `id` names, when it names one.
    pub(in super::super) fn named(id: &str) -> Option<Self> {
        if id == TERMINAL {
            return Some(Self::Terminal);
        }
        if let Some(provider) = id.strip_suffix(KEY) {
            return Provider::named(provider).map(Self::Key);
        }
        BROWSER.iter().find(|browser| browser.id == id)?.way()
    }

    /// Its method's id.
    fn id(&self) -> String {
        match self {
            Self::Terminal => TERMINAL.to_string(),
            Self::Browser(browser, _) => browser.id.to_string(),
            Self::Key(provider) => format!("{}{KEY}", provider.id()),
        }
    }

    /// What the client shows: a name, and how it signs in.
    fn words(&self) -> (String, String) {
        match self {
            Self::Terminal => (
                "Sign in from the terminal".into(),
                "Any provider rig knows: a ChatGPT account, an API key or a local model.".into(),
            ),
            Self::Browser(browser, _) => (browser.name.into(), browser.description.into()),
            Self::Key(provider) => {
                let name = provider.name();
                let how = format!("Asks for a {name} API key and keeps it in rig's config.");
                (format!("{name} API key"), how)
            }
        }
    }
}

/// The ways offered: the browser sign-ins, a key for each popular provider, and the terminal one
/// when the client can run it.
fn offered(terminal: bool) -> Vec<Way> {
    let browsers = BROWSER.iter().filter_map(InBrowser::way);
    let keys = models::popular().filter_map(Provider::named);
    browsers
        .chain(keys.map(Way::Key))
        .chain(terminal.then_some(Way::Terminal))
        .collect()
}

/// `initialize`'s `authMethods`, as `version` types them.
pub(in super::super) fn methods(version: Version, terminal: bool) -> Value {
    let ways = offered(terminal);
    let typed = match version {
        Version::V1 => serde_json::to_value(ways.iter().map(v1_method).collect::<Vec<_>>()),
        Version::V2 => serde_json::to_value(ways.iter().map(v2_method).collect::<Vec<_>>()),
    };
    // A list of the schema's own types always serializes.
    typed.unwrap_or_default()
}

fn v1_method(way: &Way) -> v1::AuthMethod {
    let (name, description) = way.words();
    let (id, description) = (way.id(), Some(Some(description)));
    match way {
        Way::Terminal => v1::AuthMethod::AllOf(v1::AuthMethodAllOf {
            meta: None,
            args: Some(vec!["--login".into()]),
            description,
            env: None,
            id,
            name,
            r#type: v1::AuthMethodAllOfType::Terminal,
            extra: BTreeMap::new(),
        }),
        Way::Browser(..) | Way::Key(_) => v1::AuthMethod::AuthMethodAgent(v1::AuthMethodAgent {
            meta: None,
            description,
            id,
            name,
            extra: BTreeMap::new(),
        }),
    }
}

fn v2_method(way: &Way) -> v2::AuthMethod {
    let (name, description) = way.words();
    let (method_id, description) = (way.id(), Some(Some(description)));
    match way {
        Way::Terminal => v2::AuthMethod::AllOf(v2::AuthMethodAllOf {
            meta: None,
            args: Some(vec!["--login".into()]),
            description,
            env: None,
            method_id,
            name,
            r#type: v2::AuthMethodAllOfType::Terminal,
            extra: BTreeMap::new(),
        }),
        Way::Browser(..) | Way::Key(_) => v2::AuthMethod::AllOf2(v2::AuthMethodAllOf2 {
            meta: None,
            description,
            method_id,
            name,
            r#type: v2::AuthMethodAllOf2Type::Agent,
            extra: BTreeMap::new(),
        }),
    }
}

#[cfg(test)]
#[path = "ways_tests.rs"]
mod tests;

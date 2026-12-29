//! The model catalog: what rig knows of models and their providers, as models.dev knows it (see
//! MODELS.md), and in one place only. The base is models.dev's own files in `data/`, resolved at
//! build time into the shape of its v2 API; models.dev's published v2 API, fetched in the
//! background ([`source`]), goes over it. A model's window, reasoning levels, default level,
//! price and API address all come from here. Reading a catalog decodes none of its models: each
//! is decoded when asked for (`Provider`).

// S5: this crate calls no operating system, so the compiler holds it to no `unsafe`.
#![forbid(unsafe_code)]

mod lines;
mod provider;
mod sight;
pub mod source;
mod switch;
mod types;

use std::collections::BTreeMap;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::sync::OnceLock;

use contracts::catalog::{Effort, ModelEntry, Price};
use provider_kit::store;
use serde_json::Value;
use serde_json::value::RawValue;

use lines::Entry;
use provider::Provider;
use types::{Model, Reasoning};

/// The providers listed first, in this order; the rest follow by id.
pub fn popular() -> impl Iterator<Item = &'static str> {
    include_str!("../popular.txt").lines()
}

/// The protocol rig speaks to any host.
pub const CHAT_COMPLETIONS: &str = "chat-completions";
/// The protocol of OpenAI's own backend, which some of its models are served over alone.
pub const RESPONSES: &str = "responses";
/// Anthropic's own protocol: where a model is served over it too, it is called over it, as its
/// prompt cache and its levels are only there.
pub const MESSAGES: &str = "messages";

/// Every provider rig knows, by id.
#[derive(Debug)]
pub struct Catalog {
    /// The file a refresh kept, when it came as lines: each provider is read from it. A later
    /// refresh puts another in its place, and this one stays as it was while it is open.
    kept: Option<File>,
    /// Each read the first time it is asked for, when the document came as lines.
    providers: BTreeMap<String, Entry>,
    /// The built-in files it lies over, read the first time a provider it lacks is asked for.
    under: Option<OnceLock<Box<Catalog>>>,
}

impl Catalog {
    /// A document in the shape of models.dev's v2 API: read whole (one cut short is refused), its
    /// models decoded as they are asked for.
    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        let providers: BTreeMap<String, Provider> =
            serde_json::from_str(text).map_err(|error| error.to_string())?;
        let providers = providers.into_iter().map(|(id, p)| (id, Entry::of(p)));
        Ok(Self {
            kept: None,
            providers: providers.collect(),
            under: None,
        })
    }

    /// The document a refresh kept at `path`: its lines indexed, no provider read until it is asked
    /// for (`lines`). One in another shape (an earlier rig's, models.dev's own answer) is parsed
    /// whole, which refuses one cut short: `None`, as where there is no file.
    pub(crate) fn open(path: &Path) -> Option<Self> {
        let file = File::open(path).ok()?;
        match lines::index(BufReader::new(&file)) {
            Some(providers) => Some(Self {
                kept: Some(file),
                providers,
                under: None,
            }),
            None => Self::parse(&store::read(path)?).ok(),
        }
    }

    /// models.dev's files built in, inflated.
    #[expect(
        clippy::expect_used,
        reason = "build.rs wrote this document in this shape, and the tests parse it"
    )]
    pub fn built_in() -> Self {
        let packed = include_bytes!(concat!(env!("OUT_DIR"), "/catalog.json.deflate"));
        let inflated = miniz_oxide::inflate::decompress_to_vec(packed);
        let text = (inflated.map_err(|error| error.to_string()))
            .and_then(|bytes| String::from_utf8(bytes).map_err(|error| error.to_string()));
        text.and_then(|text| Self::parse(&text))
            .expect("the built-in catalog is valid")
    }

    /// This catalog over the built-in files: a provider it lacks is the built-in one. They are
    /// read only when such a provider is asked for, or the list of them.
    #[must_use]
    pub(crate) fn over_built_in(self) -> Self {
        let under = Some(OnceLock::new());
        Self { under, ..self }
    }

    fn under(&self) -> Option<&Catalog> {
        let read = self.under.as_ref()?;
        Some(read.get_or_init(|| Box::new(Self::built_in())))
    }

    /// Every provider's id, this catalog's and the built-in one's: one in both twice.
    fn every(&self) -> impl Iterator<Item = &str> {
        let under = (self.under().into_iter()).flat_map(|under| under.providers.keys());
        (self.providers.keys().chain(under)).map(String::as_str)
    }

    /// Every provider's id once, the popular first.
    fn ranked(&self) -> Vec<&str> {
        let mut ids: Vec<&str> = self.every().collect();
        let rank = |id: &str| popular().position(|first| first == id);
        ids.sort_unstable_by_key(|id| (rank(id).unwrap_or(usize::MAX), *id));
        ids.dedup();
        ids
    }

    /// The providers rig can call (a usable model over chat completions), the popular first.
    pub fn ids(&self) -> Vec<&str> {
        let mut ids = self.ranked();
        ids.retain(|id| self.callable(id));
        ids
    }

    /// Whether rig can call `id`, one of [`Catalog::ids`]: its models decoded up to the first
    /// usable one.
    pub fn callable(&self, id: &str) -> bool {
        let found = self.provider(id);
        found.is_some_and(|p| p.models().any(|(_, m)| calls(m, CHAT_COMPLETIONS)))
    }

    /// The provider rig can call whose API is at `base`'s host: a host the settings name there
    /// is that provider under another name. Each provider is asked by its first model with an
    /// address, so none is decoded whole, and none after the one found is read.
    pub fn at(&self, base: &str) -> Option<&str> {
        let host = authority(base)?;
        self.ranked().into_iter().find(|id| {
            let mut models = self.provider(id).into_iter().flat_map(Provider::models);
            let hosts = models.find_map(|(_, model)| {
                let apis = model.api.values();
                let hosts: Vec<_> = apis.filter_map(|api| authority(&api.base_url)).collect();
                (!hosts.is_empty()).then_some(hosts)
            });
            hosts.is_some_and(|hosts| hosts.contains(&host)) && self.callable(id)
        })
    }

    /// Provider `id`: this catalog's, else the built-in one.
    pub fn provider(&self, id: &str) -> Option<&Provider> {
        let own = self
            .providers
            .get(id)
            .and_then(|p| p.get(self.kept.as_ref()));
        own.or_else(|| self.under()?.provider(id))
    }

    /// `provider`'s model `id`, when it has one that reads as a model.
    pub fn model(&self, provider: &str, id: &str) -> Option<&Model> {
        self.provider(provider)?.model(id)
    }

    /// Whether `provider`'s model `id` takes tools of free text held to a Lark grammar over
    /// `protocol`. models.dev's v2 API does not publish it: a fetched catalog asks the built-in
    /// files too, which do.
    pub fn takes_lark(&self, provider: &str, id: &str, protocol: &str) -> bool {
        let says = |catalog: &Self| {
            (catalog.model(provider, id)).is_some_and(|model| model.takes_lark(protocol))
        };
        says(self) || self.under().is_some_and(says)
    }

    /// `provider`'s models rig can call over `protocol`, newest first.
    pub fn served(&self, provider: &str, protocol: &str) -> Vec<ModelEntry> {
        let Some(found) = self.provider(provider) else {
            return vec![];
        };
        let mut models: Vec<(&str, &Model)> =
            found.models().filter(|(_, m)| calls(m, protocol)).collect();
        models.sort_by(|a, b| b.1.release_date.cmp(&a.1.release_date));
        models
            .into_iter()
            .map(|(id, model)| entry(id, model))
            .collect()
    }

    /// Whether `provider`'s model `id` is one of those it serves rig over `protocol`
    /// ([`Catalog::served`]), with no other model decoded.
    pub fn serves(&self, provider: &str, id: &str, protocol: &str) -> bool {
        self.model(provider, id).is_some_and(|m| calls(m, protocol))
    }

    /// The entry for `provider`'s model `id`, when the catalog has it.
    pub fn entry(&self, provider: &str, id: &str) -> Option<ModelEntry> {
        self.model(provider, id).map(|model| entry(id, model))
    }

    /// Model `id` as a host the catalog does not know names it, when the catalog has the model
    /// under any provider: by the whole id (a router's `vendor/model`), else by its vendor's
    /// own provider, else, with no vendor named, by the bare id. The entry keeps the host's id.
    pub fn known(&self, id: &str) -> Option<ModelEntry> {
        let (provider, model) = self.find(id)?;
        let mut entry = entry(id, model);
        // A vendor's model under its bare id is marked as under the router's.
        entry.marks = entry.marks || takes_marks(&format!("{provider}/"));
        Some(entry)
    }

    /// The model [`Catalog::known`] finds for `id`, itself: what a host that says no cost is
    /// priced by.
    pub fn anywhere(&self, id: &str) -> Option<&Model> {
        self.find(id).map(|(_, model)| model)
    }

    /// The model a host's `id` names, as [`Catalog::known`] says, and its provider.
    fn find(&self, id: &str) -> Option<(&str, &Model)> {
        let has = |provider: &str, id: &str| self.model(provider, id).filter(|m| m.usable());
        let anywhere = self.every().find_map(|p| Some((p, has(p, id)?)));
        anywhere.or_else(|| {
            let (vendor, bare) = id.split_once('/')?;
            let vendor = self.every().find(|provider| *provider == vendor)?;
            Some((vendor, has(vendor, bare)?))
        })
    }

    /// Whether the file at `path` is a document [`Catalog::cut_down`] wrote, whole.
    pub(crate) fn is_kept(path: &Path) -> bool {
        File::open(path).is_ok_and(|file| lines::index(BufReader::new(file)).is_some())
    }

    /// models.dev's answer as a document to keep ([`Catalog::open`]): a provider on each line, cut
    /// down to those rig can call, their chat models and the decision models. Each is read,
    /// written and let go in turn: all read at once, its thousands of models took 90 MB more, which
    /// the session then held to its end. One that does not read is left out alone; an answer that
    /// is not one whole document is refused.
    pub(crate) fn cut_down(answer: &str) -> Result<String, String> {
        let keep = |model: &Model| model.usable() || model.decides();
        let providers: BTreeMap<String, &RawValue> =
            serde_json::from_str(answer).map_err(|error| error.to_string())?;
        let kept = providers.into_iter().filter_map(|(id, raw)| {
            let provider: Provider = serde_json::from_str(raw.get()).ok()?;
            Some((id, serde_json::to_string(&provider.kept(keep)?).ok()?))
        });
        Ok(lines::write(kept))
    }
}

/// Whether rig can call `model` over `protocol`: usable, at a fixed address.
fn calls(model: &Model, protocol: &str) -> bool {
    model.usable() && model.address(protocol).is_some()
}

fn entry(id: &str, model: &Model) -> ModelEntry {
    // A model that says nothing of reasoning takes no level, and starts at `Off`.
    let reasoning = model.capabilities.reasoning.as_ref();
    let efforts = reasoning.map_or_else(Vec::new, efforts);
    let limit = model.limit.as_ref();
    ModelEntry {
        id: id.to_string(),
        name: model.name.clone(),
        default: reasoning.map_or(Effort::Off, |reasoning| default(reasoning, &efforts)),
        efforts,
        context: limit.and_then(|l| l.input.or(l.context)).unwrap_or(0),
        output: limit.and_then(|l| l.output).unwrap_or(0),
        marks: takes_marks(id),
        sight: sight::of(id, model),
        price: (model.dearer_past()).map_or(Price::Even, Price::DearerPast),
    }
}

/// The host an address names (`api.acme.dev`, with its port when it has one), in lower case.
fn authority(url: &str) -> Option<String> {
    let host = url.split_once("://")?.1.split('/').next()?;
    (!host.is_empty()).then(|| host.to_ascii_lowercase())
}

/// Whether model `id` caches a prompt only where told to: Anthropic and Qwen take
/// `cache_control` breakpoints (OpenRouter's prompt-caching guide); OpenAI, DeepSeek, Grok,
/// Moonshot, Gemini (2.5 and later, where OpenRouter keeps only the last mark and bills each as a
/// write) and the rest cache a repeated start on their own. The catalog's `cache.explicit` also
/// covers other mechanisms (OpenAI's own breakpoint field), so it cannot say this; ids name the
/// vendor first, and that is what is read, here beside the data, not in a provider (A4).
pub fn takes_marks(id: &str) -> bool {
    // `~vendor/…-latest`: OpenRouter's alias of the vendor's newest model.
    let id = id.trim_start_matches('~');
    ["anthropic/", "qwen/"]
        .iter()
        .any(|vendor| id.starts_with(vendor))
}

/// The levels a host takes for a model, lowest first (MODELS.md, reasoning controls).
fn efforts(reasoning: &Reasoning) -> Vec<Effort> {
    if !reasoning.supported {
        return vec![];
    }
    let mut levels: Vec<Effort> = reasoning
        .effort
        .iter()
        .filter_map(|name| Effort::named(name))
        .collect();
    if reasoning.toggle == Some(true) {
        levels.push(Effort::Off);
        if reasoning.effort.is_empty() {
            levels.push(Effort::Medium);
        }
    }
    if let Some(budget) = &reasoning.budget {
        levels.extend([Effort::Low, Effort::Medium, Effort::High]);
        if budget.min.unwrap_or(0) <= 0 {
            levels.push(Effort::Off);
        }
    }
    levels.sort();
    levels.dedup();
    levels
}

/// Where a model starts: the host's own default, else medium or the nearest below, else the
/// lowest level it takes.
fn default(reasoning: &Reasoning, efforts: &[Effort]) -> Effort {
    let stated = reasoning
        .default
        .as_ref()
        .and_then(|d| match (d.kind.as_str(), &d.value) {
            ("effort", Value::String(name)) => Effort::named(name),
            ("toggle", Value::Bool(false)) => Some(Effort::Off),
            _ => None,
        });
    if let Some(stated) = stated.filter(|level| efforts.contains(level)) {
        return stated;
    }
    let below = efforts
        .iter()
        .rev()
        .find(|e| **e <= Effort::Medium && **e != Effort::Off);
    below
        .or_else(|| efforts.first())
        .copied()
        .unwrap_or(Effort::Off)
}

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;

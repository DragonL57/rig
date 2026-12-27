//! The session's settings a client can change: the mode (v1's session modes too), the model and
//! its reasoning level, and the way a conversation is compacted (C10), as ACP config options. A mode
//! takes effect at the next question, in the task running too (the lane's gate reads the same cell);
//! a model or a level from the next task on, and becomes the saved default, as `/model` makes it; the
//! way from the next request on, in every session, as `/autocompact` makes it.

use std::sync::Arc;

use contracts::catalog::{Effort, ModelEntry};
use serde_json::{Value, json};

use super::rpc::{self, Error};
use super::wire::Version;
use crate::autocompact::{self, Compacting, WAYS};
use crate::choice::Choice;
use crate::mode::{Mode, ModeCell};
use crate::modes::Modes;
use crate::providers::Provider;

pub(super) const MODE: &str = "mode";
const MODEL: &str = "model";
const LEVEL: &str = "thought_level";
const WAY: &str = "compaction";

pub(super) struct Settings {
    cell: Arc<ModeCell>,
    modes: Modes,
    /// What the next task thinks with, as the client last set it.
    choice: Choice,
    compacting: Compacting,
    /// The mode and the way of compacting the client was last told of.
    told: (String, &'static str),
}

impl Settings {
    pub(super) fn new(mode: Mode, modes: Modes, choice: Choice, compacting: Compacting) -> Self {
        Self {
            told: (
                mode.name().to_string(),
                autocompact::name(compacting.now().way),
            ),
            cell: Arc::new(ModeCell::new(mode)),
            modes,
            choice,
            compacting,
        }
    }

    /// The client knows the mode and the way now.
    pub(super) fn told(&mut self) {
        self.told = (self.mode(), self.way());
    }

    /// Whether the mode or the way moved since the client was last told (a `/mode` in a turn, a
    /// choice in another session); it is told now.
    pub(super) fn moved(&mut self) -> bool {
        let moved = self.told != (self.mode(), self.way());
        self.told();
        moved
    }

    /// Whether the mode did.
    pub(super) fn mode_moved(&self) -> bool {
        self.told.0 != self.mode()
    }

    fn way(&self) -> &'static str {
        autocompact::name(self.compacting.now().way)
    }

    /// The cell the lane's gate reads.
    pub(super) fn cell(&self) -> Arc<ModeCell> {
        Arc::clone(&self.cell)
    }

    pub(super) fn mode(&self) -> String {
        self.cell.get().name().to_string()
    }

    /// v1's session modes: the same modes as the `mode` option.
    pub(super) fn modes(&self) -> Value {
        let available: Vec<Value> = (self.modes.all().iter())
            .map(|mode| json!({"id":mode.name(),"name":title(mode.name()),"description":mode.brief()}))
            .collect();
        json!({"currentModeId":self.mode(),"availableModes":available})
    }

    /// Every option, as `version` shapes them.
    pub(super) fn options(&self, version: Version) -> Value {
        let modes: Vec<Value> = (self.modes.all().iter())
            .map(|mode| json!({"value":mode.name(),"name":title(mode.name()),"description":mode.brief()}))
            .collect();
        let levels: Vec<Value> = (self.choice.selection.model().offered().iter())
            .map(|level| json!({"value":level.name(),"name":title(level.name())}))
            .collect();
        let ways: Vec<Value> = (WAYS.iter())
            .map(|(_, name, does)| json!({"value":name,"name":title(name),"description":does}))
            .collect();
        let mut compacted = select(version, WAY, "Auto-compact", self.way(), Value::Array(ways));
        // A category of llx's own: the names without `_` are the specification's.
        compacted["category"] = json!(format!("_{WAY}"));
        Value::Array(vec![
            select(version, MODE, "Mode", &self.mode(), Value::Array(modes)),
            select(
                version,
                MODEL,
                "Model",
                &value(&self.choice),
                self.models(version),
            ),
            select(
                version,
                LEVEL,
                "Reasoning",
                self.choice.level_name(),
                Value::Array(levels),
            ),
            compacted,
        ])
    }

    /// Each signed-in provider's models, a group each, the current one first: the catalog's, then
    /// the hosts that answer (as /model lists them), and the current provider whichever it is, so
    /// the current value is always one of the options.
    fn models(&self, version: Version) -> Value {
        let key = match version {
            Version::V1 => "group",
            Version::V2 => "groupId",
        };
        let current = &self.choice;
        let providers = listed(current);
        let ids: Vec<String> = providers.iter().map(|p| p.id().to_string()).collect();
        // The current value first: it is always one of the options, however it reads.
        let mut seen = std::collections::HashSet::from([value(current)]);
        let groups: Vec<Value> = (providers.into_iter())
            .map(|provider| {
                let mut models = provider.models();
                if provider == current.provider && !models.iter().any(|m| m.id == current.model()) {
                    models.insert(0, current.selection.model().clone());
                }
                // Each value once, in the group of the provider it is read as (the longest that
                // starts it, as `model` reads it): a host may list a model twice, and `team`'s
                // model `box/m` reads as host `team/box`'s `m`.
                let own = provider.id().to_string();
                let is_current =
                    |m: &&ModelEntry| provider == current.provider && m.id == current.model();
                // The current model once, however often its provider lists it.
                let mut shown = false;
                let options: Vec<Value> = (models.iter())
                    .filter(|m| {
                        if is_current(m) {
                            return !std::mem::replace(&mut shown, true);
                        }
                        let value = format!("{own}/{}", m.id);
                        let elsewhere = (ids.iter()).any(|other| {
                            other.len() > own.len() && value.starts_with(&format!("{other}/"))
                        });
                        !elsewhere && seen.insert(value)
                    })
                    .map(|m| json!({"value":format!("{own}/{}", m.id),"name":m.name}))
                    .collect();
                let mut group = json!({"name":provider.name(),"options":options});
                group[key] = json!(provider.id());
                group
            })
            .filter(|group| group["options"].as_array().is_some_and(|o| !o.is_empty()))
            .collect();
        Value::Array(groups)
    }

    /// Whether option `id` offers `value`, exactly as it is written in its options.
    pub(super) fn offers(&self, id: &str, value: &str) -> bool {
        let options = self.options(Version::V2);
        let Some(option) =
            (options.as_array().into_iter().flatten()).find(|option| option["configId"] == id)
        else {
            return false;
        };
        (option["options"].as_array().into_iter().flatten())
            .flat_map(|item| match item["options"].as_array() {
                Some(group) => group.clone(),
                None => vec![item.clone()],
            })
            .any(|item| item["value"] == value)
    }

    /// The model and level the session's worker took: what the options say from now.
    pub(super) fn chosen(&mut self, choice: Choice) {
        self.choice = choice;
    }

    /// Set option `id` to `value`, or say why it cannot. A mode is set at once (`None`), and so is the
    /// way, kept for every session; a new choice of model or level is only said: it is the session's
    /// once its worker took it ([`Settings::chosen`]).
    pub(super) fn set(&mut self, id: &str, value: &str) -> rpc::Result<Option<Choice>> {
        match id {
            MODE => {
                let mode = (self.modes.named(value))
                    .ok_or_else(|| Error::params(format!("unknown mode {value}")))?;
                self.cell.set(mode);
                Ok(None)
            }
            MODEL => model(&self.choice, value).map(Some),
            LEVEL => level(&self.choice, value).map(Some),
            WAY => {
                let way = value.parse().map_err(Error::params)?;
                self.compacting.choose(way).map_err(Error::internal)?;
                Ok(None)
            }
            _ => Err(Error::params(format!("unknown config option {id}"))),
        }
    }
}

fn select(version: Version, id: &str, name: &str, current: &str, options: Value) -> Value {
    let key = match version {
        Version::V1 => "id",
        Version::V2 => "configId",
    };
    let mut option = json!({"type":"select","name":name,"category":id,"currentValue":current});
    option["options"] = options;
    option[key] = json!(id);
    option
}

/// `openrouter/anthropic/claude-haiku-5.5`: the provider (whose id has no `/`), then the model.
fn value(choice: &Choice) -> String {
    format!("{}/{}", choice.provider.id(), choice.model())
}

/// The providers the model option lists: those signed in to, the hosts that answer now (as /model
/// lists them), and the current one whichever it is.
fn listed(current: &Choice) -> Vec<Provider> {
    let mut providers: Vec<Provider> = vec![];
    for provider in (Provider::all().into_iter())
        .filter(|p| *p == current.provider || p.signed_in().is_some())
        .chain(Provider::local(None))
        .chain([current.provider.clone()])
    {
        if !providers.contains(&provider) {
            providers.push(provider);
        }
    }
    providers
}

/// The choice for model `value`: a level other than the model's own before it is kept where this one
/// takes it, else it is this one's own.
fn model(current: &Choice, value: &str) -> rpc::Result<Choice> {
    let unknown = || Error::params(format!("unknown model {value}"));
    // The current value is the current choice's, however it reads. Any other is read as the
    // option lists it: its provider the longest listed one that starts it (a host's name may hold
    // a `/`: `team/box/m` is `team/box`'s when both are listed).
    let (provider, id) = if value == self::value(current) {
        (current.provider.clone(), current.model())
    } else {
        let listed = listed(current);
        (listed.into_iter())
            .filter(|provider| value.starts_with(&format!("{}/", provider.id())))
            .max_by_key(|provider| provider.id().len())
            .and_then(|provider| {
                let id = value.get(provider.id().len() + 1..)?;
                Some((provider, id))
            })
            .ok_or_else(unknown)?
    };
    if provider != current.provider && provider.signed_in().is_none() {
        return Err(Error::params(format!(
            "not signed in to {}",
            provider.name()
        )));
    }
    let known = provider.models().iter().any(|m| m.id == id)
        || (provider == current.provider && id == current.model());
    if !known {
        return Err(unknown());
    }
    let choice = Choice::new(provider, id);
    let level = current.selection.effort();
    let chosen = level != current.selection.model().default;
    let kept = chosen.then(|| choice.at(level)).flatten();
    Ok(kept.unwrap_or(choice))
}

/// The choice at level `value`, one the model takes.
fn level(current: &Choice, value: &str) -> rpc::Result<Choice> {
    // Exactly as the option spells it: `Effort::named` reads other spellings too.
    Effort::named(value)
        .filter(|effort| effort.name() == value)
        .and_then(|effort| current.at(effort))
        .ok_or_else(|| Error::params(format!("{} takes no level {value}", current.model())))
}

/// `bypass` as `Bypass`.
fn title(name: &str) -> String {
    let mut chars = name.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

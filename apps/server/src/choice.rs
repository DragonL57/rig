//! What the agent thinks with: a provider, one of its models, and a reasoning level that model
//! takes. `/login` saves it as the default for later sessions (`~/.config/rig/settings.json`);
//! `--provider`, `--model` and `--reasoning` override it for one run.

use std::path::PathBuf;

use contracts::catalog::{Effort, Selection};
use serde_json::{Value, json};

use crate::cli::ModelOptions;
use crate::error::Failure;
use crate::providers::Provider;
use crate::settings::{self, Settings};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Choice {
    pub provider: Provider,
    /// The model, at the level chosen, else at its own.
    pub selection: Selection,
}

impl Choice {
    /// `provider`'s model `id`, at its own level.
    pub(crate) fn new(provider: Provider, id: &str) -> Self {
        Self {
            selection: Selection::new(provider.entry(id)),
            provider,
        }
    }

    /// The same model at `effort`, chosen by the person; `None` when the model does not offer it.
    pub(crate) fn at(&self, effort: Effort) -> Option<Self> {
        Some(Self {
            provider: self.provider.clone(),
            selection: self.selection.with_effort(effort)?,
        })
    }

    /// The level's name.
    pub(crate) fn level_name(&self) -> &'static str {
        self.selection.effort().name()
    }

    pub(crate) fn model(&self) -> &str {
        &self.selection.model().id
    }

    /// `openai · gpt-6-sol · medium`.
    pub(crate) fn label(&self) -> String {
        format!(
            "{} · {} · {}",
            self.provider.id(),
            self.model(),
            self.level_name()
        )
    }

    /// Its fields, as the settings keep them.
    fn fields(&self) -> Settings {
        let fields = [
            ("provider", self.provider.id()),
            ("model", self.model()),
            ("reasoning", self.level_name()),
        ];
        (fields.into_iter())
            .map(|(name, value)| (name.to_string(), json!(value)))
            .collect()
    }

    /// The choice the `settings` keep; a level its model does not take (`auto`, among them), or none, is the model's own.
    fn kept(settings: &Settings) -> Option<Self> {
        let provider = Provider::named(settings.get("provider")?.as_str()?)?;
        let choice = Self::new(provider, settings.get("model")?.as_str()?);
        let effort = settings
            .get("reasoning")
            .and_then(Value::as_str)
            .and_then(Effort::named);
        Some(
            effort
                .and_then(|effort| choice.at(effort))
                .unwrap_or(choice),
        )
    }
}

/// The choice `/login` or `/model` saved.
pub(crate) fn saved() -> Option<Choice> {
    Choice::kept(&settings::now())
}

/// Keep `choice` for later sessions; where.
pub(crate) fn save(choice: &Choice) -> std::io::Result<PathBuf> {
    settings::save(|settings| settings.extend(choice.fields()))
}

/// The choice a run starts with: the options, else what was saved, else the first provider
/// signed in to (OpenRouter when none is) with its default model.
pub(crate) fn resolve(
    options: &ModelOptions,
    saved: Option<Choice>,
    vars: crate::providers::Vars,
) -> Result<Choice, Failure> {
    let provider = match &options.provider {
        Some(id) => Provider::named(id).ok_or_else(|| {
            Failure::Usage(format!(
                "--provider {id}: not a provider rig knows (/login lists them)"
            ))
        })?,
        None => match &saved {
            Some(saved) => saved.provider.clone(),
            None => {
                // The rest of the catalog is listed only when neither is signed in to.
                let rest = std::iter::once_with(Provider::all).flatten();
                let first = [Provider::openrouter(), Provider::openai()];
                let mut first = first.into_iter().chain(rest);
                let signed = first.find(|p| p.signed_in_by(vars).is_some());
                signed.unwrap_or_else(Provider::openrouter)
            }
        },
    };
    let saved = saved.filter(|choice| choice.provider == provider);
    let choice = match (&options.model, saved) {
        (Some(model), Some(saved)) if saved.model() == model => saved,
        (Some(model), _) => Choice::new(provider, model),
        (None, Some(saved)) => saved,
        (None, None) => {
            let model = provider.default_model();
            Choice::new(provider, &model)
        }
    };
    let Some(name) = &options.reasoning else {
        return Ok(choice);
    };
    Effort::named(name)
        .and_then(|effort| choice.at(effort))
        .ok_or_else(|| {
            Failure::Usage(format!(
                "--reasoning {name}: {} takes {}",
                choice.model(),
                levels(&choice.selection)
            ))
        })
}

/// The levels a selection's model takes, for a message: `low, medium, high`.
fn levels(selection: &Selection) -> String {
    let offered = selection.model().offered().iter().map(|e| e.name());
    offered.collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
#[path = "choice_tests.rs"]
mod tests;

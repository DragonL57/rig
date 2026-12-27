//! How a conversation is kept to its size (C10), as the person says it: the size, else the one that
//! pays best for the model (`auto`), and the way, trimmed or summed up. Said on the command line for
//! a run (`--autocompact`), or chosen in a session (`/autocompact`), which the settings keep for
//! every session and model. Read before each request (`agent::history::Chosen`), so a choice holds
//! from the next one, in every session and agent.

use std::io;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::{Arc, Mutex};

use agent::history::{Choice, FALLBACK, Size, Way, limits};
use contracts::catalog::ModelEntry;
use serde_json::{Value, json};

use crate::settings::{self, Settings};
use crate::sync::lock;

const SETTING: &str = "autocompact";
/// The least one may choose: the rules, the tools and the instructions of a session take some of
/// it, and what a pass leaves must be room to work in.
const LEAST: u64 = 20_000;
/// The sizes the scale offers, those the model does not reach left out.
const STOPS: [u64; 13] = [
    50_000, 100_000, 150_000, 200_000, 300_000, 400_000, 500_000, 600_000, 700_000, 800_000,
    900_000, 1_000_000, 2_000_000,
];

/// Each way by its name, and what it does.
pub(crate) const WAYS: [(Way, &str, &str); 2] = [
    (
        Way::Trim,
        "trim",
        "What is needed least goes, the oldest first: outputs, then whole steps. No model is asked.",
    ),
    (
        Way::Summary,
        "summary",
        "The model writes a note of the work so far and goes on from it: one more request each time.",
    ),
];

/// The sizes that are no number, by their names.
const AUTO: &str = "auto";
const MAX: &str = "max";

/// What a person said of it: the size, the way, or both.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Said {
    size: Option<Size>,
    way: Option<Way>,
}

impl Said {
    pub(crate) fn of(choice: Choice) -> Self {
        Self {
            size: Some(choice.size),
            way: Some(choice.way),
        }
    }

    /// `choice`, with what was said in its place.
    pub(crate) fn over(self, choice: Choice) -> Choice {
        Choice {
            size: self.size.unwrap_or(choice.size),
            way: self.way.unwrap_or(choice.way),
        }
    }
}

impl FromStr for Said {
    type Err = String;

    /// `200k`, `summary`, `200k summary`, in either order, a space or a comma between; the error is
    /// what to tell the person.
    fn from_str(text: &str) -> Result<Self, String> {
        let wrong = || {
            let ways = WAYS.map(|(_, name, _)| name).join(" or ");
            let least = said(LEAST);
            format!(
                "{text:?} is neither a size ({AUTO}, {MAX}, or {least} or more, as 200k) nor a way \
                 ({ways})"
            )
        };
        let mut said = Self::default();
        let words = text.split(|c: char| c.is_whitespace() || c == ',');
        for word in words.filter(|word| !word.is_empty()) {
            let word = word.to_ascii_lowercase();
            let way = WAYS.iter().find(|(_, name, _)| *name == word);
            match (way, size(&word)) {
                (Some((way, ..)), _) if said.way.is_none() => said.way = Some(*way),
                (None, Some(size)) if said.size.is_none() => said.size = Some(size),
                (Some(_) | None, _) => return Err(wrong()),
            }
        }
        match said == Self::default() {
            true => Err(wrong()),
            false => Ok(said),
        }
    }
}

/// The size `word` names: `auto`, `max`, `200k`, `1m`, `150000`.
fn size(word: &str) -> Option<Size> {
    if let Some((_, size)) = [(AUTO, Size::Best), (MAX, Size::All)]
        .into_iter()
        .find(|(name, _)| *name == word)
    {
        return Some(size);
    }
    let (digits, unit) = match (word.strip_suffix('k'), word.strip_suffix('m')) {
        (Some(digits), _) => (digits, 1_000),
        (None, Some(digits)) => (digits, 1_000_000),
        (None, None) => (word, 1),
    };
    let size = digits.parse::<u64>().ok()?.checked_mul(unit)?;
    (size >= LEAST).then_some(Size::Tokens(size))
}

/// What a run goes by: what its command line said, until the person chooses in it, over the
/// settings.
#[derive(Debug, Clone, Default)]
pub(crate) struct Compacting(Arc<Mutex<Said>>);

impl Compacting {
    /// What the command line `said`.
    pub(crate) fn of(said: Option<Said>) -> Self {
        Self(Arc::new(Mutex::new(said.unwrap_or_default())))
    }

    /// The choice that holds.
    pub(crate) fn now(&self) -> Choice {
        let said = *lock(&self.0);
        said.over(kept(&settings::now()))
    }

    /// Keep what the person `said` for every session, over what holds here: the choice then, and
    /// where it is kept.
    pub(crate) fn choose(&self, said: Said) -> io::Result<(Choice, PathBuf)> {
        let choice = said.over(self.now());
        let path = settings::save(|settings| {
            match written(choice) {
                Some(said) => settings.insert(SETTING.into(), json!(said)),
                None => settings.remove(SETTING),
            };
        })?;
        self.forget();
        Ok((choice, path))
    }

    /// Go by the settings alone from now on.
    fn forget(&self) {
        *lock(&self.0) = Said::default();
    }
}

fn kept(settings: &Settings) -> Choice {
    let said = match settings.get(SETTING) {
        None => return Choice::default(),
        Some(Value::String(said)) => said.clone(),
        Some(setting) => setting.to_string(),
    };
    let said = said.parse().unwrap_or_else(|why| {
        log::warn!("settings: `{SETTING}`: {why}: taken as auto");
        Said::default()
    });
    said.over(Choice::default())
}

/// `choice` as the settings keep it: as it is typed; `None` for what holds with nothing there.
fn written(choice: Choice) -> Option<String> {
    let size = match choice.size {
        Size::Best => None,
        Size::All => Some(MAX.to_string()),
        Size::Tokens(size) if size % 1_000 == 0 => Some(format!("{}k", size / 1_000)),
        Size::Tokens(size) => Some(size.to_string()),
    };
    let way = (choice.way != Way::default()).then(|| name(choice.way).to_string());
    let said: Vec<String> = size.into_iter().chain(way).collect();
    (!said.is_empty()).then(|| said.join(" "))
}

/// What `way` is called.
pub(crate) fn name(way: Way) -> &'static str {
    match way {
        Way::Trim => "trim",
        Way::Summary => "summary",
    }
}

/// The stops of the scale: `auto`, the sizes under `own` (what the model takes) with `chosen` among
/// them, so the scale opens on it, and `max`.
pub(crate) fn stops(own: u64, chosen: Size) -> Vec<Size> {
    let mut sizes: Vec<u64> = STOPS.into_iter().filter(|size| *size < own).collect();
    if let Size::Tokens(chosen) = chosen {
        sizes.push(chosen);
    }
    sizes.sort_unstable();
    sizes.dedup();
    let sizes = sizes.into_iter().map(Size::Tokens);
    std::iter::once(Size::Best)
        .chain(sizes)
        .chain([Size::All])
        .collect()
}

/// A stop's label: `auto`, `200k`, `max`.
pub(crate) fn label(size: Size) -> String {
    match size {
        Size::Best => AUTO.into(),
        Size::All => MAX.into(),
        Size::Tokens(size) => said(size),
    }
}

/// What `choice` comes to for `model`: `auto (150k of 1m tokens)`.
pub(crate) fn window(choice: Choice, model: &ModelEntry) -> String {
    if model.context == 0 {
        let assumed = format!(
            "({} tokens assumed: the model's window is not known)",
            said(FALLBACK)
        );
        return match choice.size {
            Size::Best | Size::All => format!("{} {assumed}", label(choice.size)),
            Size::Tokens(size) => format!("{} tokens", said(size)),
        };
    }
    let comes = limits(choice, model.context, model.price);
    let own = said(model.context);
    match choice.size {
        Size::Best if comes.ceiling < comes.limit => {
            format!("{AUTO} ({} of {own} tokens)", said(comes.ceiling))
        }
        Size::Best | Size::All => format!("{} ({own} tokens)", label(choice.size)),
        Size::Tokens(size) if size >= model.context => {
            format!("{} tokens (this model takes {own})", said(size))
        }
        Size::Tokens(size) => format!("{} tokens", said(size)),
    }
}

/// `200k`, `1.05m`.
pub(crate) fn said(tokens: u64) -> String {
    if tokens < 1_000_000 {
        return format!("{}k", tokens / 1_000);
    }
    let millions = format!("{:.2}", tokens as f64 / 1e6);
    format!("{}m", millions.trim_end_matches('0').trim_end_matches('.'))
}

#[cfg(test)]
#[path = "autocompact_tests.rs"]
mod tests;

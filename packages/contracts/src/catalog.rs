//! What a provider offers: its models, each with the reasoning levels it takes. A chat model is
//! built from a [`Selection`], which can only hold a level its model offers: there is no way to
//! construct one with another, so an unsupported level never reaches a request.

use crate::tool::{Media, Seen};

/// How much a model reasons before it answers, lowest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Effort {
    /// No reasoning: the fastest turn.
    Off,
    Minimal,
    Low,
    Medium,
    High,
    XHigh,
    Max,
    Ultra,
}

impl Effort {
    pub const ALL: [Effort; 8] = [
        Effort::Off,
        Effort::Minimal,
        Effort::Low,
        Effort::Medium,
        Effort::High,
        Effort::XHigh,
        Effort::Max,
        Effort::Ultra,
    ];

    /// The name a person types and a provider's wire mostly uses.
    pub fn name(self) -> &'static str {
        match self {
            Effort::Off => "off",
            Effort::Minimal => "minimal",
            Effort::Low => "low",
            Effort::Medium => "medium",
            Effort::High => "high",
            Effort::XHigh => "xhigh",
            Effort::Max => "max",
            Effort::Ultra => "ultra",
        }
    }

    /// The name a provider's wire takes: `none` for [`Effort::Off`].
    pub fn wire_name(self) -> &'static str {
        if self == Effort::Off {
            "none"
        } else {
            self.name()
        }
    }

    /// The level `name` names (`none` is `off`).
    pub fn named(name: &str) -> Option<Effort> {
        let name = name.trim().to_ascii_lowercase();
        if name == "none" {
            return Some(Effort::Off);
        }
        Effort::ALL.into_iter().find(|effort| effort.name() == name)
    }
}

/// One model a provider offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelEntry {
    /// What requests name it by.
    pub id: String,
    /// What a person reads.
    pub name: String,
    /// The levels it takes, lowest first; empty means it is not asked for any (`Off`).
    pub efforts: Vec<Effort>,
    /// The level it runs at when none was chosen.
    pub default: Effort,
    /// Its context window in tokens; 0 when it is not known.
    pub context: u64,
    /// The most it writes in one reply, in tokens; 0 when it is not known.
    pub output: u64,
    /// Whether it caches a prompt only where the request marks a breakpoint; the rest cache a
    /// repeated start on their own, and a mark would only reshape their content.
    pub marks: bool,
    /// What it sees; `None` for a model that only reads, or of which nothing says.
    pub sight: Option<Sight>,
    pub price: Price,
}

/// What each token of a request costs as there are more of them: the size a conversation is best kept
/// to goes by it (C10).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Price {
    /// The same, however many there are, or as far as is known.
    #[default]
    Even,
    /// More, in a request of more tokens than these.
    DearerPast(u64),
    /// Nothing but the time to read it: the model runs on the person's own machine.
    Own,
}

/// What a model sees beside the text it reads (B13).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sight {
    /// The longest side of a picture, and the most pixels in all: a larger one its host makes
    /// smaller before the model has it, or bills for what the model does not need.
    pub side: u32,
    pub area: u32,
    pub pdf: Pdf,
}

/// Whether a model takes a PDF as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pdf {
    Taken,
    Refused,
}

impl ModelEntry {
    /// Of what a call gave to see, what it takes over a wire that takes a PDF or not, and what to say
    /// of the rest (B13).
    pub fn sees<'s>(&self, seen: &'s [Seen], wire: Pdf) -> (Vec<&'s Seen>, String) {
        let takes = |it: &&Seen| match (&it.media, self.sight) {
            (_, None) => false,
            (Media::Picture(_), Some(_)) => true,
            (Media::Pdf(_), Some(sight)) => sight.pdf == Pdf::Taken && wire == Pdf::Taken,
        };
        let (taken, rest): (Vec<_>, Vec<_>) = seen.iter().partition(takes);
        let names: Vec<_> = rest.iter().map(|it| it.name.as_str()).collect();
        let note = match names.is_empty() {
            true => String::new(),
            false => format!(
                "\n(Not shown, as this model takes none such: {})",
                names.join(", ")
            ),
        };
        (taken, note)
    }

    /// The levels it offers: [`Effort::Off`] alone when it lists none.
    pub fn offered(&self) -> &[Effort] {
        match self.efforts.is_empty() {
            true => &[Effort::Off],
            false => &self.efforts,
        }
    }
}

/// A model and a level it offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection {
    model: ModelEntry,
    effort: Effort,
}

impl Selection {
    /// `model` at its default level, or its lowest when the default is not one it offers.
    pub fn new(model: ModelEntry) -> Self {
        let offered = model.offered();
        let effort = match offered.contains(&model.default) {
            true => model.default,
            false => offered[0],
        };
        Self { model, effort }
    }

    /// The same model at `effort`; `None` when the model does not offer it.
    pub fn with_effort(&self, effort: Effort) -> Option<Self> {
        self.model.offered().contains(&effort).then(|| Self {
            model: self.model.clone(),
            effort,
        })
    }

    pub fn model(&self) -> &ModelEntry {
        &self.model
    }

    pub fn effort(&self) -> Effort {
        self.effort
    }
}

#[cfg(test)]
#[path = "catalog_tests.rs"]
mod tests;

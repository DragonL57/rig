//! How a conversation is prepared for the model before each request: a [`Strategy`], chosen by
//! the app. Each participant (the main agent, each agent it started) keeps its own conversation
//! and is fitted to its own model, so one strategy serves them all.
//!
//! [`Pipeline`] is the strategy llx uses (C10). Under `HIGH` of its ceiling, the size the person
//! chose, else the one that pays best (`best`), a conversation is left alone. Once it is there it is
//! made less, by the [`Way`] the person chose:
//! - trimmed: named `Stage`s take out what they own, least valuable first and the oldest of it
//!   first, until `LOW`; no model is asked;
//! - summed up: the model writes what everything but the latest steps came to (`summary`), and the
//!   stages do the rest, or all of it where it wrote nothing whole.
//!
//! `pass` says who gives way, in which order, and when the latest steps and the person's words do.
//!
//! Made for the prompt cache:
//! - a changed prefix trades cheap cached tokens for a rewrite of everything after it, so one pass
//!   goes far down, and one cache miss buys many stable turns;
//! - a pass that could not get down to `LOW` opens again only once the conversation has grown by
//!   `HIGH - LOW` since: else every request would take out the one output just past the tail, and
//!   miss the cache from there;
//! - what goes is gone from the conversation itself, so it is never undone (a ratchet);
//! - the latest steps, `TAIL` tokens or a quarter of a smaller ceiling, are left alone unless the
//!   model's own limit is passed (not a ceiling chosen under it);
//! - so is the newest output of each call the app keeps ([`Lasting`]): what is still in force once
//!   read, as the rules of a directory are;
//! - a result no request has carried yet costs the cache nothing: one too long for the window is cut
//!   before the model first reads it.
//!
//! What went leaves its names in one message, and its whole text on the [`Shelf`].

use std::fmt;

use contracts::catalog::Price;
use contracts::chat::{Message, ToolCall};
use serde_json::Value;

use crate::conversation::Conversation;

mod desk;
pub(crate) mod names;
mod pass;
mod pointer;
mod size;
mod stages;
mod summary;

pub use desk::{Changes, Desk, Shelf, Shelve, Titles};
pub(crate) use pass::Frame;
pub(crate) use pointer::{argument, is_pointer, pointer};
pub(crate) use size::{held, specs, tokens, whole, worth};
use stages::{Arguments, Asked, Outputs, Reasoning, Spoken, Steps, Theirs};

/// The window assumed when the model's is not known: a server that says nothing of it may cut the
/// conversation's start off without a word.
pub const FALLBACK: u64 = 128_000;
/// Tokens of the latest steps llx leaves alone, at most.
const TAIL: u64 = 16_384;
/// Percent of the ceiling that opens the gate.
const HIGH: u64 = 90;
/// Percent of the ceiling a pass stops at.
const LOW: u64 = 30;
/// The sizes that pay best, trimmed and summed up ([`best`]).
const TRIMMED: u64 = 150_000;
const SUMMED: u64 = 250_000;
/// Under this, a price that goes up is no reason to keep to where it does: each session comes to it,
/// and one held there would lose more than it saves.
const EARLY: u64 = 100_000;
/// The most pictures and documents of its calls a conversation holds, and the most their data takes:
/// each request sends them all again, and a host refuses one with more than it takes.
const MOST_SEEN: usize = 48;
const HEAVIEST: usize = 8 << 20;

/// Whether the app keeps what a call got back through a pass (C3): the agent knows no tool, the
/// app knows which outputs are still in force once read. Given the call and its output.
pub type Lasting = dyn Fn(&ToolCall, &str) -> bool + Send + Sync;

/// What of one value a turn carried back may go once the turn is old: its model's reasoning,
/// which the provider that sealed it knows (C3: the agent knows no provider's format). Takes it
/// out of the value, or leaves the value null when nothing else was in it; whether it changed.
/// A value it does not know it leaves as it is.
pub type Shed = dyn Fn(&mut Value) -> bool + Send + Sync;

/// How a conversation that came to its size is made less.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Way {
    /// What is least needed goes; no model is asked.
    #[default]
    Trim,
    /// The model sums up all but the latest steps.
    Summary,
}

/// The most a conversation holds before it is made less.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Size {
    /// The one a long session costs least at for what it keeps ([`best`]).
    #[default]
    Best,
    /// All the model takes.
    All,
    /// So many real tokens.
    Tokens(u64),
}

/// What the person chose of it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Choice {
    pub size: Size,
    pub way: Way,
}

/// The choice, asked for at each request, so a new one holds from the next, an agent's too.
pub type Chosen = dyn Fn() -> Choice + Send + Sync;

/// The model a conversation is with, asked something of it that is not kept.
pub trait Teller {
    /// What it answers the last message of `asked`.
    fn tell(&self, asked: &[Message]) -> Told;
}

/// What came of asking a model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Told {
    Words(String),
    /// No words: a call, or a reply its limit cut off.
    Nothing,
    /// It could not be asked now.
    Unreached,
}

/// What a preparation did.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Report {
    /// Each thing that went, named for several of it, and how many did.
    pub did: Vec<(&'static str, usize)>,
    /// The conversation's size before it and after, in real tokens; 0 where only what no request
    /// had carried yet was changed.
    pub before: u64,
    pub after: u64,
    /// What the conversation now says of all that ever went, the model's own summary in it.
    pub told: String,
}

impl Report {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.did.is_empty()
    }

    pub(crate) fn add(&mut self, stage: &'static str, count: usize) {
        if count == 0 {
            return;
        }
        // A stage that ran twice in one pass, the second time into the tail, did one thing.
        match self.did.iter_mut().find(|(did, _)| *did == stage) {
            Some((_, done)) => *done += count,
            None => self.did.push((stage, count)),
        }
    }
}

impl fmt::Display for Report {
    /// What went, in words: `12 outputs, 1 step`.
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        for (at, (what, count)) in self.did.iter().enumerate() {
            let mut words: Vec<&str> = what.split(' ').collect();
            if *count == 1
                && let Some(several) = words.iter_mut().find(|word| word.ends_with('s'))
            {
                *several = several.trim_end_matches('s');
            }
            let before = if at == 0 { "" } else { ", " };
            write!(f, "{before}{count} {}", words.join(" "))?;
        }
        Ok(())
    }
}

/// What a request may hold, in real tokens: `ceiling`, what it is kept under (the gate opens at
/// `HIGH` of it, a pass stops at `LOW`), and `limit`, what the model itself takes, less a reserve
/// for the answer: past it, the tail gives way too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub ceiling: u64,
    pub limit: u64,
}

impl Limits {
    /// Both less `tokens`: what goes with every request and no stage can elide (the specs).
    #[must_use]
    pub(crate) fn less(self, tokens: u64) -> Self {
        Self {
            ceiling: self.ceiling.saturating_sub(tokens),
            limit: self.limit.saturating_sub(tokens),
        }
    }
}

pub trait Strategy: Send + Sync {
    /// What a request to a model with a `window` of tokens may hold: the model's own limit, and
    /// under it the ceiling, which may go by what the model's tokens cost, its `price`.
    fn limits(&self, window: u64, _price: Price) -> Limits {
        let limit = limit(window);
        Limits {
            ceiling: limit,
            limit,
        }
    }

    /// Prepare `conversation` for a request within `limits`; `ratio`: real tokens per estimated
    /// one, from the last answer's usage; `model`: who may be asked what it came to.
    fn prepare(
        &self,
        conversation: &mut Conversation,
        limits: Limits,
        ratio: f64,
        model: &dyn Teller,
    ) -> Report;
}

/// What `choice` comes to for a model with a `window` of tokens at `price`.
pub fn limits(choice: Choice, window: u64, price: Price) -> Limits {
    let limit = limit(window);
    let ceiling = match choice.size {
        Size::Best => best(choice.way, price),
        Size::All => limit,
        Size::Tokens(size) => size,
    };
    Limits {
        ceiling: ceiling.min(limit),
        limit,
    }
}

/// The size a long session pays best at. Every request sends the whole conversation, so the smaller it
/// is held, the less a session costs; and the smaller, the more often something goes that is needed
/// again. Replayed over 81 recorded sessions longer than 200k (2026-12-27), one trimmed at 150k costs
/// a half to a quarter, by the model, of what it does left to grow, and still holds three of four
/// lines the model quotes from an output; at 100k it costs a seventh less, and is made less half as
/// often again. A summary keeps less and takes work to get over, so it pays further on. Never past
/// where the model's price goes up, unless that is before a session is long (`EARLY`); and on the
/// person's own machine the whole window, as only what is read anew costs there, and each pass has
/// all that is left read anew.
fn best(way: Way, price: Price) -> u64 {
    let size = match way {
        Way::Trim => TRIMMED,
        Way::Summary => SUMMED,
    };
    match price {
        Price::DearerPast(tokens) if tokens >= EARLY => size.min(tokens),
        Price::Even | Price::DearerPast(_) => size,
        Price::Own => u64::MAX,
    }
}

/// What a model with a `window` of tokens takes of a request: the window less a reserve for the
/// answer and the growth within a run.
fn limit(window: u64) -> u64 {
    let window = if window == 0 { FALLBACK } else { window };
    window - (window / 5).min(16_384).max(window / 10)
}

/// One step of a pipeline: takes out what it owns before the frame's tail, oldest first, until the
/// conversation is down to the frame's target; how much it took out.
pub(crate) trait Stage: Send + Sync {
    fn name(&self) -> &'static str;
    fn run(&self, conversation: &mut Conversation, frame: &Frame) -> usize;
}

/// Stages behind a gate, in order.
pub struct Pipeline {
    stages: Vec<Box<dyn Stage>>,
    keep: Box<Lasting>,
    /// Tokens of the latest steps left alone.
    tail: u64,
    chosen: Box<Chosen>,
    desk: Desk,
}

impl Default for Pipeline {
    /// llx's with nothing kept, no reasoning let go and no shelf.
    fn default() -> Self {
        Self::shedding(Box::new(|_, _| false), Box::new(|_| false))
    }
}

impl Pipeline {
    /// llx's: first the reasoning old turns carried back, as `shed` lets it go (the least
    /// valuable: a provider drops it itself once the person speaks again, and in a long task it
    /// grows with every turn), then old outputs but the newest of each call `keep` names, then
    /// old arguments; then old steps whole and the model's old words; what the person said last of
    /// all, so there is always something to take, however small the window.
    pub fn shedding(keep: Box<Lasting>, shed: Box<Shed>) -> Self {
        Self {
            stages: vec![
                Box::new(Reasoning { shed }),
                Box::new(Outputs),
                Box::new(Arguments),
                Box::new(Steps),
                Box::new(Spoken),
                Box::new(Asked),
                Box::new(Theirs),
            ],
            keep,
            tail: TAIL,
            chosen: Box::new(Choice::default),
            desk: Desk::default(),
        }
    }

    /// The same, a conversation kept under the size and made less in the way `chosen` says.
    #[must_use]
    pub fn choosing(self, chosen: Box<Chosen>) -> Self {
        Self { chosen, ..self }
    }

    /// The same, what goes handled at `desk`.
    #[must_use]
    pub fn at(self, desk: Desk) -> Self {
        Self { desk, ..self }
    }
}

impl Strategy for Pipeline {
    fn limits(&self, window: u64, price: Price) -> Limits {
        limits((self.chosen)(), window, price)
    }

    fn prepare(
        &self,
        conversation: &mut Conversation,
        limits: Limits,
        ratio: f64,
        model: &dyn Teller,
    ) -> Report {
        let Limits { ceiling, limit } = limits;
        let mut report = Report::default();
        report.add("pictures", conversation.lighten(MOST_SEEN, HEAVIEST));
        let cut = [limit / 4, limit / 2].map(|tokens| borne(tokens, ratio));
        let cut = conversation.cut_fresh(cut, &self.desk);
        report.add("long outputs cut", cut);
        let size = sized(conversation, ratio);
        // At the gate, and a pass's headroom past where the last one left it.
        let due = size * 100 >= ceiling * HIGH
            && size >= conversation.settled() + ceiling * (HIGH - LOW) / 100;
        if due || size > limit {
            report.before = size;
            self.pass(conversation, limits, (ratio, model), &mut report);
            report.after = sized(conversation, ratio);
            report.told = conversation.told().to_string();
            conversation.settle(report.after);
        }
        report
    }
}

/// The conversation's size in real tokens.
fn sized(conversation: &Conversation, ratio: f64) -> u64 {
    held(conversation.tokens() as f64 * ratio)
}

/// `tokens`, real ones, as the messages are measured.
fn borne(tokens: u64, ratio: f64) -> u64 {
    whole(tokens as f64 / ratio.max(0.01))
}

#[cfg(test)]
#[path = "history_tests.rs"]
mod tests;

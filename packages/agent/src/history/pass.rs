//! One pass over a conversation that came to its size (C10): what gives way, in which order, until
//! there is room again.
//!
//! The stages take what the model did, down to `LOW`, and leave the latest steps alone. What the
//! person said is worth more and takes less: what is long of it is cut only while the conversation is
//! past `THEIRS`. Where the model's own window has still no room, the latest steps give way as well,
//! and the person's oldest messages: a conversation always goes on.

use std::collections::HashSet;

use contracts::chat::{Message, ToolCall};

use super::{Desk, LOW, Lasting, Limits, Pipeline, Report, Teller, Way, borne, held, summary};
use crate::conversation::Conversation;

/// Percent of the ceiling the person's old messages are taken down to.
const THEIRS: u64 = 65;
/// Percent of the ceiling of the newest old steps, and as much of the model's newest old words, that
/// stay where the target could not be reached without them either: the latest steps alone may be
/// past it.
const LEAST: u64 = 8;
/// The most tokens it takes to say what went (its files, its outputs, its names), and their part of a
/// smaller ceiling, in percent.
const TOLD: u64 = 7_500;
const TOLD_PART: u64 = 10;
/// The steps at the end that stay however many tokens they take: what the last one's calls got back
/// the model has not read yet.
const STEPS: usize = 2;
/// Percent of the model's own limit that a pass leaves free whatever it has to take: with less, the
/// next requests would each begin anew.
const ROOM: u64 = 25;

/// What the stages of one pass go by.
pub(crate) struct Frame<'a> {
    /// Where the pass stops taking what the model did.
    pub(crate) target: u64,
    /// Where it stops taking what the person said.
    pub(crate) theirs: u64,
    /// Real tokens per estimated one, from the last answer's usage.
    pub(crate) ratio: f64,
    /// The place the latest steps, which are left alone, start at.
    pub(crate) tail: usize,
    /// The calls whose outputs the app keeps, by their ids.
    pub(crate) kept: HashSet<String>,
    /// The tokens of its newest a stage that takes steps or the model's words leaves, whatever the
    /// target: they say where the work stands, and the room they take is little.
    pub(crate) least: u64,
    /// The model's own window has no room left: what else would stay goes too.
    pub(crate) pressed: bool,
    pub(crate) desk: &'a Desk,
}

impl Frame<'_> {
    /// `estimate` tokens, estimated, in real tokens, as far as the ratio tells.
    pub(crate) fn real(&self, estimate: u64) -> u64 {
        held(estimate as f64 * self.ratio)
    }

    /// The conversation's size in real tokens.
    pub(crate) fn size(&self, conversation: &Conversation) -> u64 {
        self.real(conversation.tokens())
    }
}

impl Pipeline {
    /// Make `conversation` less, in the way the person chose, and say in it what went.
    pub(super) fn pass(
        &self,
        conversation: &mut Conversation,
        limits: Limits,
        (ratio, model): (f64, &dyn Teller),
        report: &mut Report,
    ) {
        let Limits { ceiling, limit } = limits;
        let told = TOLD.min(ceiling * TOLD_PART / 100);
        let mut frame = Frame {
            // What is said of all that went comes on top of what the stages leave.
            target: (ceiling * LOW / 100).saturating_sub(told),
            theirs: (ceiling * THEIRS / 100).saturating_sub(told),
            ratio,
            tail: tail(
                conversation,
                borne(self.tail.min(ceiling / 4), ratio),
                STEPS,
            ),
            kept: kept(conversation.messages(), &self.keep),
            least: borne(ceiling * LEAST / 100, ratio),
            pressed: false,
            desk: &self.desk,
        };
        let told = borne(told, ratio);
        let roomy = limit * (100 - ROOM) / 100;
        if (self.chosen)().way == Way::Summary {
            let words = summary::words(ceiling);
            // What it is asked of has to fit the model, with what it said last time.
            if frame.size(conversation) > limit {
                let low = std::mem::replace(&mut frame.target, roomy);
                self.trim(conversation, &frame, report);
                conversation.tell_gone(frame.tail, told);
                frame.target = low;
            }
            let went = summary::run(conversation, &frame, model, words);
            report.add("calls summed up", went);
        }
        self.trim(conversation, &frame, report);
        conversation.tell_gone(frame.tail, told);
        // All but the last two steps, all but the last, and in the end what that one was given.
        for steps in (0..=STEPS).rev() {
            if frame.size(conversation) <= if steps > 0 { roomy } else { limit } {
                break;
            }
            frame.pressed = true;
            frame.kept.clear();
            frame.least = 0;
            if steps > 0 {
                frame.tail = tail(conversation, 0, steps);
                let cut = conversation.cut_goal(borne(limit / 4, ratio), &self.desk);
                report.add("long messages cut", cut);
                self.trim(conversation, &frame, report);
            } else {
                report.add("call arguments", conversation.elide_last_given(&self.desk));
            }
            conversation.tell_gone(frame.tail, told);
        }
    }

    /// Run the stages until the frame's target.
    fn trim(&self, conversation: &mut Conversation, frame: &Frame, report: &mut Report) {
        // It is told anew, of what goes now too.
        conversation.untell();
        for stage in &self.stages {
            if frame.size(conversation) <= frame.target {
                break;
            }
            report.add(stage.name(), stage.run(conversation, frame));
        }
    }
}

/// The ids of the outputs `keep` names, the newest of each call (its tool and arguments): a file
/// read again keeps one copy, not every one.
fn kept(messages: &[Message], keep: &Lasting) -> HashSet<String> {
    let mut calls: std::collections::HashMap<&str, &ToolCall> = std::collections::HashMap::new();
    let mut newest = std::collections::HashMap::new();
    for message in messages {
        match message {
            Message::Assistant { calls: made, .. } => {
                calls.extend(made.iter().map(|call| (call.id.as_str(), call)));
            }
            Message::ToolResult {
                id,
                content,
                failed: false,
                ..
            } => {
                if let Some(call) = calls.get(id.as_str()).filter(|call| keep(call, content)) {
                    newest.insert((&call.name, call.arguments.to_string()), id.clone());
                }
            }
            Message::ToolResult { failed: true, .. }
            | Message::System(_)
            | Message::User(_)
            | Message::Image { .. } => {}
        }
    }
    newest.into_values().collect()
}

/// The place the tail starts at: the latest messages that `budget` tokens hold, and at least the last
/// `steps` steps. The sizes are those kept with the messages: worked out again, every call's arguments
/// in the tail would be written out once more.
fn tail(conversation: &Conversation, budget: u64, steps: usize) -> usize {
    let mut size = 0;
    let mut left = steps;
    let mut start = conversation.messages().len();
    for (at, message) in conversation.messages().iter().enumerate().rev() {
        size += conversation.placed().size_at(at);
        if size > budget && left == 0 {
            break;
        }
        start = at;
        left = left.saturating_sub(usize::from(matches!(message, Message::Assistant { .. })));
    }
    conversation.placed().place_of(start)
}

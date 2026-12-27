//! The texts of a message, and one too long for what the window bears cut to its start and its end.

use contracts::chat::Message;
use serde_json::Value;

use super::Conversation;
use super::going::titled;
use super::gone::{Shelved, WROTE, returned};
use crate::history::Desk;

/// Of ten characters kept of a text, those that are its start.
const HEAD: usize = 6;
/// The fewest tokens a result is cut to: less says nothing.
const FEWEST: u64 = 200;
/// About what the line that says what was cut takes, in bytes.
const SAID: usize = 240;

impl Conversation {
    /// Cut the results no request has carried yet to `each` tokens at most, and to `all` together,
    /// the longest giving way first; how many were cut. The cache holds none of them, so it costs
    /// it nothing.
    pub(crate) fn cut_fresh(&mut self, [each, all]: [u64; 2], desk: &Desk) -> usize {
        let turn = |message: &Message| matches!(message, Message::Assistant { .. });
        let from = self.messages().iter().rposition(turn);
        let long = |message: &Message| match message {
            Message::ToolResult { content, .. } => content.len() as u64 / 4,
            Message::System(_)
            | Message::User(_)
            | Message::Assistant { .. }
            | Message::Image { .. } => 0,
        };
        let fresh = from.map_or(&[][..], |from| {
            self.messages().get(from..).unwrap_or_default()
        });
        let sizes: Vec<u64> = fresh.iter().map(long).collect();
        let mut most = each;
        while most > FEWEST && sizes.iter().map(|size| (*size).min(most)).sum::<u64>() > all {
            most = most / 4 * 3;
        }
        let over = |(at, size): (usize, &u64)| (*size > most).then_some(from.unwrap_or(0) + at);
        let over: Vec<usize> = sizes.iter().enumerate().filter_map(over).collect();
        over.iter().map(|at| self.cut(*at, most, desk)).sum()
    }

    /// Cut the goal the model is at to `most` tokens, where it is longer: how many were.
    pub(crate) fn cut_goal(&mut self, most: u64, desk: &Desk) -> usize {
        let at = self.messages.goal().start;
        match self.messages.size_at(at) > most {
            true => self.cut(at, most, desk),
            false => 0,
        }
    }

    /// Message `at`, a call's result or the person's, cut to its start and its end, `most` tokens in
    /// all, its whole on the shelf; how many were.
    pub(crate) fn cut(&mut self, at: usize, most: u64, desk: &Desk) -> usize {
        let place = self.messages.place_of(at);
        let returned = returned(&titled(self.messages(), at, desk));
        let gone = &mut self.gone;
        let cut = self.messages.change(at, |message| {
            let (head, times, text) = match message {
                Message::ToolResult { content, .. } => (returned.as_str(), 1, content),
                Message::User(text) => ("the user said", WROTE, text),
                Message::System(_) | Message::Assistant { .. } | Message::Image { .. } => return 0,
            };
            let shelved = gone.take((place, times), head, text, desk);
            *text = fitted(text, most, shelved.as_ref());
            1
        });
        cut.unwrap_or(0)
    }
}

/// `text` cut to its start and its end, `most` tokens in all, and between them where on the shelf the
/// rest is.
pub(super) fn fitted(text: &str, most: u64, shelved: Option<&Shelved>) -> String {
    let most = usize::try_from(most * 4).unwrap_or(usize::MAX);
    let (start, end) = ends(text, most.saturating_sub(SAID));
    let lines = |text: &str| text.matches('\n').count();
    let cut = text.len() - start.len() - end.len();
    let read = shelved.map_or_else(String::new, |shelved| {
        let last = lines(text).saturating_sub(lines(end) + 1);
        format!(
            "; read them with {}",
            shelved.read(lines(start), Some(last))
        )
    });
    format!(
        "{}\n... {cut} bytes cut here to fit your context{read} ...\n{end}",
        start.trim_end_matches('\n')
    )
}

/// The start and the end of `text`, `most` bytes in all, at whole lines where it has them.
fn ends(text: &str, most: usize) -> (&str, &str) {
    let head = most / 10 * HEAD;
    let boundary = |at: usize| {
        (0..=at.min(text.len()))
            .rev()
            .find(|at| text.is_char_boundary(*at))
    };
    let start = text.get(..boundary(head).unwrap_or(0)).unwrap_or_default();
    let start = start
        .rfind('\n')
        .map_or(start, |at| start.get(..=at).unwrap_or(start));
    let from = boundary(text.len().saturating_sub(most - head)).unwrap_or(0);
    let end = text.get(from.max(start.len())..).unwrap_or_default();
    let end = end
        .find('\n')
        .map_or(end, |at| end.get(at + 1..).unwrap_or(end));
    (start, end)
}

/// The texts of a call's arguments, to be changed in place: a text tool's are the text itself.
pub(super) fn texts(arguments: &mut Value) -> impl Iterator<Item = &mut String> {
    let values: Vec<&mut Value> = match arguments {
        Value::Object(map) => map.values_mut().collect(),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) | Value::Array(_) => {
            vec![arguments]
        }
    };
    values.into_iter().filter_map(|value| match value {
        Value::String(text) => Some(text),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::Array(_) | Value::Object(_) => {
            None
        }
    })
}

/// Every text a model reads of `message`.
pub(super) fn read(message: &Message) -> Vec<&str> {
    match message {
        Message::System(text)
        | Message::User(text)
        | Message::ToolResult { content: text, .. }
        | Message::Image { caption: text, .. } => vec![text],
        Message::Assistant { text, calls, .. } => {
            let given = calls.iter().flat_map(|call| match &call.arguments {
                Value::Object(map) => map.values().filter_map(Value::as_str).collect(),
                Value::String(text) => vec![text.as_str()],
                Value::Null | Value::Bool(_) | Value::Number(_) | Value::Array(_) => vec![],
            });
            text.as_deref().into_iter().chain(given).collect()
        }
    }
}

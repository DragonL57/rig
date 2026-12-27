//! A choice along a scale: its options side by side, from less to more, and a marker the arrows
//! move. What the marked one means is said above it. Under it the ways, where there are some, each
//! with what it does and one taken with the stop: up and down choose it, and Tab goes round them. No
//! number or letter does anything here: the stops are often numbers themselves.
//!
//! ```text
//!   Window: 200k tokens
//!
//!   ─────────────────▲──────────────
//!   auto  50k  100k  200k  300k  1m
//!
//!   ❯ trim     Old outputs go first, then old steps.
//!     summary  The model writes a note of the work so far and goes on from it.
//!
//!   ←→ window · ↑↓ way · enter apply · esc cancel
//! ```

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::text::{Line, Span};

use super::{Picked, Select, Shape, WINDOW};
use crate::list::moved;
use crate::printable::printable;
use crate::style;
use crate::wrap::{width as text_width, wrap};

/// Between two stops, and before the first.
const GAP: usize = 2;
/// The columns the marker of the way taken has, with the space after it.
const POINTER: usize = 2;

/// The ways beside a scale, each with what it does, and the one taken.
#[derive(Default)]
pub(super) struct Ways {
    ways: Vec<(String, String)>,
    at: usize,
}

impl Select {
    /// The options along a scale, and one of `ways` taken with the stop, `way` at first.
    pub(crate) fn scale(self, ways: Vec<(String, String)>, way: usize) -> Self {
        let at = way.min(ways.len().saturating_sub(1));
        Self {
            shape: Shape::Scale(Ways { ways, at }),
            // However many stops there are, all are in sight.
            search: None,
            ..self
        }
    }

    /// What a key did on the scale.
    pub(super) fn slide(&mut self, key: KeyEvent) -> Option<Picked> {
        let stop = key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL);
        if stop || key.code == KeyCode::Esc {
            return Some(Picked::Cancelled);
        }
        if let Shape::Scale(taken) = &mut self.shape {
            if key.code == KeyCode::Enter {
                return Some(Picked::Adjusted(self.at, taken.at));
            }
            taken.go(key.code);
        }
        // Along the scale the keys are a list's, turned on their side.
        let along = [
            (KeyCode::Left, KeyCode::Up),
            (KeyCode::Right, KeyCode::Down),
            (KeyCode::Home, KeyCode::Home),
            (KeyCode::End, KeyCode::End),
        ];
        let along = along.into_iter().find(|(pressed, _)| *pressed == key.code);
        if let Some((_, code)) = along
            && let Some(to) = moved(&self.rows(), self.at, code, WINDOW)
        {
            self.at = to;
        }
        None
    }

    /// The marked stop said, the scale under it where `width` holds it, the ways, and the keys.
    pub(super) fn along(&self, ways: &Ways, width: usize) -> Vec<Line<'static>> {
        let said = self.choices.get(self.at);
        let said = printable(said.map_or("", |stop| stop.detail.as_str()));
        let labels = self.choices.iter().map(|stop| printable(&stop.label));
        let labels: Vec<String> = labels.collect();
        let end: usize = labels.iter().map(|label| text_width(label) + GAP).sum();
        let mut out = match end <= width {
            true => self.drawn(&said, labels, end),
            false => vec![Line::from(Span::styled(
                format!("  ← {said} →"),
                style::bold(),
            ))],
        };
        let mut hint = String::from("  ←→ window · ");
        if !ways.ways.is_empty() {
            out.push(Line::default());
            out.extend(ways.drawn(width));
            hint.push_str("↑↓ way · ");
        }
        hint.push_str("enter apply · ");
        hint.push_str(&self.escape);
        out.push(Line::default());
        out.push(Line::from(Span::styled(hint, style::dim())));
        out
    }

    /// The scale itself, `end` columns wide: what the marked stop means, the line with its marker, and
    /// the stops' labels.
    fn drawn(&self, said: &str, labels: Vec<String>, end: usize) -> Vec<Line<'static>> {
        let widths = labels.iter().map(|label| text_width(label) + GAP);
        let start: usize = widths.take(self.at).sum();
        let marked = labels.get(self.at).map_or(0, |label| text_width(label));
        let mark = start + marked.saturating_sub(1) / 2;
        let after = end.saturating_sub(GAP + mark + 1);
        let mut names = vec![];
        for (at, label) in labels.into_iter().enumerate() {
            names.push(Span::raw(" ".repeat(GAP)));
            let look = match at == self.at {
                true => style::bold(),
                false => style::dim(),
            };
            names.push(Span::styled(label, look));
        }
        vec![
            Line::from(Span::styled(format!("  {said}"), style::bold())),
            Line::default(),
            Line::from(vec![
                Span::raw(" ".repeat(GAP)),
                Span::styled("─".repeat(mark), style::dim()),
                Span::styled("▲", style::bold()),
                Span::styled("─".repeat(after), style::dim()),
            ]),
            Line::from(names),
        ]
    }
}

impl Ways {
    /// Up and down take the way over or under, as in a list; Tab goes round them.
    fn go(&mut self, key: KeyCode) {
        let last = self.ways.len().saturating_sub(1);
        let over = self.at.checked_sub(1);
        if key == KeyCode::Up {
            self.at = over.unwrap_or(0);
        } else if key == KeyCode::BackTab {
            self.at = over.unwrap_or(last);
        } else if key == KeyCode::Down {
            self.at = (self.at + 1).min(last);
        } else if key == KeyCode::Tab {
            self.at = if self.at == last { 0 } else { self.at + 1 };
        }
    }

    /// A row for each way, what it does beside its name, the one taken marked.
    fn drawn(&self, width: usize) -> Vec<Line<'static>> {
        let names: Vec<String> = self.ways.iter().map(|(name, _)| printable(name)).collect();
        let wide = names.iter().map(|name| text_width(name)).max().unwrap_or(0);
        let under = Line::from(" ".repeat(GAP + POINTER + wide + GAP));
        let mut out = vec![];
        for (at, (name, (_, does))) in names.iter().zip(&self.ways).enumerate() {
            let (mark, look) = match at == self.at {
                true => (style::POINTER, style::bold()),
                false => ("  ", style::dim()),
            };
            let pad = " ".repeat(wide - text_width(name) + GAP);
            let first = Line::from(vec![
                Span::raw(" ".repeat(GAP)),
                Span::styled(format!("{mark}{name}"), look),
                Span::raw(pad),
            ]);
            let does = Line::from(Span::styled(printable(does), style::dim()));
            out.extend(wrap(&does, width, &first, &under));
        }
        out
    }
}

#[cfg(test)]
#[path = "scale_tests.rs"]
mod tests;

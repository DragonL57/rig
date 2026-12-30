//! Grouping finished blocks into the rows printed once above the live area.

use std::io::Write;

use ratatui::text::Line;

use super::{Block, Screen};
use crate::style::put;
use crate::wrap;

/// The blocks' rows, a blank row between blocks. A block that continues the chain of the one
/// before it takes its place under that bullet. The blank row after a chain is held live until
/// the next block arrives, so a chain spans frames without rewriting history.
pub(crate) fn grouped<W: Write>(screen: &mut Screen<W>, blocks: Vec<Block>) -> Vec<Line<'static>> {
    let mut out = vec![];
    for Block {
        mut lines,
        chain,
        goes_on,
        ..
    } in blocks
    {
        let joins = screen.gap && chain.is_some() && chain == screen.group;
        if screen.gap && !joins {
            out.push(Line::default());
        }
        if joins && let Some(bullet) = lines.first_mut().and_then(|head| head.spans.first_mut()) {
            bullet.content = "  ↳ ".into();
        }
        out.extend(lines);
        screen.gap = chain.is_some();
        screen.group = chain;
        if !screen.gap && !goes_on {
            out.push(Line::default());
        }
    }
    out
}

/// The live rows fitted to `width`, shifting the cursor down by rows split above it.
pub(crate) fn split(
    live: &[Line<'static>],
    mut cursor: Option<super::Cursor>,
    lead: usize,
    width: usize,
) -> (Vec<Line<'static>>, Option<super::Cursor>) {
    let given = cursor.map(|c| c.row);
    let mut out = vec![Line::default(); lead];
    for (at, line) in live.iter().enumerate() {
        let rows = wrap::fit(line.clone(), width);
        if let Some(c) = cursor.as_mut().filter(|_| given > Some(at + lead)) {
            c.row += rows.len() - 1;
        }
        out.extend(rows);
    }
    (out, cursor)
}

/// The live rows as they are drawn, and how many at the top were cut to fit.
pub(crate) fn render(split: &[Line<'static>], height: usize, colour: bool) -> (Vec<String>, usize) {
    let skipped = split.len().saturating_sub(height.saturating_sub(1).max(1));
    let rows = split[skipped..]
        .iter()
        .map(|line| {
            let mut row = String::new();
            put(&mut row, line, colour);
            row
        })
        .collect();
    (rows, skipped)
}

//! The terminal as the session draws it. Finished blocks are printed once, above a live area, in
//! the alternate screen; scrolling, selecting and copying the transcript are the interface's own
//! ([`super::selection`]). The live area (what runs now, the composer, a question) is the only
//! part redrawn: a frame with something finished erases it, prints that, and draws it again; any
//! other writes only the rows that changed. Each is one synchronized update, so the terminal never
//! shows the half-drawn state. Every row is at most the width, so the rows drawn are the rows
//! counted.

use std::fmt::Write as _;
use std::io::{self, Write};

use ratatui::text::Line;

use super::style::put;
use super::wrap::{self, fit};

mod block;
mod highlight;
mod history;
mod view;

pub(crate) use self::block::{Block, History};

/// Display gutters the screen adds under a bullet or a continuation.
const GUTTERS: [&str; 3] = ["  ↳ ", "  └ ", "  │ "];

/// The visible base terminal rows in screen order, and the transcript index of the first.
/// `content` is the number of rows above chrome that selection may cover.
#[derive(Clone, Debug, Default)]
pub(crate) struct RowMap {
    pub lines: Vec<Line<'static>>,
    pub top: usize,
    pub content: usize,
}

/// Where the visible rows sit in the transcript and where the live area starts.
#[derive(Clone, Copy)]
struct Frame {
    top: usize,
    content: usize,
    cursor_base: usize,
    height: usize,
}

/// Display columns of gutter at the start of `line`, or zero.
pub(crate) fn gutter_of(line: &Line<'static>) -> usize {
    let plain: String = line
        .spans
        .iter()
        .map(|span| span.content.as_ref())
        .collect();
    GUTTERS
        .into_iter()
        .find(|prefix| plain.starts_with(prefix))
        .map_or(0, wrap::width)
}

pub(crate) struct Screen<W: Write> {
    out: W,
    colour: bool,
    /// The live row the cursor was left on.
    cursor: usize,
    /// Where the cursor was shown last among the live rows.
    shown: Option<Cursor>,
    /// The composed ANSI strings of every visible row drawn last, selection included.
    painted: Vec<String>,
    /// The visible base rows and their transcript offset drawn last.
    view: RowMap,
    /// The history rows printed above the live area so far.
    printed: Vec<Line<'static>>,
    /// Whether each printed row ended a hard line (the last of a `fit` split).
    printed_hard: Vec<bool>,
    /// The chain of the block printed last, which a call in a later frame can continue. Its
    /// trailing gap stays live.
    group: Option<String>,
    gap: bool,
}

/// Where the composer's cursor goes: a row of the live area and a column.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Cursor {
    pub row: usize,
    pub column: usize,
}

/// The selection's spans over the first `content` content rows of a frame.
pub(crate) struct Selection {
    pub content: usize,
    pub spans: Vec<(usize, usize, usize)>,
}

/// A transcript window to show from logical line `from`.
#[derive(Clone, Copy)]
pub(crate) struct Viewport<'a> {
    pub from: usize,
    pub lines: &'a [Line<'static>],
}

impl<W: Write> Screen<W> {
    pub(crate) fn new(out: W, colour: bool) -> Self {
        Self {
            out,
            colour,
            cursor: 0,
            group: None,
            gap: false,
            painted: vec![],
            view: RowMap::default(),
            shown: None,
            printed: vec![],
            printed_hard: vec![],
        }
    }

    /// Prints `history` for good, then draws `live` below it, at most `height - 1` rows of it
    /// (its last ones), with the cursor at `cursor` or hidden.
    pub(crate) fn frame(
        &mut self,
        history: History,
        live: &[Line<'static>],
        cursor: Option<Cursor>,
        height: usize,
        width: usize,
    ) -> io::Result<()> {
        self.frame_selected(
            history,
            live,
            cursor,
            height,
            width,
            &Selection {
                content: 0,
                spans: vec![],
            },
        )
    }

    /// `frame`, with reverse-video `selected` spans over the first `content_rows` content rows.
    pub(crate) fn frame_selected(
        &mut self,
        history: History,
        live: &[Line<'static>],
        cursor: Option<Cursor>,
        height: usize,
        width: usize,
        sel: &Selection,
    ) -> io::Result<()> {
        let History { blocks, asking } = history;
        let mut cursor = cursor;
        // The chain's gap stays live: a blank row above the live area, the cursor under it.
        let lead = usize::from(self.gap);
        if let Some(cursor) = &mut cursor {
            cursor.row += lead;
        }
        // A question must visibly interrupt a chain, even if the next result succeeds.
        if asking {
            self.group = None;
        }
        let (split, cursor) = history::split(live, cursor, lead, width);
        let (rows, skipped) = history::render(&split, height, self.colour);
        let last = rows.len().saturating_sub(1);
        let cursor = cursor
            .filter(|c| c.row >= skipped && c.row - skipped <= last)
            .map(|c| Cursor {
                row: c.row - skipped,
                column: c.column,
            });
        let mut out = String::from("\x1b[?2026h");
        let full = !blocks.is_empty();
        if full {
            self.erase_into(&mut out);
            for line in history::grouped(self, blocks) {
                let rows = fit(line, width);
                let last = rows.len().saturating_sub(1);
                for (at, row) in rows.into_iter().enumerate() {
                    put(&mut out, &row, self.colour);
                    out.push_str("\r\n");
                    self.printed.push(row);
                    self.printed_hard.push(at == last);
                }
            }
            out.push_str(&rows.join("\r\n"));
        }
        // The printed rows above the live area are the transcript's scrollback. `head` is the
        // first of them that fits on screen; `top` is its index in the transcript.
        let live = &split[skipped..];
        let head = self
            .printed
            .len()
            .saturating_sub(height.saturating_sub(live.len()));
        let over = (self.printed.len() - head + live.len()).saturating_sub(height);
        let top = head + over;
        let content = (self.printed.len() - head).saturating_sub(over);
        let mut lines = self.printed[head..].to_vec();
        lines.extend(live.iter().cloned());
        lines.drain(..over);
        let top_changed = self.view.top != top || self.view.content != content;
        let frame = Frame {
            top,
            content,
            cursor_base: content,
            height,
        };
        let wrote = self.compose(&mut out, lines, frame, sel, cursor, full || top_changed);
        if !wrote {
            return Ok(());
        }
        out.push_str("\x1b[?2026l");
        self.out.write_all(out.as_bytes())?;
        self.out.flush()
    }

    /// Compose `lines` with `sel`, diff the composed ANSI rows against the last frame, write
    /// only those that changed, and put the cursor at `cursor_base + cursor.row` (or the last
    /// row when hidden). Returns whether anything was written.
    fn compose(
        &mut self,
        out: &mut String,
        lines: Vec<Line<'static>>,
        frame: Frame,
        sel: &Selection,
        cursor: Option<Cursor>,
        full: bool,
    ) -> bool {
        let Frame {
            top,
            content,
            cursor_base,
            height,
        } = frame;
        let content = content.min(lines.len());
        let mut composed: Vec<String> = lines
            .iter()
            .enumerate()
            .map(|(row, line)| {
                let mut text = String::new();
                if row < content {
                    let ranges: Vec<(usize, usize)> = (sel.spans.iter())
                        .filter(|(r, start, end)| *r == row && *end > *start)
                        .map(|(_, start, end)| (*start, *end))
                        .collect();
                    if ranges.is_empty() {
                        put(&mut text, line, self.colour);
                    } else {
                        highlight::paint(&mut text, line, &ranges, self.colour);
                    }
                } else {
                    put(&mut text, line, self.colour);
                }
                text
            })
            .collect();
        composed.resize(height.max(1), String::new());
        let cursor_at =
            cursor.map_or_else(|| lines.len().saturating_sub(1), |c| cursor_base + c.row);
        let changed = full || composed != self.painted;
        if !changed && cursor == self.shown && cursor_at == self.cursor {
            return false;
        }
        if changed {
            for (row, text) in composed.iter().enumerate() {
                if full || self.painted.get(row) != Some(text) {
                    let _ = write!(out, "\x1b[{}H\r\x1b[2K", row + 1);
                    out.push_str(text);
                }
            }
            self.painted.clone_from(&composed);
        }
        let _ = write!(out, "\x1b[{}H\r", cursor_at + 1);
        if let Some(Cursor { column, .. }) = cursor {
            if column > 0 {
                let _ = write!(out, "\x1b[{column}C");
            }
            out.push_str("\x1b[?25h");
        } else {
            out.push_str("\x1b[?25l");
        }
        // `clear` moves up this many rows from the terminal's cursor to reach the live area.
        self.cursor = cursor_at.saturating_sub(cursor_base);
        self.shown = cursor;
        self.view = RowMap {
            lines,
            top,
            content,
        };
        true
    }

    /// Takes the live area away and leaves the cursor where it started, shown: for leaving the
    /// session, or for handing the terminal to something else for a while.
    pub(crate) fn clear(&mut self) -> io::Result<()> {
        let mut out = String::from("\x1b[?2026h");
        self.erase_into(&mut out);
        if self.gap {
            out.push_str("\r\n");
        }
        self.group = None;
        self.gap = false;
        self.painted.clear();
        self.view = RowMap::default();
        self.shown = None;
        self.printed.clear();
        self.printed_hard.clear();
        out.push_str("\x1b[?25h\x1b[?2026l");
        self.cursor = 0;
        self.out.write_all(out.as_bytes())?;
        self.out.flush()
    }

    /// Clears the screen and its scrollback, the cursor at the top: another session's
    /// transcript is drawn from the start.
    pub(crate) fn reset(&mut self) -> io::Result<()> {
        self.cursor = 0;
        self.group = None;
        self.gap = false;
        self.painted.clear();
        self.view = RowMap::default();
        self.shown = None;
        self.printed.clear();
        self.printed_hard.clear();
        self.out
            .write_all(b"\x1b[?2026h\x1b[H\x1b[2J\x1b[3J\x1b[?2026l")?;
        self.out.flush()
    }

    /// The rows printed above the live area so far, and whether each ended a hard line.
    pub(crate) fn printed(&self) -> (&[Line<'static>], &[bool]) {
        (&self.printed, &self.printed_hard)
    }

    /// The visible base rows and their transcript offset from the frame drawn last.
    pub(crate) fn row_map(&self) -> &RowMap {
        &self.view
    }

    fn erase_into(&self, out: &mut String) {
        if self.cursor > 0 {
            let _ = write!(out, "\x1b[{}A", self.cursor);
        }
        out.push_str("\r\x1b[J");
    }

    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn output(&self) -> &W {
        &self.out
    }

    #[cfg(test)]
    pub(crate) fn output_mut(&mut self) -> &mut W {
        &mut self.out
    }
}

#[cfg(test)]
#[path = "screen_tests.rs"]
mod tests;

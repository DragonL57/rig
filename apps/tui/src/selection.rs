//! Document-style selection over logical transcript lines. `Line.text` holds the clean literal
//! content (gutter removed, `\u{a0}` restored on read), `Line.gutter` is the display column offset
//! the caller adds when painting the highlight, and `Point.col` indexes cells of clean text.

mod html;

pub(crate) use html::escape;

use std::time::{Duration, Instant};

use unicode_width::UnicodeWidthChar;

/// A repeated click in the same cell counts as a word or line selection only within this window.
const DOUBLE_CLICK: Duration = Duration::from_millis(500);

/// One logical transcript line: clean literal `text`, whether a hard line break follows it,
/// display columns of leading gutter, and an optional styled HTML fragment for rich paste.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Line {
    pub text: String,
    pub hard: bool,
    pub gutter: usize,
    pub html: Option<String>,
}

/// A position in the transcript: logical line index and display column within its clean text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Point {
    pub line: usize,
    pub col: usize,
}

/// The person's selection, kept after release until the next key or press.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Range,
    Word,
    Line,
}

/// The person's selection, kept after release until the next key or press.
#[derive(Clone, Debug, Default)]
pub(crate) struct Selection {
    anchor: Option<Point>,
    head: Option<Point>,
    mode: Mode,
    dragging: bool,
    clicks: u8,
    last: Option<Point>,
    last_at: Option<Instant>,
}

impl Selection {
    pub(crate) fn press(&mut self, at: Point, extend: bool) {
        if extend {
            if self.anchor.is_some() {
                self.head = Some(at);
                self.mode = Mode::Range;
                self.dragging = true;
                self.clicks = 0;
                self.last = None;
                self.last_at = None;
            }
            return;
        }
        let now = Instant::now();
        let repeat = !self.dragging
            && self.last == Some(at)
            && self.clicks < 3
            && self
                .last_at
                .is_some_and(|then| then.elapsed() < DOUBLE_CLICK);
        self.clicks = if repeat { self.clicks + 1 } else { 1 };
        self.last = Some(at);
        self.last_at = Some(now);
        self.anchor = Some(at);
        self.head = Some(at);
        self.dragging = true;
        self.mode = match self.clicks {
            2 => Mode::Word,
            3 => Mode::Line,
            _ => Mode::Range,
        };
    }

    pub(crate) fn drag(&mut self, at: Point) {
        if self.anchor.is_some() {
            self.head = Some(at);
            self.mode = Mode::Range;
            self.dragging = true;
            self.clicks = 0;
            self.last = None;
            self.last_at = None;
        }
    }

    pub(crate) fn release(&mut self) {
        self.dragging = false;
    }

    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    /// Whether the selection covers at least one character of text.
    pub(crate) fn active(&self, lines: &[Line]) -> bool {
        self.bounds(lines).is_some()
    }

    pub(crate) fn plain(&self, lines: &[Line]) -> String {
        let Some((start, end)) = self.bounds(lines) else {
            return String::new();
        };
        slice(lines, start, end)
    }

    pub(crate) fn rich(&self, lines: &[Line]) -> Option<String> {
        let (start, end) = self.bounds(lines)?;
        let last = end.line.min(lines.len().saturating_sub(1));
        let mut out = String::new();
        let mut found = false;
        for i in start.line.min(lines.len())..=last {
            let ln = lines.get(i)?;
            let Some(html) = ln.html.as_deref() else {
                continue;
            };
            let text = clean(ln);
            let from = if i == start.line {
                char_at(&text, start.col, false)
            } else {
                0
            };
            let to = if i == end.line {
                char_at(&text, end.col, true)
            } else {
                text.chars().count()
            };
            if let Some(piece) = html::slice(html, from, to) {
                if i > start.line && lines.get(i - 1).is_some_and(|prev| prev.hard) {
                    out.push_str("<br>");
                }
                found = true;
                out.push_str(&piece);
            }
        }
        found.then_some(out)
    }

    /// Reverse-video spans over `rows`, the clean-text cells of visible lines starting at `top`.
    pub(crate) fn spans(
        &self,
        lines: &[Line],
        rows: &[Vec<String>],
        top: usize,
    ) -> Vec<(usize, usize, usize)> {
        let Some((start, end)) = self.bounds(lines) else {
            return Vec::new();
        };
        if end.line < top || start.line >= top.saturating_add(rows.len()) {
            return Vec::new();
        }
        let first = start.line.max(top) - top;
        let last = end
            .line
            .min(top.saturating_add(rows.len()).saturating_sub(1))
            - top;
        let mut out = Vec::new();
        for r in first..=last {
            let Some(row) = rows.get(r) else { break };
            let line = top + r;
            let len = row.len();
            let from = if line == start.line {
                start.col.min(len)
            } else {
                0
            };
            let to = if line == end.line {
                end.col.min(len)
            } else {
                len
            };
            if to > from {
                out.push((r, from, to));
            }
        }
        out
    }

    /// The one effective range: a selection is active only when it covers transcript text.
    fn bounds(&self, lines: &[Line]) -> Option<(Point, Point)> {
        let a = self.anchor?;
        let b = self.head?;
        let (start, end) = match self.mode {
            Mode::Range => {
                if a == b {
                    return None;
                }
                (a.min(b), a.max(b))
            }
            Mode::Word => {
                let ln = lines.get(a.line)?;
                let text = clean(ln);
                let (first, last) = word_bounds(&text, char_at(&text, a.col, false));
                (first < last).then_some((
                    Point {
                        line: a.line,
                        col: col_at(&text, first),
                    },
                    Point {
                        line: a.line,
                        col: col_at(&text, last),
                    },
                ))?
            }
            Mode::Line => {
                let ln = lines.get(a.line)?;
                (!clean(ln).is_empty()).then_some((
                    Point {
                        line: a.line,
                        col: 0,
                    },
                    Point {
                        line: a.line,
                        col: usize::MAX,
                    },
                ))?
            }
        };
        (!slice(lines, start, end).is_empty()).then_some((start, end))
    }
}

/// Clean literal text between two points, without consulting selection state.
fn slice(lines: &[Line], start: Point, end: Point) -> String {
    let mut out = String::new();
    let last = end.line.min(lines.len().saturating_sub(1));
    for i in start.line.min(lines.len())..=last {
        let Some(ln) = lines.get(i) else { break };
        let chars: Vec<char> = clean(ln).chars().collect();
        let from = if i == start.line {
            char_at(&clean(ln), start.col, false).min(chars.len())
        } else {
            0
        };
        let to = if i == end.line {
            char_at(&clean(ln), end.col, true).min(chars.len())
        } else {
            chars.len()
        };
        for &c in chars.iter().take(to).skip(from) {
            out.push(c);
        }
        if i < last && ln.hard {
            out.push('\n');
        }
    }
    out
}

/// Display column where the char at `char_idx` starts, counting wide chars as two columns.
fn col_at(text: &str, char_idx: usize) -> usize {
    let mut col = 0;
    for (i, c) in text.chars().enumerate() {
        if i >= char_idx {
            break;
        }
        col += UnicodeWidthChar::width(c).unwrap_or(0);
    }
    col
}

/// Char index at display column `col`. An end bound includes the char occupying `col - 1`.
fn char_at(text: &str, col: usize, end: bool) -> usize {
    let mut at = 0;
    for (i, c) in text.chars().enumerate() {
        let wide = UnicodeWidthChar::width(c).unwrap_or(0);
        if end {
            if at >= col {
                return i;
            }
        } else if at + wide > col {
            return i;
        }
        at += wide;
    }
    text.chars().count()
}

fn clean(ln: &Line) -> String {
    ln.text.replace('\u{a0}', " ")
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn word_bounds(text: &str, col: usize) -> (usize, usize) {
    let chars: Vec<char> = text.chars().collect();
    let at = col.min(chars.len());
    let mut left = at;
    while left > 0 && is_word(chars[left - 1]) {
        left -= 1;
    }
    let mut right = at;
    while right < chars.len() && is_word(chars[right]) {
        right += 1;
    }
    if left < right {
        return (left, right);
    }
    let mut start = at;
    while start < chars.len() && !is_word(chars[start]) {
        start += 1;
    }
    let mut end = start;
    while end < chars.len() && is_word(chars[end]) {
        end += 1;
    }
    if start < end {
        (start, end)
    } else {
        (0, chars.len())
    }
}

#[cfg(test)]
#[path = "selection_tests.rs"]
mod tests;

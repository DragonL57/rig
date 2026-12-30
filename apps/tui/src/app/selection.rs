//! How the interface turns its blocks into selectable logical lines, and how the pointer moves
//! through them. A logical line is one hard line of the transcript, soft-wrapped rows joined;
//! what the terminal adds for its own layout (hanging indents, non-breaking spaces) is left out.

use std::fmt::Write as _;

use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::style::{Color, Modifier};

use super::{Action, App};
use crate::screen::RowMap;
use crate::selection::{Line, Point};

impl App {
    /// The copy action for the selection, if there is one: clean literal text and, where the
    /// selected lines carry formatting, an HTML fragment for rich paste.
    pub(crate) fn selection_copy(&self) -> Option<Action> {
        let plain = self.selection.plain(&self.transcript);
        (!plain.is_empty()).then(|| Action::CopySelection {
            plain,
            html: self.selection.rich(&self.transcript),
        })
    }

    /// What the pointer did: scroll the transcript, or start, extend and end a selection.
    pub(crate) fn mouse(&mut self, mouse: MouseEvent) {
        let content = self.content_rows();
        let bottom = self.transcript.len().saturating_sub(content);
        match mouse.kind {
            MouseEventKind::ScrollUp => {
                self.following = false;
                self.scroll = self.scroll.saturating_sub(3);
            }
            MouseEventKind::ScrollDown => {
                self.scroll = (self.scroll + 3).min(bottom);
                self.following = self.scroll >= bottom;
            }
            MouseEventKind::Down(MouseButton::Left) => {
                if let Some(at) = self.point(mouse.column, mouse.row) {
                    self.selection
                        .press(at, mouse.modifiers.contains(KeyModifiers::SHIFT));
                }
            }
            MouseEventKind::Drag(MouseButton::Left) => {
                if let Some(at) = self.point(mouse.column, mouse.row) {
                    self.selection.drag(at);
                }
            }
            MouseEventKind::Up(MouseButton::Left) => self.selection.release(),
            MouseEventKind::Down(_)
            | MouseEventKind::Drag(_)
            | MouseEventKind::Up(_)
            | MouseEventKind::Moved
            | MouseEventKind::ScrollLeft
            | MouseEventKind::ScrollRight => {}
        }
    }

    /// The rows the screen printed above the live area, and whether each ended a hard line.
    /// Selection works on what is actually on screen, including an answer still streaming.
    pub(crate) fn set_printed(&mut self, rows: &[ratatui::text::Line<'static>], hard: &[bool]) {
        self.transcript = rows
            .iter()
            .enumerate()
            .map(|(i, row)| {
                logical(
                    row,
                    hard.get(i).copied().unwrap_or(true),
                    crate::screen::gutter_of(row),
                )
            })
            .collect();
        self.rendered = rows.to_vec();
        let bottom = self.transcript.len().saturating_sub(self.content_rows());
        self.scroll = if self.following && !self.selection.active(&self.transcript) {
            bottom
        } else {
            self.scroll.min(bottom)
        };
    }

    /// The visible rows and transcript offset `Screen` drew last: the one coordinate system for
    /// clicks, highlight spans and scrolling.
    pub(crate) fn set_view(&mut self, view: &RowMap) {
        self.view = view.clone();
        self.scroll = view.top;
    }

    /// Display columns of the visible transcript viewport, one cell per column.
    pub(crate) fn viewport_rows(&self, content_rows: usize) -> Vec<Vec<String>> {
        (self.transcript.iter())
            .skip(self.scroll)
            .take(content_rows)
            .map(|line| {
                let mut cells = vec![];
                for c in line.text.chars() {
                    let wide = unicode_width::UnicodeWidthChar::width(c).unwrap_or(0);
                    cells.push(c.to_string());
                    for _ in 1..wide {
                        cells.push(String::new());
                    }
                }
                cells
            })
            .collect()
    }

    /// Reverse-video spans over the visible content rows.
    pub(crate) fn highlight(&self, content_rows: usize) -> Vec<(usize, usize, usize)> {
        (self.selection.spans(
            &self.transcript,
            &self.viewport_rows(content_rows),
            self.scroll,
        ))
        .into_iter()
        .map(|(row, start, end)| {
            let gutter = self
                .transcript
                .get(self.scroll + row)
                .map_or(0, |line| line.gutter);
            (row, start + gutter, end + gutter)
        })
        .collect()
    }

    /// How many rows at the top of the screen are transcript content, as `Screen` drew them.
    pub(crate) fn content_rows(&self) -> usize {
        if self.view.lines.is_empty() {
            self.height.saturating_sub(1).max(1)
        } else {
            self.view.content
        }
    }

    /// Whether the viewport is showing earlier transcript rows than the live end.
    pub(crate) fn scrolled(&self) -> bool {
        self.scroll != self.transcript.len().saturating_sub(self.content_rows())
    }

    /// Any key other than Ctrl-C disarms the quit window.
    pub(crate) fn clear_quit(&mut self, ctrl: bool, key: &crossterm::event::KeyEvent) {
        if !(ctrl && key.code == crossterm::event::KeyCode::Char('c')) {
            self.quitting = None;
        }
    }

    /// Where a screen row and column land in the logical transcript.
    fn point(&self, col: u16, row: u16) -> Option<Point> {
        if usize::from(row) >= self.content_rows() || usize::from(col) >= self.width {
            return None;
        }
        let line = self.scroll.checked_add(usize::from(row))?;
        let gutter = self.transcript.get(line)?.gutter;
        Some(Point {
            line,
            col: usize::from(col).saturating_sub(gutter),
        })
    }
}

/// One rendered row as a logical line: its clean text, hard-break flag, gutter and optional HTML.
fn logical(row: &ratatui::text::Line<'static>, hard: bool, gutter: usize) -> Line {
    let plain: String = row.spans.iter().map(|span| span.content.as_ref()).collect();
    let text = plain.get(gutter..).unwrap_or("").replace('\u{a0}', " ");
    Line {
        html: html_line(row, gutter),
        text,
        hard,
        gutter,
    }
}

/// The row's styled pieces as an HTML fragment, or `None` when nothing in it is styled. The
/// fragment's text is the same length as [`Line::text`], so a partial selection can slice it.
fn html_line(row: &ratatui::text::Line<'static>, gutter: usize) -> Option<String> {
    let mut out = String::new();
    let mut skip = gutter;
    let mut tagged = false;
    for span in &row.spans {
        let style = row.style.patch(span.style);
        let mut text = span.content.as_ref();
        if skip > 0 {
            let mut used = 0;
            let mut at = text.len();
            for (i, c) in text.char_indices() {
                used += unicode_width::UnicodeWidthChar::width(c).unwrap_or(0);
                if used >= skip {
                    at = i + c.len_utf8();
                    break;
                }
            }
            skip = skip.saturating_sub(used);
            text = text.get(at..).unwrap_or("");
            if text.is_empty() {
                continue;
            }
        }
        let mut tags: Vec<&str> = vec![];
        if style.add_modifier.contains(Modifier::BOLD) {
            tags.push("strong");
        }
        if style.add_modifier.contains(Modifier::ITALIC) {
            tags.push("em");
        }
        if style.add_modifier.contains(Modifier::UNDERLINED) {
            tags.push("u");
        }
        if style.fg == Some(Color::Cyan) {
            tags.push("code");
        }
        for tag in &tags {
            let _ = write!(out, "<{tag}>");
        }
        crate::selection::escape(&mut out, &text.replace('\u{a0}', " "));
        for tag in tags.iter().rev() {
            let _ = write!(out, "</{tag}>");
        }
        tagged |= !tags.is_empty();
    }
    tagged.then_some(out)
}

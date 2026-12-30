//! Repainting a transcript window when the person scrolls up above the live area.

use std::io::{self, Write};

use ratatui::text::Line;

use super::{Cursor, Screen, Selection, Viewport};
use crate::wrap;

impl<W: Write> Screen<W> {
    /// Draw transcript rows starting at `from` above the live area, with `selected` highlighted.
    /// Terminal scrollback holds the bottom of the transcript, so scrolling up repaints the
    /// visible window from the transcript itself in one synchronized update.
    pub(crate) fn show_view(
        &mut self,
        view: Viewport<'_>,
        live: &[Line<'static>],
        cursor: Option<Cursor>,
        height: usize,
        width: usize,
        sel: &Selection,
    ) -> io::Result<()> {
        let split: Vec<Line<'static>> = live
            .iter()
            .flat_map(|l| wrap::fit(l.clone(), width))
            .collect();
        let room = height.saturating_sub(split.len());
        let printed: Vec<Line<'static>> = view
            .lines
            .iter()
            .skip(view.from)
            .take(sel.content.min(room))
            .flat_map(|l| wrap::fit(l.clone(), width))
            .take(room)
            .collect();
        let shown = cursor.filter(|c| c.row <= split.len().saturating_sub(1));
        let content = printed.len();
        let mut lines = printed.clone();
        lines.extend(split);
        let mut out = String::from("\x1b[?2026h\x1b[H\x1b[2J");
        let frame = super::Frame {
            top: view.from,
            content,
            cursor_base: content,
            height,
        };
        let _ = self.compose(&mut out, lines, frame, sel, shown, true);
        out.push_str("\x1b[?2026l");
        self.printed = printed;
        self.printed_hard.clear();
        self.out.write_all(out.as_bytes())?;
        self.out.flush()
    }
}

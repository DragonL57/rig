//! Reverse-video painting of the selected cells on a row, inside the frame's single composed
//! pass. Chrome rows (the composer, its rules, the footer and controls) are never highlighted.

use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

use crate::style::put;

/// `line` with the display columns in `ranges` drawn in reverse video.
pub(crate) fn paint(
    out: &mut String,
    line: &Line<'static>,
    ranges: &[(usize, usize)],
    colour: bool,
) {
    let mut spans: Vec<Span<'static>> = vec![];
    let mut col = 0;
    for span in &line.spans {
        let style = line.style.patch(span.style);
        let mut chunk = String::new();
        let mut reversed = None;
        for c in span.content.chars() {
            let on = ranges
                .iter()
                .any(|(start, end)| col >= *start && col < *end);
            if reversed.is_some_and(|before| before != on) {
                push(
                    &mut spans,
                    std::mem::take(&mut chunk),
                    style,
                    reversed.unwrap_or(false),
                    colour,
                );
            }
            reversed = Some(on);
            chunk.push(c);
            col += unicode_width::UnicodeWidthChar::width(c).unwrap_or(0);
        }
        if !chunk.is_empty() {
            push(&mut spans, chunk, style, reversed.unwrap_or(false), colour);
        }
    }
    put(out, &Line::from(spans), true);
}

/// One piece of `line`, with reverse video even where colour is off.
fn push(out: &mut Vec<Span<'static>>, text: String, style: Style, reversed: bool, colour: bool) {
    let style = if colour {
        if reversed {
            style.add_modifier(Modifier::REVERSED)
        } else {
            style
        }
    } else if reversed {
        Style::new().add_modifier(Modifier::REVERSED)
    } else {
        Style::new()
    };
    out.push(Span::styled(text, style));
}

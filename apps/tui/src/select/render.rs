//! A choice drawn: its title wrapped (cut to the window, and whole to print above it), a window of
//! its options with the marked one, the line being typed, and the hint for the keys.

use std::ops::Range;

use ratatui::style::Style;
use ratatui::text::{Line, Span};

use super::{Choice, Select, Shape, Tabs, WINDOW};
use crate::list::{more, window_start};
use crate::printable::printable;
use crate::screen::Block;
use crate::style;
use crate::wrap::{line_width, width as text_width, wrap};

impl Select {
    /// The rows at `width`, and the cursor's place among them while typing.
    pub(crate) fn render(&self, width: usize) -> (Vec<Line<'static>>, Option<(usize, usize)>) {
        let mut out = titled(&self.title, width);
        if !out.is_empty() {
            out.push(Line::default());
        }
        if let Shape::Scale(ways) = &self.shape {
            out.extend(self.along(ways, width));
            return (out, None);
        }
        let listed = if self.direct { vec![] } else { self.rows() };
        if let Some(tabs) = self.tabs.as_ref().filter(|_| !self.direct) {
            out.extend(tabs.render(&self.matching(), width));
        }
        if let Some(search) = self.search.as_ref().filter(|_| !self.direct) {
            out.extend(search.render(listed.is_empty()));
        }
        // A long list shows a window around the marked option, and how many are past it.
        let now = listed.iter().position(|at| *at == self.at).unwrap_or(0);
        let start = window_start(now, listed.len(), WINDOW);
        let end = (start + WINDOW).min(listed.len());
        if start > 0 {
            out.push(more(start, "↑"));
        }
        if self.previews() {
            out.extend(self.beside(&listed[start..end], width));
        } else {
            let columns = self.columns(&listed[start..end], width);
            for &at in &listed[start..end] {
                out.extend(self.row(at, columns, width));
            }
        }
        if end < listed.len() {
            out.push(more(listed.len() - end, "↓"));
        }
        let mut cursor = None;
        if let Some(composer) = &self.typing {
            if !self.direct {
                out.push(Line::default());
            }
            let (rows, (row, column)) = composer.render(
                &Span::styled(format!("  {}", style::POINTER), style::bold()),
                "Type here",
                width,
            );
            cursor = Some((out.len() + row, column));
            out.extend(rows);
        }
        out.push(Line::default());
        out.push(Line::from(Span::styled(self.hint(), style::dim())));
        (out, cursor)
    }

    /// As [`Select::render`], in `room` rows: a title they have no place for keeps its first rows,
    /// and says how many more are above, where [`Select::whole`] is printed.
    pub(crate) fn within(
        &self,
        width: usize,
        room: usize,
    ) -> (Vec<Line<'static>>, Option<(usize, usize)>) {
        let (mut rows, mut cursor) = self.render(width);
        let spilled = self.spilled(width, room);
        if !spilled.is_empty() {
            let count = spilled.len();
            let s = if count == 1 { "" } else { "s" };
            let above = format!("  … {count} more row{s} above");
            rows.splice(spilled, [Line::from(Span::styled(above, style::dim()))]);
            if let Some((row, _)) = &mut cursor {
                *row -= count - 1;
            }
        }
        (rows, cursor)
    }

    /// The title whole, to be printed above the question; `None` when `room` rows hold it all.
    pub(crate) fn whole(&self, width: usize, room: usize) -> Option<Block> {
        if self.spilled(width, room).is_empty() {
            return None;
        }
        let title = self.title.clone();
        Some(Block::drawn(width, move |width| titled(&title, width)))
    }

    /// The title's rows `room` rows have no place for: never its first, the question itself.
    fn spilled(&self, width: usize, room: usize) -> Range<usize> {
        let title = titled(&self.title, width).len();
        let over = self.render(width).0.len().saturating_sub(room);
        let kept = match over {
            0 => title,
            // The row that says so takes the place of one more.
            over => title.saturating_sub(over + 1).max(1).min(title),
        };
        kept..title
    }

    /// Option `at` drawn: its mark, number or check, label, detail and value, in `columns`. Where
    /// the options have previews, the marked one's detail goes under its preview instead.
    pub(super) fn row(
        &self,
        at: usize,
        columns: (usize, usize),
        width: usize,
    ) -> Vec<Line<'static>> {
        let choice = &self.choices[at];
        let detail = match self.previews() {
            true => "",
            false => choice.detail.as_str(),
        };
        let marked = at == self.at;
        let mark = if marked {
            Span::styled(style::POINTER, style::bold())
        } else {
            Span::raw("  ")
        };
        let label_style = if marked {
            style::bold()
        } else {
            Default::default()
        };
        let check = match (self.multiple, self.checked.get(at)) {
            (true, Some(true)) => style::CHECKED,
            (true, Some(false)) if !choice.types => "[ ] ",
            _ => "",
        };
        let number = match self.search {
            Some(_) => String::new(),
            None => format!("{}. ", at + 1),
        };
        // The label padded only where something follows it: no row ends in spaces.
        let rest = Line::from(" ".repeat(number.len() + 2));
        // No column for the details: some row has no room for its own, so each goes under its
        // label, and every row reads the same.
        if columns.0 == 0 && !detail.is_empty() {
            let label = Line::from(vec![
                Span::styled(format!("{number}{check}"), label_style),
                Span::styled(printable(&choice.label), label_style),
            ]);
            let mut rows = wrap(&label, width, &Line::from(mark), &rest);
            let detail = Line::from(coded(detail, style::dim()));
            rows.extend(wrap(&detail, width, &rest, &rest));
            return rows;
        }
        let follows = !detail.is_empty() || self.adjustments.is_some();
        let label = padded(&choice.label, if follows { columns.0 } else { 0 });
        let mut line = Line::from(vec![
            Span::styled(format!("{number}{check}"), label_style),
            Span::styled(label, label_style),
        ]);
        if !detail.is_empty() {
            line.spans.push(Span::raw("  "));
            line.spans
                .extend(coded(&padded(detail, columns.1), style::dim()));
        }
        // The value is adjusted on the marked row alone: its arrows there, and only there.
        if let Some(adjustment) = self.adjustments.as_ref().and_then(|rows| rows.get(at))
            && let Some(value) = adjustment.values.get(adjustment.at)
        {
            let value = printable(value);
            let (text, look) = match marked {
                true => (format!("  ← {value} →"), style::bold()),
                false => (format!("    {value}"), style::dim()),
            };
            line.spans.push(Span::styled(text, look));
        }
        let first = Line::from(mark);
        if line_width(&first) + line_width(&line) <= width {
            // It fits: as it is, its columns' spaces kept (a wrap joins words with one).
            let mut row = first;
            row.spans.extend(line.spans);
            vec![row]
        } else {
            wrap(&line, width, &first, &rest)
        }
    }

    /// How wide the label and the detail columns are among `rows`: where any row has a detail,
    /// the details line up after the labels (at most a third of `width`; a longer label pushes
    /// its own row's along), and where a value follows, the values after the details too.
    fn columns(&self, rows: &[usize], width: usize) -> (usize, usize) {
        if rows.iter().all(|at| self.choices[*at].detail.is_empty()) {
            return (0, 0);
        }
        let widest =
            |of: &dyn Fn(&Choice) -> usize| rows.iter().map(|at| of(&self.choices[*at])).max();
        // Rows with nothing after their label (`Something else: type it`) leave its width be.
        let described = |c: &Choice| match c.detail.is_empty() && self.adjustments.is_none() {
            true => 0,
            false => text_width(&c.label),
        };
        let labels = widest(&described).unwrap_or(0).min(width / 3);
        let details = widest(&|c| text_width(&c.detail)).unwrap_or(0);
        let Some(adjustments) = &self.adjustments else {
            let label = |c: &Choice| text_width(&c.label).max(labels);
            let fits = |c: &Choice| c.detail.is_empty() || 8 + label(c) + details <= width;
            let fit = rows.iter().all(|at| fits(&self.choices[*at]));
            return (if fit { labels } else { 0 }, 0);
        };
        let values = rows.iter().filter_map(|at| adjustments.get(*at));
        let value = values
            .filter_map(|a| a.values.get(a.at))
            .map(|v| text_width(v))
            .max();
        // The mark, the number, the label, its gap, the detail and `  ← value →`: when a row
        // would not fit, the details go unaligned rather than wrap.
        let number = if self.search.is_some() { 0 } else { 4 };
        let row = 2 + number + labels + 2 + details + value.map_or(0, |v| v + 6);
        (labels, if row <= width { details } else { 0 })
    }

    /// The keys' hint under the choice: each key that does something here and what it does,
    /// in a word (`tab provider · enter select · esc cancel`). Moving (↑↓) and typing to search
    /// go without saying: the list and its search line show them.
    fn hint(&self) -> String {
        let keys: Vec<&str> = match self.typing {
            Some(_) if self.direct => vec!["enter send", &self.escape],
            Some(_) => vec!["enter send", "esc back"],
            None => {
                let searching = self.search.as_ref().is_some_and(|s| !s.is_empty());
                // The one list in tabs with a value per row is `/model`'s: its providers and
                // their models' reasoning.
                let tabs = self.tabs.as_ref().is_some_and(Tabs::several);
                let flags = [
                    (tabs, "tab provider"),
                    (self.adjustments.is_some(), "←→ reasoning"),
                    (self.multiple, "space check"),
                    (!self.multiple, "enter select"),
                    // Enter sends what is checked.
                    (self.multiple, "enter send"),
                ];
                let mut keys: Vec<&str> = (flags.iter())
                    .filter_map(|(on, key)| on.then_some(*key))
                    .collect();
                keys.push(if searching { "esc clear" } else { &self.escape });
                keys
            }
        };
        format!("  {}", keys.join(" · "))
    }
}

/// `text` made printable, in `style`, what it writes between backticks as code; a backtick with no
/// pair stays as it is.
pub(crate) fn coded(text: &str, style: Style) -> Vec<Span<'static>> {
    let text = printable(text);
    let mut spans = vec![];
    let mut rest = text.as_str();
    while let Some((before, (code, after))) =
        (rest.split_once('`')).and_then(|(before, from)| Some((before, from.split_once('`')?)))
    {
        spans.push(Span::styled(before.to_string(), style));
        spans.push(Span::styled(code.to_string(), style::code()));
        rest = after;
    }
    spans.push(Span::styled(rest.to_string(), style));
    spans.retain(|span| !span.content.is_empty());
    spans
}

/// `text` made printable, and padded with spaces to `columns` when it is narrower.
fn padded(text: &str, columns: usize) -> String {
    let text = printable(text);
    let pad = columns.saturating_sub(text_width(&text));
    format!("{text}{}", " ".repeat(pad))
}

/// `title` as rows of at most `width` columns.
fn titled(title: &[Line<'static>], width: usize) -> Vec<Line<'static>> {
    let rows = title.iter().flat_map(|line| title_rows(line, width));
    rows.collect()
}

/// A title row wrapped at words, its rows under its own indent: a long command stays readable.
fn title_rows(line: &Line<'static>, width: usize) -> Vec<Line<'static>> {
    // A row that fits keeps its spaces (the questions' tabs): a wrap joins words with one.
    let heading = line.spans.first().is_some_and(|span| span.content == "• ");
    if !heading && line_width(line) <= width {
        return vec![line.clone()];
    }
    let mut body = line.clone();
    let mut indent = String::new();
    while let Some(first) = body.spans.first_mut() {
        let text = first.content.to_string();
        let kept = text.trim_start();
        indent.push_str(text.strip_suffix(kept).unwrap_or_default());
        if kept.is_empty() {
            body.spans.remove(0);
        } else {
            first.content = kept.to_string().into();
            break;
        }
    }
    // A heading's bullet hangs: its rows go on under its words, not under the bullet.
    if body.spans.first().is_some_and(|span| span.content == "• ") {
        let bullet = body.spans.remove(0);
        let first = Line::from(vec![Span::raw(indent.clone()), bullet]);
        return wrap(&body, width, &first, &Line::from(format!("{indent}  ")));
    }
    let prefix = Line::from(indent);
    wrap(&body, width, &prefix, &prefix)
}

//! Slicing a well-formed styled HTML fragment by visible characters, keeping tags balanced.

use std::fmt::Write;

/// Append `text` as HTML text, escaping markup characters as one visible entity each.
pub(crate) fn escape(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
}

pub(super) fn slice(html: &str, from: usize, to: usize) -> Option<String> {
    if to <= from {
        return None;
    }
    let mut stack: Vec<String> = Vec::new();
    let mut out = String::new();
    let mut sink = Sink {
        from,
        to,
        visible: 0,
        started: false,
        stack: &mut stack,
        out: &mut out,
    };
    let mut chars = html.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '<' {
            let mut tag = String::new();
            let mut closed = false;
            for t in chars.by_ref() {
                if t == '>' {
                    closed = true;
                    break;
                }
                tag.push(t);
            }
            if closed {
                visit_tag(&tag, &mut sink);
                continue;
            }
            sink.push('<');
            for t in tag.chars() {
                sink.push(t);
            }
            continue;
        }
        if c == '&' {
            let mut entity = String::from("&");
            for e in chars.by_ref().take(15) {
                entity.push(e);
                if e == ';' {
                    break;
                }
            }
            if entity.ends_with(';') {
                sink.entity(&entity);
            } else {
                for e in entity.chars() {
                    sink.push(e);
                }
            }
            continue;
        }
        sink.push(c);
        if sink.started && sink.visible >= to {
            break;
        }
    }
    if sink.started {
        while let Some(tag) = sink.stack.pop() {
            let _ = write!(sink.out, "</{tag}>");
        }
        Some(out)
    } else {
        None
    }
}

struct Sink<'a> {
    from: usize,
    to: usize,
    visible: usize,
    started: bool,
    stack: &'a mut Vec<String>,
    out: &'a mut String,
}

impl Sink<'_> {
    fn push(&mut self, c: char) {
        if self.visible >= self.from && self.visible < self.to {
            self.open();
            self.out.push(c);
        }
        self.visible += 1;
    }

    fn entity(&mut self, entity: &str) {
        if self.visible >= self.from && self.visible < self.to {
            self.open();
            self.out.push_str(entity);
        }
        self.visible += 1;
    }

    fn open(&mut self) {
        if !self.started {
            for tag in self.stack.iter() {
                let _ = write!(self.out, "<{tag}>");
            }
            self.started = true;
        }
    }
}

fn visit_tag(tag: &str, sink: &mut Sink<'_>) {
    if let Some(name) = tag.strip_prefix('/') {
        let name = name.trim();
        if sink.started {
            if sink.stack.last().is_some_and(|top| top == name) {
                sink.stack.pop();
                let _ = write!(sink.out, "</{name}>");
            }
        } else {
            if let Some(at) = sink.stack.iter().rposition(|top| top == name) {
                sink.stack.remove(at);
            }
        }
        return;
    }
    let name = tag
        .split(|c: char| c.is_whitespace() || c == '/')
        .next()
        .unwrap_or("");
    if !name.is_empty() && !["br", "hr", "img", "input"].contains(&name) {
        sink.stack.push(name.to_owned());
        if sink.started {
            let _ = write!(sink.out, "<{tag}>");
        }
    }
}

//! The record of what went out of a conversation (C10): how much of it, its names, the files it
//! changed, and on the shelf its whole text, each output under its call's title. `told` says it.

use std::collections::HashMap;

use contracts::chat::ToolCall;

use crate::history::names::Names;
use crate::history::{Desk, Shelf, pointer, worth};

/// How many times a name counts for one the model wrote itself: it is what it works with.
pub(super) const WROTE: usize = 3;
/// The characters a call's title may take.
const TITLE: usize = 100;

/// Lines of a shelf, the first and the last.
pub(super) type Lines = (usize, usize);

/// A call that went with what it returned.
#[derive(Debug, Clone)]
pub(super) struct Went {
    id: String,
    /// What it was, in a line.
    pub(super) title: String,
    /// Where what it returned is, where that was long: what a model looks up.
    pub(super) returned: Option<Lines>,
}

/// All that went out of a conversation so far.
#[derive(Debug, Default, Clone)]
pub(super) struct Gone {
    pub(super) calls: Vec<Went>,
    /// Outputs put away, their calls still there: where each is, by its call's id.
    pub(super) outputs: HashMap<String, Option<Lines>>,
    /// Messages of the person's, and others said to the model.
    pub(super) said: usize,
    pub(super) names: Names,
    /// The files its calls changed, each once, in the order they last were.
    pub(super) changed: Vec<String>,
    pub(super) shelf: Option<Shelf>,
    /// The model's own account of the work, where it was asked for one.
    pub(super) account: String,
}

/// Where on the shelf a text is.
pub(super) struct Shelved {
    lines: Lines,
    file: String,
}

impl Shelved {
    /// The command that reads the lines from `first` to `last` of the file, counted from the text's
    /// own first, 0.
    pub(super) fn read(&self, first: usize, last: Option<usize>) -> String {
        let (start, end) = self.lines;
        let last = last.map_or(end, |last| start + last);
        format!("`sed -n '{},{last}p' {}`", start + first, self.file)
    }
}

impl Gone {
    /// `text`, said at `place`, goes under `head`: its names are kept, each counted `times`, and its
    /// whole put on the shelf, where there is one.
    pub(super) fn take(
        &mut self,
        (place, times): (usize, usize),
        head: &str,
        text: &str,
        desk: &Desk,
    ) -> Option<Shelved> {
        self.names.meet(text, place, times);
        let end = if text.ends_with('\n') { "" } else { "\n" };
        let shelf = (desk.shelve)(self.shelf.as_ref(), &format!("#### {head}\n{text}{end}"))?;
        // After its heading.
        let first = self.shelf.as_ref().map_or(0, |shelf| shelf.lines) + 2;
        let shelved = Shelved {
            lines: (first, shelf.lines),
            file: shelf.file.clone(),
        };
        self.shelf = Some(shelf);
        Some(shelved)
    }

    /// What `call` was given goes, or all of it: the files it changed are kept, unless it `failed`.
    pub(super) fn did(&mut self, call: &ToolCall, failed: bool, desk: &Desk) {
        for file in (desk.changes)(call).into_iter().filter(|_| !failed) {
            self.changed.retain(|changed| *changed != file);
            self.changed.push(file);
        }
    }

    /// `call`, made at `place`, goes with what it was `given`.
    pub(super) fn call(&mut self, place: usize, call: &ToolCall, given: &str, desk: &Desk) {
        let title = title(call, desk);
        self.take((place, WROTE), &title, given, desk);
        self.calls.push(Went {
            id: call.id.clone(),
            title,
            returned: None,
        });
    }

    /// What the call `id` returned goes after it; one put away before its call did is on the shelf
    /// already: the two are one that went now.
    pub(super) fn output(&mut self, place: usize, id: &str, content: &str, desk: &Desk) {
        let made = |went: &&mut Went| went.id == id;
        let title = self.calls.iter_mut().rev().find(made);
        let title = title.map_or_else(String::new, |went| went.title.clone());
        let lines = self.outputs.remove(id).unwrap_or_else(|| {
            let shelved = self.take((place, 1), &returned(&title), content, desk)?;
            worth(content).then_some(shelved.lines)
        });
        if let Some(went) = self.calls.iter_mut().rev().find(made) {
            went.returned = lines;
        }
    }

    /// `content`, what the call `id` of this `title` returned, is put away with the call left there:
    /// the pointer that stands for it.
    pub(super) fn put_away(
        &mut self,
        place: usize,
        (id, title): (&str, &str),
        content: &str,
        desk: &Desk,
    ) -> String {
        let shelved = self.take((place, 1), &returned(title), content, desk);
        let read = shelved.as_ref().map(|shelved| shelved.read(0, None));
        let lines = shelved.map(|shelved| shelved.lines);
        self.outputs.insert(id.to_string(), lines);
        pointer(content.chars().count(), read.as_deref())
    }
}

/// What `call` was, in a line.
pub(super) fn title(call: &ToolCall, desk: &Desk) -> String {
    let title = (desk.titles)(call);
    let line = title.lines().next().unwrap_or_default().trim();
    match line.char_indices().nth(TITLE) {
        Some((end, _)) => format!("{}…", line.get(..end).unwrap_or(line)),
        None => line.to_string(),
    }
}

/// What heads the output of the call of this `title` on the shelf.
pub(super) fn returned(title: &str) -> String {
    format!("returned: {title}")
}
